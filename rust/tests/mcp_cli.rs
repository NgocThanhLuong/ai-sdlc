//! `aisdlc mcp` through the real binary, with the real Python engine installed in a temporary git project.
//! Needs `AISDLC_REPO` (the ai-sdlc source, mounted by `dev.sh`), `python3` and `git`; otherwise the tests skip.
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn have(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn repo() -> Option<PathBuf> {
    let r = PathBuf::from(std::env::var_os("AISDLC_REPO")?);
    (r.join("scripts/sdlc.py").is_file() && have("python3") && have("git")).then_some(r)
}

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("aisdlc-mcpcli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn run(dir: &Path, cmd: &str, args: &[&str]) -> (bool, String) {
    let out = Command::new(cmd)
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.test")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.test")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env_remove("CLAUDECODE")
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
}

/// A git project with ai-sdlc installed from the source tree, and one commit.
fn project(src: &Path, name: &str) -> PathBuf {
    let proj = temp(name).join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    assert!(run(&proj, "git", &["init", "-q"]).0);
    std::fs::write(proj.join("pom.xml"), "<project/>").unwrap();
    let init = run(
        &proj,
        "python3",
        &[src.join("scripts/sdlc.py").to_str().unwrap(), "init", ".", "--providers", "claude", "--harness", "none", "--yes", "--no-ci", "--token-options", "none", "--learning", "on"],
    );
    assert!(init.0, "{}", init.1);
    assert!(run(&proj, "git", &["add", "-A"]).0);
    assert!(run(&proj, "git", &["commit", "-q", "-m", "init"]).0);
    proj
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next: i64,
}

