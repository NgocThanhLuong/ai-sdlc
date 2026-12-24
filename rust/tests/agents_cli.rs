//! The worker hub through the real binary: a supervisor process starts fake "AI" scripts as the leader and
//! the workers, which talk to the hub over MCP with the tokens the launcher gives them. The scripts stand in
//! for Claude Code and Codex (no model is called); everything else is the real thing: processes, tokens,
//! git worktrees, the hub database, the audit chain.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_aisdlc")
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-agents-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn aisdlc(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(bin()).args(args).current_dir(dir).env("AISDLC_HOME", home).env("AISDLC_ACTOR", "Lương").env_remove("AISDLC_TOKEN").stdin(Stdio::null()).output().unwrap()
}

fn out(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@e.test").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@e.test").output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn edit_hook(dir: &Path, home: &Path, token: Option<&str>, file: &str) -> Output {
    let input = format!(r#"{{"tool_name":"Edit","cwd":"{}","tool_input":{{"file_path":"{}"}}}}"#, dir.to_string_lossy().replace('\\', "/"), file);
    let mut c = Command::new(bin());
    c.args(["guard", "tool"]).current_dir(dir).env("AISDLC_HOME", home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    match token {
        Some(t) => c.env("AISDLC_TOKEN", t),
        None => c.env_remove("AISDLC_TOKEN"),
    };
    let mut child = c.spawn().unwrap();
    // a command that refuses may exit before it reads: the asserts on its output decide
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[test]
fn w10_the_file_hook_keeps_a_worker_inside_the_paths_of_its_task() {
    let (dir, home) = (tmp("hook"), tmp("hook-home"));
    let issue = |args: &[&str]| -> String {
        let mut a = vec!["token", "issue"];
        a.extend(args);
        String::from_utf8_lossy(&aisdlc(&dir, &home, &a).stdout).trim().to_string()
    };
    let worker = issue(&["--role", "implementer", "--task", "A", "--path", "src/model"]);
    let leader = issue(&["--role", "leader", "--task", "*"]);
    let outside = std::env::temp_dir().join("somewhere-else.txt").to_string_lossy().replace('\\', "/");
    let inside_abs = format!("{}/src/model/Deep/A.java", dir.to_string_lossy().replace('\\', "/"));
    let denied = |o: &Output| o.status.code() == Some(2);
    assert!(edit_hook(&dir, &home, Some(&worker), "src/model/A.java").status.success(), "inside its paths");
    assert!(edit_hook(&dir, &home, Some(&worker), &inside_abs).status.success(), "an absolute path inside the worktree and the paths");
    for bad in ["src/api/B.java", "src/modelX/A.java", "../outside.txt", "src/model/../api/B.java", &outside, "README.md"] {
        let o = edit_hook(&dir, &home, Some(&worker), bad);
        assert!(denied(&o), "{bad} must be denied: {}", out(&o));
    }
    assert!(out(&edit_hook(&dir, &home, Some(&worker), "src/api/B.java")).contains("outside the paths"), "and the reason says why");
    assert!(denied(&edit_hook(&dir, &home, Some(&leader), "src/model/A.java")), "the leader never edits files");
    assert!(denied(&edit_hook(&dir, &home, Some("garbage"), "src/model/A.java")), "a bad token is not 'no token'");
    assert!(edit_hook(&dir, &home, None, "src/api/B.java").status.success(), "a person without a token is not limited by this rule");
    aisdlc(&dir, &home, &["hub", "stop"]);
    assert!(denied(&edit_hook(&dir, &home, Some(&worker), "src/model/A.java")), "after `hub stop` the old token is void");
}

#[test]
fn a_worker_cannot_use_the_commands_that_are_a_persons_decisions() {
    let (dir, home) = (tmp("human"), tmp("human-home"));
    std::fs::create_dir_all(dir.join(".ai-sdlc")).unwrap();
    let as_worker = |args: &[&str]| -> Output { Command::new(bin()).args(args).current_dir(&dir).env("AISDLC_HOME", &home).env("AISDLC_TOKEN", "anything").stdin(Stdio::null()).output().unwrap() };
    for args in [vec!["agents", "task", "approve", "A"], vec!["agents", "task", "unblock", "A"], vec!["agents", "stop"], vec!["agents", "merged", "R"], vec!["agents", "answer", "1", "x"], vec!["agents", "evidence", "add", "--task", "A", "--check", "test", "--result", "pass", "--commit", "abc1234"], vec!["agents", "push", "R"]] {
        let o = as_worker(&args);
        assert!(!o.status.success() && out(&o).contains("a person's decision"), "{args:?}: {}", out(&o));
    }
    assert!(aisdlc(&dir, &home, &["agents", "task", "list"]).status.success(), "reading is fine");
}

fn start_supervisor(root: &Path, home: &Path) -> Child {
    Command::new(bin()).args(["agents", "run"]).current_dir(root).env("AISDLC_HOME", home).env("AISDLC_ACTOR", "Lương").env_remove("AISDLC_TOKEN").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

fn status(root: &Path, home: &Path, id: &str) -> String {
    let o = out(&aisdlc(root, home, &["agents", "task", "list"]));
    o.lines().find(|l| l.split_whitespace().next() == Some(id)).and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string()
}

fn wait_status(root: &Path, home: &Path, id: &str, want: &str) {
    let end = Instant::now() + Duration::from_secs(40);
    while Instant::now() < end {
        if status(root, home, id) == want {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    panic!("{id} never became {want}; now {}\n{}", status(root, home, id), out(&aisdlc(root, home, &["agents", "task", "list"])));
}

/// The fake AI. It is the leader (waits), a worker (changes a file, commits, reports) or a reviewer (approves),
/// and it only talks to the hub through the MCP server with the token it was given.
const FAKE_AI: &str = r#"#!/bin/sh
rpc() {
  { echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"fake-ai"}}}'
    echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
    echo "$1"; } | "$AISDLC_EXE" mcp --root "$AISDLC_ROOT" >> "$AISDLC_ROOT/.ai-sdlc/mcp-$AISDLC_AGENT.out" 2>&1
}
call() { rpc "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}"; }
case "$AISDLC_TASK" in
  '*') sleep 600 ;;
  *-review)
    call task_report "{\"task\":\"$AISDLC_TASK\",\"result\":{\"verdict\":\"approve\",\"summary\":\"reviewed\"}}" ;;
  *)
    mkdir -p src/model
    echo "class Model {}" > src/model/Model.java
    git add -A
    git -c user.name=fake -c user.email=fake@e.test commit -qm "implement $AISDLC_TASK"
    sha=$(git rev-parse HEAD)
    echo "$sha" > "$AISDLC_ROOT/.ai-sdlc/commit-$AISDLC_TASK.txt"
    call ask "{\"task\":\"$AISDLC_TASK\",\"to\":\"leader\",\"text\":\"is src/model right?\",\"refs\":[\"spec.md#2\"]}"
    call task_report "{\"task\":\"$AISDLC_TASK\",\"result\":{\"status\":\"done\",\"summary\":\"model added\",\"commit\":\"$sha\"}}" ;;
