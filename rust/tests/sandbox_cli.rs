//! `aisdlc run --sandbox --task` end to end, with a stand-in for `docker` that writes down what it was asked.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const DOCKER: &str = r#"#!/bin/sh
echo "$*" >> "$FAKE_LOG"
case "$1" in
  version) echo 1 ;;
  image) echo sha256:abc ;;
  run) for a in "$@"; do case "$a" in *:/work) (cd "${a%:/work}" && find . -type f | sort) >> "$FAKE_LOG" ;; esac; done ;;
esac
"#;

fn run(dir: &Path, program: &str, args: &[&str], env: &[(&str, &str)]) -> String {
    let o = Command::new(program).args(args).current_dir(dir).envs(env.iter().copied()).env_remove("AISDLC_TOKEN").output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success(), "{program} {args:?}: {text}");
    text
}

#[test]
fn a_tasks_evidence_run_sees_the_whole_commit_and_nothing_else_with_a_throwaway_cache() {
    let base = std::env::temp_dir().join(format!("aisdlc-sandbox-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, bin, log) = (base.join("shop"), base.join("bin"), base.join("docker.log"));
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    std::fs::create_dir_all(root.join("src/target")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("docker"), DOCKER).unwrap();
    std::fs::set_permissions(bin.join("docker"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(root.join(".ai-sdlc/project.json"), r#"{"commands":{"unit":"true"},"sandbox":{"image":"img:1","cache":"/root/.m2"},"agents":{"schedule":{"utc_offset":"+00:00","hours":"00:00-23:59","workdays":["mon","tue","wed","thu","fri","sat","sun"]}}}"#).unwrap();
    std::fs::write(root.join(".gitignore"), ".ai-sdlc/\nignored.txt\n").unwrap();
    // names that a copy of a live folder leaves out, but that are part of this commit
    for f in ["src/A.java", "src/target/T.java", ".env.test"] {
        std::fs::write(root.join(f), "x").unwrap();
    }
    run(&root, "git", &["init", "-q", "-b", "trunk"], &[]);
    run(&root, "git", &["add", "-A"], &[]);
    run(&root, "git", &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "c"], &[]);
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let env = [("PATH", path.as_str()), ("FAKE_LOG", log.to_str().unwrap()), ("AISDLC_HOME", base.join("home").to_str().unwrap())].map(|(k, v)| (k, v.to_string()));
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let aisdlc = env!("CARGO_BIN_EXE_aisdlc");
    std::fs::write(base.join("plan.json"), r#"{"tasks":[{"id":"A","req":"R","title":"t","paths":["src"]}]}"#).unwrap();
    run(&root, aisdlc, &["agents", "plan", "import", base.join("plan.json").to_str().unwrap()], &env);
    run(&root, aisdlc, &["agents", "task", "approve", "A"], &env);
    run(&root, aisdlc, &["agents", "task", "assign", "A", "implementer", "claude"], &env);
    run(&root, "git", &["branch", "feature/r-a"], &[]);
    std::fs::write(root.join("ignored.txt"), "x").unwrap();
    std::fs::write(root.join("src/Uncommitted.java"), "x").unwrap();
    for _ in 0..2 {
        let out = run(&root, aisdlc, &["run", "--sandbox", "--task", "A"], &env);
        assert!(out.contains("evidence recorded: A test pass"), "{out}");
    }
    let asked = std::fs::read_to_string(&log).unwrap();
    for committed in ["./src/A.java", "./src/target/T.java", "./.env.test"] {
        assert!(asked.contains(committed), "{committed} is in the commit: {asked}");
    }
    assert!(!asked.contains("ignored.txt") && !asked.contains("Uncommitted"), "{asked}");
    let volumes: Vec<&str> = asked.lines().filter_map(|l| l.strip_prefix("volume rm -f ")).collect();
    assert_eq!(volumes.len(), 2, "each run's cache is removed: {asked}");
    assert_ne!(volumes[0], volumes[1]);
    assert!(volumes.iter().all(|v| asked.contains(&format!("-v {v}:/root/.m2"))), "{asked}");
    assert_eq!(std::fs::read_dir(base.join("home/sandbox")).unwrap().count(), 0, "no checkout is left behind");
}
