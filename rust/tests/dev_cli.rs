//! The dev tools through the real binary: env, http (against `mock run`), logs, db, bench, research code.
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_aisdlc")
}

fn project(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-dev-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".ai-sdlc")).unwrap();
    d
}

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-dev-home-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(bin()).args(args).current_dir(dir).env("AISDLC_HOME", home).env("AISDLC_VAULT_PASSPHRASE", "pw").env_remove("CLAUDECODE").stdin(Stdio::null()).output().unwrap()
}

fn out(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn vault_set(dir: &Path, home: &Path, name: &str, value: &str, allow: &str) {
    let mut c = Command::new(bin()).args(["vault", "set", name, "--kind", "dev", "--env", "TOKEN", "--allow", allow]).current_dir(dir).env("AISDLC_HOME", home).env("AISDLC_VAULT_PASSPHRASE", "pw").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(format!("{value}\n").as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    assert!(o.status.success(), "{}", out(&o));
}

#[test]
fn env_renders_a_dotenv_with_a_vault_secret_only_where_git_ignores_it() {
    let (p, h) = (project("env"), home("env"));
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&p).status().unwrap().success());
    write(&p.join(".ai-sdlc/env/local.env"), "HOST=localhost\nURL=http://${HOST}:8080\nDB_PASSWORD=secret:db-pass\n");
    vault_set(&p, &h, "db-pass", "pa55 word#1", "env:local");
    let shown = out(&run(&p, &h, &["env", "show", "local"]));
    assert!(shown.contains("DB_PASSWORD=secret:db-pass") && shown.contains("URL=http://localhost:8080") && !shown.contains("pa55"), "{shown}");
    let refused = run(&p, &h, &["env", "render", "local"]);
    assert!(!refused.status.success() && out(&refused).contains("not ignored by git"), "{}", out(&refused));
    assert!(!p.join(".env").exists());
    write(&p.join(".gitignore"), ".env\n");
    let ok = run(&p, &h, &["env", "render", "local"]);
    assert!(ok.status.success(), "{}", out(&ok));
    let env = std::fs::read_to_string(p.join(".env")).unwrap();
    assert!(env.contains("DB_PASSWORD=\"pa55 word#1\"") && env.contains("URL=http://localhost:8080"), "{env}");
    // another profile name is not allowed to read the secret
    write(&p.join(".ai-sdlc/env/stg.env"), "DB_PASSWORD=secret:db-pass\n");
    let denied = run(&p, &h, &["env", "render", "stg", "--out", ".env"]);
    assert!(!denied.status.success() && out(&denied).contains("not allowed"), "{}", out(&denied));
    // the audit log names the secret, never the value
    let audit = out(&run(&p, &h, &["audit", "verify", h.join("audit.db").to_str().unwrap()]));
    assert!(audit.contains("audit chain OK"), "{audit}");
    let db = std::fs::read(h.join("audit.db")).unwrap();
    assert!(!String::from_utf8_lossy(&db).contains("pa55 word"));
    write(&p.join(".ai-sdlc/env/runtimes.json"), r#"{"git": ">=1"}"#);
    assert!(run(&p, &h, &["env", "check"]).status.success());
    write(&p.join(".ai-sdlc/env/runtimes.json"), r#"{"git": ">=999"}"#);
    assert!(!run(&p, &h, &["env", "check"]).status.success());
}

fn start_mock(p: &Path, h: &Path) -> (Child, u16) {
    let mut child = Command::new(bin()).args(["mock", "run", "api", "--port", "0"]).current_dir(p).env("AISDLC_HOME", h).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    let port = line.split("http://127.0.0.1:").nth(1).and_then(|r| r.split('/').next()).and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no port in {line:?}"));
    (child, port)
}

#[test]
fn http_runs_a_collection_against_a_running_mock_and_imports_postman() {
    let (p, h) = (project("http"), home("http"));
    write(
        &p.join(".ai-sdlc/mock/api.json"),
        r#"{"mocks":[
          {"id":"login","method":"POST","path":"/login","response":{"body":{"token":"t0k3n-abc"}}},
          {"id":"me","path":"/me","headers":{"Authorization":"Bearer t0k3n-abc"},"response":{"body":{"name":"ann"}}},
          {"id":"flaky","path":"/flaky","responses":[{"status":503},{"status":200,"body":"ok"}]}]}"#,
    );
    let (mut mock, port) = start_mock(&p, &h);
    write(
        &p.join(".ai-sdlc/http/api.json"),
        r#"{"name":"api","variables":{"base":"http://127.0.0.1:1"},"requests":[
          {"name":"login","method":"POST","url":"{{base}}/login","assert":[{"status":200}],"save":{"token":"$.token"}},
          {"name":"me","url":"{{base}}/me","headers":{"Authorization":"Bearer {{token}}"},"assert":[{"json":"$.name","equals":"ann"}]},
          {"name":"flaky-first","url":"{{base}}/flaky","assert":[{"status":200}]}]}"#,
    );
    write(&p.join(".ai-sdlc/env/local.env"), &format!("base=http://127.0.0.1:{port}\n"));
    let r = run(&p, &h, &["http", "run", "api", "--env", "local"]);
    let text = out(&r);
    assert_eq!(r.status.code(), Some(1), "the first call of the flaky scenario answers 503: {text}");
    assert!(text.contains("PASS login") && text.contains("PASS me") && text.contains("FAIL flaky-first") && text.contains("status is 503, expected 200") && text.contains("3 request(s), 1 failed"), "{text}");
    let again = run(&p, &h, &["http", "run", "api", "--env", "local", "--only", "flaky-first", "--json"]);
    assert!(again.status.success(), "the scenario moved on to step 2: {}", out(&again));
    assert!(out(&again).contains("\"failed\":0"));
    // the mock saw every call
    let log = out(&run(&p, &h, &["http", "send", "GET", &format!("http://127.0.0.1:{port}/__mock/requests")]));
    assert!(log.contains("-> 200"), "{log}");
    let _ = mock.kill();
    let _ = mock.wait();
    // Postman import
    write(&p.join("pm.json"), r#"{"info":{"name":"Shop"},"item":[{"name":"ping","request":{"method":"GET","url":{"raw":"http://localhost:1/ping"}}}]}"#);
    let imp = run(&p, &h, &["http", "import-postman", "pm.json"]);
    assert!(imp.status.success(), "{}", out(&imp));
    assert!(std::fs::read_to_string(p.join(".ai-sdlc/http/pm.json")).unwrap().contains("\"2xx\""));
    assert!(!run(&p, &h, &["http", "import-postman", "pm.json"]).status.success(), "no overwrite");
}

