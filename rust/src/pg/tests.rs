use super::*;
use crate::util::hex;
use std::net::TcpListener;

#[test]
fn base64_round_trip_and_vectors() {
    for (raw, enc) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(b64_encode(raw.as_bytes()), enc);
        assert_eq!(b64_decode(enc).unwrap(), raw.as_bytes());
    }
    for bad in ["Zm9", "Zm9v!", "====", "Z"] {
        assert!(b64_decode(bad).is_none() || bad == "====", "{bad}");
    }
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(b64_decode(&b64_encode(&bytes)).unwrap(), bytes);
}

#[test]
fn pbkdf2_matches_published_vectors() {
    assert_eq!(hex(&pbkdf2_sha256(b"password", b"salt", 1)), "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
    assert_eq!(hex(&pbkdf2_sha256(b"password", b"salt", 2)), "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43");
    assert_eq!(hex(&pbkdf2_sha256(b"password", b"salt", 4096)), "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a");
}

#[test]
fn scram_matches_the_rfc_7677_example() {
    let (mut s, first) = Scram::start("user", "rOprNGfwEbeRWgbNEkqO");
    assert_eq!(first, "n,,n=user,r=rOprNGfwEbeRWgbNEkqO");
    let server_first = "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    let fin = s.respond("pencil", server_first).unwrap();
    assert_eq!(fin, "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ=");
    assert!(s.verify_server("v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=").is_ok());
    assert!(s.verify_server("v=7rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=").is_err());
    assert!(s.verify_server("e=invalid-proof").unwrap_err().contains("refused"));
}

#[test]
fn scram_refuses_a_bad_server() {
    let (mut s, _) = Scram::start("", "abcdefgh");
    assert!(s.respond("pw", "r=zzzzzzzzzzzz,s=c2FsdA==,i=4096").unwrap_err().contains("nonce"));
    assert!(s.respond("pw", "r=abcdefgh,s=c2FsdA==,i=4096").unwrap_err().contains("nonce"), "the nonce must be extended");
    assert!(s.respond("pw", "r=abcdefghXYZ,s=c2FsdA==,i=1").unwrap_err().contains("iterations"), "downgrade protection");
    assert!(s.respond("pw", "r=abcdefghXYZ,s=c2FsdA==").is_err());
    assert!(s.respond("pw", "garbage").is_err());
}

#[test]
fn the_startup_message_is_well_formed() {
    let m = startup_message("app", "shop", true, Duration::from_secs(30));
    assert_eq!(u32::from_be_bytes([m[0], m[1], m[2], m[3]]) as usize, m.len());
    assert_eq!(&m[4..8], &196_608u32.to_be_bytes());
    let text = String::from_utf8_lossy(&m[8..]).to_string();
    assert!(text.contains("user\0app\0") && text.contains("database\0shop\0") && text.contains("-c default_transaction_read_only=on -c statement_timeout=30000"), "{text:?}");
    assert!(!String::from_utf8_lossy(&startup_message("a", "b", false, Duration::from_secs(1))).contains("read_only"));
    assert_eq!(*m.last().unwrap(), 0);
}

// --- a server that speaks enough of the protocol to test the client -----------------------------------

fn read_startup(s: &mut impl Read) -> String {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).unwrap();
    let mut body = vec![0u8; u32::from_be_bytes(len) as usize - 4];
    s.read_exact(&mut body).unwrap();
    String::from_utf8_lossy(&body[4..]).to_string()
}

fn read_typed(s: &mut impl Read) -> Option<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    s.read_exact(&mut head).ok()?;
    let mut body = vec![0u8; u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize - 4];
    s.read_exact(&mut body).ok()?;
    Some((head[0], body))
}

fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut m = vec![kind];
    m.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
    m.extend_from_slice(body);
    m
}

fn auth(code: u32, extra: &[u8]) -> Vec<u8> {
    let mut b = code.to_be_bytes().to_vec();
    b.extend_from_slice(extra);
    frame(b'R', &b)
}

enum Mode {
    Good,
    Cleartext,
    FewIterations,
}

/// Serves one connection: SCRAM login for `password`, then answers a few queries.
fn serve_once(listener: TcpListener, password: &'static str, mode: Mode) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        protocol(s, password, mode)
    })
}

