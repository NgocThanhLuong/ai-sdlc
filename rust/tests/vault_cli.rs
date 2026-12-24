//! End to end: the real binary against a throwaway AISDLC_HOME. Covers SEC-02..06 and SEC-08..11
//! of docs/design/ai-sdlc-secrets.md section 9.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const PASS: &str = "test-passphrase";
const TOKEN: &str = "glpat-a1B2c3D4e5F6g7H8i9J0";
const VALUE: &str = "Zx9-correct-horse-battery";

struct Env {
    home: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Env {
        let home = std::env::temp_dir().join(format!("aisdlc-cli-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        Env { home }
    }

    fn run(&self, args: &[&str], stdin: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aisdlc"))
            .args(args)
            .env("AISDLC_HOME", &self.home)
            .env("AISDLC_VAULT_PASSPHRASE", PASS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // a command that refuses may exit before it reads: the asserts on its output decide
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        child.wait_with_output().unwrap()
    }
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[cfg(unix)]
const SHOW: [&str; 3] = ["sh", "-c", "echo \"$DB_PASSWORD\""];
#[cfg(windows)]
const SHOW: [&str; 3] = ["cmd", "/c", "echo %DB_PASSWORD%"];

fn allow_line() -> String {
    SHOW.join(" ")
}

#[test]
fn sec02_a_value_on_the_command_line_is_refused() {
    let e = Env::new("sec02");
    for args in [&["vault", "set", "x", "--value", VALUE][..], &["vault", "set", "x", VALUE][..], &["vault", "set", "x", "--password", VALUE][..]] {
        let o = e.run(args, "");
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(!text(&o).contains(VALUE));
    }
    assert!(text(&e.run(&["vault", "list"], "")).trim().is_empty(), "nothing was stored");
}

#[test]
fn sec06_a_prod_secret_is_refused_before_the_value_is_read() {
    let e = Env::new("sec06");
    let o = e.run(&["vault", "set", "p", "--kind", "prod"], &format!("{VALUE}\n"));
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("refused"));
    assert!(text(&e.run(&["vault", "list"], "")).trim().is_empty());
}

#[test]
fn sec03_sec04_run_allows_only_the_listed_command_and_masks_the_output() {
    let e = Env::new("sec0304");
    let set = e.run(&["vault", "set", "db", "--kind", "test", "--env", "DB_PASSWORD", "--allow", &allow_line()], &format!("{VALUE}\n"));
    assert!(set.status.success(), "{}", text(&set));

    let mut ok = vec!["run", "--secret", "db", "--"];
    ok.extend(SHOW);
    let o = e.run(&ok, "");
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("***secret:db***"), "{}", text(&o));
    assert!(!text(&o).contains(VALUE), "SEC-04: the value must not appear");

    let denied = e.run(&["run", "--secret", "db", "--", "env"], "");
    assert_eq!(denied.status.code(), Some(2));
    assert!(text(&denied).contains("not allowed") && !text(&denied).contains(VALUE), "SEC-03");

    // every decision is in the audit chain, and the chain verifies
    let audit = e.home.join("audit.db");
    let v = e.run(&["audit", "verify", audit.to_str().unwrap()], "");
    assert!(v.status.success() && text(&v).contains("OK"), "{}", text(&v));
}

#[test]
fn sec05_sec08_secrets_check() {
    let e = Env::new("sec0508");
    std::fs::create_dir_all(&e.home).unwrap();
    let good = e.home.join("good.json");
    let bad = e.home.join("bad.json");
    std::fs::write(&good, r#"{"secrets":[{"name":"db","kind":"test","backend":"vault","env":"DB_PASSWORD"}]}"#).unwrap();
    std::fs::write(&bad, r#"{"secrets":[{"name":"db","kind":"test","backend":"vault","env":"X","value":"oops"}]}"#).unwrap();

    assert!(e.run(&["secrets", "check", good.to_str().unwrap()], "").status.success(), "no vault yet: names are not checked");
    let o = e.run(&["secrets", "check", bad.to_str().unwrap()], "");
    assert_eq!(o.status.code(), Some(1), "SEC-05");
    assert!(text(&o).contains("value"));

    e.run(&["vault", "set", "other", "--env", "X"], &format!("{VALUE}\n"));
    let o = e.run(&["secrets", "check", good.to_str().unwrap()], "");
    assert_eq!(o.status.code(), Some(1), "SEC-08: 'db' is not in the vault");
    assert!(text(&o).contains("not in the vault"));

    let o = e.run(&["run", "--secret", "db", "--", "env"], "");
    assert_eq!(o.status.code(), Some(2), "SEC-08: run refuses an unknown name");
}

#[test]
fn sec09_sec10_a_pasted_token_is_blocked_stored_and_scrubbed() {
    let e = Env::new("sec0910");
    let payload = format!("{{\"prompt\":\"my gitlab token is {TOKEN} please push\"}}");
    let o = e.run(&["guard", "prompt"], &payload);
    assert!(o.status.success());
    let out = text(&o);
    assert!(out.contains("\"decision\":\"block\"") && !out.contains(TOKEN), "SEC-09: {out}");
    let list = text(&e.run(&["vault", "list"], ""));
    assert!(list.contains("pasted-gitlab-token-"), "{list}");

    // a chat history that holds the token
    let chats = e.home.join("chats");
    std::fs::create_dir_all(&chats).unwrap();
    let f = chats.join("session.jsonl");
    std::fs::write(&f, format!("{payload}\n")).unwrap();

    let dry = e.run(&["vault", "scrub", chats.to_str().unwrap()], "");
    assert!(text(&dry).contains("dry run") && !text(&dry).contains(TOKEN));
    assert!(std::fs::read_to_string(&f).unwrap().contains(TOKEN), "SEC-10: a dry run writes nothing");

    let apply = e.run(&["vault", "scrub", chats.to_str().unwrap(), "--apply"], "");
    assert_eq!(apply.status.code(), Some(2), "rewriting needs a person at a console");
    assert!(std::fs::read_to_string(&f).unwrap().contains(TOKEN), "nothing is rewritten without the confirmation");
}

#[test]
fn sec11_reveal_fails_without_a_person_at_a_console() {
    let e = Env::new("sec11");
    e.run(&["vault", "set", "db", "--env", "X"], &format!("{VALUE}\n"));
    // an agent can answer a prompt on stdin, but not a console check
    let o = e.run(&["vault", "reveal", "db"], "db\n");
    assert_eq!(o.status.code(), Some(2));
    assert!(!text(&o).contains(VALUE));
    let audit = e.home.join("audit.db");
    assert!(text(&e.run(&["audit", "verify", audit.to_str().unwrap()], "")).contains("OK"));
}
