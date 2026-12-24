//! The CI job's side of level 3: `aisdlc agents work` takes one task from the hub, makes a repository of its
//! own for it, runs the AI tool there and tells the hub how it ended. The tool gets a token for that one task
//! and a short list of environment variables: not the runner's token, not what the CI system put in the job.
use super::launcher::{cost_usd, git, git_io, program, render, write_run, Seat};
use crate::json::Json;
use crate::tls::Tls;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A whole history can be large; the hub is trusted, this only bounds a mistake.
const MAX_WORK: usize = 500_000_000;
/// What a program needs to run at all. Everything else is named with `--env`.
const KEEP: [&str; 16] = ["PATH", "HOME", "USER", "LOGNAME", "SHELL", "LANG", "LC_ALL", "TERM", "TMPDIR", "TEMP", "TMP", "SYSTEMROOT", "COMSPEC", "PATHEXT", "APPDATA", "USERPROFILE"];
const CERT: [&str; 3] = ["AISDLC_CA_FILE", "AISDLC_CLIENT_CERT", "AISDLC_CLIENT_KEY"];

/// The connector for the hub: the client certificate and CA named in the environment.
pub fn hub_tls() -> Result<Tls, String> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).ok_or_else(|| format!("{k} is not set"));
    let (cert, key) = (var("AISDLC_CLIENT_CERT")?, var("AISDLC_CLIENT_KEY")?);
    crate::tls::connector_with(std::env::var_os("AISDLC_CA_FILE").map(PathBuf::from).as_deref(), Some((&cert, &key)))
}

fn post(hub: &str, path: &str, token: &str, tls: &Tls, head: Option<&str>, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    if !hub.starts_with("https://") {
        return Err("the hub needs an https URL".into());
    }
    let mut headers = vec![("Authorization".to_string(), format!("Bearer {token}"))];
    headers.extend(head.map(|h| ("X-Aisdlc-Head".to_string(), h.to_string())));
    let r = crate::httpc::exchange(Some(tls), "POST", &format!("{}{path}", hub.trim_end_matches('/')), &headers, body, Duration::from_secs(120), MAX_WORK)?;
    Ok((r.status, r.body))
}

/// The worker's repository in the job, which the hub does not see: `mcp --connect` hands its commits in.
pub struct Sync {
    pub dir: PathBuf,
    /// Where the hub's branch was when the job started.
    pub start: String,
}

impl Sync {
    /// `task_commit` for a tool that cannot write `.git` itself. The hub checks the commit when it is handed in.
    pub fn commit(&self, message: &str) -> Result<String, String> {
        let quiet = ["-c", "core.hooksPath=/dev/null"];
        git(&self.dir, &["add", "-A"])?;
        git(&self.dir, &[&quiet[..], &["commit", "-q", "-m", message]].concat()).map_err(|e| if e.is_empty() { "nothing to commit".into() } else { e })?;
        git(&self.dir, &["rev-parse", "HEAD"])
    }

    pub fn push(&self, hub: &str, token: &str, tls: &Tls) -> Result<(), String> {
        if !git(&self.dir, &["status", "--porcelain"])?.is_empty() {
            return Err("uncommitted changes: commit first, only commits are handed in".into());
        }
        let head = git(&self.dir, &["rev-parse", "HEAD"])?;
        let pack = git_io(&self.dir, &[], &["pack-objects", "--revs", "--stdout", "--thin", "-q"], format!("{head}\n^{}\n", self.start).as_bytes())?;
        if pack.len() > crate::web::MAX_BODY {
            return Err(format!("the commits are {} KB, the hub takes {} KB: split the task", pack.len() / 1000, crate::web::MAX_BODY / 1000));
        }
        match post(hub, "/runner/push", token, tls, Some(&head), &pack)? {
            (200, _) => Ok(()),
            (status, why) => Err(format!("the hub did not take the commits ({status}): {}", String::from_utf8_lossy(&why))),
        }
    }
}

pub struct Work {
    pub hub: String,
    pub tool: String,
    pub runner_token: String,
    /// Names of variables the AI tool needs, e.g. its API key.
    pub env: Vec<String>,
    pub log: PathBuf,
}

/// The tool runs under our own user: without this it could read the runner's token from our memory.
#[cfg(target_os = "linux")]
fn close_memory() {
    extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    const PR_SET_DUMPABLE: i32 = 4;
    // SAFETY: sets one flag of this process; no pointer is passed.
    unsafe { prctl(PR_SET_DUMPABLE, 0u64, 0u64, 0u64, 0u64) };
}

#[cfg(not(target_os = "linux"))]
fn close_memory() {}

