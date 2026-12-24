//! `aisdlc run --sandbox`: runs a build or test command in a throwaway container (docs/roadmap.md
//! section 4). The container gets a *copy* of the worktree (without `.git`, secrets or build output),
//! no network in the test phase, capped CPU, memory and process count, no capabilities, and never
//! the Docker socket. It uses the `docker` command line, which Docker, Rancher Desktop and Podman all
//! provide, instead of speaking the Engine API itself.
use crate::json::Json;
use crate::rules;
use crate::sqlite::{Error, Result};
use crate::vault::fail;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Spec {
    pub image: String,
    /// Where the copy of the worktree lives on the host.
    pub copy_dir: PathBuf,
    pub deps: Vec<String>,
    pub cmd: Vec<String>,
    pub cpus: String,
    pub memory: String,
    pub timeout: Duration,
    /// Folder inside the container that keeps downloaded dependencies between runs (`/root/.m2`).
    pub cache_path: Option<String>,
    /// Empty: the image's shared cache. Otherwise the volume is for this run alone and removed afterwards.
    pub cache_scope: String,
}

/// The `docker run` arguments for one phase. Pure, so the isolation flags are tested without Docker.
pub fn docker_args(s: &Spec, name: &str, network: bool, argv: &[String]) -> Vec<String> {
    let mut a: Vec<String> = ["run", "--rm", "--name", name, "--network", if network { "bridge" } else { "none" }, "--cpus", &s.cpus, "--memory", &s.memory, "--memory-swap", &s.memory, "--pids-limit", "512", "--cap-drop", "ALL", "--security-opt", "no-new-privileges", "--tmpfs", "/tmp:rw,size=512m", "-w", "/work"].iter().map(|x| x.to_string()).collect();
    a.push("-v".into());
    a.push(format!("{}:/work", s.copy_dir.display()));
    if let Some(c) = &s.cache_path {
        a.push("-v".into());
        a.push(format!("{}:{c}", cache_volume(&s.image, &s.cache_scope)));
    }
    a.push(s.image.clone());
    a.extend(argv.iter().cloned());
    a
}

/// One named volume per image (and scope), so a Java cache never mixes with a Python one.
pub fn cache_volume(image: &str, scope: &str) -> String {
    let safe: String = format!("{image}{scope}").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    format!("aisdlc-cache-{safe}")
}

const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".venv", ".gradle", ".mypy_cache", "__pycache__", ".pytest_cache", ".ruff_cache"];

/// Copies the worktree for the container. Symlinks are skipped (they could point outside), and so are
/// the files the guard calls secret.
pub fn copy_worktree(src: &Path, dst: &Path) -> Result<usize> {
    let policy = rules::Policy::default();
    let mut n = 0;
    walk(src, dst, &policy, &mut n)?;
    Ok(n)
}

fn walk(src: &Path, dst: &Path, policy: &rules::Policy, n: &mut usize) -> Result<()> {
    std::fs::create_dir_all(dst).map_err(|e| Error(format!("cannot create {}: {e}", dst.display())))?;
    for e in std::fs::read_dir(src).map_err(|e| Error(format!("cannot read {}: {e}", src.display())))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !rules::is_secret_path(policy, &name) {
                walk(&e.path(), &dst.join(&name), policy, n)?;
            }
        } else if ft.is_file() && !rules::is_secret_path(policy, &name) && !name.ends_with(".aisdlc-bak") {
            std::fs::copy(e.path(), dst.join(&name)).map_err(|er| Error(format!("cannot copy {name}: {er}")))?;
            *n += 1;
        }
    }
    Ok(())
}

pub struct Phase {
    pub name: &'static str,
    pub network: bool,
    pub exit: i32,
    pub ms: u128,
}

pub struct Outcome {
    pub phases: Vec<Phase>,
    pub image_id: String,
    pub commit: String,
}

impl Outcome {
    pub fn exit(&self) -> i32 {
        self.phases.iter().map(|p| p.exit).find(|c| *c != 0).unwrap_or(0)
    }

    /// One line of evidence: which commit, which image, what happened in each phase. No secret can be in it.
    pub fn evidence(&self, image: &str, cmd: &[String]) -> String {
        let phases = Json::Arr(self.phases.iter().map(|p| Json::obj([("phase", Json::from(p.name)), ("network", Json::Bool(p.network)), ("exit", Json::Num(f64::from(p.exit))), ("ms", Json::Num(p.ms as f64))])).collect());
        Json::obj([("commit", Json::from(self.commit.as_str())), ("image", Json::from(image)), ("image_id", Json::from(self.image_id.as_str())), ("command", Json::from(cmd.join(" ").as_str())), ("phases", phases)]).to_string()
    }
}

fn docker_out(args: &[&str]) -> Option<String> {
    let o = Command::new("docker").args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn commit_of(dir: &Path) -> String {
    Command::new("git").args(["rev-parse", "HEAD"]).current_dir(dir).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|| "no-git".into())
}

