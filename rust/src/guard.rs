//! `aisdlc guard prompt`: the hook that stops a pasted credential from reaching the model and
//! keeps it in the vault instead (docs/design/ai-sdlc-secrets.md section 4, decision SC5).
use crate::audit;
use crate::clock;
use crate::detect;
use crate::json::Json;
use crate::sqlite::{Db, Result};
use crate::vault::{Unlock, Vault};
use std::path::Path;

pub struct HookResult {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

fn allow() -> HookResult {
    HookResult { stdout: String::new(), stderr: String::new(), code: 0 }
}

/// `format`: `claude` answers with the documented `{"decision":"block"}` JSON; `grok` (Grok Build /
/// Cursor-style hooks) blocks with exit code 2 and the reason on stderr (**cần kiểm tra** against a live Grok Build).
/// Input that is not a JSON hook payload is allowed: a broken hook must not lock the user out.
pub fn prompt_hook(input: &str, format: &str, home: &Path, unlock: Result<Unlock>) -> HookResult {
    let Some(prompt) = Json::parse(input).ok().and_then(|j| j.get("prompt").and_then(Json::as_str).map(str::to_string)) else {
        return allow();
    };
    let findings = detect::scan(&prompt);
    if findings.is_empty() {
        return allow();
    }
    let (saved, problem) = match store(&prompt, &findings, home, unlock) {
        Ok(names) => (names, None),
        Err(e) => (Vec::new(), Some(e.0)),
    };
    let msg = message(&findings, &saved, problem.as_deref());
    if format == "grok" {
        return HookResult { stdout: String::new(), stderr: msg, code: 2 };
    }
    let out = Json::obj([("decision", Json::from("block")), ("reason", Json::from(msg.as_str()))]);
    HookResult { stdout: out.to_string(), stderr: String::new(), code: 0 }
}

fn store(prompt: &str, findings: &[detect::Finding], home: &Path, unlock: Result<Unlock>) -> Result<Vec<(String, &'static str)>> {
    let vault = Vault::open(home, &unlock?)?;
    let audit_db = Db::open(&home.join("audit.db"))?;
    audit_db.exec_batch(audit::SCHEMA)?;
    let day = clock::now_utc()[0..10].replace('-', "");
    let owner = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let rotate = clock::date_of_days(crate::util::today_days() + 90);
    let mut saved = Vec::new();
    for f in findings {
        let base = format!("pasted-{}-{day}-", f.kind);
        let name = format!("{base}{}", vault.count_prefix(&base)? + 1);
        vault.set(&name, &prompt[f.start..f.end], "dev", "", &[], &rotate, &owner)?;
        let _ = audit::append(&audit_db, "hook", "vault.set", &name, "allow", &format!("pasted {} saved by guard prompt", f.kind));
        saved.push((name, f.kind));
    }
    Ok(saved)
}

fn message(findings: &[detect::Finding], saved: &[(String, &'static str)], problem: Option<&str>) -> String {
    let mut m = format!("ai-sdlc blocked this prompt: it contains {} credential(s). Nothing was sent to the model.\n", findings.len());
    if let Some(p) = problem {
        m.push_str(&format!("The value could NOT be saved ({p}). Treat it as exposed: rotate it, and enter it yourself with: aisdlc vault set <name>\n"));
        return m;
    }
    for (name, kind) in saved {
        m.push_str(&format!("Saved in your local vault as {name} ({kind}).\n"));
    }
    m.push_str("Send your request again and write secret:<name> instead of the value.\n");
    m.push_str("Set its environment variable and the commands allowed to use it: aisdlc vault edit <name> --env NAME --allow \"command\".\n");
    m.push_str("The blocked prompt may still be in your chat history on disk: aisdlc vault scrub <folder>.\n");
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("aisdlc-guard-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const TOKEN: &str = "glpat-a1B2c3D4e5F6g7H8i9J0";

    fn payload(prompt: &str) -> String {
        Json::obj([("prompt", Json::from(prompt))]).to_string()
    }

    #[test]
    fn a_pasted_token_is_blocked_stored_and_never_echoed() {
        let h = home("block");
        let r = prompt_hook(&payload(&format!("use {TOKEN} for gitlab")), "claude", &h, Ok(Unlock::Passphrase("pw".into())));
        assert_eq!(r.code, 0);
        assert!(r.stdout.contains("\"decision\":\"block\""), "{}", r.stdout);
        assert!(!r.stdout.contains(TOKEN) && !r.stderr.contains(TOKEN), "the reason must not repeat the value");
        assert!(r.stdout.contains("pasted-gitlab-token-"));
        let v = Vault::open(&h, &Unlock::Passphrase("pw".into())).unwrap();
        let m = v.list().unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].kind.as_str(), v.get(&m[0].name).unwrap().as_str()), ("dev", TOKEN));
        assert!(m[0].allowed.is_empty(), "no command may use it yet");
    }

    #[test]
    fn the_second_paste_gets_the_next_name() {
        let h = home("two");
        for _ in 0..2 {
            prompt_hook(&payload(TOKEN), "claude", &h, Ok(Unlock::Passphrase("pw".into())));
        }
        let names: Vec<String> = list_names(&h);
        assert_eq!(names.len(), 2);
        assert!(names[0].ends_with("-1") && names[1].ends_with("-2"), "{names:?}");
    }

    fn list_names(h: &Path) -> Vec<String> {
        crate::vault::list_meta(h).unwrap().into_iter().map(|m| m.name).collect()
    }

    #[test]
    fn a_clean_prompt_and_garbage_input_pass() {
        let h = home("clean");
        let ok = || Ok(Unlock::Passphrase("pw".into()));
        assert_eq!(prompt_hook(&payload("please run the tests"), "claude", &h, ok()).code, 0);
        assert!(prompt_hook(&payload("please run the tests"), "claude", &h, ok()).stdout.is_empty());
        assert!(prompt_hook("not json", "claude", &h, ok()).stdout.is_empty());
        assert!(!h.join("vault.db").exists(), "nothing is created when there is nothing to store");
    }

    #[test]
    fn grok_format_blocks_with_exit_2() {
        let h = home("grok");
        let r = prompt_hook(&payload(TOKEN), "grok", &h, Ok(Unlock::Passphrase("pw".into())));
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("Saved in your local vault") && !r.stderr.contains(TOKEN));
    }

    #[test]
    fn when_the_vault_cannot_open_the_prompt_is_still_blocked() {
        let h = home("nokey");
        let r = prompt_hook(&payload(TOKEN), "claude", &h, crate::vault::fail("no key store"));
        assert!(r.stdout.contains("block") && r.stdout.contains("could NOT be saved") && !r.stdout.contains(TOKEN));
    }
}