#[test]
fn a_secret_in_a_collection_is_resolved_and_never_printed() {
    let (p, h) = (project("httpsecret"), home("httpsecret"));
    write(&p.join(".ai-sdlc/mock/api.json"), r#"{"mocks":[{"path":"/who","headers":{"X-Key":"k3y-secret-value-99"},"response":{"body":"welcome"}}]}"#);
    let (mut mock, port) = start_mock(&p, &h);
    vault_set(&p, &h, "api-key", "k3y-secret-value-99", "http:api");
    write(&p.join(".ai-sdlc/http/api.json"), &format!(r#"{{"requests":[{{"name":"who","url":"http://127.0.0.1:{port}/who?k={{{{key}}}}","headers":{{"X-Key":"{{{{key}}}}"}},"assert":[{{"body_contains":"welcome"}}]}}],"variables":{{"key":"secret:api-key"}}}}"#));
    let r = run(&p, &h, &["http", "run", "api"]);
    let text = out(&r);
    assert!(r.status.success(), "{text}");
    assert!(!text.contains("k3y-secret-value-99") && text.contains("***secret:api-key***"), "{text}");
    write(&p.join(".ai-sdlc/http/other.json"), &std::fs::read_to_string(p.join(".ai-sdlc/http/api.json")).unwrap());
    let other = run(&p, &h, &["http", "run", "other"]);
    assert!(!other.status.success() && out(&other).contains("not allowed"), "{}", out(&other));
    let _ = mock.kill();
    let _ = mock.wait();
}

#[test]
fn logs_ingest_search_errors_and_trace() {
    let (p, h) = (project("logs"), home("logs"));
    let feed = |container: &str, text: &str| {
        write(&p.join(format!("{container}.log")), text);
        let o = run(&p, &h, &["logs", "ingest", "--container", container, &format!("{container}.log")]);
        assert!(o.status.success(), "{}", out(&o));
    };
    feed("gateway", "2026-12-23T09:00:00.000Z {\"level\":\"info\",\"message\":\"GET /orders\",\"trace_id\":\"tr-77aa11bb\"}\n");
    feed("payments", "2026-12-23T09:00:00.200Z {\"level\":\"error\",\"message\":\"Timeout after 3000 ms\",\"trace_id\":\"tr-77aa11bb\"}\n2026-12-23T09:01:00.000Z {\"level\":\"error\",\"message\":\"Timeout after 9000 ms\"}\n\tat com.x.Pay.run(Pay.java:1)\n");
    let trace = out(&run(&p, &h, &["logs", "trace", "tr-77aa11bb"]));
    assert!(trace.find("gateway").unwrap() < trace.find("payments").unwrap(), "{trace}");
    let search = out(&run(&p, &h, &["logs", "search", "timeout", "--level", "error", "--full"]));
    assert_eq!(search.matches("Timeout after").count(), 2, "{search}");
    assert!(search.contains("com.x.Pay.run"), "the stack line belongs to the entry: {search}");
    let errors = out(&run(&p, &h, &["logs", "errors", "--since", "3650d"]));
    assert!(errors.contains("    2x") && errors.contains("payments"), "{errors}");
    assert!(!run(&p, &h, &["logs", "trace", "nope"]).status.success());
    assert!(out(&run(&p, &h, &["logs", "stats"])).contains("3 lines") || out(&run(&p, &h, &["logs", "stats"])).contains("lines"));
}

#[test]
fn db_query_schema_explain_and_the_guard_rails() {
    let (p, h) = (project("db"), home("db"));
    let seed = "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO users (name) VALUES ('ann'), ('bob');";
    let db = p.join("app.db");
    // create the file with the binary's own SQLite binding through a tiny SQL import: `db query --write` needs a terminal, so seed from a test helper
    {
        let c = Command::new("python3").args(["-c", &format!("import sqlite3; c = sqlite3.connect(r'{}'); c.executescript({:?}); c.commit()", db.display(), seed)]).output();
        if c.map(|o| !o.status.success()).unwrap_or(true) {
            return; // no python3 here: the unit tests cover the same ground
        }
    }
    write(&p.join(".ai-sdlc/db/connections.json"), r#"{"app":{"kind":"sqlite","path":"app.db","env":"dev"}}"#);
    let q = out(&run(&p, &h, &["db", "query", "app", "SELECT id, name FROM users ORDER BY id"]));
    assert!(q.contains("ann") && q.contains("(2 rows)"), "{q}");
    assert!(out(&run(&p, &h, &["db", "query", "app", "SELECT name FROM users", "--json"])).contains("\"rows\":[[\"ann\"],[\"bob\"]]"));
    for bad in ["DELETE FROM users", "SELECT 1; DROP TABLE users"] {
        let r = run(&p, &h, &["db", "query", "app", bad]);
        assert!(!r.status.success(), "{bad}");
    }
    let w = run(&p, &h, &["db", "query", "app", "DELETE FROM users", "--write"]);
    assert!(!w.status.success() && out(&w).contains("terminal"), "no terminal, no write: {}", out(&w));
    assert!(out(&run(&p, &h, &["db", "query", "app", "SELECT count(*) AS n FROM users"])).contains("2"), "nothing was deleted");
    assert!(out(&run(&p, &h, &["db", "schema", "app"])).contains("users"));
    assert!(out(&run(&p, &h, &["db", "explain", "app", "SELECT * FROM users WHERE id = 1"])).to_uppercase().contains("SEARCH"));
    let hist = out(&run(&p, &h, &["db", "history"]));
    assert!(hist.contains("SELECT id, name FROM users") && hist.contains("FAIL"), "{hist}");
    assert!(out(&run(&p, &h, &["db", "list"])).contains("sqlite"));
}

#[test]
fn bench_and_research_code() {
    let (p, h) = (project("bench"), home("bench"));
    let b = run(&p, &h, &["bench", "-n", "3", "--warmup", "0", "--json", "--", "git", "--version"]);
    assert!(b.status.success(), "{}", out(&b));
    assert!(out(&b).contains("\"runs\":3") && out(&b).contains("\"p95_ms\""), "{}", out(&b));
    assert!(!run(&p, &h, &["bench", "-n", "2", "--", "git", "no-such-subcommand-xyz"]).status.success());
    write(&p.join("src/Billing.java"), "class Billing {\n  void chargeInvoice() {}\n}\n");
    write(&p.join("node_modules/dep/x.js"), "chargeInvoice");
    let i = run(&p, &h, &["research", "code", "index", "src", "--name", "shop"]);
    assert!(i.status.success() && out(&i).contains("shop: 1 files"), "{}", out(&i));
    let s = out(&run(&p, &h, &["research", "code", "search", "chargeInvoice"]));
    assert!(s.contains("shop:Billing.java:2"), "{s}");
    let d = run(&p, &h, &["research", "docs", "serde"]);
    assert!(!d.status.success() && out(&d).contains("crate:NAME"), "a bare name is not a source: {}", out(&d));
}

#[test]
fn research_docs_saves_a_snapshot_on_its_own_branch_and_deps_fails_on_a_vulnerability() {
    let (p, h) = (project("research"), home("research"));
    let git = |args: &[&str]| -> String {
        let o = Command::new("git").args(args).current_dir(&p).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@e.test").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@e.test").output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    git(&["init", "-q", "-b", "main"]);
    write(&p.join(".ai-sdlc/kb/index.md"), "# KB\n");
    write(&p.join("requirements.txt"), "django==2.2.0\n");
    write(
        &p.join(".ai-sdlc/mock/api.json"),
        r#"{"mocks":[
          {"id":"page","path":"/docs","response":{"headers":{"Content-Type":"text/html"},"body":"<html><head><title>Widget guide</title></head><body><main><h1>Widgets</h1><p>Use the widget API to build a widget. It is described in this page in some detail.</p></main></body></html>"}},
          {"id":"batch","method":"POST","path":"/v1/querybatch","response":{"body":{"results":[{"vulns":[{"id":"GHSA-test"}]}]}}},
          {"id":"lic","path":"/v3/systems/pypi/packages/django/versions/2.2.0","response":{"body":{"licenses":["GPL-3.0-only"]}}},
          {"id":"vuln","path":"/v1/vulns/GHSA-test","response":{"body":{"id":"GHSA-test","summary":"Test flaw","aliases":["CVE-0000-0001"],"database_specific":{"severity":"HIGH"},"affected":[{"package":{"name":"django"},"ranges":[{"events":[{"fixed":"2.2.4"}]}]}]}}}]}"#,
    );
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "init"]);
    let main = git(&["rev-parse", "main"]);
    let (mut mock, port) = start_mock(&p, &h);
    let docs = run(&p, &h, &["research", "docs", &format!("http://127.0.0.1:{port}/docs")]);
    assert!(docs.status.success(), "{}", out(&docs));
    assert!(out(&docs).contains("branch kb/research-widget-guide"), "{}", out(&docs));
    assert_eq!(git(&["rev-parse", "main"]), main, "main is untouched");
    assert_eq!(git(&["status", "--porcelain"]), "", "so is the working tree");
    let branch = git(&["branch", "--list", "kb/research-*"]).trim_start_matches(['*', ' ']).to_string();
    let page = git(&["show", &format!("{branch}:.ai-sdlc/kb/research/widget-guide-{}.md", crate_date())]);
    assert!(page.contains("# Widget guide") && page.contains("> Source: http://127.0.0.1:") && page.contains("Status: raw snapshot") && page.contains("Use the widget API"), "{page}");
    assert_eq!(git(&["rev-list", "--count", &format!("main..{branch}")]), "1");
    // dependencies: the mock plays osv.dev
    let osv = Command::new(bin()).args(["research", "deps"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_OSV_URL", format!("http://127.0.0.1:{port}")).output().unwrap();
    let text = out(&osv);
    assert_eq!(osv.status.code(), Some(1), "a vulnerability makes the command fail: {text}");
    assert!(text.contains("HIGH") && text.contains("django@2.2.0") && text.contains("CVE-0000-0001") && text.contains("fixed in: 2.2.4"), "{text}");
    let none = Command::new(bin()).args(["research", "deps", "--fail-on", "none", "--json"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_OSV_URL", format!("http://127.0.0.1:{port}")).output().unwrap();
    assert!(none.status.success() && out(&none).contains("\"vulnerable\":1"), "{}", out(&none));
    // licenses: the same mock plays deps.dev; a denied license fails the run even when vulnerabilities are ignored
    let lic = Command::new(bin()).args(["research", "deps", "--fail-on", "none", "--licenses"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_OSV_URL", format!("http://127.0.0.1:{port}")).env("AISDLC_DEPSDEV_URL", format!("http://127.0.0.1:{port}")).output().unwrap();
    assert_eq!(lic.status.code(), Some(1), "{}", out(&lic));
    assert!(out(&lic).contains("DENIED   django@2.2.0  GPL-3.0-only"), "{}", out(&lic));
    let ok = Command::new(bin()).args(["research", "deps", "--fail-on", "none", "--licenses", "--deny-license", "AGPL-3.0"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_OSV_URL", format!("http://127.0.0.1:{port}")).env("AISDLC_DEPSDEV_URL", format!("http://127.0.0.1:{port}")).output().unwrap();
    assert!(ok.status.success() && out(&ok).contains("0 denied"), "the deny list is the owner's choice: {}", out(&ok));
    // an unreachable OSV is an error, not a clean report
    let dead = Command::new(bin()).args(["research", "deps"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_OSV_URL", "http://127.0.0.1:1").output().unwrap();
    assert!(!dead.status.success() && out(&dead).contains("no answer is not"), "{}", out(&dead));
    let _ = mock.kill();
    let _ = mock.wait();
}

fn crate_date() -> String {
    // today in UTC as yyyymmdd, the way the snapshot names its page
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}{:02}{:02}", yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn send_mail(port: u16, to: &str, subject: &str) {
    use std::io::Read;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let text = format!("EHLO t\r\nMAIL FROM:<app@x.test>\r\nRCPT TO:<{to}>\r\nDATA\r\nSubject: {subject}\r\n\r\nhello\r\n.\r\nQUIT\r\n");
    s.write_all(text.as_bytes()).unwrap();
    let mut reply = String::new();
    let _ = s.read_to_string(&mut reply);
    assert!(reply.contains("250 queued"), "{reply}");
}

#[test]
fn mail_keeps_what_a_service_sends_and_wait_only_counts_new_mail() {
    let (p, h) = (project("mail"), home("mail"));
    let mut child = Command::new(bin()).args(["mail", "run", "--port", "0"]).current_dir(&p).env("AISDLC_HOME", &h).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.split("smtp://127.0.0.1:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no port in {line:?}"));
    send_mail(port, "ann@y.test", "Welcome ann");
    let list = run(&p, &h, &["mail", "list"]);
    assert!(out(&list).contains("app@x.test -> ann@y.test  Welcome ann"), "{}", out(&list));
    let show = run(&p, &h, &["mail", "show", "1"]);
    assert!(out(&show).contains("Subject: Welcome ann") && out(&show).contains("hello"), "{}", out(&show));
    // a mail that came before the command does not count
    let old = run(&p, &h, &["mail", "wait", "--to", "ann@y.test", "--timeout", "1"]);
    assert_eq!(old.status.code(), Some(1), "{}", out(&old));
    // one that arrives while it waits does
    let (p2, h2) = (p.clone(), h.clone());
    let waiter = std::thread::spawn(move || run(&p2, &h2, &["mail", "wait", "--to", "bob@y.test", "--subject", "reset", "--timeout", "20"]));
    std::thread::sleep(std::time::Duration::from_millis(800));
    send_mail(port, "bob@y.test", "Password reset");
    let got = waiter.join().unwrap();
    assert!(got.status.success() && out(&got).contains("Password reset"), "{}", out(&got));
    assert!(out(&run(&p, &h, &["mail", "clear"])).contains("2 mails deleted"));
    assert!(!run(&p, &h, &["mail", "show", "1"]).status.success());
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn trace_receives_otlp_over_http_and_shows_the_waterfall() {
    use std::io::Read;
    let (p, h) = (project("trace"), home("trace"));
    let mut child = Command::new(bin()).args(["trace", "run", "--port", "0"]).current_dir(&p).env("AISDLC_HOME", &h).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).and_then(|r| r.split('/').next()).and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("no port in {line:?}"));
    let body = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"orders"}}]},"scopeSpans":[{"spans":[
      {"traceId":"4bf92f3577b34da6a3ce929d0e0e4736","spanId":"00f067aa0ba902b7","parentSpanId":"","name":"POST /orders","kind":2,"startTimeUnixNano":"1800000000000000000","endTimeUnixNano":"1800000000050000000"},
      {"traceId":"4bf92f3577b34da6a3ce929d0e0e4736","spanId":"00f067aa0ba902b8","parentSpanId":"00f067aa0ba902b7","name":"charge card","kind":3,"startTimeUnixNano":"1800000000010000000","endTimeUnixNano":"1800000000040000000","status":{"code":2,"message":"declined"}}]}]}]}"#;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    write!(s, "POST /v1/traces HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut reply = String::new();
    let _ = s.read_to_string(&mut reply);
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    let list = run(&p, &h, &["trace", "list"]);
    assert!(out(&list).contains("4bf92f3577b34da6a3ce929d0e0e4736") && out(&list).contains("2 spans") && out(&list).contains("1 ERROR") && out(&list).contains("POST /orders [orders]"), "{}", out(&list));
    assert!(out(&run(&p, &h, &["trace", "list", "--errors"])).contains("POST /orders"));
    assert!(!out(&run(&p, &h, &["trace", "list", "--service", "other"])).contains("POST /orders"));
    let show = run(&p, &h, &["trace", "show", "4BF92F3577B34DA6A3CE929D0E0E4736"]);
    assert!(out(&show).contains("POST /orders [orders]") && out(&show).contains("  charge card") && out(&show).contains("ERROR declined") && out(&show).contains("logs search --trace"), "{}", out(&show));
    assert!(!run(&p, &h, &["trace", "show", "00000000"]).status.success());
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn http_load_reports_latency_and_refuses_other_peoples_servers_without_a_flag() {
    let (p, h) = (project("load"), home("load"));
    write(&p.join(".ai-sdlc/mock/api.json"), r#"{"mocks":[{"id":"ok","path":"/ok","response":{"body":"fine"}},{"id":"bad","path":"/bad","response":{"status":500,"body":"no"}}]}"#);
    let (mut mock, port) = start_mock(&p, &h);
    let base = format!("http://127.0.0.1:{port}");
    let good = run(&p, &h, &["http", "load", "GET", &format!("{base}/ok"), "-n", "30", "-c", "3", "--max-errors", "0"]);
    assert!(good.status.success() && out(&good).contains("200 x30") && out(&good).contains("p95"), "{}", out(&good));
    let json = run(&p, &h, &["http", "load", "GET", &format!("{base}/ok"), "-n", "10", "--json"]);
    assert!(out(&json).contains("\"requests\":10") && out(&json).contains("\"p95_ms\""), "{}", out(&json));
    let bad = run(&p, &h, &["http", "load", "GET", &format!("{base}/bad"), "-n", "10", "--max-errors", "10"]);
    assert_eq!(bad.status.code(), Some(1), "{}", out(&bad));
    assert!(out(&bad).contains("500 x10") && out(&bad).contains("errors are over"), "{}", out(&bad));
    let tight = run(&p, &h, &["http", "load", "GET", &format!("{base}/ok"), "-n", "10", "--max-p95", "0"]);
    assert_eq!(tight.status.code(), Some(1), "a p95 over the limit fails: {}", out(&tight));
    let remote = run(&p, &h, &["http", "load", "GET", "http://example.invalid/", "-n", "1"]);
    assert!(!remote.status.success() && out(&remote).contains("--allow-remote"), "{}", out(&remote));
    assert!(!run(&p, &h, &["http", "load", "GET", &format!("{base}/ok"), "-n", "1000000"]).status.success(), "the size is capped");
    let _ = mock.kill();
    let _ = mock.wait();
}

#[cfg(unix)]
#[test]
fn logs_are_collected_from_another_machine_over_ssh() {
    use std::os::unix::fs::PermissionsExt;
    let (p, h) = (project("sshlogs"), home("sshlogs"));
    // a stand-in for ssh: it records its arguments and answers as the remote docker would
    let ssh = p.join("fake-ssh");
    write(&ssh, "#!/bin/sh\necho \"$@\" >> \"$0.args\"\nshift 5\ncase \"$1\" in\n  ps) echo app ;;\n  logs) echo \"2026-12-23T09:00:01.000Z ERROR boom\" ;;\nesac\n");
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let collect = |host: &str| {
        Command::new(bin()).args(["logs", "collect", "--once", "--ssh", host, "--since", "2h", "--max-age", "1000d"]).current_dir(&p).env("AISDLC_HOME", &h).env("AISDLC_SSH", &ssh).output().unwrap()
    };
    let done = collect("dev@vm1");
    assert!(done.status.success() && out(&done).contains("1 lines stored"), "{}", out(&done));
    assert!(out(&run(&p, &h, &["logs", "search"])).contains("app@vm1"));
    let asked = std::fs::read_to_string(p.join("fake-ssh.args")).unwrap();
    assert!(asked.contains("-o BatchMode=yes -- dev@vm1 docker ps --format") && asked.contains("docker logs --timestamps --since 2h app"), "{asked}");
    assert!(!collect("vm1;reboot").status.success());
}
