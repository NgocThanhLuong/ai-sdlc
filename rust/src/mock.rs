//! `aisdlc mock`: a mock HTTP server (docs/roadmap.md section 8). Mocks match on method, path template
//! (`/users/{id}`, trailing `/*`), query, headers and body text; a mock can answer in several steps
//! (a scenario); a request no mock matches is forwarded to a real system or answered 404. Every request is
//! logged. The admin API lives under `/__mock/` and only exists while the server listens on loopback.
use crate::detect;
use crate::httpc;
use crate::json::Json;
use crate::web::{Request, Response};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

const LOG_LIMIT: usize = 500;
const MAX_DELAY_MS: u64 = 30_000;

#[derive(Debug, Clone)]
pub struct MockResp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub delay_ms: u64,
}

#[derive(Debug, Clone)]
pub struct Mock {
    pub id: String,
    pub method: Option<String>,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body_contains: Option<String>,
    pub responses: Vec<MockResp>,
    pub repeat: bool,
}

pub struct Config {
    pub port: u16,
    pub forward: Option<String>,
    pub mocks: Vec<Mock>,
}

fn str_pairs(j: Option<&Json>, what: &str) -> Result<Vec<(String, String)>, String> {
    match j {
        None | Some(Json::Null) => Ok(vec![]),
        Some(Json::Obj(items)) => items.iter().map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())).ok_or_else(|| format!("{what} '{k}' must be a string"))).collect(),
        Some(_) => Err(format!("{what} must be an object")),
    }
}

fn parse_response(j: &Json) -> Result<MockResp, String> {
    let status = match j.get("status") {
        None => 200,
        Some(s) => s.as_i64().filter(|n| (100..600).contains(n)).ok_or("status must be a number from 100 to 599")? as u16,
    };
    let body = match j.get("body") {
        None | Some(Json::Null) => String::new(),
        Some(Json::Str(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let mut headers = str_pairs(j.get("headers"), "header")?;
    if !body.is_empty() && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) && j.get("body").is_some_and(|b| !matches!(b, Json::Str(_))) {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    let delay_ms = j.get("delay_ms").map_or(Ok(0), |d| d.as_i64().filter(|n| (0..=MAX_DELAY_MS as i64).contains(n)).map(|n| n as u64).ok_or(format!("delay_ms must be from 0 to {MAX_DELAY_MS}")))?;
    Ok(MockResp { status, headers, body, delay_ms })
}

pub fn parse_mock(j: &Json, n: usize) -> Result<Mock, String> {
    let id = j.get("id").and_then(Json::as_str).map_or(format!("mock-{n}"), str::to_string);
    let label = id.clone();
    let at = |m: &str| format!("mock '{label}': {m}");
    let path = j.get("path").and_then(Json::as_str).ok_or_else(|| at("needs a path"))?.to_string();
    if !path.starts_with('/') || path.starts_with("/__mock") {
        return Err(at("the path must start with / and must not use /__mock"));
    }
    let method = j.get("method").and_then(Json::as_str).filter(|m| *m != "*").map(str::to_ascii_uppercase);
    let responses = match (j.get("responses").and_then(Json::as_array), j.get("response")) {
        (Some(list), None) if !list.is_empty() => list.iter().map(parse_response).collect::<Result<Vec<_>, _>>(),
        (None, Some(one)) => parse_response(one).map(|r| vec![r]),
        _ => Err("give exactly one of 'response' or a non-empty 'responses'".into()),
    }
    .map_err(|e| at(&e))?;
    Ok(Mock {
        id,
        method,
        path,
        query: str_pairs(j.get("query"), "query").map_err(|e| at(&e))?,
        headers: str_pairs(j.get("headers"), "header").map_err(|e| at(&e))?,
        body_contains: j.get("body_contains").and_then(Json::as_str).map(str::to_string),
        repeat: j.get("loop").and_then(Json::as_bool).unwrap_or(false),
        responses,
    })
}

pub fn parse_config(j: &Json) -> Result<Config, String> {
    let port = match j.get("port") {
        None => 8089,
        Some(p) => p.as_i64().filter(|n| (0..65536).contains(n)).ok_or("port must be from 0 to 65535")? as u16,
    };
    let forward = j.get("forward").and_then(Json::as_str).map(str::to_string);
    if let Some(f) = &forward {
        httpc::parse_url(f).map_err(|e| format!("forward: {e}"))?;
    }
    let mocks = j.get("mocks").and_then(Json::as_array).unwrap_or(&[]).iter().enumerate().map(|(i, m)| parse_mock(m, i + 1)).collect::<Result<Vec<_>, _>>()?;
    let mut ids: Vec<&String> = mocks.iter().map(|m| &m.id).collect();
    ids.sort();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("two mocks have the id '{}'", w[0]));
    }
    Ok(Config { port, forward, mocks })
}

/// Match `/users/{id}/orders` against a path; `{name}` captures one segment, a final `*` takes the rest.
pub fn match_path(template: &str, path: &str) -> Option<Vec<(String, String)>> {
    let (t, p): (Vec<&str>, Vec<&str>) = (template.trim_matches('/').split('/').collect(), path.trim_matches('/').split('/').collect());
    let mut params = Vec::new();
    for (i, seg) in t.iter().enumerate() {
        if *seg == "*" && i == t.len() - 1 {
            return (p.len() > i).then_some(params);
        }
        let got = p.get(i)?;
        if let Some(name) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            params.push((name.to_string(), (*got).to_string()));
        } else if seg != got {
            return None;
        }
    }
    (t.len() == p.len()).then_some(params)
}

