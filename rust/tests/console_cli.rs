//! `identity`, `hub stop`, `console` and `kb serve` through the real binary.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_aisdlc")
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-console-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(bin()).args(args).current_dir(dir).env("AISDLC_HOME", home).env("AISDLC_IDENTITY_PIN", "correct horse").stdin(Stdio::null()).output().unwrap()
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[test]
fn identity_is_created_once_and_the_pin_is_not_stored() {
    let (home, work) = (tmp("id-h"), tmp("id-w"));
    assert!(run(&work, &home, &["identity", "init", "--name", "Lương"]).status.success());
    let again = run(&work, &home, &["identity", "init", "--name", "Other"]);
    assert!(!again.status.success() && text(&again).contains("already exists"), "{}", text(&again));
    let stored = std::fs::read_to_string(home.join("identity.json")).unwrap();
    assert!(stored.contains("Lương") && !stored.contains("correct horse"));
    let weak = run(&work, &tmp("id-h2"), &["identity", "init"]);
    assert!(weak.status.success(), "the default name comes from the environment");
}

#[test]
fn zt07_hub_stop_voids_tokens_and_is_audited() {
    let (home, work) = (tmp("stop-h"), tmp("stop-w"));
    let issued = run(&work, &home, &["token", "issue", "--role", "implementer", "--task", "A", "--path", "src"]);
    let token = String::from_utf8_lossy(&issued.stdout).trim().to_string();
    let check = |t: &str| run(&work, &home, &["token", "check", t, "--perm", "file.write", "--task", "A", "--path", "src/x"]).status.code();
    assert_eq!(check(&token), Some(0));
    let stop = run(&work, &home, &["hub", "stop"]);
    assert!(stop.status.success() && text(&stop).contains("void"), "{}", text(&stop));
    assert_eq!(check(&token), Some(1), "the old token is refused");
    let verify = run(&work, &home, &["audit", "verify", home.join("audit.db").to_str().unwrap()]);
    assert!(text(&verify).contains("audit chain OK"), "{}", text(&verify));
}

fn serve(args: &[&str], work: &Path, home: &Path) -> (Child, u16) {
    let mut child = Command::new(bin()).args(args).current_dir(work).env("AISDLC_HOME", home).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    let out = child.stdout.as_mut().unwrap();
    let mut byte = [0u8; 1];
    while out.read(&mut byte).unwrap_or(0) == 1 && byte[0] != b'\n' {
        line.push(byte[0] as char);
    }
    let port = line.split("127.0.0.1:").nth(1).and_then(|r| r.split('/').next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("no port in {line:?}"));
    (child, port)
}

fn get(port: u16, path: &str, host: &str) -> String {
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(c, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn the_console_and_kb_serve_start_only_with_an_identity_and_a_project() {
    let (home, work) = (tmp("srv-h"), tmp("srv-w"));
    let no_project = run(&work, &home, &["console"]);
    assert!(!no_project.status.success() && text(&no_project).contains("no .ai-sdlc folder"));
    std::fs::create_dir_all(work.join(".ai-sdlc")).unwrap();
    let no_identity = run(&work, &home, &["console", "--port", "0"]);
    assert!(!no_identity.status.success() && text(&no_identity).contains("identity init"), "{}", text(&no_identity));
    assert!(run(&work, &home, &["identity", "init", "--name", "t"]).status.success());
    for (args, expect) in [(vec!["console", "--port", "0"], "console"), (vec!["kb", "serve", "--port", "0"], "knowledge base")] {
        let (mut child, port) = serve(&args, &work, &home);
        let page = get(port, "/login", &format!("127.0.0.1:{port}"));
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("Đăng nhập"), "{expect}: {page}");
        assert!(get(port, "/", &format!("127.0.0.1:{port}")).starts_with("HTTP/1.1 303"), "needs a session");
        assert!(get(port, "/login", "evil.test").starts_with("HTTP/1.1 421"));
        let _ = child.kill();
        let _ = child.wait();
    }
}
