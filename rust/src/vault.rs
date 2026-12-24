//! Local secret store: one SQLite file outside every repo, each value sealed on its own with
//! XChaCha20-Poly1305 (the secret name is the associated data, so rows cannot be swapped). The data
//! key is kept by the OS (Windows DPAPI, macOS Keychain), or by a passphrase through Argon2id where there is no OS
//! key store wired yet (macOS Keychain, Linux Secret Service: Open). Design:
//! docs/design/ai-sdlc-secrets.md section 5.
use crate::clock;
use crate::json::Json;
use crate::sqlite::{Db, Error, Result, Value};
use crate::util::{hex, unhex};
use argon2::Argon2;
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::path::{Path, PathBuf};

const KEY_AAD: &[u8] = b"aisdlc-vault-key-v1";
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS secret (
  name TEXT PRIMARY KEY, kind TEXT NOT NULL, env TEXT NOT NULL, allowed TEXT NOT NULL,
  rotate_by TEXT NOT NULL, owner TEXT NOT NULL, created_at TEXT NOT NULL, last_used TEXT NOT NULL,
  enc TEXT NOT NULL
);";

pub fn fail<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}

/// How the data key is unlocked.
pub enum Unlock {
    Passphrase(String),
    /// The key store of the operating system: DPAPI on Windows, Keychain on macOS.
    OsStore,
}

impl Unlock {
    /// `AISDLC_VAULT_PASSPHRASE` wins; otherwise DPAPI on Windows, Keychain on macOS; otherwise an error that says what to set.
    pub fn from_env() -> Result<Unlock> {
        match std::env::var("AISDLC_VAULT_PASSPHRASE") {
            Ok(p) if !p.is_empty() => Ok(Unlock::Passphrase(p)),
            _ if cfg!(test) => fail("unit tests never use the OS key store: set AISDLC_VAULT_PASSPHRASE"),
            _ if cfg!(any(windows, target_os = "macos")) => Ok(Unlock::OsStore),
            _ => fail("no key store on this OS yet: set AISDLC_VAULT_PASSPHRASE"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub name: String,
    pub kind: String,
    pub env: String,
    pub allowed: Vec<String>,
    pub rotate_by: String,
    pub owner: String,
    pub created_at: String,
    pub last_used: String,
}

pub struct Vault {
    db: Db,
    key: [u8; 32],
}

/// `AISDLC_HOME`, else `~/.ai-sdlc`. Created with owner-only permissions on Unix.
/// Unit tests always get a temporary folder, so they never touch the vault or audit log of the machine.
pub fn home() -> Result<PathBuf> {
    let given = if cfg!(test) {
        Some(std::env::temp_dir().join(format!("aisdlc-test-home-{}", std::process::id())).into_os_string())
    } else {
        std::env::var_os("AISDLC_HOME")
    };
    let dir = match given {
        Some(h) => PathBuf::from(h),
        None => {
            let base = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
            match base {
                Some(b) => PathBuf::from(b).join(".ai-sdlc"),
                None => return fail("cannot find the home folder: set AISDLC_HOME"),
            }
        }
    };
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
    Ok(dir)
}

pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(Key::from_slice(key))
}

fn seal(key: &[u8; 32], aad: &[u8], plain: &[u8]) -> Result<String> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let ct = cipher(key).encrypt(&nonce, Payload { msg: plain, aad }).map_err(|_| Error("encryption failed".into()))?;
    let mut all = nonce.to_vec();
    all.extend(ct);
    Ok(hex(&all))
}

fn unseal(key: &[u8; 32], aad: &[u8], sealed: &str) -> Result<Vec<u8>> {
    let raw = unhex(sealed).filter(|r| r.len() >= 24 + 16).ok_or_else(|| Error("stored value is damaged".into()))?;
    let (nonce, ct) = raw.split_at(24);
    cipher(key).decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad }).map_err(|_| Error("cannot decrypt: wrong passphrase, or the value was altered".into()))
}

fn passphrase_key(pass: &str, salt: &[u8]) -> Result<[u8; 32]> {
    let mut kek = [0u8; 32];
    Argon2::default().hash_password_into(pass.as_bytes(), salt, &mut kek).map_err(|e| Error(format!("key derivation failed: {e}")))?;
    Ok(kek)
}