#[derive(Debug, Clone)]
pub struct Logged {
    pub at: String,
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: String,
    pub outcome: String,
    pub status: u16,
}

/// Send `req` to the real system at `base` (same path and query, caller's headers except hop-by-hop ones).
pub fn forward(base: &str, req: &Request) -> Result<httpc::Resp, String> {
    let query = if req.query.is_empty() { String::new() } else { format!("?{}", req.query.iter().map(|(k, v)| format!("{}={}", crate::web::url_encode(k), crate::web::url_encode(v))).collect::<Vec<_>>().join("&")) };
    let url = format!("{}{}{query}", base.trim_end_matches('/'), req.path);
    let headers: Vec<(String, String)> = req.headers.iter().filter(|(k, _)| !["host", "connection", "content-length", "transfer-encoding", "accept-encoding"].contains(&k.as_str())).cloned().collect();
    httpc::send(&req.method, &url, &headers, &req.body, Duration::from_secs(30))
}

pub struct Server {
    config: Mutex<Config>,
    hits: Mutex<HashMap<String, usize>>,
    log: Mutex<VecDeque<Logged>>,
    pub admin: bool,
}

impl Server {
    pub fn new(config: Config, admin: bool) -> Server {
        Server { config: Mutex::new(config), hits: Mutex::new(HashMap::new()), log: Mutex::new(VecDeque::new()), admin }
    }

    pub fn mock_count(&self) -> usize {
        self.cfg().mocks.len()
    }

