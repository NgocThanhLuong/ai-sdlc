//! Identity tokens and the permission decision of the policy engine (docs/design/ai-sdlc-zero-trust.md
//! sections 1, 3, 4). Every call carries a token that names who, in which role, for which task, over
//! which paths, until when. No token, a bad signature, an expired token, another task, a path outside
//! the scope or a permission the role never has: deny. The hub (M6) puts this behind its named pipe;
//! here it is the rule set and the token format, both tested.
use crate::json::Json;
use crate::rules::Decision;
use crate::util::{hex, unhex};
use sha2::{Digest, Sha256};

pub const DEFAULT_TTL_SECS: i64 = 15 * 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Claims {
    pub sub: String,
    pub role: String,
    pub task: String,
    pub paths: Vec<String>,
    pub exp: i64,
}

#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub perm: &'a str,
    pub task: &'a str,
    pub path: Option<&'a str>,
}

/// HMAC-SHA256 (RFC 2104) on top of SHA-256: there is no crate for it in the allowed list (RS1).
pub(crate) fn hmac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Compares without stopping at the first difference.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn issue(key: &[u8], c: &Claims) -> String {
    let payload = Json::obj([("sub", Json::from(c.sub.as_str())), ("role", Json::from(c.role.as_str())), ("task", Json::from(c.task.as_str())), ("paths", Json::Arr(c.paths.iter().map(|p| Json::from(p.as_str())).collect())), ("exp", Json::Num(c.exp as f64))]).to_string();
    format!("{}.{}", hex(payload.as_bytes()), hex(&hmac(key, payload.as_bytes())))
}

pub fn verify(key: &[u8], token: &str, now: i64) -> Result<Claims, String> {
    let (p, m) = token.split_once('.').ok_or("malformed token")?;
    let payload = unhex(p).ok_or("malformed token")?;
    let mac = unhex(m).ok_or("malformed token")?;
    if !same(&hmac(key, &payload), &mac) {
        return Err("bad signature".into());
    }
    let j = Json::parse(&String::from_utf8(payload).map_err(|_| "malformed token")?).map_err(|_| "malformed token")?;
    let s = |k: &str| j.get(k).and_then(Json::as_str).map(str::to_string).ok_or(format!("token has no {k}"));
    let c = Claims {
        sub: s("sub")?,
        role: s("role")?,
        task: s("task")?,
        paths: j.get("paths").and_then(Json::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        exp: j.get("exp").and_then(Json::as_i64).ok_or("token has no exp")?,
    };
    if now >= c.exp {
        return Err(format!("token expired {} s ago: ask for a new one", now - c.exp));
    }
    Ok(c)
}

/// What each role may ever do (zero-trust doc section 4). A permission not listed is denied.
pub fn role_permissions(role: &str) -> &'static [&'static str] {
    match role {
        "human" => &["gate.approve", "policy.change", "secret.reveal", "hub.stop", "task.assign", "worker.stop", "mr.approve", "file.read", "file.write", "cmd.run"],
        "leader" => &["task.assign", "task.rescope", "task.view", "review.request", "question.answer", "question.ask", "report.write", "file.read", "agent.status"],
        "implementer" => &["file.read", "file.write", "cmd.run", "task.claim", "review.request", "task.report", "question.ask", "question.answer", "agent.status"],
        "test-writer" => &["file.read", "file.write", "cmd.run", "task.claim", "review.request", "task.report", "question.ask", "question.answer", "agent.status"],
        "reviewer" => &["file.read", "review.submit", "task.claim", "task.report", "question.ask", "question.answer", "agent.status"],
        "spec-writer" => &["file.read", "file.write", "task.claim", "task.report", "question.ask", "question.answer", "agent.status"],
        "planner" => &["file.read", "task.claim", "task.report", "plan.propose", "question.ask", "question.answer", "agent.status"],
        // a CI job that asks for work: it gets a worker's token for the one task it is given
        "runner" => &["runner.claim"],
        "integrator" => &["file.read", "file.write", "git.integrate", "git.push_feature", "task.claim", "task.report", "question.ask", "question.answer", "agent.status"],
        _ => &[],
    }
}

fn components(p: &str) -> Vec<String> {
    crate::rules::parts_of(p)
}

fn in_scope(path: &str, scopes: &[String]) -> bool {
    if path.replace('\\', "/").split('/').any(|c| c == "..") {
        return false;
    }
    let p = components(path);
    scopes.iter().any(|s| p.starts_with(&components(s)))
}

