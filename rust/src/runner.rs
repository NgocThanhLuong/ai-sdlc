//! `aisdlc run --secret <name> -- <command>`: gives a secret to one allowed command as an
//! environment variable and masks it in the output (SEC-03, SEC-04, SC4). The agent never sees the
//! value. No sandbox yet: that is `run --sandbox` (M4).
use crate::sqlite::{Error, Result};
use crate::util::{days_of_date, today_days};
use crate::vault::{fail, Meta, Vault};
use std::process::Command;

const GRACE_DAYS: i64 = 30;

pub struct Injected {
    pub name: String,
    pub env: String,
    pub value: String,
}

pub struct Outcome {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub warnings: Vec<String>,
}

/// Checks every rule before any value is read: it exists, has an env name, allows this exact command, is not long overdue.
pub fn check(m: &Meta, command: &[String], today: i64) -> Result<Option<String>> {
    if m.env.is_empty() {
        return fail(format!("secret '{}' has no environment variable: aisdlc vault edit {} --env NAME", m.name, m.name));
    }
    let line = command.join(" ");
    if !m.allowed.contains(&line) {
        return fail(format!("secret '{}' is not allowed for this command; allowed: {:?}", m.name, m.allowed));
    }
    if let Some(due) = days_of_date(&m.rotate_by) {
        if today > due + GRACE_DAYS {
            return fail(format!("secret '{}' is {} days past its rotate-by date {}: rotate it", m.name, today - due, m.rotate_by));
        }
        if today > due {
            return Ok(Some(format!("secret '{}' is past its rotate-by date {}: rotate it", m.name, m.rotate_by)));
        }
    }
    Ok(None)
}

pub fn mask(text: &str, injected: &[Injected]) -> String {
    let mut order: Vec<&Injected> = injected.iter().filter(|i| !i.value.is_empty()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(i.value.len()));
    let mut out = text.to_string();
    for i in order {
        out = out.replace(&i.value, &format!("***secret:{}***", i.name));
    }
    out
}

pub fn run(vault: &Vault, names: &[String], command: &[String]) -> Result<Outcome> {
    if command.is_empty() {
        return fail("no command given: aisdlc run --secret NAME -- COMMAND ARGS");
    }
    let today = today_days();
    let mut warnings = Vec::new();
    let mut metas = Vec::new();
    for n in names {
        let Some(m) = vault.meta(n)? else { return fail(format!("no secret named '{n}' in the vault (SEC-08)")) };
        if let Some(w) = check(&m, command, today)? {
            warnings.push(w);
        }
        metas.push(m);
    }
    let mut injected = Vec::new();
    for m in &metas {
        injected.push(Injected { name: m.name.clone(), env: m.env.clone(), value: vault.get(&m.name)? });
        vault.mark_used(&m.name)?;
    }
    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..]);
    for i in &injected {
        cmd.env(&i.env, &i.value);
    }
    let out = cmd.output().map_err(|e| Error(format!("cannot run '{}': {e}", command[0])))?;
    Ok(Outcome {
        code: out.status.code().unwrap_or(1),
        stdout: mask(&String::from_utf8_lossy(&out.stdout), &injected),
        stderr: mask(&String::from_utf8_lossy(&out.stderr), &injected),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(allowed: &[&str], rotate_by: &str) -> Meta {
        Meta { name: "db-test".into(), kind: "test".into(), env: "DB_PASSWORD".into(), allowed: allowed.iter().map(|s| s.to_string()).collect(), rotate_by: rotate_by.into(), owner: "me".into(), created_at: String::new(), last_used: String::new() }
    }

    fn cmd(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn only_the_exact_allowed_command_passes() {
        let m = meta(&["mvn -B test"], "");
        assert!(check(&m, &cmd("mvn -B test"), 0).is_ok());
        assert!(check(&m, &cmd("mvn -B test -DskipTests"), 0).is_err());
        assert!(check(&m, &cmd("env"), 0).is_err());
        assert!(check(&meta(&[], ""), &cmd("mvn -B test"), 0).is_err(), "empty allow list denies everything");
    }

    #[test]
    fn rotation_warns_then_refuses() {
        let m = meta(&["x"], "2027-03-01");
        let due = days_of_date("2027-03-01").unwrap();
        assert_eq!(check(&m, &cmd("x"), due).unwrap(), None);
        assert!(check(&m, &cmd("x"), due + 1).unwrap().is_some());
        assert!(check(&m, &cmd("x"), due + 30).unwrap().is_some());
        assert!(check(&m, &cmd("x"), due + 31).is_err());
    }

    #[test]
    fn masking_replaces_every_value_longest_first() {
        let inj = vec![Injected { name: "a".into(), env: "A".into(), value: "hunter2".into() }, Injected { name: "b".into(), env: "B".into(), value: "hunter2hunter2".into() }];
        assert_eq!(mask("x hunter2hunter2 y hunter2", &inj), "x ***secret:b*** y ***secret:a***");
    }
}