/// Runs one phase and waits, killing the container when the time is up.
fn run_phase(s: &Spec, name: &'static str, network: bool, argv: &[String], id: &str) -> Result<Phase> {
    let cname = format!("aisdlc-{id}-{name}");
    let started = Instant::now();
    let mut child = Command::new("docker").args(docker_args(s, &cname, network, argv)).stdin(Stdio::null()).spawn().map_err(|e| Error(format!("cannot start docker: {e}")))?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| Error(e.to_string()))? {
            return Ok(Phase { name, network, exit: st.code().unwrap_or(1), ms: started.elapsed().as_millis() });
        }
        if started.elapsed() > s.timeout {
            let _ = Command::new("docker").args(["kill", &cname]).output();
            let _ = child.wait();
            return Ok(Phase { name, network, exit: 124, ms: started.elapsed().as_millis() });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Copies `worktree` into `work_root` and runs it.
pub fn run(worktree: &Path, work_root: &Path, mut spec: Spec) -> Result<Outcome> {
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    spec.copy_dir = work_root.join(format!("{}-{millis}", std::process::id()));
    copy_worktree(worktree, &spec.copy_dir)?;
    execute(spec, commit_of(worktree))
}

/// Runs what is in `spec.copy_dir`, all of it, and removes that folder afterwards.
pub fn execute(spec: Spec, commit: String) -> Result<Outcome> {
    let result = phases(&spec);
    let _ = std::fs::remove_dir_all(&spec.copy_dir);
    if !spec.cache_scope.is_empty() && spec.cache_path.is_some() {
        let _ = docker_out(&["volume", "rm", "-f", &cache_volume(&spec.image, &spec.cache_scope)]);
    }
    let image_id = docker_out(&["image", "inspect", "--format", "{{.Id}}", &spec.image]).unwrap_or_else(|| "unknown".into());
    Ok(Outcome { phases: result?, image_id, commit })
}

/// The optional dependency phase (network on), then the command (network off).
fn phases(spec: &Spec) -> Result<Vec<Phase>> {
    if docker_out(&["version", "--format", "{{.Server.Version}}"]).is_none() {
        return fail("docker is not reachable: start Docker, Rancher Desktop or Podman first");
    }
    if spec.cmd.is_empty() {
        return fail("no command given: aisdlc run --sandbox [--image IMG] -- COMMAND ARGS");
    }
    let id = format!("{}-{}", std::process::id(), crate::util::random_hex(6));
    let mut phases = Vec::new();
    if !spec.deps.is_empty() {
        let p = run_phase(spec, "deps", true, &spec.deps, &id)?;
        let failed = p.exit != 0;
        phases.push(p);
        if failed {
            return Ok(phases);
        }
    }
    phases.push(run_phase(spec, "test", false, &spec.cmd, &id)?);
    Ok(phases)
}

/// `sandbox.image` of `.ai-sdlc/project.json`, when the project declares one.
pub fn image_from_project(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(".ai-sdlc").join("project.json")).ok()?;
    Json::parse(&text).ok()?.get("sandbox")?.get("image")?.as_str().map(str::to_string)
}

/// What a run that counts as evidence for a task executes. It is read from the project the hub lives in, so
/// the worker who is being checked chooses neither the command nor the image.
#[derive(Debug, PartialEq)]
pub struct TaskPlan {
    pub image: String,
    pub cmd: Vec<String>,
    pub deps: Vec<String>,
    pub cache: Option<String>,
}

