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
    let mut child = Command::new(bin()).args(args).current_dir(work).env("AISDLC_HOME", home).env("AISDLC_VAULT_PASSPHRASE", "test-pass").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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

fn request(port: u16, method: &str, path: &str, cookie: &str, fields: &[(&str, &str)]) -> String {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let body = fields.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&");
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(c, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    out
}

/// Stops the console even when an assert fails, so a red run leaves no process behind.
struct Stop(Child);

impl Drop for Stop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Every new page through the real program: a tool runs, an issue moves, a server starts and stops, a file is saved.
#[test]
fn the_console_is_an_interface_for_the_tools() {
    let (home, work) = (tmp("ui-h"), tmp("ui-w"));
    std::fs::create_dir_all(work.join(".ai-sdlc")).unwrap();
    std::fs::write(work.join("app.py"), "def charge():\n    pass\n").unwrap();
    std::fs::create_dir_all(work.join(".ai-sdlc/kb")).unwrap();
    std::fs::write(work.join(".ai-sdlc/kb/refund.md"), "# Hoàn tiền\n\nQuy tắc hoàn tiền trong 7 ngày.\n").unwrap();
    std::fs::write(work.join(".ai-sdlc/kb/index.md"), "# Mục lục\n\nXem [hoàn tiền](refund.md).\n").unwrap();
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=ann", "-c", "user.email=a@e.test", "commit", "-qm", "docs: refunds"]] {
        assert!(Command::new("git").args(args).current_dir(&work).status().unwrap().success());
    }
    assert!(run(&work, &home, &["identity", "init", "--name", "ann"]).status.success());
    let (child, port) = serve(&["console", "--port", "0"], &work, &home);
    let _stop = Stop(child);
    let login = request(port, "POST", "/login", "", &[("pin", "correct horse")]);
    let cookie = login.split("Set-Cookie: ").nth(1).and_then(|c| c.split(';').next()).unwrap_or_else(|| panic!("{login}")).to_string();
    let get = |path: &str| request(port, "GET", path, &cookie, &[]);
    // with "no-referrer" a real browser posts "Origin: null" and every form is refused
    assert!(get("/tools").contains("Referrer-Policy: same-origin\r\n"));
    let csrf = get("/tools/run?t=text_encode").split("name=\"csrf\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let post = |path: &str, fields: &[(&str, &str)]| {
        let mut all = vec![("csrf", csrf.as_str())];
        all.extend_from_slice(fields);
        request(port, "POST", path, &cookie, &all)
    };

    for path in ["/tools", "/services", "/files", "/board", "/issue/new", "/kb", "/kb/new?template=adr", "/"] {
        assert!(get(path).starts_with("HTTP/1.1 200"), "{path}");
    }
    assert!(get("/kb?q=ho%C3%A0n").contains("href=\"/kb/page?path=refund.md\""), "search finds the page");
    let wiki = get("/kb/page?path=refund.md");
    assert!(wiki.contains("Trang liên kết tới đây") && wiki.contains("index.md") && wiki.contains("docs: refunds"), "{wiki}");
    let out = post("/tools/run", &[("tool", "text_encode"), ("operation", "sha256"), ("input", "abc")]);
    assert!(out.contains("Kết quả") && out.contains("ba7816bf8f01cfea"), "{out}");
    assert!(post("/tools/run", &[("tool", "code-outline"), ("file", "app.py")]).contains("function charge"));
    assert!(post("/tools/run", &[("tool", "guard-try"), ("command", "git push origin main")]).contains("blocked"));
    assert!(post("/tools/run", &[("tool", "code-outline"), ("file", "--root")]).contains("không được bắt đầu"));

    // a tool that changes something asks for the PIN
    let no_pin = post("/tools/run", &[("tool", "mail-clear")]);
    assert!(!no_pin.contains("Xong"), "{no_pin}");
    assert!(post("/tools/run", &[("tool", "mail-clear"), ("pin", "correct horse")]).contains("Xong"));

    // the value of a secret goes in once and is never shown
    let added = post("/tools/run", &[("tool", "vault-add"), ("name", "t1"), ("kind", "dev"), ("env", "TOKEN"), ("allow", "printenv TOKEN"), ("value", "zq-value-7788"), ("pin", "correct horse")]);
    assert!(added.contains("Xong") && !added.contains("zq-value-7788"), "{added}");
    let listed = post("/tools/run", &[("tool", "vault-list")]);
    assert!(listed.contains("t1") && !listed.contains("zq-value-7788"), "{listed}");

    // optional fields left empty are left out, filled ones reach the command
    assert!(post("/tools/run", &[("tool", "vault-edit"), ("name", "t1"), ("env", ""), ("allow", "printenv TOKEN"), ("pin", "correct horse")]).contains("updated &#39;t1&#39;"));
    assert!(post("/tools/run", &[("tool", "logs-purge"), ("age", ""), ("rows", ""), ("pin", "correct horse")]).contains("lines deleted"));
    assert!(post("/tools/run", &[("tool", "guard-hooks"), ("pin", "correct horse")]).contains("installed"));
    assert!(work.join(".git/hooks/pre-push").is_file());

    let made = post("/issue/save", &[("title", "Trả tiền <b>"), ("kind", "bug"), ("status", "todo"), ("priority", "1")]);
    assert!(made.contains("Location: /issue?id=T-1"), "{made}");
    assert!(get("/board").contains("Trả tiền &lt;b&gt;"), "shown escaped");
    // from a script (no terminal) nobody can finish an issue
    let closed = run(&work, &home, &["issue", "move", "T-1", "done"]);
    assert!(!closed.status.success() && text(&closed).contains("only a person"), "{}", text(&closed));
    assert!(!run(&work, &home, &["issue", "add", "--title", "x", "--status", "done"]).status.success());
    assert!(run(&work, &home, &["issue", "move", "T-1", "review"]).status.success());
    assert!(post("/issue/move", &[("id", "T-1"), ("status", "doing")]).contains("Location: /board"));
    assert!(get("/issue?id=T-1").contains("<option selected>doing</option>"));
    assert!(post("/issue/agent", &[("id", "T-1"), ("paths", "src"), ("pin", "correct horse")]).contains("Location: /tasks"));
    assert!(get("/tasks").contains("Trả tiền"), "the draft task is on the AI task page");

    let saved = post("/files/save", &[("path", "mock/api.json"), ("content", "{\"mocks\":[{\"path\":\"/ok\",\"response\":{\"body\":\"fine\"}}]}"), ("pin", "correct horse")]);
    assert!(saved.contains("Đã lưu"), "{saved}");
    assert!(post("/files/save", &[("path", "mock/api.json"), ("content", "{oops"), ("pin", "correct horse")]).contains("JSON sai"));
    assert!(post("/services/start", &[("tool", "mock"), ("name", "api"), ("port", "0")]).starts_with("HTTP/1.1 303"));
    let services = get("/services");
    let mock_port = services.split("http://127.0.0.1:").nth(1).and_then(|r| r.split('/').next()).unwrap_or_else(|| panic!("{services}")).to_string();
    let answer = post("/tools/run", &[("tool", "http-send"), ("method", "GET"), ("url", &format!("http://127.0.0.1:{mock_port}/ok"))]);
    assert!(answer.contains("-&gt; 200") && answer.contains("fine"), "{answer}");
    assert!(post("/services/stop", &[("id", "1")]).starts_with("HTTP/1.1 303"));
    assert!(get("/services").contains("Chưa chạy dịch vụ nào"));
    assert!(get("/services").contains("mock/&lt;tên&gt;.json"), "a hint is text, not markup");
}