/// Takes and does one task. `None`: there was nothing to do. `Some(true)`: the worker reported.
pub fn work(w: &Work, exe: &Path) -> Result<Option<bool>, String> {
    close_memory();
    let tls = hub_tls()?;
    let ask = Json::obj([("tool", w.tool.as_str().into())]).to_string();
    let answer = match post(&w.hub, "/runner/claim", &w.runner_token, &tls, None, ask.as_bytes())? {
        (200, body) => body,
        (204, _) => return Ok(None),
        (status, why) => return Err(format!("the hub gave no task ({status}): {}", String::from_utf8_lossy(&why))),
    };
    let cut = answer.iter().position(|b| *b == b'\n').ok_or("the hub's answer is cut off")?;
    let task = Json::parse(std::str::from_utf8(&answer[..cut]).map_err(|e| e.to_string())?)?;
    let get = |k: &str| task.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    let base = std::env::temp_dir().join(format!("aisdlc-job-{}", crate::util::random_hex(8)));
    println!("task {} as {}", get("task"), get("agent"));
    let ended = run(w, exe, &tls, &task, &answer[cut + 1..], &base);
    let end = ended.as_ref().map_or("error", |e| *e);
    let _ = std::fs::remove_dir_all(&base);
    let mut done = Json::obj([("end", end.into())]);
    if let Some(usd) = std::fs::read(&w.log).ok().and_then(|l| cost_usd(&String::from_utf8_lossy(&l))) {
        done.set("usd", Json::Num(usd));
    }
    let said = post(&w.hub, "/runner/done", &get("token"), &tls, None, done.to_string().as_bytes());
    ended?;
    let (status, text) = said?;
    println!("{end}: {}", String::from_utf8_lossy(&text));
    Ok(Some(status == 200 && text == b"reported"))
}

fn run(w: &Work, exe: &Path, tls: &Tls, task: &Json, pack: &[u8], base: &Path) -> Result<&'static str, String> {
    let get = |k: &str| task.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    let (token, start, branch) = (get("token"), get("start"), get("branch"));
    let (dir, runs) = (base.join("repo"), base.join("run"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    git(&dir, &["init", "-q"])?;
    git_io(&dir, &[], &["index-pack", "--stdin"], pack)?;
    if let Some(Json::Obj(refs)) = task.get("refs") {
        for (name, at) in refs {
            git(&dir, &["update-ref", &format!("refs/heads/{name}"), at.as_str().unwrap_or("")])?;
        }
    }
    if git(&dir, &["config", "user.email"]).is_err() {
        git(&dir, &["config", "user.name", "ai-sdlc worker"])?;
        git(&dir, &["config", "user.email", "ai-sdlc-worker@localhost"])?;
    }
    if branch.is_empty() {
        git(&dir, &["checkout", "-q", "--detach", &start])?;
    } else {
        git(&dir, &["checkout", "-q", "-B", &branch, &start])?;
    }
    let s = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let mut server = vec!["mcp".to_string(), "--connect".into(), w.hub.clone()];
    if !branch.is_empty() {
        server.extend(["--sync".into(), s(&dir), start]);
    }
    let certs: Vec<(String, String)> = CERT.iter().filter_map(|k| Some((k.to_string(), std::env::var(k).ok()?))).collect();
    let seat = Seat { exe: s(exe), root: s(&dir), run_dir: s(&runs), workdir: s(&dir), server, server_env: certs };
    let (agent, role) = (get("agent"), get("role"));
    let mut vars = write_run(seat, &dir, &w.tool, &role, &runs, &dir, &get("handoff"), &token, &agent)?;
    vars.extend([("model", get("model")), ("task", get("task"))]);
    let template: Vec<String> = task.get("command").and_then(Json::as_array).unwrap_or_default().iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
    let argv = render(&template, &vars);
    let first = argv.first().ok_or("the hub named no command")?;
    let out = std::fs::File::create(&w.log).map_err(|e| format!("cannot write {}: {e}", w.log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let kept = KEEP.iter().chain(CERT.iter()).map(|k| k.to_string()).chain(w.env.iter().cloned()).filter_map(|k| Some((k.clone(), std::env::var_os(k)?)));
    let mut child = Command::new(program(first))
        .args(&argv[1..])
        .current_dir(&dir)
        .env_clear()
        .envs(kept)
        .envs([("AISDLC_TOKEN", token.as_str()), ("AISDLC_TOOL", &w.tool), ("AISDLC_AGENT", &agent), ("AISDLC_TASK", &get("task")), ("AISDLC_HUB", &w.hub)])
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("cannot start {first}: {e}"))?;
    let mut paused = Duration::ZERO;
    let limit = Duration::from_secs(task.get("seconds").and_then(Json::as_i64).unwrap_or(3600).max(1) as u64);
    let (began, mut beat) = (Instant::now(), Instant::now());
    let end = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(if status.success() { "exit" } else { "error" });
        }
        if began.elapsed() > limit + paused.min(Duration::from_secs(super::MAX_PAUSE as u64)) {
            break "timeout";
        }
        if beat.elapsed() >= Duration::from_secs(20) {
            // a hub that cannot be reached for a while is no reason to throw the work away; one that refuses the token is
            match post(&w.hub, "/runner/beat", &token, tls, None, b"{}") {
                Ok((200, t)) if t == b"stop" => break "stop",
                Ok((200, t)) if t == b"pause" => paused += beat.elapsed(),
                Ok((401, _)) => break "stop",
                _ => {}
            }
            beat = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let _ = child.kill();
    let _ = child.wait();
    Ok(end)
}