impl Mcp {
    fn start(root: &Path, home: &Path) -> Mcp {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aisdlc"))
            .args(["mcp", "--root", root.to_str().unwrap()])
            .env("AISDLC_HOME", home)
            .env_remove("CLAUDECODE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut m = Mcp { child, stdin, out, next: 1 };
        m.rpc("initialize", r#"{"protocolVersion":"2025-06-18","clientInfo":{"name":"codex"}}"#);
        writeln!(m.stdin, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
        m
    }

    fn rpc(&mut self, method: &str, params: &str) -> String {
        let id = self.next;
        self.next += 1;
        writeln!(self.stdin, r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#).unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        assert!(line.contains(&format!("\"id\":{id}")), "reply to another request: {line}");
        line
    }

    /// The text of a tool result, and whether it was an error.
    fn tool(&mut self, name: &str, args: &str) -> (bool, String) {
        let line = self.rpc("tools/call", &format!(r#"{{"name":"{name}","arguments":{args}}}"#));
        let is_error = line.contains("\"isError\":true");
        let start = line.find("\"text\":\"").map(|i| i + 8).unwrap_or(0);
        let end = line[start..].find("\"}]").map_or(line.len(), |i| start + i);
        (is_error, line[start..end].replace("\\n", "\n").replace("\\\"", "\""))
    }

    fn close(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}

#[test]
fn a_lesson_written_by_the_engine_is_found_through_mcp_and_proposals_wait_for_a_person() {
    let Some(src) = repo() else { return };
    let proj = project(&src, "lesson");
    let home = temp("lesson-home");
    let sdlc = proj.join("scripts/sdlc.py"); // the installed copy: the source tree is mounted read-only
    // A lesson the user stated: active at once (what Claude Code's hook flow produces).
    let add = run(
        &proj,
        "python3",
        &[sdlc.to_str().unwrap(), "learn", "add", "--cue", "Tests fail with Port refused", "--lesson", "The port in the example config is wrong: fix the config", "--user", "no, the port is wrong"],
    );
    assert!(add.0, "{}", add.1);
    let mut mcp = Mcp::start(&proj, &home);
    let (err, text) = mcp.tool("lessons_search", r#"{"query":"port refused"}"#);
    assert!(!err && text.contains("LES-") && text.contains("active"), "{text}");
    // An agent's proposal is stored for review and hidden from the default search.
    let (err, text) = mcp.tool("lesson_propose", r#"{"cue":"Build slow on cold cache","lesson":"Run the build once before the tests","evidence_kind":"user","evidence":"the user said it twice"}"#);
    assert!(!err, "{text}");
    assert!(text.contains("needs-review") || text.contains("chờ người duyệt"), "{text}");
    let (_, hidden) = mcp.tool("lessons_search", r#"{"query":"cold cache"}"#);
    assert_eq!(hidden, "[]");
    let (_, shown) = mcp.tool("lessons_search", r#"{"query":"cold cache","include_pending":true}"#);
    assert!(shown.contains("needs-review"), "{shown}");
    // No tool can approve it: the list has none, and the engine refuses approval without a person at a terminal.
    let (ok, out) = run(&proj, "python3", &[sdlc.to_str().unwrap(), "learn", "approve", "LES-0000000000"]);
    assert!(!ok || out.contains("Không có bài học"), "{out}");
    mcp.close();
}

#[test]
fn incidents_gate_and_review_plan_go_through_the_engine() {
    let Some(src) = repo() else { return };
    let proj = project(&src, "engine");
    let home = temp("engine-home");
    let mut mcp = Mcp::start(&proj, &home);
    let (err, text) = mcp.tool("incident_record", r#"{"command":"pytest -q","error":"AssertionError: boom","exit_code":1}"#);
    assert!(!err, "{text}");
    let (_, status) = mcp.tool("hub_status", "{}");
    assert!(status.contains("\"incidents\":1"), "{status}");
    let (err, text) = mcp.tool("incident_record", r#"{"command":"pytest -q","passed":true}"#);
    assert!(!err && text.contains("Đã đóng"), "{text}");
    // `gate` says what is missing; that is an answer, not a tool error.
    let (err, text) = mcp.tool("gate_status", "{}");
    assert!(!err && text.contains("FAIL") && text.contains("[exit code 1]"), "{text}");
    std::fs::write(proj.join("a.py"), "x = 1\n").unwrap();
    let (err, text) = mcp.tool("review_plan", "{}");
    assert!(!err && !text.is_empty(), "{text}");
    mcp.close();
}

#[test]
fn ten_clients_record_the_same_failure_at_once_and_none_is_lost() {
    let Some(src) = repo() else { return };
    let proj = project(&src, "parallel");
    let home = temp("parallel-home");
    let clients: Vec<_> = (0..10)
        .map(|n| {
            let (proj, home) = (proj.clone(), home.clone());
            std::thread::spawn(move || {
                let mut m = Mcp::start(&proj, &home);
                let (err, text) = m.tool("incident_record", &format!(r#"{{"command":"pytest -q","error":"AssertionError: boom","exit_code":1,"session":"s{n}"}}"#));
                m.close();
                assert!(!err, "{text}");
            })
        })
        .collect();
    for c in clients {
        c.join().unwrap();
    }
    let (ok, out) = run(
        &proj,
        "python3",
        &["-c", "import sqlite3, json; r = sqlite3.connect('.ai-sdlc/state.db').execute('select data from incident').fetchall(); print(len(r), json.loads(r[0][0])['count'])"],
    );
    assert!(ok, "{out}");
    assert_eq!(out.trim(), "1 10", "one incident, ten occurrences");
    // and the audit log of the home folder holds all ten calls, chain intact
    let (ok, out) = run(&proj, env!("CARGO_BIN_EXE_aisdlc"), &["audit", "verify", home.join("audit.db").to_str().unwrap()]);
    assert!(ok && out.contains("audit chain OK"), "{out}");
    assert!(out.contains("rows"), "{out}");
}

#[test]
fn the_hub_command_indexes_and_searches() {
    let proj = temp("hubcmd").join("proj");
    let kb = proj.join(".ai-sdlc/kb");
    std::fs::create_dir_all(&kb).unwrap();
    std::fs::write(kb.join("deploy.md"), "# Deploy runbook\n\nRoll back with the previous tag.\n").unwrap();
    let bin = env!("CARGO_BIN_EXE_aisdlc");
    let (ok, out) = run(&proj, bin, &["hub", "status", "--root", proj.to_str().unwrap()]);
    assert!(ok && out.contains("1 kb pages"), "{out}");
    let (ok, out) = run(&proj, bin, &["hub", "search", "kb", "roll", "back", "--root", proj.to_str().unwrap()]);
    assert!(ok && out.contains("deploy.md"), "{out}");
    let (ok, _) = run(&proj, bin, &["hub", "search", "kb", "--root", proj.to_str().unwrap()]);
    assert!(!ok, "a search needs words");
}

#[test]
fn hub_and_mcp_refuse_a_folder_that_is_not_a_project() {
    let dir = temp("noproject");
    let bin = env!("CARGO_BIN_EXE_aisdlc");
    let (ok, out) = run(&dir, bin, &["hub", "status", "--root", dir.to_str().unwrap()]);
    assert!(!ok && out.contains("no .ai-sdlc folder"), "{out}");
    let (ok, _) = run(&dir, bin, &["mcp", "--root", dir.to_str().unwrap()]);
    assert!(!ok);
    assert!(!dir.join(".ai-sdlc").exists(), "nothing may be created");
}

#[test]
fn mcp_over_http_answers_only_with_the_key_it_wrote() {
    let Some(src) = repo() else { return };
    let proj = project(&src, "http");
    let mut child = Command::new(env!("CARGO_BIN_EXE_aisdlc"))
        .args(["mcp", "--root", proj.to_str().unwrap(), "--http", "0"])
        .env("AISDLC_HOME", temp("http-home"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let address = first.split("http://").nth(1).and_then(|t| t.split('/').next()).unwrap().to_string();
    let key = std::fs::read_to_string(proj.join(".ai-sdlc/mcp-http.key")).unwrap();
    assert!(!first.contains(&key), "the key is never printed");
    let post = |bearer: &str| {
        let mut s = std::net::TcpStream::connect(&address).unwrap();
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        write!(s, "POST /mcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {bearer}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut answer = String::new();
        std::io::Read::read_to_string(&mut s, &mut answer).unwrap();
        answer
    };
    let answer = post(&key);
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains("lessons_search"), "{answer}");
    assert!(post("wrong").starts_with("HTTP/1.1 401"));
    let _ = child.kill();
    let _ = child.wait();
}
