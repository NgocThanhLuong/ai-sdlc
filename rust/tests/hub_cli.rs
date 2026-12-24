//! `aisdlc agents serve` and `aisdlc mcp --connect` against each other over real TLS: the hub that workers
//! in containers reach. The certificates are made here, no key is committed.
#![cfg(feature = "tls")]
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_aisdlc");

fn pki(dir: &Path) {
    let ca_key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::new(vec![]).unwrap();
    params.distinguished_name.push(DnType::CommonName, "test CA");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = params.self_signed(&ca_key).unwrap();
    std::fs::write(dir.join("ca.pem"), ca.pem()).unwrap();
    for name in ["server", "client"] {
        let key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["127.0.0.1".to_string()]).unwrap().signed_by(&key, &ca, &ca_key).unwrap();
        std::fs::write(dir.join(format!("{name}.pem")), leaf.pem()).unwrap();
        std::fs::write(dir.join(format!("{name}.key")), key.serialize_pem()).unwrap();
    }
}

fn run(dir: &Path, home: &Path, args: &[&str]) -> String {
    let o = Command::new(BIN).args(args).current_dir(dir).env("AISDLC_HOME", home).env_remove("AISDLC_TOKEN").output().unwrap();
    assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `agents serve` on a free port, ready to answer.
fn serve(root: &Path, home: &Path, certs: &Path) -> (Server, String) {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let listen = format!("127.0.0.1:{port}");
    let file = |n: &str| certs.join(n).to_string_lossy().into_owned();
    let server = Command::new(BIN)
        .args(["agents", "serve", "--listen", &listen, "--cert", &file("server.pem"), "--key", &file("server.key"), "--client-ca", &file("ca.pem")])
        .current_dir(root)
        .env("AISDLC_HOME", home)
        .env_remove("AISDLC_TOKEN")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(&listen).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    (Server(server), format!("https://{listen}"))
}

/// One `mcp --connect` session: the lines in, the lines out.
fn connect(certs: &Path, url: &str, token: &str, client: bool, lines: &[&str]) -> (bool, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(["mcp", "--connect", url]).env("AISDLC_TOKEN", token).env("AISDLC_CA_FILE", certs.join("ca.pem")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // without a certificate of its own a client shows the server's, which the CA signed for another purpose
    let who = if client { "client" } else { "absent" };
    cmd.env("AISDLC_CLIENT_CERT", certs.join(format!("{who}.pem"))).env("AISDLC_CLIENT_KEY", certs.join(format!("{who}.key")));
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for l in lines {
        let _ = writeln!(stdin, "{l}");
    }
    drop(stdin);
    let o = child.wait_with_output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
}

#[test]
fn a_worker_reaches_the_hub_only_with_a_certificate_and_its_token() {
    let base: PathBuf = std::env::temp_dir().join(format!("aisdlc-hubcli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, home, certs) = (base.join("p"), base.join("home"), base.join("certs"));
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    std::fs::create_dir_all(&certs).unwrap();
    pki(&certs);
    let token = run(&root, &home, &["token", "issue", "--role", "implementer", "--task", "A", "--path", "src"]);
    let (_server, url) = serve(&root, &home, &certs);
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let (ok, out) = connect(&certs, &url, &token, true, &[list, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"db_query","arguments":{}}}"#]);
    assert!(ok, "{out}");
    assert!(out.contains("task_report") && !out.contains("db_query\",\"description"), "only the hub's tools: {out}");
    assert!(out.contains("unknown tool"), "a tool that reads the server is not offered to a remote worker: {out}");

    let (_, out) = connect(&certs, &url, "not-a-token", true, &[list]);
    assert!(out.contains("401") && !out.contains("task_report"), "{out}");

    // another CA's certificate does not open the door
    let other = base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    pki(&other);
    std::fs::copy(certs.join("ca.pem"), other.join("ca.pem")).unwrap();
    let (_, out) = connect(&other, &url, &token, true, &[list]);
    assert!(!out.contains("task_report"), "{out}");
    let (ok, out) = connect(&certs, &url, &token, false, &[list]);
    assert!(!ok && !out.contains("task_report"), "no certificate, no start: {out}");
    let (ok, out) = connect(&certs, "http://127.0.0.1:1", &token, true, &[list]);
    assert!(!ok && out.contains("https"), "{out}");
}

/// Level 3 as a whole: the hub gives a task to a CI job, the job's tool commits and reports, the hub has the
/// commits. The tool is a shell script; everything between it and the hub is real.
#[cfg(unix)]
#[test]
fn a_ci_job_does_a_task_without_a_copy_of_the_runner_token_or_the_jobs_variables() {
    let base: PathBuf = std::env::temp_dir().join(format!("aisdlc-cijob-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, home, certs, out) = (base.join("p"), base.join("home"), base.join("certs"), base.join("out"));
    for d in [&root.join(".ai-sdlc"), &root.join("src/a"), &certs, &out] {
        std::fs::create_dir_all(d).unwrap();
    }
    pki(&certs);
    let git = |args: &[&str]| {
        let o = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).current_dir(&root).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    std::fs::write(root.join(".gitignore"), ".ai-sdlc/\n").unwrap();
    std::fs::write(root.join("src/a/A.java"), "class A {}\n").unwrap();
    git(&["init", "-q", "-b", "trunk"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "init"]);
    let script = r#"
args=$(printf %s "$1" | tr ',' ' ')
call() { printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"%s","arguments":{"task":"A",%s}}}\n' "$1" "$2" | eval "\"$exe\" $args"; }
exe=$2
env > "$3/env"; cat "$4" > "$3/handoff"
echo 'class B {}' > src/a/B.java
call task_report '"result":{"status":"done","commit":"'"$(git rev-parse HEAD)"'"}' > "$3/early"
call task_commit '"message":"Add B"' > "$3/commit"
call task_report '"result":{"status":"done","summary":"s","commit":"'"$(git rev-parse HEAD)"'"}' > "$3/report"
"#;
    let file = base.join("worker.sh");
    std::fs::write(&file, script).unwrap();
    let project = format!(r#"{{"agents":{{"runner":"ci","schedule":{{"workdays":["mon","tue","wed","thu","fri","sat","sun"],"hours":"00:00-23:59"}},"commands":{{"claude":["sh","{}","{{mcp_args}}","{{exe}}","{}","{{prompt_file}}"]}}}}}}"#, file.display(), out.display());
    std::fs::write(root.join(".ai-sdlc/project.json"), project).unwrap();
    let plan = base.join("plan.json");
    std::fs::write(&plan, r#"{"tasks":[{"id":"A","req":"REQ-1","title":"Add B","paths":["src/a"],"budget_minutes":2}]}"#).unwrap();
    run(&root, &home, &["agents", "plan", "import", &plan.to_string_lossy()]);
    run(&root, &home, &["agents", "task", "approve", "A"]);
    let (_server, url) = serve(&root, &home, &certs);
    let ci = base.join("ci");
    std::fs::create_dir_all(&ci).unwrap();
    let job = |token: &str| {
        let file = ci.join("runner-token");
        std::fs::write(&file, token).unwrap();
        let o = Command::new(BIN)
            .args(["agents", "work", "--hub", &url, "--tool", "claude", "--token-file", "runner-token", "--env", "TOOL_LOGIN"])
            .current_dir(&ci)
            .env_remove("AISDLC_TOKEN")
            .env("AISDLC_CA_FILE", certs.join("ca.pem"))
            .env("AISDLC_CLIENT_CERT", certs.join("client.pem"))
            .env("AISDLC_CLIENT_KEY", certs.join("client.key"))
            .env("CI_JOB_THING", "not-for-the-tool")
            .env("TOOL_LOGIN", "for-the-tool")
            .output()
            .unwrap();
        assert!(!file.exists(), "the token file is gone before anything else runs");
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
    };
    let runner = run(&root, &home, &["agents", "runner-token"]);
    let (ok, text) = job(&runner);
    assert!(ok && text.contains("nothing to do"), "{text}");
    let worker = run(&root, &home, &["token", "issue", "--role", "implementer", "--task", "A", "--path", "src"]);
    let (ok, text) = job(&worker);
    assert!(!ok && text.contains("403"), "a worker's token takes no task: {text}");
    let (_, listed) = connect(&certs, &url, &runner, true, &[r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"task_list","arguments":{}}}"#]);
    assert!(listed.contains("never has"), "the runner's token opens no tool: {listed}");

    run(&root, &home, &["agents", "task", "assign", "A", "implementer", "claude"]);
    let (ok, text) = job(&runner);
    let read = |n: &str| std::fs::read_to_string(out.join(n)).unwrap_or_default();
    assert!(ok, "{text}\n{}\n{}", std::fs::read_to_string(ci.join("aisdlc-worker.log")).unwrap_or_default(), read("report"));
    assert!(read("early").contains("uncommitted changes"), "{}", read("early"));
    assert!(read("report").contains("submitted"), "{}", read("report"));
    assert!(read("handoff").contains("src/a"));
    let env = read("env");
    assert!(env.contains("TOOL_LOGIN=for-the-tool") && !env.contains("CI_JOB_THING") && !env.contains(runner.trim()), "{env}");
    assert_eq!(git(&["show", "feature/req-1-a:src/a/B.java"]), "class B {}");
    let shown = run(&root, &home, &["agents", "task", "show", "A"]);
    assert!(shown.contains("InReview") && shown.contains(&git(&["rev-parse", "feature/req-1-a"])), "{shown}");
    std::fs::remove_dir_all(&base).unwrap();
}
