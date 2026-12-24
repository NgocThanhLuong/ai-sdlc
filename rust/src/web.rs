//! A small HTTP/1.1 server for the console (RS1: no framework). One request per connection, small
//! limits everywhere, and nothing that needs a body longer than the declared `Content-Length`.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MAX_HEAD: usize = 16_384;
const MAX_HEADERS: usize = 100;
pub const MAX_BODY: usize = 1_000_000;

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    /// Header names are lower-case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
    }

    pub fn form(&self) -> Vec<(String, String)> {
        parse_pairs(&String::from_utf8_lossy(&self.body))
    }

    pub fn param<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
        pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Response {
        Response { status, headers: vec![("Content-Type".into(), content_type.into())], body: body.into() }
    }

    pub fn html(status: u16, body: String) -> Response {
        Response::new(status, "text/html; charset=utf-8", body)
    }

    pub fn redirect(to: &str) -> Response {
        let mut r = Response::new(303, "text/plain; charset=utf-8", "");
        r.headers.push(("Location".into(), to.into()));
        r
    }

    pub fn header(mut self, name: &str, value: &str) -> Response {
        self.headers.push((name.into(), value.into()));
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        303 => "See Other",
        400 => "Bad Request",
        202 => "Accepted",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Error",
    }
}

pub fn write_response(r: &Response, out: &mut impl Write) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {} {}\r\n", r.status, reason(r.status))?;
    for (k, v) in &r.headers {
        // a header value with a line break would split the response
        if !k.contains(['\r', '\n']) && !v.contains(['\r', '\n']) {
            write!(out, "{k}: {v}\r\n")?;
        }
    }
    write!(out, "Content-Length: {}\r\nConnection: close\r\n\r\n", r.body.len())?;
    out.write_all(&r.body)?;
    out.flush()
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit) => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_pairs(s: &str) -> Vec<(String, String)> {
    s.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').map_or((url_decode(p), String::new()), |(k, v)| (url_decode(k), url_decode(v)))).collect()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Read one request. The error carries the status to answer with.
pub fn parse(input: &mut impl BufRead) -> Result<Request, u16> {
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = input.by_ref().take(MAX_HEAD as u64 + 1).read_until(b'\n', &mut line).map_err(|e| if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock { 408u16 } else { 400u16 })?;
        if n == 0 {
            return Err(400);
        }
        head.extend_from_slice(&line);
        if head.len() > MAX_HEAD {
            return Err(431);
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let text = String::from_utf8(head).map_err(|_| 400u16)?;
    let mut lines = text.split('\n').map(|l| l.trim_end_matches('\r'));
    let first = lines.next().ok_or(400u16)?;
    let mut parts = first.split(' ');
    let (method, target, version) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if parts.next().is_some() || !version.starts_with("HTTP/1.") || method.is_empty() || !target.starts_with('/') {
        return Err(400);
    }
    let mut req = Request { method: method.to_string(), ..Request::default() };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    req.path = url_decode(path);
    req.query = parse_pairs(query);
    for l in lines {
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').ok_or(400u16)?;
        if req.headers.len() >= MAX_HEADERS {
            return Err(431);
        }
        req.headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    if req.header("transfer-encoding").is_some() {
        return Err(501);
    }
    let len = match req.header("content-length") {
        None => 0,
        Some(v) => v.parse::<usize>().map_err(|_| 400u16)?,
    };
    if len > MAX_BODY {
        return Err(413);
    }
    if len == 0 && req.method == "POST" && req.header("content-length").is_none() {
        return Err(400);
    }
    req.body = vec![0; len];
    input.read_exact(&mut req.body).map_err(|_| 400u16)?;
    Ok(req)
}

pub type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

fn timeouts(stream: &TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
}

fn serve_one<S: std::io::Read + Write>(stream: &mut S, handler: &Handler) {
    let parsed = parse(&mut BufReader::new(&mut *stream));
    let response = match parsed {
        Ok(req) => handler(&req),
        Err(code) => Response::new(code, "text/plain; charset=utf-8", reason(code)),
    };
    let _ = write_response(&response, stream);
}

/// Serve until `stop` is set. The listener must be bound to a loopback address by the caller.
pub fn serve(listener: TcpListener, handler: Handler, stop: Arc<AtomicBool>) {
    accept(listener, stop, move |mut stream| serve_one(&mut stream, &handler))
}

/// The same over TLS, for the one server that other machines reach: `config` demands a client certificate.
#[cfg(feature = "tls")]
pub fn serve_tls(listener: TcpListener, config: Arc<rustls::ServerConfig>, handler: Handler, stop: Arc<AtomicBool>) {
    accept(listener, stop, move |stream| {
        let Ok(conn) = rustls::ServerConnection::new(config.clone()) else { return };
        let mut tls = rustls::StreamOwned::new(conn, stream);
        serve_one(&mut tls, &handler);
        tls.conn.send_close_notify();
        let _ = tls.flush();
    })
}

fn accept(listener: TcpListener, stop: Arc<AtomicBool>, serve: impl Fn(TcpStream) + Send + Sync + 'static) {
    let serve = Arc::new(serve);
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                timeouts(&stream);
                let serve = serve.clone();
                std::thread::spawn(move || serve(stream));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(s: &str) -> Result<Request, u16> {
        parse(&mut s.as_bytes())
    }

    #[test]
    fn parses_a_post() {
        let r = parse_str("POST /a%20b?x=1&y=%C3%A9 HTTP/1.1\r\nHost: 127.0.0.1:1\r\nCookie: a=1; s=tok\r\nContent-Length: 9\r\n\r\nk=v&n=a+b").unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/a b"));
        assert_eq!(Request::param(&r.query, "y"), Some("é"));
        assert_eq!(r.cookie("s"), Some("tok"));
        assert_eq!(r.header("host"), Some("127.0.0.1:1"));
        assert_eq!(Request::param(&r.form(), "n"), Some("a b"));
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        assert_eq!(parse_str("GET /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").err(), Some(501));
        assert_eq!(parse_str("GET x HTTP/1.1\r\n\r\n").err(), Some(400));
        assert_eq!(parse_str("GET /x HTTP/2\r\n\r\n").err(), Some(400));
        assert_eq!(parse_str("POST /x HTTP/1.1\r\n\r\n").err(), Some(400), "a POST must declare its length");
        assert_eq!(parse_str("POST /x HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").err(), Some(413));
        assert_eq!(parse_str("POST /x HTTP/1.1\r\nContent-Length: 5\r\n\r\nabc").err(), Some(400), "short body");
        assert_eq!(parse_str("GET /x HTTP/1.1\r\nBad header\r\n\r\n").err(), Some(400));
        let big = format!("GET /x HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(20_000));
        assert_eq!(parse_str(&big).err(), Some(431));
        let many = format!("GET /x HTTP/1.1\r\n{}\r\n", "A: b\r\n".repeat(150));
        assert_eq!(parse_str(&many).err(), Some(431));
    }

    #[test]
    fn response_headers_cannot_split_the_response() {
        let r = Response::new(200, "text/plain", "ok").header("X-A", "v\r\nSet-Cookie: evil=1");
        let mut out = Vec::new();
        write_response(&r, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("evil=1"));
        assert!(text.contains("Content-Length: 2"));
    }

    #[test]
    fn url_codec_round_trip() {
        assert_eq!(url_decode("a%2Fb%zz+%4"), "a/b%zz %4");
        assert_eq!(url_decode(&url_encode("kiến trúc/x y.md")), "kiến trúc/x y.md");
    }
}