fn meta_get(db: &Db, k: &str) -> Result<Option<String>> {
    Ok(db.query("SELECT v FROM meta WHERE k = ?", &[k.into()])?.first().and_then(|r| r[0].as_str().map(str::to_string)))
}

fn meta_set(db: &Db, k: &str, v: &str) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO meta (k, v) VALUES (?, ?)", &[k.into(), v.into()])?;
    Ok(())
}

impl Vault {
    /// Opens `<home>/vault.db`, creating it (with a fresh data key) the first time.
    pub fn open(home: &Path, unlock: &Unlock) -> Result<Vault> {
        let db = Db::open(&home.join("vault.db"))?;
        db.exec_batch(SCHEMA)?;
        let key = match meta_get(&db, "wrap")? {
            None => {
                let mut key = [0u8; 32];
                OsRng.fill_bytes(&mut key);
                match unlock {
                    Unlock::Passphrase(p) => {
                        let mut salt = [0u8; 16];
                        OsRng.fill_bytes(&mut salt);
                        meta_set(&db, "wrapped_key", &seal(&passphrase_key(p, &salt)?, KEY_AAD, &key)?)?;
                        meta_set(&db, "salt", &hex(&salt))?;
                        meta_set(&db, "wrap", "passphrase")?;
                    }
                    Unlock::OsStore => {
                        meta_set(&db, "wrapped_key", &hex(&os_store::protect(&key)?))?;
                        meta_set(&db, "wrap", os_store::KIND)?;
                    }
                }
                key
            }
            Some(kind) => {
                let wrapped = meta_get(&db, "wrapped_key")?.unwrap_or_default();
                match (kind.as_str(), unlock) {
                    ("passphrase", Unlock::Passphrase(p)) => {
                        let salt = unhex(&meta_get(&db, "salt")?.unwrap_or_default()).ok_or_else(|| Error("vault salt is damaged".into()))?;
                        let raw = unseal(&passphrase_key(p, &salt)?, KEY_AAD, &wrapped)?;
                        raw.try_into().map_err(|_| Error("vault key is damaged".into()))?
                    }
                    (os_store::KIND, Unlock::OsStore) => {
                        let raw = os_store::unprotect(&unhex(&wrapped).unwrap_or_default())?;
                        raw.try_into().map_err(|_| Error("vault key is damaged".into()))?
                    }
                    (k, _) => return fail(format!("this vault is locked with {k}: unlock it the same way")),
                }
            }
        };
        Ok(Vault { db, key })
    }

    /// Adds or replaces a secret. Only `test` and `dev` secrets are accepted (S4).
    #[allow(clippy::too_many_arguments)]
    pub fn set(&self, name: &str, value: &str, kind: &str, env: &str, allowed: &[String], rotate_by: &str, owner: &str) -> Result<()> {
        if !valid_name(name) {
            return fail("name must be 1-64 characters of letters, digits, '.', '_' or '-'");
        }
        if !matches!(kind, "test" | "dev") {
            return fail(format!("kind '{kind}' is refused: only 'test' or 'dev' secrets are stored (S4)"));
        }
        if value.is_empty() {
            return fail("empty value");
        }
        let enc = seal(&self.key, name.as_bytes(), value.as_bytes())?;
        let allowed = Json::Arr(allowed.iter().map(|a| Json::Str(a.clone())).collect()).to_string();
        let now = clock::now_utc();
        self.db.execute(
            "INSERT OR REPLACE INTO secret (name, kind, env, allowed, rotate_by, owner, created_at, last_used, enc) VALUES (?, ?, ?, ?, ?, ?, ?, '', ?)",
            &[name.into(), kind.into(), env.into(), allowed.into(), rotate_by.into(), owner.into(), now.into(), enc.into()],
        )?;
        Ok(())
    }

