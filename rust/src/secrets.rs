//! Checks `.ai-sdlc/secrets.json`, the committed list of secret *names* (SEC-05, SEC-06, SEC-08).
//! It must never hold a value, a prod secret, or a name the vault does not have.
use crate::json::Json;
use crate::vault::{valid_name, Meta};

const FORBIDDEN_KEYS: &[&str] = &["value", "password", "passwd", "token", "secret", "api_key", "apikey", "private_key", "key_value"];

fn walk(j: &Json, path: &str, problems: &mut Vec<String>) {
    match j {
        Json::Obj(items) => {
            for (k, v) in items {
                if FORBIDDEN_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
                    problems.push(format!("{path}.{k}: a field that can hold a secret value is not allowed"));
                }
                walk(v, &format!("{path}.{k}"), problems);
            }
        }
        Json::Arr(items) => items.iter().enumerate().for_each(|(i, v)| walk(v, &format!("{path}[{i}]"), problems)),
        _ => {}
    }
}

/// Returns the list of problems; empty means the file is fine. `vault` is `None` when no vault exists on this machine.
pub fn check(text: &str, vault: Option<&[Meta]>) -> Vec<String> {
    let mut problems = Vec::new();
    let root = match Json::parse(text) {
        Ok(j) => j,
        Err(e) => return vec![format!("not valid JSON: {e}")],
    };
    walk(&root, "$", &mut problems);
    let Some(list) = root.get("secrets").and_then(Json::as_array) else {
        problems.push("$.secrets: an array is required".into());
        return problems;
    };
    for (i, s) in list.iter().enumerate() {
        let at = format!("$.secrets[{i}]");
        let name = s.get("name").and_then(Json::as_str).unwrap_or("");
        if !valid_name(name) {
            problems.push(format!("{at}.name: missing or invalid"));
        }
        match s.get("kind").and_then(Json::as_str) {
            Some("test" | "dev") => {}
            other => problems.push(format!("{at}.kind: must be 'test' or 'dev', got {other:?} (S4)")),
        }
        if s.get("backend").and_then(Json::as_str) != Some("vault") {
            problems.push(format!("{at}.backend: must be 'vault'"));
        }
        if s.get("env").and_then(Json::as_str).unwrap_or("").is_empty() {
            problems.push(format!("{at}.env: missing"));
        }
        if let Some(v) = vault {
            if !name.is_empty() && !v.iter().any(|m| m.name == name) {
                problems.push(format!("{at}: '{name}' is not in the vault on this machine: aisdlc vault set {name}"));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"secrets":[{"name":"db-test","kind":"test","backend":"vault","env":"DB_PASSWORD","allowed_commands":["mvn -B test"],"owner":"me","rotate_by":"2027-03-01"}]}"#;

    fn meta(name: &str) -> Meta {
        Meta { name: name.into(), kind: "test".into(), env: "X".into(), allowed: vec![], rotate_by: String::new(), owner: String::new(), created_at: String::new(), last_used: String::new() }
    }

    #[test]
    fn a_clean_file_passes() {
        assert!(check(GOOD, None).is_empty());
        assert!(check(GOOD, Some(&[meta("db-test")])).is_empty());
    }

    #[test]
    fn a_value_field_fails() {
        let bad = GOOD.replace("\"owner\":\"me\"", "\"owner\":\"me\",\"value\":\"x\"");
        assert!(check(&bad, None).iter().any(|p| p.contains("value")));
    }

    #[test]
    fn prod_kind_fails() {
        assert!(check(&GOOD.replace("\"test\"", "\"prod\""), None).iter().any(|p| p.contains("kind")));
    }

    #[test]
    fn a_name_missing_from_the_vault_fails() {
        assert!(check(GOOD, Some(&[meta("other")])).iter().any(|p| p.contains("not in the vault")));
    }

    #[test]
    fn broken_input() {
        assert!(!check("{", None).is_empty());
        assert!(!check("{}", None).is_empty());
    }
}
