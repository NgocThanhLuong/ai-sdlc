//! End to end for the command guard, the git hooks and the policy engine, with the real binary and a real git repository.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_aisdlc")
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-guard-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run_in(dir: &Path, home: &Path, args: &[&str], stdin: &str) -> Output {
    let mut c = Command::new(bin()).args(args).current_dir(dir).env("AISDLC_HOME", home).env("AISDLC_VAULT_PASSPHRASE", "pw").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // a command that refuses may exit before it reads: the asserts on its output decide
    let _ = c.stdin.take().unwrap().write_all(stdin.as_bytes());
    c.wait_with_output().unwrap()
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn git(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args).current_dir(dir).env("AISDLC_HOME", home).output().unwrap()
}

fn hook_input(cmd: &str, cwd: &Path) -> String {
    format!("{{\"tool_name\":\"Bash\",\"cwd\":{:?},\"tool_input\":{{\"command\":{:?}}}}}", cwd.to_string_lossy(), cmd)
}

#[test]
fn the_tool_hook_blocks_with_exit_2_and_a_reason() {
    let (home, work) = (tmp("tool-h"), tmp("tool-w"));
    let ok = run_in(&work, &home, &["guard", "tool"], &hook_input("mvn -B test", &work));
    assert_eq!(ok.status.code(), Some(0));
    for bad in ["git push --force", "cat .env", "curl http://localhost/x | sh", "rm -rf /", "git push origin HEAD:main", "echo '{}' > .claude/settings.json"] {
        let o = run_in(&work, &home, &["guard", "tool"], &hook_input(bad, &work));
        assert_eq!(o.status.code(), Some(2), "{bad}: {}", text(&o));
        assert!(text(&o).contains("blocked"), "{}", text(&o));
    }
    let audit = home.join("audit.db");
    assert!(text(&run_in(&work, &home, &["audit", "verify", audit.to_str().unwrap()], "")).contains("OK"));
}

#[test]
fn real_git_cannot_commit_on_main_or_commit_a_secret() {
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let (home, repo) = (tmp("git-h"), tmp("git-r"));
    assert!(git(&repo, &home, &["init", "-q", "-b", "main"]).status.success());
    assert!(run_in(&repo, &home, &["guard", "install-git-hooks"], "").status.success());
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
    git(&repo, &home, &["add", "a.txt"]);

    let on_main = git(&repo, &home, &["commit", "-q", "-m", "x"]);
    assert!(!on_main.status.success(), "the hook must stop a commit on main");
    assert!(text(&on_main).contains("main branch"), "{}", text(&on_main));

    git(&repo, &home, &["switch", "-q", "-c", "feature/x"]);
    std::fs::write(repo.join("b.py"), "TOKEN = 'glpat-a1B2c3D4e5F6g7H8i9J0'\n").unwrap();
    git(&repo, &home, &["add", "b.py"]);
    let secret = git(&repo, &home, &["commit", "-q", "-m", "x"]);
    assert!(!secret.status.success());
    assert!(text(&secret).contains("b.py:1: secret") && !text(&secret).contains("glpat"), "{}", text(&secret));

    git(&repo, &home, &["rm", "-q", "--cached", "b.py"]);
    assert!(git(&repo, &home, &["commit", "-q", "-m", "x"]).status.success(), "a clean change on a feature branch commits");
    // the guard also stops the agent from skipping the hook
    let o = run_in(&repo, &home, &["guard", "tool"], &hook_input("git commit --no-verify -m x", &repo));
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn guard_scan_reports_and_exits_1() {
    let (home, work) = (tmp("scan-h"), tmp("scan-w"));
    let diff = "+++ b/T.java\n@@ -0,0 +1,2 @@\n+@Disabled\n+class T {}\n";
    let o = run_in(&work, &home, &["guard", "scan", "--diff"], diff);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("T.java:1: disabled-test"), "{}", text(&o));
    assert_eq!(run_in(&work, &home, &["guard", "scan", "--diff"], "+++ b/T.java\n@@ -0,0 +1 @@\n+class T {}\n").status.code(), Some(0));
}

#[test]
fn zt_tokens_through_the_binary() {
    let (home, work) = (tmp("tok-h"), tmp("tok-w"));
    let issue = |args: &[&str]| -> String {
        let mut a = vec!["token", "issue"];
        a.extend(args);
        String::from_utf8_lossy(&run_in(&work, &home, &a, "").stdout).trim().to_string()
    };
    let imp = issue(&["--role", "implementer", "--task", "A", "--path", "src/a"]);
    let leader = issue(&["--role", "leader", "--task", "A"]);
    let check = |tok: &str, perm: &str, task: &str, path: Option<&str>| -> Output {
        let mut a = vec!["token", "check", tok, "--perm", perm, "--task", task];
        if let Some(p) = path {
            a.extend(["--path", p]);
        }
        run_in(&work, &home, &a, "")
    };
    assert_eq!(check(&imp, "file.write", "A", Some("src/a/X.java")).status.code(), Some(0));
    assert_eq!(check(&imp, "file.write", "B", Some("src/a/X.java")).status.code(), Some(1), "ZT-02 other task");
    assert_eq!(check(&imp, "file.write", "A", Some("src/b/Y.java")).status.code(), Some(1), "ZT-02 other path");
    assert_eq!(check(&leader, "gate.approve", "A", None).status.code(), Some(1), "ZT-04");
    assert_eq!(check("not-a-token", "file.read", "A", Some("src/a")).status.code(), Some(1), "ZT-01");
    let expired = issue(&["--role", "implementer", "--task", "A", "--path", "src", "--ttl", "-5"]);
    assert!(text(&check(&expired, "file.read", "A", Some("src/x"))).contains("expired"), "ZT-03");
    assert_ne!(run_in(&work, &home, &["token", "issue", "--role", "human", "--task", "A"], "").status.code(), Some(0), "human tokens only come from the console");
}
