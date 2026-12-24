//! `aisdlc mail`: a fake SMTP server that keeps every mail it receives, to test the mails a service sends.
//! It never relays: a mail is stored in `.ai-sdlc/mail.db` and nowhere else. Plain SMTP only (no STARTTLS, no
//! AUTH, so a client must be set to "no TLS, no login"). Limits: 10 MB a mail, 100 recipients, 16 connections,
//! 30 s idle, the last 1000 mails kept. The subject is decoded (RFC 2047); other headers are stored as sent.
use crate::sqlite::{Db, Error, Result, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MAX_MESSAGE: usize = 10 * 1024 * 1024;
const MAX_LINE: u64 = 1000;
const MAX_RCPT: usize = 100;
const MAX_CONNECTIONS: usize = 16;
const KEEP: i64 = 1000;
const IDLE: Duration = Duration::from_secs(30);
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS message (id INTEGER PRIMARY KEY AUTOINCREMENT, ts TEXT NOT NULL, sender TEXT NOT NULL, rcpt TEXT NOT NULL, subject TEXT NOT NULL, headers TEXT NOT NULL, body TEXT NOT NULL, size INTEGER NOT NULL);";

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: i64,
    pub ts: String,
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    pub headers: String,
    pub body: String,
    pub size: i64,
}

pub fn open(root: &Path) -> Result<Db> {
    let dir = root.join(".ai-sdlc");
    std::fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
    let ignore = dir.join(".gitignore");
    let current = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !current.contains("mail.db") {
        let _ = std::fs::write(&ignore, format!("{current}{}mail.db\nmail.db-wal\nmail.db-shm\n", if current.is_empty() || current.ends_with('\n') { "" } else { "\n" }));
    }
    open_at(&dir.join("mail.db"))
}

pub fn open_at(path: &Path) -> Result<Db> {
    let db = Db::open(path)?;
    db.exec_batch(SCHEMA)?;
    Ok(db)
}

/// Header block and body of a raw mail (split at the first empty line). Headers are unfolded.
pub fn split(raw: &str) -> (String, String) {
    let (head, body) = match raw.find("\r\n\r\n") {
        Some(i) => (&raw[..i], &raw[i + 4..]),
        None => match raw.find("\n\n") {
            Some(i) => (&raw[..i], &raw[i + 2..]),
            None => (raw, ""),
        },
    };
    let mut headers = String::new();
    for line in head.lines() {
        if line.starts_with([' ', '\t']) && !headers.is_empty() {
            headers.push(' ');
            headers.push_str(line.trim());
        } else {
            if !headers.is_empty() {
                headers.push('\n');
            }
            headers.push_str(line);
        }
    }
    (headers, body.to_string())
}

pub fn header(headers: &str, name: &str) -> String {
    headers.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string())).unwrap_or_default()
}

/// `=?utf-8?B?...?=` and `=?utf-8?Q?...?=` as text. Anything it cannot read stays as sent.
pub fn decode_words(text: &str) -> String {
    let word = |w: &str| -> Option<(Vec<u8>, usize)> {
        let mut parts = w.strip_prefix("=?")?.splitn(3, '?');
        let (charset, how, rest) = (parts.next()?, parts.next()?, parts.next()?);
        let data = &rest[..rest.find("?=")?];
        let used = 2 + charset.len() + 1 + how.len() + 1 + data.len() + 2;
        let bytes = match how {
            "B" | "b" => crate::pg::b64_decode(data)?,
            "Q" | "q" => {
                let (mut out, mut at) = (Vec::new(), data.bytes());
                while let Some(c) = at.next() {
                    match c {
                        b'_' => out.push(b' '),
                        b'=' => {
                            let hex = [at.next()?, at.next()?];
                            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
                        }
                        other => out.push(other),
                    }
                }
                out
            }
            _ => return None,
        };
        match charset.to_ascii_lowercase().as_str() {
            "utf-8" | "us-ascii" => Some((bytes, used)),
            "iso-8859-1" => Some((bytes.iter().map(|&b| b as char).collect::<String>().into_bytes(), used)),
            _ => None,
        }
    };
    // bytes of adjacent words are joined before decoding: one character may be split over two of them
    let (mut out, mut pending, mut rest) = (String::new(), Vec::new(), text);
    while !rest.is_empty() {
        let start = rest.find("=?").unwrap_or(rest.len());
        let (plain, at) = rest.split_at(start);
        let decoded = word(at);
        if !(plain.trim().is_empty() && !pending.is_empty() && decoded.is_some()) {
            out.push_str(&String::from_utf8_lossy(&pending));
            pending.clear();
            out.push_str(plain);
        }
        match decoded {
            Some((bytes, used)) => {
                pending.extend(bytes);
                rest = &at[used..];
            }
            None => {
                out.push_str(&String::from_utf8_lossy(&pending));
                pending.clear();
                let skip = at.len().min(2);
                out.push_str(&at[..skip]);
                rest = &at[skip..];
            }
        }
    }
    out.push_str(&String::from_utf8_lossy(&pending));
    out
}