    fn cfg(&self) -> std::sync::MutexGuard<'_, Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn requests(&self) -> Vec<Logged> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    fn record(&self, req: &Request, outcome: &str, status: u16) {
        let body = String::from_utf8_lossy(&req.body);
        let mut body: String = body.chars().take(2000).collect();
        for f in detect::scan(&body).into_iter().rev() {
            body.replace_range(f.start..f.end.min(body.len()), "***");
        }
        let query = req.query.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
        let mut log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        if log.len() >= LOG_LIMIT {
            log.pop_front();
        }
        log.push_back(Logged { at: crate::clock::now_utc(), method: req.method.clone(), path: req.path.clone(), query, body, outcome: outcome.to_string(), status });
    }

    fn find(&self, req: &Request) -> Option<(Mock, Vec<(String, String)>)> {
        let cfg = self.cfg();
        let body = String::from_utf8_lossy(&req.body);
        cfg.mocks.iter().find_map(|m| {
            if m.method.as_ref().is_some_and(|x| *x != req.method) {
                return None;
            }
            let params = match_path(&m.path, &req.path)?;
            let query_ok = m.query.iter().all(|(k, v)| Request::param(&req.query, k) == Some(v.as_str()));
            let headers_ok = m.headers.iter().all(|(k, v)| req.header(&k.to_ascii_lowercase()) == Some(v.as_str()));
            let body_ok = m.body_contains.as_ref().is_none_or(|t| body.contains(t.as_str()));
            (query_ok && headers_ok && body_ok).then(|| (m.clone(), params))
        })
    }

    pub fn handle(&self, req: &Request) -> Response {
        if req.path.starts_with("/__mock/") || req.path == "/__mock" {
            return if self.admin { self.admin_call(req) } else { Response::new(404, "application/json", r#"{"error":"the admin API is off when the server listens beyond loopback"}"#) };
        }
        if let Some((m, params)) = self.find(req) {
            let n = {
                let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
                let c = hits.entry(m.id.clone()).or_insert(0);
                *c += 1;
                *c - 1
            };
            let step = if m.repeat { n % m.responses.len() } else { n.min(m.responses.len() - 1) };
            let r = &m.responses[step];
            if r.delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(r.delay_ms));
            }
            let fill = |t: &str| -> String {
                let mut out = t.to_string();
                for (k, v) in &params {
                    out = out.replace(&format!("{{{{path.{k}}}}}"), v);
                }
                for (k, v) in &req.query {
                    out = out.replace(&format!("{{{{query.{k}}}}}"), v);
                }
                out
            };
            self.record(req, &format!("mock {} step {}", m.id, step + 1), r.status);
            let mut resp = Response { status: r.status, headers: vec![], body: fill(&r.body).into_bytes() };
            for (k, v) in &r.headers {
                resp.headers.push((k.clone(), fill(v)));
            }
            return resp;
        }
        let upstream = self.cfg().forward.clone();
        if let Some(base) = upstream {
            return match forward(&base, req) {
                Ok(up) => {
                    self.record(req, "forwarded", up.status);
                    let mut r = Response { status: up.status, headers: vec![], body: up.body.clone() };
                    for (k, v) in &up.headers {
                        if !["transfer-encoding", "connection", "content-length"].contains(&k.to_ascii_lowercase().as_str()) {
                            r.headers.push((k.clone(), v.clone()));
                        }
                    }
                    r
                }
                Err(e) => {
                    self.record(req, "forward failed", 502);
                    Response::new(502, "application/json", Json::obj([("error", format!("forward failed: {e}").into())]).to_string())
                }
            };
        }
        self.record(req, "no mock", 404);
        Response::new(404, "application/json", Json::obj([("error", "no mock matches".into()), ("method", req.method.as_str().into()), ("path", req.path.as_str().into())]).to_string())
    }

    fn admin_call(&self, req: &Request) -> Response {
        let json = |status: u16, j: Json| Response::new(status, "application/json", j.to_string());
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/__mock/requests") => json(
                200,
                Json::Arr(self.requests().iter().map(|l| Json::obj([("at", l.at.as_str().into()), ("method", l.method.as_str().into()), ("path", l.path.as_str().into()), ("query", l.query.as_str().into()), ("body", l.body.as_str().into()), ("outcome", l.outcome.as_str().into()), ("status", (l.status as i64).into())])).collect()),
            ),
            ("POST", "/__mock/reset") => {
                self.hits.lock().unwrap_or_else(|e| e.into_inner()).clear();
                self.log.lock().unwrap_or_else(|e| e.into_inner()).clear();
                json(200, Json::obj([("reset", true.into())]))
            }
            ("GET", "/__mock/mocks") => json(200, Json::Arr(self.cfg().mocks.iter().map(|m| Json::obj([("id", m.id.as_str().into()), ("method", m.method.clone().into()), ("path", m.path.as_str().into()), ("steps", (m.responses.len() as i64).into())])).collect())),
            ("POST", "/__mock/mocks") => {
                let parsed = Json::parse(&String::from_utf8_lossy(&req.body)).map_err(|e| format!("body is not JSON: {e}")).and_then(|j| {
                    let n = self.cfg().mocks.len() + 1;
                    parse_mock(&j, n)
                });
                match parsed {
                    Ok(m) => {
                        let mut cfg = self.cfg();
                        cfg.mocks.retain(|e| e.id != m.id); // the same id replaces the mock
                        let id = m.id.clone();
                        cfg.mocks.insert(0, m); // a mock added at run time wins over the file's
                        self.hits.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                        json(200, Json::obj([("added", id.into())]))
                    }
                    Err(e) => json(400, Json::obj([("error", e.into())])),
                }
            }
            ("DELETE", p) if p.starts_with("/__mock/mocks/") => {
                let id = &p["/__mock/mocks/".len()..];
                let mut cfg = self.cfg();
                let before = cfg.mocks.len();
                cfg.mocks.retain(|m| m.id != id);
                json(if cfg.mocks.len() < before { 200 } else { 404 }, Json::obj([("removed", ((before - cfg.mocks.len()) as i64).into())]))
            }
            _ => json(404, Json::obj([("error", "unknown admin call".into())])),
        }
    }
}