    /// Changes metadata only; the value is untouched.
    pub fn edit(&self, name: &str, env: Option<&str>, allowed: Option<&[String]>, rotate_by: Option<&str>) -> Result<()> {
        if self.meta(name)?.is_none() {
            return fail(format!("no secret named '{name}'"));
        }
        if let Some(e) = env {
            self.db.execute("UPDATE secret SET env = ? WHERE name = ?", &[e.into(), name.into()])?;
        }
        if let Some(a) = allowed {
            let a = Json::Arr(a.iter().map(|x| Json::Str(x.clone())).collect()).to_string();
            self.db.execute("UPDATE secret SET allowed = ? WHERE name = ?", &[a.into(), name.into()])?;
        }
        if let Some(r) = rotate_by {
            self.db.execute("UPDATE secret SET rotate_by = ? WHERE name = ?", &[r.into(), name.into()])?;
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> Result<String> {
        let rows = self.db.query("SELECT enc FROM secret WHERE name = ?", &[name.into()])?;
        let Some(row) = rows.first() else { return fail(format!("no secret named '{name}'")) };
        let plain = unseal(&self.key, name.as_bytes(), row[0].as_str().unwrap_or_default())?;
        String::from_utf8(plain).map_err(|_| Error("stored value is not UTF-8".into()))
    }

    pub fn mark_used(&self, name: &str) -> Result<()> {
        self.db.execute("UPDATE secret SET last_used = ? WHERE name = ?", &[clock::now_utc().into(), name.into()])?;
        Ok(())
    }

    pub fn delete(&self, name: &str) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM secret WHERE name = ?", &[name.into()])? > 0)
    }

    pub fn meta(&self, name: &str) -> Result<Option<Meta>> {
        Ok(read_meta(&self.db, Some(name))?.into_iter().next())
    }

    pub fn list(&self) -> Result<Vec<Meta>> {
        read_meta(&self.db, None)
    }

    /// Every name with its value, for scrubbing a transcript.
    pub fn all_values(&self) -> Result<Vec<(String, String)>> {
        self.list()?.into_iter().map(|m| self.get(&m.name).map(|v| (m.name, v))).collect()
    }

    /// Number of secrets whose name starts with `prefix` (to pick the next free pasted-secret name).
    pub fn count_prefix(&self, prefix: &str) -> Result<usize> {
        Ok(self.list()?.iter().filter(|m| m.name.starts_with(prefix)).count())
    }
}

fn read_meta(db: &Db, name: Option<&str>) -> Result<Vec<Meta>> {
    let sql = "SELECT name, kind, env, allowed, rotate_by, owner, created_at, last_used FROM secret";
    let rows = match name {
        Some(n) => db.query(&format!("{sql} WHERE name = ?"), &[n.into()])?,
        None => db.query(&format!("{sql} ORDER BY name"), &[])?,
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(rows
        .iter()
        .map(|r| Meta {
            name: text(&r[0]),
            kind: text(&r[1]),
            env: text(&r[2]),
            allowed: Json::parse(&text(&r[3])).ok().and_then(|j| j.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())).unwrap_or_default(),
            rotate_by: text(&r[4]),
            owner: text(&r[5]),
            created_at: text(&r[6]),
            last_used: text(&r[7]),
        })
        .collect())
}

/// Names and metadata without unlocking anything (they are not secret). Empty when no vault exists.
pub fn list_meta(home: &Path) -> Result<Vec<Meta>> {
    if !home.join("vault.db").exists() {
        return Ok(Vec::new());
    }
    let db = Db::open(&home.join("vault.db"))?;
    db.exec_batch(SCHEMA)?;
    read_meta(&db, None)
}

#[cfg(windows)]
mod os_store {
    //! Windows Data Protection API through a hand-written FFI (RS1). The key is bound to the
    //! signed-in Windows user and to a fixed entropy string.
    use crate::sqlite::{Error, Result};
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    pub const KIND: &str = "dpapi";
    const UI_FORBIDDEN: u32 = 1;
    const ENTROPY: &[u8] = b"aisdlc-vault-v1";

