//! A PostgreSQL client for `aisdlc db` (RS1: written here, no driver). Protocol version 3, the simple
//! query protocol, and one login method: SCRAM-SHA-256 (the default since PostgreSQL 14). Password and MD5
//! logins are refused. There is no TLS yet, so use it for local, Docker or VPN-internal servers.
use crate::engine::hmac;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use crate::tls::{self, Stream, Tls};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const MAX_MESSAGE: usize = 64_000_000;
const MIN_ITERATIONS: u32 = 4096;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// --- base64, PBKDF2, SCRAM ---------------------------------------------------------------------------

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn b64_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim_end_matches('=');
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in t.bytes() {
        acc = (acc << 6) | B64.iter().position(|&b| b == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    text.len().is_multiple_of(4).then_some(out)
}

pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut first = salt.to_vec();
    first.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &first);
    let mut out = u;
    for _ in 1..iterations {
        u = hmac(password, &u);
        for (o, b) in out.iter_mut().zip(u) {
            *o ^= b;
        }
    }
    out
}

pub struct Scram {
    client_first_bare: String,
    nonce: String,
    server_signature: Vec<u8>,
}

impl Scram {
    pub fn start(user: &str, nonce: &str) -> (Scram, String) {
        let bare = format!("n={},r={nonce}", user.replace('=', "=3D").replace(',', "=2C"));
        (Scram { client_first_bare: bare.clone(), nonce: nonce.to_string(), server_signature: vec![] }, format!("n,,{bare}"))
    }

    /// Answer the server's first message. Refuses a server that does not echo our nonce or uses few iterations.
    pub fn respond(&mut self, password: &str, server_first: &str) -> Result<String, String> {
        let field = |k: &str| server_first.split(',').find_map(|p| p.strip_prefix(k)).map(str::to_string);
        let (r, s, i) = (field("r=").ok_or("no nonce from the server")?, field("s=").ok_or("no salt from the server")?, field("i=").ok_or("no iteration count from the server")?);
        if !r.starts_with(&self.nonce) || r.len() <= self.nonce.len() {
            return Err("the server nonce does not extend ours: refusing the login".into());
        }
        let iterations: u32 = i.parse().map_err(|_| "bad iteration count")?;
        if iterations < MIN_ITERATIONS {
            return Err(format!("the server asks for only {iterations} iterations (minimum {MIN_ITERATIONS}): refusing the login"));
        }
        let salt = b64_decode(&s).ok_or("bad salt")?;
        let salted = pbkdf2_sha256(password.as_bytes(), &salt, iterations);
        let client_key = hmac(&salted, b"Client Key");
        let stored_key = Sha256::digest(client_key);
        let without_proof = format!("c=biws,r={r}");
        let auth_message = format!("{},{server_first},{without_proof}", self.client_first_bare);
        let signature = hmac(&stored_key, auth_message.as_bytes());
        let proof: Vec<u8> = client_key.iter().zip(signature).map(|(a, b)| a ^ b).collect();
        self.server_signature = hmac(&hmac(&salted, b"Server Key"), auth_message.as_bytes()).to_vec();
        Ok(format!("{without_proof},p={}", b64_encode(&proof)))
    }

    pub fn verify_server(&self, server_final: &str) -> Result<(), String> {
        if let Some(e) = server_final.strip_prefix("e=") {
            return Err(format!("the server refused the login: {e}"));
        }
        let v = server_final.strip_prefix("v=").and_then(b64_decode).ok_or("bad final message from the server")?;
        if crate::util::ct_eq(&v, &self.server_signature) {
            Ok(())
        } else {
            Err("the server's signature is wrong: it does not know the password".into())
        }
    }
}

// --- wire protocol -----------------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
pub struct ResultSet {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub tag: String,
    pub truncated: bool,
}

pub struct Settings<'a> {
    /// Encrypt the connection (PostgreSQL's SSLRequest) and check the server certificate and name. `None` is plain text.
    pub tls: Option<&'a Tls>,
    pub host: &'a str,
    pub port: u16,
    pub database: &'a str,
    pub user: &'a str,
    pub password: &'a str,
    pub read_only: bool,
    pub timeout: Duration,
}