pub fn task_plan(root: &Path) -> Result<TaskPlan> {
    let j = std::fs::read_to_string(root.join(".ai-sdlc").join("project.json")).ok().and_then(|t| Json::parse(&t).ok());
    let at = |a: &str, b: &str| j.as_ref().and_then(|j| j.get(a)).and_then(|v| v.get(b)).and_then(Json::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string);
    let (Some(image), Some(unit)) = (at("sandbox", "image"), at("commands", "unit")) else {
        return fail("a task's evidence needs `commands.unit` and `sandbox.image` in .ai-sdlc/project.json: a person sets them");
    };
    let shell = |line: String| vec!["sh".to_string(), "-c".to_string(), line];
    Ok(TaskPlan { image, cmd: shell(unit), deps: at("sandbox", "deps").map(shell).unwrap_or_default(), cache: at("sandbox", "cache") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec { image: "maven:3.9-eclipse-temurin-21".into(), copy_dir: PathBuf::from("/tmp/copy-1"), deps: vec![], cmd: vec!["mvn".into(), "-B".into(), "test".into()], cpus: "2".into(), memory: "2g".into(), timeout: Duration::from_secs(60), cache_path: Some("/root/.m2".into()), cache_scope: String::new() }
    }

    #[test]
    fn the_test_phase_has_no_network_and_every_hardening_flag() {
        let s = spec();
        let a = docker_args(&s, "n", false, &s.cmd);
        let joined = a.join(" ");
        for must in ["--network none", "--cap-drop ALL", "--security-opt no-new-privileges", "--pids-limit 512", "--memory 2g", "--memory-swap 2g", "--cpus 2", "--rm"] {
            assert!(joined.contains(must), "missing {must}: {joined}");
        }
        assert!(joined.ends_with("maven:3.9-eclipse-temurin-21 mvn -B test"), "{joined}");
        assert!(joined.contains("/tmp/copy-1:/work") && joined.contains("aisdlc-cache-maven-3-9-eclipse-temurin-21:/root/.m2"));
    }

    #[test]
    fn each_task_has_its_own_cache() {
        assert_ne!(cache_volume("maven:3.9", "-task-A"), cache_volume("maven:3.9", "-task-B"));
        assert_ne!(cache_volume("maven:3.9", "-task-A"), cache_volume("maven:3.9", ""));
    }

    #[test]
    fn the_dependency_phase_is_the_only_one_with_a_network() {
        let s = spec();
        assert!(docker_args(&s, "n", true, &s.cmd).join(" ").contains("--network bridge"));
        assert!(!docker_args(&s, "n", false, &s.cmd).join(" ").contains("bridge"));
    }

    #[test]
    fn nothing_dangerous_is_ever_mounted_or_granted() {
        let s = spec();
        for network in [true, false] {
            let args = docker_args(&s, "n", network, &s.cmd);
            let joined = args.join(" ");
            for never in ["--privileged", "--pid", "--ipc", "--userns", "--cap-add", "--device", "--volumes-from", "--uts"] {
                assert!(!args.iter().any(|t| t == never || t.starts_with(&format!("{never}="))), "{never} must never appear: {joined}");
            }
            for never in ["docker.sock", "/var/run", "--network host"] {
                assert!(!joined.contains(never), "{never} must never appear: {joined}");
            }
            assert_eq!(joined.matches(" -v ").count(), 2, "only the copy and the cache are mounted: {joined}");
        }
    }

    #[test]
    fn the_copy_leaves_out_git_secrets_symlinks_and_build_output() {
        let root = std::env::temp_dir().join(format!("aisdlc-sbx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (src, dst) = (root.join("src"), root.join("dst"));
        for d in [".git/hooks", "target/classes", "node_modules/x", "app/main", "secrets"] {
            std::fs::create_dir_all(src.join(d)).unwrap();
        }
        for (f, body) in [(".git/config", "x"), ("target/classes/A.class", "x"), ("node_modules/x/i.js", "x"), ("app/main/App.java", "class App {}"), (".env", "A=1"), (".env.example", "A="), ("server.pem", "k"), ("pom.xml", "<p/>"), ("secrets/db.txt", "p")] {
            std::fs::write(src.join(f), body).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", src.join("link")).unwrap();
        copy_worktree(&src, &dst).unwrap();
        let mut got: Vec<String> = Vec::new();
        fn list(d: &Path, base: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    list(&e.path(), base, out);
                } else {
                    out.push(e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        list(&dst, &dst, &mut got);
        got.sort();
        assert_eq!(got, vec![".env.example", "app/main/App.java", "pom.xml"]);
    }

    #[test]
    fn evidence_names_commit_image_and_each_phase() {
        let o = Outcome { phases: vec![Phase { name: "deps", network: true, exit: 0, ms: 5 }, Phase { name: "test", network: false, exit: 1, ms: 9 }], image_id: "sha256:abc".into(), commit: "deadbeef".into() };
        assert_eq!(o.exit(), 1);
        let e = o.evidence("maven:3.9", &["mvn".into(), "test".into()]);
        for part in ["\"commit\":\"deadbeef\"", "\"image_id\":\"sha256:abc\"", "\"command\":\"mvn test\"", "\"phase\":\"test\",\"network\":false,\"exit\":1"] {
            assert!(e.contains(part), "{e}");
        }
    }

    #[test]
    fn the_image_can_come_from_project_json() {
        let d = std::env::temp_dir().join(format!("aisdlc-sbx-pj-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".ai-sdlc")).unwrap();
        assert_eq!(image_from_project(&d), None);
        std::fs::write(d.join(".ai-sdlc/project.json"), r#"{"sandbox":{"image":"python:3.13-slim"}}"#).unwrap();
        assert_eq!(image_from_project(&d).as_deref(), Some("python:3.13-slim"));
    }

    #[test]
    fn a_task_runs_what_the_project_declares() {
        let d = std::env::temp_dir().join(format!("aisdlc-sbx-plan-{}", crate::util::random_hex(6)));
        std::fs::create_dir_all(d.join(".ai-sdlc")).unwrap();
        assert!(task_plan(&d).is_err(), "nothing declared, nothing runs");
        std::fs::write(d.join(".ai-sdlc/project.json"), r#"{"commands":{"unit":"mvn -B test"},"sandbox":{"image":"maven:3.9","deps":"mvn -B dependency:go-offline","cache":"/root/.m2"}}"#).unwrap();
        let plan = task_plan(&d).unwrap();
        assert_eq!((plan.image.as_str(), plan.cmd.join(" ").as_str(), plan.cache.as_deref()), ("maven:3.9", "sh -c mvn -B test", Some("/root/.m2")));
        assert_eq!(plan.deps.last().map(String::as_str), Some("mvn -B dependency:go-offline"));
    }
}
