//! A small HTTP/1.1 client (RS1: no library). `http://` and `https://` (TLS through `tls.rs`, which checks the
//! certificate chain and the host name). One request per connection, no redirects here (`get_following` adds them).
use crate::tls::{self, Stream, Tls};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const MAX_RESPONSE: usize = 20_000_000;

#[derive(Debug, PartialEq)]
pub struct Url {
    pub host: String,
    pub port: u16,
    pub target: String,
    pub https: bool,
}

#[derive(Debug)]
pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub fn parse_url(s: &str) -> Result<Url, String> {
    if s.chars().any(|c| c.is_control() || c == ' ') {
        return Err("the URL has a space or a control character".into());
    }
    let (https, rest) = match (s.strip_prefix("https://"), s.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        (_, Some(r)) => (false, r),
        _ => return Err("the URL must start with http:// or https://".into()),
    };
    let (authority, target) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], if rest[i..].starts_with('/') { rest[i..].to_string() } else { format!("/{}", &rest[i..]) }),
        None => (rest, "/".to_string()),
    };
    if authority.contains('@') {
        return Err("credentials in a URL are not accepted: use a header with secret:<name>".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => (h, p.parse::<u16>().map_err(|_| "bad port".to_string())?),
        _ => (authority, if https { 443 } else { 80 }),
    };
    if host.is_empty() {
        return Err("the URL has no host".into());
    }
    Ok(Url { host: host.trim_matches(['[', ']']).to_string(), port, target, https })
}

fn bad_header(s: &str) -> bool {
    s.contains(['\r', '\n', '\0'])
}

pub fn send(method: &str, url: &str, headers: &[(String, String)], body: &[u8], timeout: Duration) -> Result<Resp, String> {
    send_with(None, method, url, headers, body, timeout)
}

/// `tls` is the connector for an `https://` URL; without one the default connector (system roots,
/// `AISDLC_CA_FILE`) is made when it is needed.
pub fn send_with(tls: Option<&Tls>, method: &str, url: &str, headers: &[(String, String)], body: &[u8], timeout: Duration) -> Result<Resp, String> {
    exchange(tls, method, url, headers, body, timeout, MAX_RESPONSE)
}