pub fn store(db: &Db, ts: &str, from: &str, to: &[String], raw: &str) -> Result<i64> {
    let (headers, body) = split(raw);
    let subject = decode_words(&header(&headers, "subject"));
    db.execute(
        "INSERT INTO message (ts, sender, rcpt, subject, headers, body, size) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        &[ts.into(), from.into(), to.join(", ").into(), subject.into(), headers.into(), body.into(), (raw.len() as i64).into()],
    )?;
    let id = db.last_insert_rowid();
    db.execute("DELETE FROM message WHERE id <= ?1", &[(id - KEEP).into()])?;
    Ok(id)
}

fn row(r: &[Value]) -> Message {
    let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
    Message { id: r[0].as_i64().unwrap_or(0), ts: s(1), from: s(2), to: s(3).split(", ").filter(|x| !x.is_empty()).map(str::to_string).collect(), subject: s(4), headers: s(5), body: s(6), size: r[7].as_i64().unwrap_or(0) }
}

const COLS: &str = "id, ts, sender, rcpt, subject, headers, body, size";

pub fn list(db: &Db, limit: usize) -> Result<Vec<Message>> {
    Ok(db.query(&format!("SELECT {COLS} FROM message ORDER BY id DESC LIMIT ?1"), &[(limit.clamp(1, 1000) as i64).into()])?.iter().map(|r| row(r)).collect())
}

pub fn get(db: &Db, id: i64) -> Result<Option<Message>> {
    Ok(db.query(&format!("SELECT {COLS} FROM message WHERE id = ?1"), &[id.into()])?.first().map(|r| row(r)))
}

pub fn clear(db: &Db) -> Result<usize> {
    db.execute("DELETE FROM message", &[])
}

/// The newest mail with an id above `after`, to `to` (case-insensitive substring of the recipients) and, when given,
/// with `subject` inside its subject.
pub fn find(db: &Db, after: i64, to: &str, subject: &str) -> Result<Option<Message>> {
    let rows = db.query(&format!("SELECT {COLS} FROM message WHERE id > ?1 ORDER BY id DESC LIMIT 200"), &[after.into()])?;
    let (to, subject) = (to.to_lowercase(), subject.to_lowercase());
    Ok(rows.iter().map(|r| row(r)).find(|m| (to.is_empty() || m.to.iter().any(|t| t.to_lowercase().contains(&to))) && (subject.is_empty() || m.subject.to_lowercase().contains(&subject))))
}

pub fn last_id(db: &Db) -> Result<i64> {
    Ok(db.query("SELECT COALESCE(MAX(id), 0) FROM message", &[])?.first().and_then(|r| r[0].as_i64()).unwrap_or(0))
}

// --- the SMTP server -----------------------------------------------------------------------------------