pub struct Client {
    stream: Stream,
}

fn put_cstr(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

pub fn startup_message(user: &str, database: &str, read_only: bool, timeout: Duration) -> Vec<u8> {
    let mut body = 196_608u32.to_be_bytes().to_vec();
    for (k, v) in [("user", user.to_string()), ("database", database.to_string()), ("client_encoding", "UTF8".to_string()), ("application_name", "aisdlc".to_string()), ("options", format!("{}-c statement_timeout={}", if read_only { "-c default_transaction_read_only=on " } else { "" }, timeout.as_millis()))] {
        put_cstr(&mut body, k);
        put_cstr(&mut body, &v);
    }
    body.push(0);
    let mut msg = ((body.len() + 4) as u32).to_be_bytes().to_vec();
    msg.extend(body);
    msg
}

fn error_text(payload: &[u8]) -> String {
    let mut fields: Vec<(u8, String)> = Vec::new();
    let mut i = 0;
    while i < payload.len() && payload[i] != 0 {
        let code = payload[i];
        let end = payload[i + 1..].iter().position(|&b| b == 0).map_or(payload.len(), |p| i + 1 + p);
        fields.push((code, String::from_utf8_lossy(&payload[i + 1..end]).into_owned()));
        i = end + 1;
    }
    let get = |c: u8| fields.iter().find(|(k, _)| *k == c).map(|(_, v)| v.clone());
    format!("{}{}", get(b'M').unwrap_or_else(|| "server error".into()), get(b'C').map(|c| format!(" (SQLSTATE {c})")).unwrap_or_default())
}

impl Client {
    pub fn connect(s: &Settings) -> Result<Client, String> {
        let addrs: Vec<_> = (s.host, s.port).to_socket_addrs().map_err(|e| format!("cannot resolve {}: {e}", s.host))?.collect();
        let mut last = format!("no address for {}", s.host);
        let mut found = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, s.timeout) {
                Ok(t) => {
                    found = Some(t);
                    break;
                }
                Err(e) => last = format!("cannot connect to {}:{}: {e}", s.host, s.port),
            }
        }
        let mut tcp = found.ok_or(last)?;
        let _ = tcp.set_read_timeout(Some(s.timeout));
        let _ = tcp.set_write_timeout(Some(s.timeout));
        let stream = match s.tls {
            None => Stream::Plain(tcp),
            Some(t) => {
                // SSLRequest: length 8, code 80877103. The server answers one byte: S (go ahead) or N (no TLS here).
                tcp.write_all(&[0, 0, 0, 8, 0x04, 0xD2, 0x16, 0x2F]).map_err(|e| format!("send failed: {e}"))?;
                let mut answer = [0u8; 1];
                tcp.read_exact(&mut answer).map_err(|e| format!("the server closed the connection: {e}"))?;
                if answer[0] != b'S' {
                    return Err("the server does not offer TLS: switch it on (ssl = on), or set sslmode to disable if this network is trusted".into());
                }
                tls::wrap(t, tcp, s.host)?
            }
        };
        let mut c = Client { stream };
        c.stream.write_all(&startup_message(s.user, s.database, s.read_only, s.timeout)).map_err(|e| e.to_string())?;
        let mut scram: Option<Scram> = None;
        loop {
            let (t, p) = c.read_message()?;
            match t {
                b'R' => {
                    let code = u32::from_be_bytes(p.get(0..4).ok_or("short auth message")?.try_into().map_err(|_| "short auth message")?);
                    match code {
                        0 => {}
                        10 => {
                            if !String::from_utf8_lossy(&p[4..]).split('\0').any(|m| m == "SCRAM-SHA-256") {
                                return Err("the server offers no SCRAM-SHA-256 login".into());
                            }
                            let nonce = crate::util::random_hex(18);
                            let (st, first) = Scram::start("", &nonce);
                            scram = Some(st);
                            let mut body = Vec::new();
                            put_cstr(&mut body, "SCRAM-SHA-256");
                            body.extend_from_slice(&(first.len() as u32).to_be_bytes());
                            body.extend_from_slice(first.as_bytes());
                            c.send(b'p', &body)?;
                        }
                        11 => {
                            let reply = scram.as_mut().ok_or("unexpected SASL message")?.respond(s.password, &String::from_utf8_lossy(&p[4..]))?;
                            c.send(b'p', reply.as_bytes())?;
                        }
                        12 => scram.as_ref().ok_or("unexpected SASL message")?.verify_server(&String::from_utf8_lossy(&p[4..]))?,
                        3 | 5 => return Err("the server wants a cleartext or MD5 password: refused. Use SCRAM-SHA-256 (password_encryption = scram-sha-256)".into()),
                        other => return Err(format!("unsupported login method {other}")),
                    }
                }
                b'E' => return Err(error_text(&p)),
                b'Z' => return Ok(c),
                _ => {}
            }
        }
    }

    fn send(&mut self, kind: u8, body: &[u8]) -> Result<(), String> {
        let mut m = vec![kind];
        m.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
        m.extend_from_slice(body);
        self.stream.write_all(&m).map_err(|e| format!("send failed: {e}"))
    }

    fn read_message(&mut self) -> Result<(u8, Vec<u8>), String> {
        let mut head = [0u8; 5];
        self.stream.read_exact(&mut head).map_err(|e| format!("the server closed the connection: {e}"))?;
        let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
        if !(4..=MAX_MESSAGE).contains(&len) {
            return Err("the server sent a message of a size that makes no sense".into());
        }
        let mut payload = vec![0u8; len - 4];
        self.stream.read_exact(&mut payload).map_err(|e| format!("the server closed the connection: {e}"))?;
        Ok((head[0], payload))
    }

    /// One statement (simple query protocol). At most `max_rows` rows are kept; the rest are counted and dropped.
    pub fn query(&mut self, sql: &str, max_rows: usize) -> Result<Vec<ResultSet>, String> {
        let mut body = Vec::new();
        put_cstr(&mut body, sql);
        self.send(b'Q', &body)?;
        let (mut sets, mut current): (Vec<ResultSet>, Option<ResultSet>) = (vec![], None);
        let mut error = None;
        loop {
            let (t, p) = self.read_message()?;
            match t {
                b'T' => {
                    let n = i16::from_be_bytes([p[0], p[1]]) as usize;
                    let mut cols = Vec::new();
                    let mut i = 2;
                    for _ in 0..n {
                        let end = p[i..].iter().position(|&b| b == 0).ok_or("bad row description")? + i;
                        cols.push(String::from_utf8_lossy(&p[i..end]).into_owned());
                        i = end + 1 + 18;
                    }
                    current = Some(ResultSet { columns: cols, ..ResultSet::default() });
                }
                b'D' => {
                    let set = current.get_or_insert_with(ResultSet::default);
                    let n = i16::from_be_bytes([p[0], p[1]]) as usize;
                    let (mut i, mut row) = (2, Vec::new());
                    for _ in 0..n {
                        let len = i32::from_be_bytes(p.get(i..i + 4).ok_or("bad data row")?.try_into().map_err(|_| "bad data row")?);
                        i += 4;
                        if len < 0 {
                            row.push(None);
                        } else {
                            let end = i + len as usize;
                            row.push(Some(String::from_utf8_lossy(p.get(i..end).ok_or("bad data row")?).into_owned()));
                            i = end;
                        }
                    }
                    if set.rows.len() < max_rows {
                        set.rows.push(row);
                    } else {
                        set.truncated = true;
                    }
                }
                b'C' => {
                    let mut set = current.take().unwrap_or_default();
                    set.tag = String::from_utf8_lossy(&p).trim_end_matches('\0').to_string();
                    sets.push(set);
                }
                b'E' => error = Some(error_text(&p)),
                b'Z' => return error.map_or(Ok(sets), Err),
                _ => {}
            }
        }
    }

    pub fn close(mut self) {
        let _ = self.send(b'X', &[]);
    }
}

#[cfg(test)]
mod tests;