pub(crate) fn exchange(tls: Option<&Tls>, method: &str, url: &str, headers: &[(String, String)], body: &[u8], timeout: Duration, max: usize) -> Result<Resp, String> {
    let u = parse_url(url)?;
    if method.is_empty() || !method.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("the method must be upper-case letters".into());
    }
    for (k, v) in headers {
        if bad_header(k) || bad_header(v) || k.is_empty() || k.contains(':') {
            return Err(format!("header '{k}' is not valid"));
        }
    }
    let addrs: Vec<_> = (u.host.as_str(), u.port).to_socket_addrs().map_err(|e| format!("cannot resolve {}: {e}", u.host))?.collect();
    let mut last = format!("no address for {}", u.host);
    let mut tcp = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(t) => {
                tcp = Some(t);
                break;
            }
            Err(e) => last = format!("cannot connect to {}:{}: {e}", u.host, u.port),
        }
    }
    let tcp = tcp.ok_or(last)?;
    let _ = tcp.set_read_timeout(Some(timeout));
    let _ = tcp.set_write_timeout(Some(timeout));
    let mut s = if u.https {
        let made;
        let connector = match tls {
            Some(t) => t,
            None => {
                made = tls::default_connector()?;
                &made
            }
        };
        tls::wrap(connector, tcp, &u.host)?
    } else {
        Stream::Plain(tcp)
    };
    let default_port = if u.https { 443 } else { 80 };
    let authority = if u.port == default_port { u.host.clone() } else { format!("{}:{}", u.host, u.port) };
    let mut head = format!("{method} {} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n", u.target);
    let has = |n: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(n));
    if !has("user-agent") {
        head.push_str("User-Agent: aisdlc\r\n");
    }
    if !has("accept") {
        head.push_str("Accept: */*\r\n");
    }
    for (k, v) in headers {
        if !k.eq_ignore_ascii_case("host") && !k.eq_ignore_ascii_case("content-length") && !k.eq_ignore_ascii_case("connection") {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    if !body.is_empty() || ["POST", "PUT", "PATCH"].contains(&method) {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).map_err(|e| format!("send failed: {e}"))?;
    let mut raw = Vec::new();
    let mut limited = (&mut s).take(max as u64 + 1);
    limited.read_to_end(&mut raw).map_err(|e| format!("receive failed: {e}"))?;
    if raw.len() > max {
        return Err(format!("the response is larger than {} MB", max / 1_000_000));
    }
    parse_response(&raw)
}

/// GET with up to `max` redirects (301, 302, 303, 307, 308), to http or https. A redirect that leaves https for plain
/// http is refused.
pub fn get_following(tls: Option<&Tls>, url: &str, headers: &[(String, String)], max: usize, timeout: Duration) -> Result<(Resp, String), String> {
    get_capped(tls, url, headers, max, timeout, MAX_RESPONSE)
}

/// `get_following` for a response that may be larger than a page, such as a runtime archive.
pub fn get_capped(tls: Option<&Tls>, url: &str, headers: &[(String, String)], max: usize, timeout: Duration, max_bytes: usize) -> Result<(Resp, String), String> {
    let mut current = url.to_string();
    for _ in 0..=max {
        let r = exchange(tls, "GET", &current, headers, b"", timeout, max_bytes)?;
        if ![301, 302, 303, 307, 308].contains(&r.status) {
            return Ok((r, current));
        }
        let Some(loc) = r.header("location") else { return Ok((r, current)) };
        let next = resolve(&current, loc)?;
        if current.starts_with("https://") && next.starts_with("http://") {
            return Err(format!("{current} redirects to {next}: a move from https to plain http is refused"));
        }
        current = next;
    }
    Err(format!("more than {max} redirects from {url}"))
}

/// The absolute URL a `Location` header means, relative to the URL that sent it.
pub fn resolve(base: &str, location: &str) -> Result<String, String> {
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(location.to_string());
    }
    if location.split(['/', '?', '#']).next().is_some_and(|first| first.contains(':')) {
        return Err(format!("'{location}' uses a scheme other than http and https"));
    }
    let b = parse_url(base)?;
    let origin = format!("{}://{}{}", if b.https { "https" } else { "http" }, b.host, if b.port == if b.https { 443 } else { 80 } { String::new() } else { format!(":{}", b.port) });
    if location.starts_with("//") {
        return Ok(format!("{}:{location}", if b.https { "https" } else { "http" }));
    }
    if location.starts_with('/') {
        return Ok(format!("{origin}{location}"));
    }
    let dir = b.target.split(['?', '#']).next().unwrap_or("/");
    let dir = &dir[..dir.rfind('/').map_or(0, |i| i + 1)];
    Ok(format!("{origin}{dir}{location}"))
}

pub fn parse_response(raw: &[u8]) -> Result<Resp, String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("the server closed the connection before the headers ended")?;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line.split(' ').nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| format!("bad status line '{status_line}'"))?;
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect();
    let rest = &raw[split + 4..];
    let find = |n: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.as_str());
    let body = if find("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        dechunk(rest)?
    } else if let Some(len) = find("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if rest.len() < len {
            return Err("the response body is shorter than Content-Length".into());
        }
        rest[..len].to_vec()
    } else {
        rest.to_vec()
    };
    Ok(Resp { status, headers, body })
}