/// Serves until `stop` is set. One thread per connection, at most `MAX_CONNECTIONS` at a time.
pub fn serve(listener: TcpListener, db_path: PathBuf, stop: Arc<AtomicBool>) {
    let live = Arc::new(AtomicUsize::new(0));
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((mut s, _)) => {
                let _ = s.set_nonblocking(false);
                if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    live.fetch_sub(1, Ordering::SeqCst);
                    let _ = s.write_all(b"421 too many connections\r\n");
                    continue;
                }
                let (live, path) = (live.clone(), db_path.clone());
                std::thread::spawn(move || {
                    let _ = session(s, &path);
                    live.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// One line, at most `MAX_LINE` bytes; `None` when the peer closed or sent a longer line.
fn line(r: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut buf = String::new();
    let n = r.by_ref().take(MAX_LINE + 2).read_line(&mut buf)?;
    if n == 0 || (!buf.ends_with('\n') && n as u64 > MAX_LINE) {
        return Ok(None);
    }
    Ok(Some(buf.trim_end_matches(['\r', '\n']).to_string()))
}

fn address(arg: &str) -> String {
    let a = arg.split_once(':').map_or(arg, |x| x.1).trim();
    let a = a.split_whitespace().next().unwrap_or("");
    a.trim_start_matches('<').trim_end_matches('>').to_string()
}

fn session(stream: TcpStream, db_path: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(IDLE))?;
    let mut out = stream.try_clone()?;
    let mut r = BufReader::new(stream);
    out.write_all(b"220 aisdlc-mail ready\r\n")?;
    let (mut from, mut to): (Option<String>, Vec<String>) = (None, Vec::new());
    while let Some(l) = line(&mut r)? {
        let (cmd, arg) = l.split_once(' ').unwrap_or((l.as_str(), ""));
        match cmd.to_uppercase().as_str() {
            "EHLO" => out.write_all(format!("250-aisdlc-mail\r\n250-SIZE {MAX_MESSAGE}\r\n250 8BITMIME\r\n").as_bytes())?,
            "HELO" | "RSET" | "NOOP" => {
                if cmd.eq_ignore_ascii_case("RSET") {
                    (from, to) = (None, Vec::new());
                }
                out.write_all(b"250 ok\r\n")?
            }
            "MAIL" => {
                (from, to) = (Some(address(arg)), Vec::new());
                out.write_all(b"250 ok\r\n")?
            }
            "RCPT" if from.is_none() => out.write_all(b"503 MAIL first\r\n")?,
            "RCPT" if to.len() >= MAX_RCPT => out.write_all(b"452 too many recipients\r\n")?,
            "RCPT" => {
                to.push(address(arg));
                out.write_all(b"250 ok\r\n")?
            }
            "DATA" if from.is_none() || to.is_empty() => out.write_all(b"503 MAIL and RCPT first\r\n")?,
            "DATA" => {
                out.write_all(b"354 end with <CRLF>.<CRLF>\r\n")?;
                let mut raw = String::new();
                let mut too_big = false;
                loop {
                    let Some(l) = line(&mut r)? else { return Ok(()) };
                    if l == "." {
                        break;
                    }
                    if raw.len() + l.len() + 2 > MAX_MESSAGE {
                        too_big = true; // keep reading to the end of the data, store nothing
                        raw.clear();
                        continue;
                    }
                    if !too_big {
                        raw.push_str(l.strip_prefix('.').filter(|_| l.starts_with("..")).unwrap_or(&l));
                        raw.push_str("\r\n");
                    }
                }
                if too_big {
                    out.write_all(b"552 message too large\r\n")?;
                } else {
                    let saved = open_at(db_path).and_then(|db| store(&db, &crate::clock::now_utc(), from.as_deref().unwrap_or(""), &to, &raw));
                    out.write_all(if saved.is_ok() { b"250 queued\r\n" as &[u8] } else { b"451 could not store the mail\r\n" })?;
                }
                (from, to) = (None, Vec::new());
            }
            "VRFY" => out.write_all(b"252 not checked\r\n")?,
            "QUIT" => return out.write_all(b"221 bye\r\n"),
            "STARTTLS" | "AUTH" => out.write_all(b"502 not supported: use no TLS and no login\r\n")?,
            _ => out.write_all(b"500 unknown command\r\n")?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod decoding {
    #[test]
    fn encoded_subjects_are_readable() {
        let d = super::decode_words;
        assert_eq!(d("=?utf-8?b?xJDGoW4gaMOgbmcgbOG7l2k=?="), "Đơn hàng lỗi");
        assert_eq!(d("=?utf-8?q?=C4=90=C6=A1n_h=C3=A0?= =?utf-8?q?ng?="), "Đơn hàng");
        assert_eq!(d("Re: =?UTF-8?Q?a=3Db?= now"), "Re: a=b now");
        for kept in ["plain", "=?x?b?aGk=?=", "=?utf-8?q?=ZZ?=", "broken =?utf-8?b?", "=?"] {
            assert_eq!(d(kept), kept);
        }
    }
}

#[cfg(test)]
mod tests;