    #[link(name = "crypt32", kind = "raw-dylib")]
    extern "system" {
        fn CryptProtectData(input: *const Blob, desc: *const u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(input: *const Blob, desc: *mut *mut u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, out: *mut Blob) -> i32;
    }
    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    fn run(data: &[u8], protect: bool) -> Result<Vec<u8>> {
        let input = Blob { len: data.len() as u32, data: data.as_ptr() as *mut u8 };
        let entropy = Blob { len: ENTROPY.len() as u32, data: ENTROPY.as_ptr() as *mut u8 };
        let mut out = Blob { len: 0, data: ptr::null_mut() };
        // SAFETY: the blobs point at live slices for the whole call; `out` is filled by the OS and freed below.
        let ok = unsafe {
            if protect {
                CryptProtectData(&input, ptr::null(), &entropy, ptr::null_mut(), ptr::null_mut(), UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, ptr::null_mut(), &entropy, ptr::null_mut(), ptr::null_mut(), UI_FORBIDDEN, &mut out)
            }
        };
        if ok == 0 || out.data.is_null() {
            return Err(Error("Windows DPAPI refused the key (another Windows user, or the profile changed)".into()));
        }
        // SAFETY: on success `out.data` points at `out.len` bytes allocated by the OS.
        let v = unsafe { std::slice::from_raw_parts(out.data, out.len as usize).to_vec() };
        // SAFETY: the buffer came from CryptProtectData/CryptUnprotectData and is freed once.
        unsafe { LocalFree(out.data.cast()) };
        Ok(v)
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        run(data, true)
    }
    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
        run(data, false)
    }
}

#[cfg(target_os = "macos")]
mod os_store {
    //! macOS Keychain through a hand-written FFI (RS1). The data key is kept in the login keychain;
    //! the vault only remembers the random account name of the item.
    use crate::sqlite::{Error, Result};
    use chacha20poly1305::aead::{rand_core::RngCore, OsRng};
    use std::ffi::c_void;
    use std::ptr;

    pub const KIND: &str = "keychain";
    const SERVICE: &[u8] = b"aisdlc-vault";

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecKeychainAddGenericPassword(chain: *const c_void, service_len: u32, service: *const u8, account_len: u32, account: *const u8, len: u32, data: *const c_void, item: *mut *mut c_void) -> i32;
        fn SecKeychainFindGenericPassword(chain: *const c_void, service_len: u32, service: *const u8, account_len: u32, account: *const u8, len: *mut u32, data: *mut *mut c_void, item: *mut *mut c_void) -> i32;
        fn SecKeychainItemFreeContent(attrs: *mut c_void, data: *mut c_void) -> i32;
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        let mut id = [0u8; 16];
        OsRng.fill_bytes(&mut id);
        let account = super::hex(&id).into_bytes();
        // SAFETY: every pointer is a live slice given with its own length; a null keychain means the default one.
        let status = unsafe { SecKeychainAddGenericPassword(ptr::null(), SERVICE.len() as u32, SERVICE.as_ptr(), account.len() as u32, account.as_ptr(), data.len() as u32, data.as_ptr().cast(), ptr::null_mut()) };
        if status != 0 {
            return Err(Error(format!("macOS Keychain refused to store the key (status {status})")));
        }
        Ok(account)
    }