/// The server side of the login and a few queries, over any stream (plain, or TLS after the SSLRequest).
fn protocol(mut s: impl Read + Write, password: &'static str, mode: Mode) -> String {
    {
        let startup = read_startup(&mut s);
        if matches!(mode, Mode::Cleartext) {
            s.write_all(&auth(3, &[])).unwrap();
            return startup;
        }
        s.write_all(&auth(10, b"SCRAM-SHA-256\0\0")).unwrap();
        let (_, first) = read_typed(&mut s).unwrap();
        let mech_end = first.iter().position(|&b| b == 0).unwrap();
        let initial = String::from_utf8_lossy(&first[mech_end + 5..]).to_string();
        let bare = initial.strip_prefix("n,,").unwrap().to_string();
        let client_nonce = bare.split(',').find_map(|p| p.strip_prefix("r=")).unwrap().to_string();
        let (salt, iterations) = (b"serversalt-123456".to_vec(), if matches!(mode, Mode::FewIterations) { 1 } else { 4096 });
        let server_first = format!("r={client_nonce}SERVERPART,s={},i={iterations}", b64_encode(&salt));
        s.write_all(&auth(11, server_first.as_bytes())).unwrap();
        if matches!(mode, Mode::FewIterations) {
            return startup; // the client must hang up
        }
        let (_, fin) = read_typed(&mut s).unwrap();
        let fin = String::from_utf8_lossy(&fin).to_string();
        let (without_proof, proof) = fin.rsplit_once(",p=").unwrap();
        let salted = pbkdf2_sha256(password.as_bytes(), &salt, iterations);
        let stored = Sha256::digest(hmac(&salted, b"Client Key"));
        let auth_message = format!("{bare},{server_first},{without_proof}");
        let sig = hmac(&stored, auth_message.as_bytes());
        let client_key: Vec<u8> = b64_decode(proof).unwrap().iter().zip(sig).map(|(a, b)| a ^ b).collect();
        if Sha256::digest(&client_key)[..] != stored[..] {
            let mut e = vec![b'S'];
            e.extend_from_slice(b"FATAL\0C28P01\0Mpassword authentication failed\0\0");
            s.write_all(&frame(b'E', &e[1..].to_vec().iter().fold(vec![b'S'], |mut a, b| {
                a.push(*b);
                a
            }))).unwrap();
            return startup;
        }
        let server_sig = hmac(&hmac(&salted, b"Server Key"), auth_message.as_bytes());
        s.write_all(&auth(12, format!("v={}", b64_encode(&server_sig)).as_bytes())).unwrap();
        s.write_all(&auth(0, &[])).unwrap();
        s.write_all(&frame(b'S', b"server_version\x0016.0\0")).unwrap();
        s.write_all(&frame(b'Z', b"I")).unwrap();
        while let Some((t, body)) = read_typed(&mut s) {
            if t == b'X' {
                break;
            }
            let sql = String::from_utf8_lossy(&body).trim_end_matches('\0').to_string();
            let mut out = Vec::new();
            match sql.as_str() {
                "SELECT 1" => {
                    let mut rd = 2i16.to_be_bytes().to_vec();
                    for name in ["n", "note"] {
                        rd.extend_from_slice(name.as_bytes());
                        rd.push(0);
                        rd.extend_from_slice(&[0u8; 18]);
                    }
                    out.extend(frame(b'T', &rd));
                    let mut row = 2i16.to_be_bytes().to_vec();
                    row.extend_from_slice(&1i32.to_be_bytes());
                    row.push(b'1');
                    row.extend_from_slice(&(-1i32).to_be_bytes());
                    out.extend(frame(b'D', &row));
                    out.extend(frame(b'C', b"SELECT 1\0"));
                }
                "MANY" => {
                    let mut rd = 1i16.to_be_bytes().to_vec();
                    rd.extend_from_slice(b"i\0");
                    rd.extend_from_slice(&[0u8; 18]);
                    out.extend(frame(b'T', &rd));
                    for i in 0..10 {
                        let mut row = 1i16.to_be_bytes().to_vec();
                        row.extend_from_slice(&1i32.to_be_bytes());
                        row.push(b'0' + i);
                        out.extend(frame(b'D', &row));
                    }
                    out.extend(frame(b'C', b"SELECT 10\0"));
                }
                _ => out.extend(frame(b'E', b"SERROR\0C42601\0Msyntax error\0\0")),
            }
            out.extend(frame(b'Z', b"I"));
            s.write_all(&out).unwrap();
        }
        startup
    }
}