esac
"#;

#[test]
fn a_task_goes_from_plan_to_verified_with_real_processes_and_tokens() {
    if cfg!(windows) {
        return;
    }
    let (root, home) = (tmp("e2e"), tmp("e2e-home"));
    git(&root, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    std::fs::write(root.join(".gitignore"), ".ai-sdlc/\n").unwrap();
    std::fs::write(root.join("README.md"), "demo\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    let main_before = git(&root, &["rev-parse", "main"]);
    let script = root.join(".ai-sdlc/fake-ai.sh");
    std::fs::write(&script, FAKE_AI).unwrap();
    let s = script.to_string_lossy().replace('\\', "/");
    std::fs::write(
        root.join(".ai-sdlc/project.json"),
        format!(
            r#"{{"agents":{{"schedule":{{"utc_offset":"+00:00","hours":"00:00-23:59","workdays":["mon","tue","wed","thu","fri","sat","sun"]}},"tools":["claude","codex"],"commands":{{"claude":["sh","{s}"],"codex":["sh","{s}"]}}}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(root.join(".ai-sdlc/plan.json"), r#"{"tasks":[{"id":"A","req":"REQ-1","title":"Model","paths":["src/model"],"budget_minutes":5}]}"#).unwrap();
    let ok = |args: &[&str]| {
        let o = aisdlc(&root, &home, args);
        assert!(o.status.success(), "{args:?}: {}", out(&o));
        out(&o)
    };
    ok(&["agents", "plan", "import", ".ai-sdlc/plan.json"]);
    assert_eq!(status(&root, &home, "A"), "Draft");
    ok(&["agents", "task", "approve", "A"]);
    ok(&["agents", "task", "assign", "A", "implementer", "claude"]);
    let mut supervisor = start_supervisor(&root, &home);
    wait_status(&root, &home, "A", "InReview");
    // the worker ran in its own worktree, on its own branch, with a token for task A
    let branch = git(&root, &["branch", "--list", "feature/req-1-a"]);
    assert!(branch.contains("feature/req-1-a"), "{branch}");
    let sha = std::fs::read_to_string(root.join(".ai-sdlc/commit-A.txt")).unwrap().trim().to_string();
    assert_eq!(git(&root, &["rev-parse", "feature/req-1-a"]), sha, "the worker's commit is on its branch");
    assert_eq!(git(&root, &["rev-parse", "main"]), main_before, "main is untouched");
    assert_eq!(git(&root, &["status", "--porcelain"]), "", "the main worktree is clean");
    // the worker asked the leader a question through MCP; the hub recorded it
    let reviews = out(&aisdlc(&root, &home, &["agents", "task", "list"]));
    assert!(reviews.contains("A-review"), "{reviews}");
    // the reviewer (the other tool) is started, but cannot verify without the sandbox's evidence
    wait_status(&root, &home, "A-review", "Ready");
    assert_eq!(status(&root, &home, "A"), "InReview", "an approval without evidence did not verify the task");
    let log_of = |prefix: &str| std::fs::read_dir(root.join(".ai-sdlc")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix)).map(|e| std::fs::read_to_string(e.path()).unwrap()).collect::<String>();
    assert!(log_of("mcp-reviewer").contains("no sandbox evidence"), "the hub explained why: {}", log_of("mcp-reviewer"));
    assert!(log_of("mcp-implementer").contains("question 1 asked"), "the worker's question went through MCP: {}", log_of("mcp-implementer"));
    // the sandbox runner records the evidence for that commit; the review is assigned again and now passes
    ok(&["agents", "evidence", "add", "--task", "A", "--check", "test", "--result", "pass", "--commit", &sha]);
    ok(&["agents", "task", "assign", "A-review", "reviewer", "codex"]);
    wait_status(&root, &home, "A", "Verified");
    assert_eq!(status(&root, &home, "A-review"), "Done");
    let reports = ok(&["agents", "reports", "5"]);
    assert!(reports.contains("Hourly report") || reports.contains("Day plan"), "the hub posted its own reports: {reports}");
    ok(&["agents", "stop"]);
    std::thread::sleep(Duration::from_millis(2500));
    let ps = Command::new("sh").args(["-c", &format!("ps -eo args | grep '{s}' | grep -v grep | wc -l")]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ps.stdout).trim(), "0", "after `agents stop` no fake AI is left running");
    let _ = supervisor.kill();
    let _ = supervisor.wait();
    let verify = out(&aisdlc(&root, &home, &["audit", "verify", root.join(".ai-sdlc/agents.db").to_str().unwrap()]));
    assert!(verify.contains("audit chain OK"), "three processes wrote the hub's audit log: {verify}");
}
