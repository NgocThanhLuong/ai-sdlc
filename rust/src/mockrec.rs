//! `aisdlc mock record`: a proxy that forwards every request to a real system and turns what it saw into a mock
//! file (`.ai-sdlc/mock/<name>.json`), so a later test can run without that system. It matches on method, path
//! and query only: request headers and bodies are never stored. In the answers, `Set-Cookie`, `Authorization`
//! style headers and `Date`/`Server` are dropped, and anything `detect` takes for a secret (tokens, keys,
//! passwords in JSON or URLs) is replaced by `***`. A person still reads the file before committing it.
use crate::detect;
use crate::json::Json;
use crate::mock;
use crate::web::{Request, Response};
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_BODY: usize = 200_000;
const MAX_EXCHANGES: usize = 2000;
/// Answer headers that are never stored: they carry a session, or they only describe this one exchange.
const DROP: &[&str] = &["set-cookie", "set-cookie2", "authorization", "proxy-authorization", "www-authenticate", "proxy-authenticate", "cookie", "date", "server", "transfer-encoding", "connection", "content-length", "content-encoding", "keep-alive", "age", "etag", "last-modified", "x-request-id", "x-amzn-requestid", "traceparent"];

#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

pub fn clean_body(bytes: &[u8]) -> String {
    let mut body: String = String::from_utf8_lossy(bytes).chars().take(MAX_BODY).collect();
    for f in detect::scan(&body).into_iter().rev() {
        body.replace_range(f.start..f.end.min(body.len()), "***");
    }
    body
}

pub fn clean_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers.iter().filter(|(k, _)| !DROP.contains(&k.to_ascii_lowercase().as_str())).map(|(k, v)| (k.clone(), clean_body(v.as_bytes()))).collect()
}

fn same_key(a: &Exchange, b: &Exchange) -> bool {
    a.method == b.method && a.path == b.path && a.query == b.query
}

/// One mock per (method, path, query). The same request answered differently over time becomes the steps of
/// one scenario, in the order seen; answered the same every time it is one plain answer.
pub fn to_config(exchanges: &[Exchange]) -> Json {
    let mut keys: Vec<&Exchange> = Vec::new();
    for e in exchanges {
        if !keys.iter().any(|k| same_key(k, e)) {
            keys.push(e);
        }
    }
    let mocks = keys
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut answers: Vec<&Exchange> = Vec::new();
            for e in exchanges.iter().filter(|e| same_key(e, k)) {
                if !answers.last().is_some_and(|l| l.status == e.status && l.body == e.body && l.headers == e.headers) {
                    answers.push(e);
                }
            }
            let answer = |e: &Exchange| {
                let headers = Json::Obj(e.headers.iter().map(|(k, v)| (k.clone(), Json::Str(v.clone()))).collect());
                let mut o = vec![("status".to_string(), Json::Num(f64::from(e.status))), ("body".to_string(), Json::Str(e.body.clone()))];
                if !e.headers.is_empty() {
                    o.push(("headers".to_string(), headers));
                }
                Json::Obj(o)
            };
            let mut m = vec![("id".to_string(), Json::Str(format!("rec-{}", i + 1))), ("method".to_string(), Json::Str(k.method.clone())), ("path".to_string(), Json::Str(k.path.clone()))];
            if !k.query.is_empty() {
                m.push(("query".to_string(), Json::Obj(k.query.iter().map(|(a, b)| (a.clone(), Json::Str(b.clone()))).collect())));
            }
            if answers.len() == 1 {
                m.push(("response".to_string(), answer(answers[0])));
            } else {
                m.push(("responses".to_string(), Json::Arr(answers.iter().map(|e| answer(e)).collect())));
            }
            Json::Obj(m)
        })
        .collect();
    Json::obj([("mocks", Json::Arr(mocks))])
}

pub struct Recorder {
    target: String,
    file: PathBuf,
    seen: Mutex<Vec<Exchange>>,
}

impl Recorder {
    pub fn new(target: String, file: PathBuf) -> Recorder {
        Recorder { target, file, seen: Mutex::new(Vec::new()) }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Forward the request, answer the caller with the real answer and keep a cleaned copy of it.
    pub fn handle(&self, req: &Request) -> Response {
        match mock::forward(&self.target, req) {
            Ok(up) => {
                let kept: Vec<(String, String)> = up.headers.iter().filter(|(k, _)| !["transfer-encoding", "connection", "content-length"].contains(&k.to_ascii_lowercase().as_str())).cloned().collect();
                let e = Exchange { method: req.method.clone(), path: req.path.clone(), query: req.query.clone(), status: up.status, headers: clean_headers(&kept), body: clean_body(&up.body) };
                let mut seen = self.seen.lock().unwrap_or_else(|x| x.into_inner());
                if seen.len() < MAX_EXCHANGES {
                    seen.push(e);
                    // written after every request, so Ctrl+C loses nothing
                    let _ = std::fs::write(&self.file, to_config(&seen).pretty() + "\n");
                }
                Response { status: up.status, headers: kept, body: up.body }
            }
            Err(e) => Response::new(502, "application/json", Json::obj([("error", format!("forward failed: {e}").into())]).to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