// --- OpenAPI -------------------------------------------------------------------------------------------

fn sample(schema: &Json, depth: usize) -> Json {
    if let Some(e) = schema.get("example") {
        return e.clone();
    }
    if let Some(Json::Arr(v)) = schema.get("enum") {
        if let Some(first) = v.first() {
            return first.clone();
        }
    }
    if depth > 4 {
        return Json::Null;
    }
    match schema.get("type").and_then(Json::as_str) {
        Some("string") => match schema.get("format").and_then(Json::as_str) {
            Some("date-time") => "2026-01-01T00:00:00Z".into(),
            Some("date") => "2026-01-01".into(),
            Some("uuid") => "00000000-0000-0000-0000-000000000000".into(),
            _ => "string".into(),
        },
        Some("integer") => 0i64.into(),
        Some("number") => Json::Num(0.0),
        Some("boolean") => false.into(),
        Some("array") => Json::Arr(schema.get("items").map(|i| vec![sample(i, depth + 1)]).unwrap_or_default()),
        _ => match schema.get("properties") {
            Some(Json::Obj(props)) => Json::Obj(props.iter().map(|(k, v)| (k.clone(), sample(v, depth + 1))).collect()),
            _ => Json::Null,
        },
    }
}

/// A mock per operation of an OpenAPI 3 document (JSON): the first 2xx response with its example, or a body made from the schema.
/// `$ref` is not followed: a response that is only a reference gets an empty body and a note.
pub fn from_openapi(doc: &Json) -> Result<(Json, Vec<String>), String> {
    let Some(Json::Obj(paths)) = doc.get("paths") else { return Err("not an OpenAPI document: no 'paths' (YAML files are not read: convert to JSON first)".into()) };
    let (mut mocks, mut notes) = (Vec::new(), Vec::new());
    for (path, item) in paths {
        let Json::Obj(ops) = item else { continue };
        for (method, op) in ops {
            if !["get", "put", "post", "delete", "patch", "head", "options"].contains(&method.as_str()) {
                continue;
            }
            let id = format!("{method}-{}", path.trim_matches('/').replace(['/', '{', '}'], "-").trim_matches('-'));
            let responses = op.get("responses");
            let (code, resp) = match responses {
                Some(Json::Obj(items)) => items.iter().find(|(c, _)| c.starts_with('2')).map(|(c, r)| (c.clone(), Some(r))).unwrap_or(("200".into(), None)),
                _ => ("200".into(), None),
            };
            let media = resp.and_then(|r| r.get("content")).and_then(|c| c.get("application/json"));
            let body = match media {
                Some(m) => m.get("example").cloned().or_else(|| match m.get("examples") {
                    Some(Json::Obj(ex)) => ex.first().and_then(|(_, e)| e.get("value")).cloned(),
                    _ => None,
                }).or_else(|| m.get("schema").map(|s| {
                    if s.get("$ref").is_some() {
                        notes.push(format!("{method} {path}: the schema is a $ref, so the body is empty"));
                        Json::Null
                    } else {
                        sample(s, 0)
                    }
                })),
                None => None,
            };
            let mut response = vec![("status".to_string(), Json::Num(code.parse::<f64>().unwrap_or(200.0)))];
            if let Some(b) = body.filter(|b| *b != Json::Null) {
                response.push(("body".into(), b));
            }
            mocks.push(Json::obj([("id", id.into()), ("method", method.to_ascii_uppercase().into()), ("path", path.as_str().into()), ("response", Json::Obj(response))]));
        }
    }
    if mocks.is_empty() {
        return Err("the document has no operations".into());
    }
    Ok((Json::obj([("port", 8089i64.into()), ("mocks", Json::Arr(mocks))]), notes))
}

#[cfg(test)]
mod tests;