fn dechunk(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let eol = data.windows(2).position(|w| w == b"\r\n").ok_or("bad chunked body")?;
        let size_text = String::from_utf8_lossy(&data[..eol]).into_owned();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "bad chunk size")?;
        data = &data[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if data.len() < size + 2 {
            return Err("the chunked body ends early".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(parse_url("http://localhost:8080/a/b?x=1").unwrap(), Url { host: "localhost".into(), port: 8080, target: "/a/b?x=1".into(), https: false });
        assert_eq!(parse_url("https://example.test/x").unwrap(), Url { host: "example.test".into(), port: 443, target: "/x".into(), https: true });
        assert_eq!(parse_url("https://example.test:8443").unwrap().port, 8443);
        assert_eq!(parse_url("http://example.test").unwrap().target, "/");
        assert_eq!(parse_url("http://example.test?x=1").unwrap().target, "/?x=1");
        assert_eq!(parse_url("http://[::1]:9/").unwrap().host, "::1");
        assert!(parse_url("ftp://x").is_err());
        assert!(parse_url("http://user:pw@host/").unwrap_err().contains("credentials"));
        assert!(parse_url("http://a b/").is_err());
        assert!(parse_url("http://host:99999/").is_err());
        assert!(parse_url("http:///x").is_err());
    }

    #[test]
    fn responses() {
        let r = parse_response(b"HTTP/1.1 201 Created\r\nContent-Length: 5\r\nX-A: b\r\n\r\nhelloEXTRA").unwrap();
        assert_eq!((r.status, r.text().as_str(), r.header("x-a")), (201, "hello", Some("b")));
        let r = parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5;ext=1\r\npedia\r\n0\r\n\r\n").unwrap();
        assert_eq!(r.text(), "Wikipedia");
        assert_eq!(parse_response(b"HTTP/1.0 200 OK\r\n\r\nuntil close").unwrap().text(), "until close");
        for bad in [&b"garbage"[..], b"HTTP/1.1 abc\r\n\r\n", b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"] {
            assert!(parse_response(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn request_validation() {
        let t = Duration::from_secs(1);
        assert!(send("get", "http://127.0.0.1:1/", &[], b"", t).is_err());
        assert!(send("GET", "http://127.0.0.1:1/", &[("X\r\nEvil".into(), "v".into())], b"", t).unwrap_err().contains("not valid"));
        assert!(send("GET", "http://127.0.0.1:1/", &[("X".into(), "v\r\nSet-Cookie: a=b".into())], b"", t).unwrap_err().contains("not valid"));
        assert!(send("GET", "http://127.0.0.1:1/", &[], b"", t).unwrap_err().contains("cannot connect"));
    }

    #[test]
    fn talks_to_the_console_server() {
        use crate::web::{serve, Request, Response};
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let t = std::thread::spawn(move || serve(listener, Arc::new(|r: &Request| Response::new(200, "text/plain", format!("{} {} {}", r.method, r.path, String::from_utf8_lossy(&r.body)))), s2));
        let r = send("POST", &format!("http://127.0.0.1:{port}/echo?q=1"), &[("X-T".into(), "1".into())], b"payload", Duration::from_secs(5)).unwrap();
        assert_eq!((r.status, r.text().as_str()), (200, "POST /echo payload"));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        t.join().unwrap();
    }

    #[test]
    fn locations_are_resolved_against_the_url_that_sent_them() {
        assert_eq!(resolve("https://a.test/x/y?q=1", "https://b.test/z").unwrap(), "https://b.test/z");
        assert_eq!(resolve("https://a.test/x/y?q=1", "/abs").unwrap(), "https://a.test/abs");
        assert_eq!(resolve("https://a.test/x/y?q=1", "rel").unwrap(), "https://a.test/x/rel");
        assert_eq!(resolve("http://a.test:8080/x", "//c.test/p").unwrap(), "http://c.test/p");
        assert_eq!(resolve("http://a.test:8080/x/", "d").unwrap(), "http://a.test:8080/x/d");
        for bad in ["javascript:alert(1)", "data:text/html,x", "mailto:a@b.test", "ftp://x/y"] {
            assert!(resolve("https://a.test/", bad).is_err(), "{bad}");
        }
    }

    #[cfg(feature = "tls")]
    mod secure {
        use super::*;
        use crate::tls::{connector, testpki};

        fn answer(s: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>, response: &str) {
            let mut seen = Vec::new();
            let mut buf = [0u8; 512];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            let _ = s.write_all(response.as_bytes());
            let _ = s.flush();
        }

        #[test]
        fn an_https_request_is_checked_and_answered() {
            let pki = testpki::make(&["localhost"]);
            let ca = testpki::ca_file(&pki, "http");
            let (port, server) = testpki::serve_once(&pki, |s| answer(s, "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nsecure"));
            let tls = connector(Some(&ca)).unwrap();
            let r = send_with(Some(&tls), "GET", &format!("https://localhost:{port}/x"), &[], b"", Duration::from_secs(5)).unwrap();
            assert_eq!((r.status, r.text().as_str()), (200, "secure"));
            server.join().unwrap();
        }

        #[test]
        fn a_server_that_ends_without_close_notify_still_gives_its_body() {
            let pki = testpki::make(&["localhost"]);
            let ca = testpki::ca_file(&pki, "noclose");
            let (port, server) = testpki::serve_once(&pki, |s| {
                answer(s, "HTTP/1.1 200 OK\r\n\r\nuntil the connection ends");
                // dropped without close_notify
            });
            let r = send_with(Some(&connector(Some(&ca)).unwrap()), "GET", &format!("https://localhost:{port}/"), &[], b"", Duration::from_secs(5)).unwrap();
            assert_eq!(r.text(), "until the connection ends");
            server.join().unwrap();
        }

        #[test]
        fn a_certificate_for_another_name_stops_the_request_before_anything_is_sent() {
            let pki = testpki::make(&["other.example"]);
            let ca = testpki::ca_file(&pki, "wrongname");
            let (port, server) = testpki::serve_once(&pki, |_| {});
            let e = send_with(Some(&connector(Some(&ca)).unwrap()), "GET", &format!("https://localhost:{port}/"), &[("Authorization".into(), "Bearer secret".into())], b"", Duration::from_secs(5)).unwrap_err();
            assert!(e.contains("TLS to localhost failed"), "{e}");
            let _ = server.join();
        }

        #[test]
        fn redirects_are_followed_but_never_from_https_down_to_http() {
            let pki = testpki::make(&["localhost"]);
            let ca = testpki::ca_file(&pki, "redir");
            let (port, server) = testpki::serve_once(&pki, |s| answer(s, "HTTP/1.1 302 Found\r\nLocation: http://localhost:1/plain\r\nContent-Length: 0\r\n\r\n"));
            let tls = connector(Some(&ca)).unwrap();
            let e = get_following(Some(&tls), &format!("https://localhost:{port}/a"), &[], 5, Duration::from_secs(5)).unwrap_err();
            assert!(e.contains("https to plain http is refused"), "{e}");
            server.join().unwrap();
        }
    }

    #[test]
    fn redirects_are_followed_and_limited() {
        use crate::web::{serve, Request, Response};
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let t = std::thread::spawn(move || {
            serve(
                listener,
                Arc::new(|r: &Request| match r.path.as_str() {
                    "/a" => Response { status: 302, headers: vec![("Location".into(), "/b".into())], body: vec![] },
                    "/b" => Response::new(200, "text/plain", "arrived"),
                    _ => Response { status: 302, headers: vec![("Location".into(), "/loop".into())], body: vec![] },
                }),
                s2,
            )
        });
        let base = format!("http://127.0.0.1:{port}");
        let (r, last) = get_following(None, &format!("{base}/a"), &[], 3, Duration::from_secs(5)).unwrap();
        assert_eq!((r.text().as_str(), last.as_str()), ("arrived", format!("{base}/b").as_str()));
        assert!(get_following(None, &format!("{base}/loop"), &[], 3, Duration::from_secs(5)).unwrap_err().contains("more than 3 redirects"));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        t.join().unwrap();
    }
}