/// The one decision point. `token` is what the caller presented; `None` means it presented nothing.
pub fn decide(key: &[u8], token: Option<&str>, now: i64, req: &Request) -> Decision {
    let Some(token) = token else { return Decision::Deny("no token: every call must carry one (ZT-01)".into()) };
    let c = match verify(key, token, now) {
        Ok(c) => c,
        Err(e) => return Decision::Deny(e),
    };
    if !role_permissions(&c.role).contains(&req.perm) {
        return Decision::Deny(format!("role '{}' never has '{}'", c.role, req.perm));
    }
    // only the leader holds a token that covers every task ("*"); the launcher never issues one to a worker
    if c.role != "human" && c.task != req.task && !(c.role == "leader" && c.task == "*") {
        return Decision::Deny(format!("this token is for task '{}', not '{}'", c.task, req.task));
    }
    if matches!(req.perm, "file.read" | "file.write") && c.role != "human" {
        match req.path {
            None => return Decision::Deny("a file permission needs a path".into()),
            Some(p) if !in_scope(p, &c.paths) => return Decision::Deny(format!("'{p}' is outside the paths of this task")),
            _ => {}
        }
    }
    Decision::Allow
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = b"0123456789abcdef0123456789abcdef";
    const NOW: i64 = 1_800_000_000;

    fn claims(role: &str, task: &str, paths: &[&str], exp: i64) -> Claims {
        Claims { sub: format!("{role}-1"), role: role.into(), task: task.into(), paths: paths.iter().map(|s| s.to_string()).collect(), exp }
    }

    fn token(role: &str, task: &str, paths: &[&str]) -> String {
        issue(KEY, &claims(role, task, paths, NOW + 900))
    }

    fn req<'a>(perm: &'a str, task: &'a str, path: Option<&'a str>) -> Request<'a> {
        Request { perm, task, path }
    }

    #[test]
    fn hmac_matches_the_rfc_4231_vectors() {
        // test case 1 and 2 of RFC 4231
        assert_eq!(hex(&hmac(&[0x0b; 20], b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // key longer than the block size is hashed first (test case 6)
        assert_eq!(hex(&hmac(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
    }

    #[test]
    fn zt01_no_token_is_denied() {
        assert!(matches!(decide(KEY, None, NOW, &req("file.read", "A", Some("src/a"))), Decision::Deny(_)));
        assert!(matches!(decide(KEY, Some("garbage"), NOW, &req("file.read", "A", Some("src/a"))), Decision::Deny(_)));
    }

    #[test]
    fn a_token_from_another_key_or_with_edited_claims_is_denied() {
        let t = token("implementer", "A", &["src/a"]);
        assert_eq!(decide(KEY, Some(&t), NOW, &req("file.write", "A", Some("src/a/X.java"))), Decision::Allow);
        assert!(matches!(decide(b"another-key-another-key-another-k", Some(&t), NOW, &req("file.write", "A", Some("src/a/X.java"))), Decision::Deny(_)));
        // widen the scope inside the payload but keep the old signature
        let (p, m) = t.split_once('.').unwrap();
        let widened = String::from_utf8(unhex(p).unwrap()).unwrap().replace("src/a", "src");
        assert!(matches!(decide(KEY, Some(&format!("{}.{m}", hex(widened.as_bytes()))), NOW, &req("file.write", "A", Some("src/b/Y.java"))), Decision::Deny(_)));
    }

    #[test]
    fn zt02_a_token_for_task_a_cannot_touch_task_b() {
        let t = token("implementer", "A", &["src/a"]);
        let other_task = decide(KEY, Some(&t), NOW, &req("file.write", "B", Some("src/a/X.java")));
        assert!(matches!(&other_task, Decision::Deny(r) if r.contains("task 'A'")), "{other_task:?}");
        let other_path = decide(KEY, Some(&t), NOW, &req("file.write", "A", Some("src/b/Y.java")));
        assert!(matches!(&other_path, Decision::Deny(r) if r.contains("outside")), "{other_path:?}");
        for escape in ["src/a/../b/Y.java", "../etc/passwd", "src/ab/X.java"] {
            assert!(matches!(decide(KEY, Some(&t), NOW, &req("file.write", "A", Some(escape))), Decision::Deny(_)), "{escape}");
        }
        assert!(matches!(decide(KEY, Some(&t), NOW, &req("file.write", "A", None)), Decision::Deny(_)));
    }

    #[test]
    fn zt03_an_expired_token_is_denied_until_renewed() {
        let t = issue(KEY, &claims("implementer", "A", &["src"], NOW + DEFAULT_TTL_SECS));
        assert_eq!(decide(KEY, Some(&t), NOW + DEFAULT_TTL_SECS - 1, &req("file.read", "A", Some("src/x"))), Decision::Allow);
        let late = decide(KEY, Some(&t), NOW + DEFAULT_TTL_SECS, &req("file.read", "A", Some("src/x")));
        assert!(matches!(&late, Decision::Deny(r) if r.contains("expired")), "{late:?}");
    }

    #[test]
    fn zt04_the_leader_cannot_approve_a_gate_or_touch_code() {
        let t = token("leader", "A", &["src"]);
        for perm in ["gate.approve", "mr.approve", "policy.change", "secret.reveal", "hub.stop", "file.write", "cmd.run", "git.integrate"] {
            assert!(matches!(decide(KEY, Some(&t), NOW, &req(perm, "A", Some("src/x"))), Decision::Deny(_)), "{perm}");
        }
        assert_eq!(decide(KEY, Some(&t), NOW, &req("task.assign", "A", None)), Decision::Allow);
    }

    #[test]
    fn roles_never_exceed_their_table() {
        let reviewer = token("reviewer", "A", &["src"]);
        assert!(matches!(decide(KEY, Some(&reviewer), NOW, &req("file.write", "A", Some("src/x"))), Decision::Deny(_)));
        assert_eq!(decide(KEY, Some(&reviewer), NOW, &req("review.submit", "A", None)), Decision::Allow);
        assert!(matches!(decide(KEY, Some(&token("nobody", "A", &[])), NOW, &req("file.read", "A", Some("x"))), Decision::Deny(_)));
        let human = token("human", "-", &[]);
        assert_eq!(decide(KEY, Some(&human), NOW, &req("gate.approve", "A", None)), Decision::Allow);
        for r in ["leader", "implementer", "test-writer", "reviewer", "integrator", "spec-writer", "planner", "runner"] {
            for p in ["gate.approve", "policy.change", "secret.reveal", "hub.stop"] {
                assert!(!role_permissions(r).contains(&p), "{r} must not have {p}");
            }
        }
    }
}
