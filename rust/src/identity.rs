//! The person's identity for the console: a name and a PIN or passphrase kept as an Argon2id hash in
//! `<home>/identity.json` (zero trust, section 1). The PIN is asked again for every sensitive action.
use crate::json::Json;
use crate::sqlite::{Error, Result};
use crate::util::{ct_eq, hex, random_hex, unhex};
use argon2::Argon2;
use std::path::{Path, PathBuf};

pub const MIN_PIN: usize = 8;

fn file(home: &Path) -> PathBuf {
    home.join("identity.json")
}

fn derive(pin: &str, salt: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0u8; 32];
    Argon2::default().hash_password_into(pin.as_bytes(), salt, &mut out).map_err(|e| Error(format!("key derivation failed: {e}")))?;
    Ok(out)
}

pub fn exists(home: &Path) -> bool {
    file(home).is_file()
}

/// Register the person. Refuses to overwrite: a PIN is not changed by whoever can run this command.
pub fn init(home: &Path, name: &str, pin: &str) -> Result<()> {
    if exists(home) {
        return Err(Error("an identity already exists; delete identity.json yourself to start over".into()));
    }
    if pin.chars().count() < MIN_PIN {
        return Err(Error(format!("the PIN or passphrase needs at least {MIN_PIN} characters")));
    }
    let name = name.trim();
    if name.is_empty() || name.len() > 80 || name.chars().any(char::is_control) {
        return Err(Error("the name must be 1 to 80 characters without control characters".into()));
    }
    let salt = unhex(&random_hex(16)).unwrap_or_default();
    let hash = derive(pin, &salt)?;
    let json = Json::obj([("name", name.into()), ("kdf", "argon2id".into()), ("salt", hex(&salt).into()), ("hash", hex(&hash).into())]);
    let path = file(home);
    std::fs::write(&path, json.pretty() + "\n").map_err(|e| Error(format!("cannot write {}: {e}", path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// `Ok(Some(name))` when the PIN is right, `Ok(None)` when it is wrong.
pub fn verify(home: &Path, pin: &str) -> Result<Option<String>> {
    let text = std::fs::read_to_string(file(home)).map_err(|_| Error("no identity yet: run 'aisdlc identity init'".into()))?;
    let j = Json::parse(&text).map_err(Error)?;
    let get = |k: &str| j.get(k).and_then(Json::as_str).ok_or_else(|| Error(format!("identity.json has no {k}")));
    let (salt, want) = (unhex(get("salt")?).ok_or_else(|| Error("bad salt".into()))?, unhex(get("hash")?).ok_or_else(|| Error("bad hash".into()))?);
    Ok(ct_eq(&derive(pin, &salt)?, &want).then(|| get("name").unwrap_or("").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("aisdlc-id-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn right_pin_opens_wrong_pin_does_not() {
        let h = home("pin");
        init(&h, "Lương", "correct horse").unwrap();
        assert_eq!(verify(&h, "correct horse").unwrap().as_deref(), Some("Lương"));
        assert_eq!(verify(&h, "correct horsf").unwrap(), None);
        assert_eq!(verify(&h, "").unwrap(), None);
        let text = std::fs::read_to_string(h.join("identity.json")).unwrap();
        assert!(!text.contains("correct horse"), "the PIN is never stored");
    }

    #[test]
    fn weak_pin_second_init_and_bad_names_are_refused() {
        let h = home("rules");
        assert!(init(&h, "a", "short").is_err());
        assert!(init(&h, "", "long enough pin").is_err());
        assert!(init(&h, "bad\nname", "long enough pin").is_err());
        init(&h, "a", "long enough pin").unwrap();
        assert!(init(&h, "b", "another long pin").is_err(), "no silent overwrite");
        assert!(verify(&home("none"), "x").is_err());
    }
}