fn settings(port: u16, password: &str) -> Settings<'_> {
    Settings { tls: None, host: "127.0.0.1", port, database: "shop", user: "app", password, read_only: true, timeout: Duration::from_secs(5) }
}

#[test]
fn logs_in_with_scram_and_reads_rows() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = serve_once(listener, "s3cret-pass", Mode::Good);
    let mut c = Client::connect(&settings(port, "s3cret-pass")).unwrap();
    let sets = c.query("SELECT 1", 100).unwrap();
    assert_eq!(sets, [ResultSet { columns: vec!["n".into(), "note".into()], rows: vec![vec![Some("1".into()), None]], tag: "SELECT 1".into(), truncated: false }]);
    let many = c.query("MANY", 3).unwrap();
    assert_eq!((many[0].rows.len(), many[0].truncated), (3, true), "rows past the limit are dropped and flagged");
    assert_eq!(c.query("nonsense", 10).unwrap_err(), "syntax error (SQLSTATE 42601)");
    assert_eq!(c.query("SELECT 1", 10).unwrap().len(), 1, "the connection is still usable after an error");
    c.close();
    assert!(server.join().unwrap().contains("default_transaction_read_only=on"));
}

#[test]
fn a_wrong_password_is_reported() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = serve_once(listener, "right", Mode::Good);
    let err = Client::connect(&settings(port, "wrong")).err().unwrap();
    assert!(err.contains("password authentication failed"), "{err}");
    server.join().unwrap();
}

#[test]
fn cleartext_logins_and_weak_servers_are_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = serve_once(listener, "x", Mode::Cleartext);
    assert!(Client::connect(&settings(port, "x")).err().unwrap().contains("cleartext"));
    server.join().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = serve_once(listener, "x", Mode::FewIterations);
    assert!(Client::connect(&settings(port, "x")).err().unwrap().contains("iterations"));
    server.join().unwrap();
}

#[test]
fn a_dead_port_is_an_error() {
    assert!(Client::connect(&settings(1, "x")).err().unwrap().contains("cannot connect"));
}

/// Against a real server: set AISDLC_TEST_PG=host:port:database:user:password (rust/pg-test.sh does).
#[test]
fn a_real_postgres_if_one_is_given() {
    let Ok(spec) = std::env::var("AISDLC_TEST_PG") else { return };
    let p: Vec<&str> = spec.split(':').collect();
    let mut c = Client::connect(&Settings { tls: None, host: p[0], port: p[1].parse().unwrap(), database: p[2], user: p[3], password: p[4], read_only: true, timeout: Duration::from_secs(10) }).unwrap();
    let r = c.query("SELECT 41 + 1 AS answer, 'é' AS text, NULL AS nothing", 10).unwrap();
    assert_eq!(r[0].columns, ["answer", "text", "nothing"]);
    assert_eq!(r[0].rows[0], [Some("42".into()), Some("é".into()), None]);
    let r = c.query("SELECT generate_series(1, 50) AS n", 10).unwrap();
    assert_eq!((r[0].rows.len(), r[0].truncated), (10, true));
    assert!(c.query("CREATE TABLE should_not_exist (a int)", 10).unwrap_err().contains("read-only"), "the server itself refuses writes");
    assert!(c.query("SELEC 1", 10).unwrap_err().contains("syntax error"));
    assert_eq!(c.query("SELECT 1", 10).unwrap()[0].rows.len(), 1);
    let bad = Client::connect(&Settings { tls: None, host: p[0], port: p[1].parse().unwrap(), database: p[2], user: p[3], password: "definitely-wrong", read_only: true, timeout: Duration::from_secs(10) });
    assert!(bad.err().unwrap().contains("password authentication failed"));
}

#[cfg(feature = "tls")]
mod secure {
    use super::*;
    use crate::tls::{connector, testpki};

