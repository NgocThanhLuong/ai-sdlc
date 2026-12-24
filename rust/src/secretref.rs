//! `secret:<name>` references in dev-tool files (env profiles, http collections, db connections).
//! A secret is released to a tool only when its `allowed` list names that use, for example `http:api` or
//! `env:*` (the same rule as `run --secret`, SEC-03). The value is kept in memory, never written to a
//! committed file, and `mask` hides it in anything printed.
use crate::sqlite::{Error, Result};
use crate::util::{days_of_date, today_days};
use crate::vault::{self, Unlock, Vault};
use std::path::PathBuf;

const GRACE_DAYS: i64 = 30;

pub fn parse_ref(value: &str) -> Option<&str> {
    value.strip_prefix("secret:").filter(|n| vault::valid_name(n))
}

pub struct Resolver {
    home: Option<PathBuf>,
    vault: Option<Vault>,
    tool: &'static str,
    purpose: String,
    used: Vec<(String, String)>,
}

impl Resolver {
    /// `tool` is `http`, `env` or `db`; `purpose` is what the secret is used for (collection, profile, connection).
    pub fn new(tool: &'static str, purpose: &str) -> Resolver {
        Resolver { home: None, vault: None, tool, purpose: purpose.to_string(), used: Vec::new() }
    }

    #[cfg(test)]
    pub fn with_home(mut self, home: PathBuf) -> Resolver {
        self.home = Some(home);
        self
    }

    pub fn resolve(&mut self, name: &str) -> Result<String> {
        if let Some((_, v)) = self.used.iter().find(|(n, _)| n == name) {
            return Ok(v.clone());
        }
        if self.vault.is_none() {
            let home = match &self.home {
                Some(h) => h.clone(),
                None => vault::home()?,
            };
            self.vault = Some(Vault::open(&home, &Unlock::from_env()?)?);
        }
        let v = self.vault.as_ref().ok_or_else(|| Error("vault not open".into()))?;
        let Some(m) = v.meta(name)? else { return vault::fail(format!("no secret named '{name}' in the vault")) };
        let exact = format!("{}:{}", self.tool, self.purpose);
        let wild = format!("{}:*", self.tool);
        if !m.allowed.iter().any(|a| *a == exact || *a == wild) {
            return vault::fail(format!("secret '{name}' is not allowed for {exact}: aisdlc vault edit {name} --allow \"{exact}\" (or \"{wild}\")"));
        }
        if let Some(due) = days_of_date(&m.rotate_by) {
            if today_days() > due + GRACE_DAYS {
                return vault::fail(format!("secret '{name}' is more than {GRACE_DAYS} days past its rotate-by date {}: rotate it", m.rotate_by));
            }
        }
        let value = v.get(name)?;
        v.mark_used(name)?;
        self.used.push((name.to_string(), value.clone()));
        Ok(value)
    }

    /// Resolve `secret:<name>` or return the text unchanged.
    pub fn value(&mut self, text: &str) -> Result<String> {
        match parse_ref(text) {
            Some(name) => self.resolve(name),
            None => Ok(text.to_string()),
        }
    }

    pub fn names(&self) -> Vec<String> {
        self.used.iter().map(|(n, _)| n.clone()).collect()
    }

    /// Replace every released value in `text`, longest first.
    pub fn mask(&self, text: &str) -> String {
        let mut order: Vec<&(String, String)> = self.used.iter().filter(|(_, v)| !v.is_empty()).collect();
        order.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
        order.iter().fold(text.to_string(), |t, (n, v)| t.replace(v.as_str(), &format!("***secret:{n}***")))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A vault in a temporary home with one secret that only `http:api` may use.
    pub fn vault_with(name: &str, value: &str, allow: &[&str]) -> PathBuf {
        let home = std::env::temp_dir().join(format!("aisdlc-secretref-{}-{}", std::process::id(), crate::util::random_hex(4)));
        std::fs::create_dir_all(&home).unwrap();
        let v = Vault::open(&home, &Unlock::Passphrase("pw".into())).unwrap();
        let allowed: Vec<String> = allow.iter().map(|s| s.to_string()).collect();
        v.set(name, value, "dev", "TOKEN", &allowed, "2099-01-01", "t").unwrap();
        home
    }

    fn with_pass<T>(f: impl FnOnce() -> T) -> T {
        // the passphrase is read from the environment by Unlock::from_env; tests that call it use this one value
        std::env::set_var("AISDLC_VAULT_PASSPHRASE", "pw");
        f()
    }

    #[test]
    fn a_reference_is_released_only_to_the_allowed_use() {
        let home = vault_with("api-token", "s3cr3t-value", &["http:api"]);
        with_pass(|| {
            let mut ok = Resolver::new("http", "api").with_home(home.clone());
            assert_eq!(ok.value("secret:api-token").unwrap(), "s3cr3t-value");
            assert_eq!(ok.value("plain text").unwrap(), "plain text");
            assert_eq!(ok.mask("Bearer s3cr3t-value!"), "Bearer ***secret:api-token***!");
            let mut other = Resolver::new("http", "other").with_home(home.clone());
            assert!(other.value("secret:api-token").unwrap_err().to_string().contains("not allowed"));
            let mut tool = Resolver::new("env", "api").with_home(home.clone());
            assert!(tool.value("secret:api-token").is_err());
            let mut missing = Resolver::new("http", "api").with_home(home.clone());
            assert!(missing.value("secret:nope").unwrap_err().to_string().contains("no secret"));
        });
    }

    #[test]
    fn a_wildcard_allows_every_use_of_that_tool() {
        let home = vault_with("db-pass", "pw-123456", &["db:*"]);
        with_pass(|| {
            assert!(Resolver::new("db", "anything").with_home(home.clone()).value("secret:db-pass").is_ok());
            assert!(Resolver::new("http", "anything").with_home(home.clone()).value("secret:db-pass").is_err());
        });
    }

    #[test]
    fn only_valid_names_are_references() {
        assert_eq!(parse_ref("secret:a-b_1"), Some("a-b_1"));
        assert_eq!(parse_ref("secret:../x"), None);
        assert_eq!(parse_ref("secret:"), None);
        assert_eq!(parse_ref("my secret:x"), None);
    }
}