    pub fn unprotect(account: &[u8]) -> Result<Vec<u8>> {
        let (mut len, mut data) = (0u32, ptr::null_mut::<c_void>());
        // SAFETY: as above; `len` and `data` are filled by the OS and the buffer is freed below.
        let status = unsafe { SecKeychainFindGenericPassword(ptr::null(), SERVICE.len() as u32, SERVICE.as_ptr(), account.len() as u32, account.as_ptr(), &mut len, &mut data, ptr::null_mut()) };
        if status != 0 || data.is_null() {
            return Err(Error(format!("macOS Keychain did not give the key back (status {status}): another user, a deleted item, or access was denied")));
        }
        // SAFETY: on success `data` points at `len` bytes owned by the Keychain API.
        let v = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize).to_vec() };
        // SAFETY: the buffer came from SecKeychainFindGenericPassword and is freed once.
        unsafe { SecKeychainItemFreeContent(ptr::null_mut(), data) };
        Ok(v)
    }

    #[cfg(test)]
    mod tests {
        /// Touches the real login keychain, so it only runs when asked: `cargo test keychain -- --ignored`.
        #[test]
        #[ignore]
        fn keychain_keeps_a_key_and_gives_it_back() {
            let account = super::protect(&[7u8; 32]).unwrap();
            assert_eq!(super::unprotect(&account).unwrap(), vec![7u8; 32]);
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod os_store {
    use crate::sqlite::{Error, Result};
    pub const KIND: &str = "os-store";
    pub fn protect(_: &[u8]) -> Result<Vec<u8>> {
        Err(Error("this system has no supported key store: set AISDLC_VAULT_PASSPHRASE".into()))
    }
    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>> {
        Err(Error("this system has no supported key store: set AISDLC_VAULT_PASSPHRASE".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aisdlc-vault-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn pass(p: &str) -> Unlock {
        Unlock::Passphrase(p.into())
    }

    #[test]
    fn set_get_round_trip_and_metadata() {
        let d = tmp("rt");
        let v = Vault::open(&d, &pass("pw")).unwrap();
        v.set("db-test", "s3cret-value", "test", "DB_PASSWORD", &["mvn -B test".into()], "2027-03-01", "me").unwrap();
        assert_eq!(v.get("db-test").unwrap(), "s3cret-value");
        let m = v.meta("db-test").unwrap().unwrap();
        assert_eq!((m.kind.as_str(), m.env.as_str(), m.allowed.clone()), ("test", "DB_PASSWORD", vec!["mvn -B test".to_string()]));
        // no plain text in the file
        let raw = std::fs::read(d.join("vault.db")).unwrap();
        assert!(!raw.windows(12).any(|w| w == b"s3cret-value"));
    }

    #[test]
    fn prod_kind_is_refused() {
        let d = tmp("prod");
        let v = Vault::open(&d, &pass("pw")).unwrap();
        assert!(v.set("x", "v", "prod", "", &[], "", "me").unwrap_err().0.contains("refused"));
        assert!(v.set("x", "v", "", "", &[], "", "me").is_err());
        assert!(v.list().unwrap().is_empty());
    }

    #[test]
    fn wrong_passphrase_cannot_open() {
        let d = tmp("wrong");
        Vault::open(&d, &pass("right")).unwrap().set("a", "v", "dev", "", &[], "", "me").unwrap();
        assert!(Vault::open(&d, &pass("wrong")).is_err());
        assert_eq!(Vault::open(&d, &pass("right")).unwrap().get("a").unwrap(), "v");
        assert!(Vault::open(&d, &Unlock::OsStore).err().unwrap().0.contains("locked with passphrase"));
    }

    #[test]
    fn swapping_rows_is_detected() {
        let d = tmp("swap");
        let v = Vault::open(&d, &pass("pw")).unwrap();
        v.set("a", "value-a", "dev", "", &[], "", "me").unwrap();
        v.set("b", "value-b", "dev", "", &[], "", "me").unwrap();
        let enc_b = v.db.query("SELECT enc FROM secret WHERE name = 'b'", &[]).unwrap()[0][0].as_str().unwrap().to_string();
        v.db.execute("UPDATE secret SET enc = ? WHERE name = 'a'", &[enc_b.into()]).unwrap();
        assert!(v.get("a").is_err(), "the name is bound as associated data");
    }

    #[test]
    fn edit_delete_and_names() {
        let d = tmp("edit");
        let v = Vault::open(&d, &pass("pw")).unwrap();
        v.set("a", "v", "dev", "", &[], "", "me").unwrap();
        v.edit("a", Some("TOKEN"), Some(&["cmd one".to_string()]), Some("2027-01-01")).unwrap();
        let m = v.meta("a").unwrap().unwrap();
        assert_eq!((m.env.as_str(), m.rotate_by.as_str(), m.allowed.len()), ("TOKEN", "2027-01-01", 1));
        assert_eq!(v.get("a").unwrap(), "v");
        assert!(v.edit("nope", None, None, None).is_err());
        assert!(!valid_name("../x") && !valid_name("") && valid_name("pasted-gitlab-token-20261223-1"));
        assert_eq!(list_meta(&d).unwrap().len(), 1);
        assert!(v.delete("a").unwrap() && !v.delete("a").unwrap());
        assert!(list_meta(&tmp("none")).unwrap().is_empty());
    }
}