    /// A server that wants the SSLRequest first, answers S, and runs the usual protocol inside TLS.
    fn tls_server(pki: &testpki::Pki, offer: bool) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let config = testpki::server_config(pki);
        let handle = std::thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            let mut ssl = [0u8; 8];
            tcp.read_exact(&mut ssl).unwrap();
            assert_eq!(ssl, [0, 0, 0, 8, 0x04, 0xD2, 0x16, 0x2F], "the SSLRequest message");
            if !offer {
                tcp.write_all(b"N").unwrap();
                return "no TLS offered".into();
            }
            tcp.write_all(b"S").unwrap();
            let conn = rustls::ServerConnection::new(config).unwrap();
            protocol(rustls::StreamOwned::new(conn, tcp), "s3cret-pass", Mode::Good)
        });
        (port, handle)
    }

    fn tls_settings<'a>(port: u16, tls: &'a Tls, host: &'a str) -> Settings<'a> {
        Settings { tls: Some(tls), host, port, database: "shop", user: "app", password: "s3cret-pass", read_only: true, timeout: Duration::from_secs(5) }
    }

    #[test]
    fn a_login_and_a_query_run_inside_tls() {
        let pki = testpki::make(&["localhost"]);
        let tls = connector(Some(&testpki::ca_file(&pki, "pg"))).unwrap();
        let (port, server) = tls_server(&pki, true);
        let mut c = Client::connect(&tls_settings(port, &tls, "localhost")).unwrap();
        assert_eq!(c.query("SELECT 1", 10).unwrap()[0].rows[0][0].as_deref(), Some("1"));
        c.close();
        assert!(server.join().unwrap().contains("default_transaction_read_only=on"));
    }

    #[test]
    fn a_server_without_tls_is_refused_when_tls_is_required() {
        let pki = testpki::make(&["localhost"]);
        let tls = connector(Some(&testpki::ca_file(&pki, "pg2"))).unwrap();
        let (port, server) = tls_server(&pki, false);
        let e = Client::connect(&tls_settings(port, &tls, "localhost")).err().unwrap();
        assert!(e.contains("does not offer TLS"), "{e}");
        server.join().unwrap();
    }

    #[test]
    fn a_certificate_for_another_host_name_is_refused_and_no_password_proof_is_sent() {
        let pki = testpki::make(&["db.internal"]);
        let tls = connector(Some(&testpki::ca_file(&pki, "pg3"))).unwrap();
        let (port, server) = tls_server(&pki, true);
        let e = Client::connect(&tls_settings(port, &tls, "localhost")).err().unwrap();
        assert!(e.contains("TLS to localhost failed"), "{e}");
        let _ = server.join();
    }
}

/// Against a real server with TLS: AISDLC_TEST_PG_CA names the PEM file of the CA that signed its certificate.
#[cfg(feature = "tls")]
#[test]
fn a_real_postgres_over_tls_if_one_is_given() {
    let (Ok(spec), Ok(ca)) = (std::env::var("AISDLC_TEST_PG"), std::env::var("AISDLC_TEST_PG_CA")) else { return };
    let p: Vec<&str> = spec.split(':').collect();
    let port: u16 = p[1].parse().unwrap();
    let tls = crate::tls::connector(Some(std::path::Path::new(&ca))).unwrap();
    let mut c = Client::connect(&Settings { tls: Some(&tls), host: p[0], port, database: p[2], user: p[3], password: p[4], read_only: true, timeout: Duration::from_secs(10) }).unwrap();
    let r = c.query("SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()", 5).unwrap();
    assert_eq!(r[0].rows[0][0].as_deref(), Some("t"), "the server confirms this session is encrypted");
    assert!(c.query("CREATE TABLE nope (a int)", 5).unwrap_err().contains("read-only"));
    c.close();
    // without the CA the system roots do not know the certificate
    let strict = crate::tls::connector(None).unwrap();
    let e = Client::connect(&Settings { tls: Some(&strict), host: p[0], port, database: p[2], user: p[3], password: p[4], read_only: true, timeout: Duration::from_secs(10) }).err().unwrap();
    assert!(e.contains("TLS to"), "{e}");
    // and a plain connection to a server that insists on its login still works with the password check
    assert!(Client::connect(&Settings { tls: Some(&tls), host: p[0], port, database: p[2], user: p[3], password: "definitely-wrong", read_only: true, timeout: Duration::from_secs(10) }).err().unwrap().contains("password authentication failed"));
}
