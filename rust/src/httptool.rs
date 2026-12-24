//! `aisdlc http`: API collections as files in git (docs/roadmap.md section 8). Variables come from the
//! collection, an `aisdlc env` profile and values saved from earlier responses; `secret:<name>` is read from
//! the vault when the request is sent and hidden in everything printed. Assertions give the exit code, so a
//! collection can run in CI. A Postman v2.1 collection can be imported.
use crate::httpc;
use crate::json::Json;
use crate::secretref::Resolver;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Clone)]
pub enum Assert {
    Status(u16),
    StatusClass(u16),
    HeaderContains(String, String),
    JsonEquals(String, Json),
    JsonExists(String),
    BodyContains(String),
    MaxMs(u64),
}

#[derive(Debug, Clone)]
pub struct Req {
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Json>,
    pub asserts: Vec<Assert>,
    pub save: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Collection {
    pub name: String,
    pub variables: Vec<(String, String)>,
    pub requests: Vec<Req>,
}

pub struct Outcome {
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub ms: u64,
    pub failures: Vec<String>,
    /// Response headers and body, secrets masked, cut at 100 KB (shown by `http send`).
    pub response: String,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

// --- JSON path ($.a.b[0].c) --------------------------------------------------------------------------

pub fn json_path<'a>(root: &'a Json, path: &str) -> Option<&'a Json> {
    let mut rest = path.strip_prefix('$')?;
    let mut cur = root;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            let end = r.find(['.', '[']).unwrap_or(r.len());
            if end == 0 {
                return None;
            }
            cur = cur.get(&r[..end])?;
            rest = &r[end..];
        } else {
            let r = rest.strip_prefix('[')?;
            let end = r.find(']')?;
            let n: usize = r[..end].parse().ok()?;
            cur = cur.as_array()?.get(n)?;
            rest = &r[end + 1..];
        }
    }
    Some(cur)
}

fn json_text(j: &Json) -> String {
    match j {
        Json::Str(s) => s.clone(),
        other => other.to_string(),
    }
}

// --- collection files --------------------------------------------------------------------------------

fn pairs(j: Option<&Json>, what: &str) -> Result<Vec<(String, String)>, String> {
    match j {
        None | Some(Json::Null) => Ok(vec![]),
        Some(Json::Obj(items)) => items.iter().map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())).ok_or_else(|| format!("{what} '{k}' must be a string"))).collect(),
        Some(_) => Err(format!("{what} must be an object")),
    }
}

fn parse_assert(a: &Json) -> Result<Assert, String> {
    let get = |k: &str| a.get(k);
    if let Some(s) = get("status") {
        return match (s.as_i64(), s.as_str()) {
            (Some(n), _) if (100..600).contains(&n) => Ok(Assert::Status(n as u16)),
            (_, Some(t)) if t.len() == 3 && t.ends_with("xx") && t[..1].parse::<u16>().is_ok_and(|d| (1..6).contains(&d)) => Ok(Assert::StatusClass(t[..1].parse().unwrap_or(2))),
            _ => Err("status must be a number like 200 or a class like \"2xx\"".into()),
        };
    }
    if let Some(h) = get("header").and_then(Json::as_str) {
        return Ok(Assert::HeaderContains(h.to_string(), get("contains").and_then(Json::as_str).ok_or("a header assertion needs 'contains'")?.to_string()));
    }
    if let Some(p) = get("json").and_then(Json::as_str) {
        if !p.starts_with('$') {
            return Err("a json path starts with $".into());
        }
        return Ok(match get("equals") {
            Some(v) => Assert::JsonEquals(p.to_string(), v.clone()),
            None if get("exists").and_then(Json::as_bool) == Some(true) => Assert::JsonExists(p.to_string()),
            None => return Err("a json assertion needs 'equals' or \"exists\": true".into()),
        });
    }
    if let Some(b) = get("body_contains").and_then(Json::as_str) {
        return Ok(Assert::BodyContains(b.to_string()));
    }
    if let Some(m) = get("max_ms").and_then(Json::as_i64) {
        return Ok(Assert::MaxMs(m.max(0) as u64));
    }
    Err("unknown assertion: use status, header+contains, json+equals|exists, body_contains or max_ms".into())
}

pub fn parse_collection(j: &Json) -> Result<Collection, String> {
    let name = j.get("name").and_then(Json::as_str).unwrap_or("collection").to_string();
    let variables = pairs(j.get("variables"), "variable")?;
    let mut requests = Vec::new();
    for (i, r) in j.get("requests").and_then(Json::as_array).ok_or("the collection needs a 'requests' array")?.iter().enumerate() {
        let rname = r.get("name").and_then(Json::as_str).unwrap_or("").to_string();
        let at = |m: &str| format!("request {} ({}): {m}", i + 1, r.get("name").and_then(Json::as_str).unwrap_or(""));
        if rname.is_empty() || requests.iter().any(|q: &Req| q.name == rname) {
            return Err(format!("request {}: needs a name that no other request uses", i + 1));
        }
        let method = r.get("method").and_then(Json::as_str).unwrap_or("GET").to_ascii_uppercase();
        let url = r.get("url").and_then(Json::as_str).ok_or_else(|| at("needs a url"))?.to_string();
        let asserts = r.get("assert").and_then(Json::as_array).unwrap_or(&[]).iter().map(parse_assert).collect::<Result<Vec<_>, _>>().map_err(|e| at(&e))?;
        let save = pairs(r.get("save"), "save").map_err(|e| at(&e))?;
        if let Some((k, p)) = save.iter().find(|(_, p)| !p.starts_with('$')) {
            return Err(at(&format!("save '{k}': '{p}' is not a json path")));
        }
        requests.push(Req { name: rname, method, url, headers: pairs(r.get("headers"), "header").map_err(|e| at(&e))?, body: r.get("body").cloned().filter(|b| *b != Json::Null), asserts, save });
    }
    Ok(Collection { name, variables, requests })
}

// --- running -----------------------------------------------------------------------------------------

pub struct Vars {
    pub values: Vec<(String, String)>,
}

impl Vars {
    fn set(&mut self, k: &str, v: String) {
        match self.values.iter_mut().find(|(n, _)| n == k) {
            Some(slot) => slot.1 = v,
            None => self.values.push((k.to_string(), v)),
        }
    }
}

/// Replace `{{name}}`. A value of the form `secret:<name>` is read from the vault now.
pub fn substitute(text: &str, vars: &Vars, resolver: &mut Resolver) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let end = rest[i..].find("}}").ok_or_else(|| format!("unterminated {{{{ in '{text}'"))?;
        let name = rest[i + 2..i + end].trim();
        let raw = &vars.values.iter().rev().find(|(k, _)| k == name).ok_or_else(|| format!("variable {{{{{name}}}}} is not defined"))?.1;
        out.push_str(&resolver.value(raw).map_err(|e| e.to_string())?);
        rest = &rest[i + end + 2..];
    }
    out.push_str(rest);
    // a literal `secret:<name>` written straight into a header or url is also resolved
    resolver.value(&out).map_err(|e| e.to_string())
}

fn check(a: &Assert, status: u16, resp: &httpc::Resp, json: &Option<Json>, ms: u64) -> Option<String> {
    match a {
        Assert::Status(n) => (status != *n).then(|| format!("status is {status}, expected {n}")),
        Assert::StatusClass(c) => (status / 100 != *c).then(|| format!("status is {status}, expected {c}xx")),
        Assert::HeaderContains(h, v) => match resp.header(h) {
            Some(found) if found.contains(v.as_str()) => None,
            Some(found) => Some(format!("header {h} is '{found}', expected it to contain '{v}'")),
            None => Some(format!("header {h} is missing")),
        },
        Assert::JsonEquals(p, want) => match json.as_ref().and_then(|j| json_path(j, p)) {
            Some(got) if got == want => None,
            Some(got) => Some(format!("{p} is {got}, expected {want}")),
            None => Some(format!("{p} is not in the response")),
        },
        Assert::JsonExists(p) => json.as_ref().and_then(|j| json_path(j, p)).is_none().then(|| format!("{p} is not in the response")),
        Assert::BodyContains(t) => (!resp.text().contains(t.as_str())).then(|| format!("the body does not contain '{t}'")),
        Assert::MaxMs(m) => (ms > *m).then(|| format!("took {ms} ms, limit {m} ms")),
    }
}

pub type Prepared = (String, Vec<(String, String)>, Vec<u8>);

/// The request as it goes on the wire: variables and secrets filled in once.
pub fn prepare(r: &Req, vars: &Vars, resolver: &mut Resolver) -> Result<Prepared, String> {
    let url = substitute(&r.url, vars, resolver)?;
    let mut headers = r.headers.iter().map(|(k, v)| Ok((k.clone(), substitute(v, vars, resolver)?))).collect::<Result<Vec<_>, String>>()?;
    let body = match &r.body {
        None => vec![],
        Some(Json::Str(s)) => substitute(s, vars, resolver)?.into_bytes(),
        Some(j) => {
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
                headers.push(("Content-Type".into(), "application/json".into()));
            }
            substitute(&j.to_string(), vars, resolver)?.into_bytes()
        }
    };
    Ok((url, headers, body))
}

pub fn run_request(r: &Req, vars: &mut Vars, resolver: &mut Resolver) -> Outcome {
    let mut o = Outcome { name: r.name.clone(), method: r.method.clone(), url: r.url.clone(), status: None, ms: 0, failures: vec![], response: String::new() };
    let prepared = prepare(r, vars, resolver);
    let (url, headers, body) = match prepared {
        Ok(p) => p,
        Err(e) => {
            o.failures.push(resolver.mask(&e));
            return o;
        }
    };
    o.url = resolver.mask(&url);
    let start = Instant::now();
    let resp = httpc::send(&r.method, &url, &headers, &body, Duration::from_secs(30));
    o.ms = start.elapsed().as_millis() as u64;
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            o.failures.push(resolver.mask(&e));
            return o;
        }
    };
    o.status = Some(resp.status);
    let shown: String = resp.text().chars().take(100_000).collect();
    let headers: String = resp.headers.iter().map(|(k, v)| format!("{k}: {v}\n")).collect();
    o.response = resolver.mask(&format!("{headers}\n{shown}"));
    let json = Json::parse(&resp.text()).ok();
    for a in &r.asserts {
        if let Some(f) = check(a, resp.status, &resp, &json, o.ms) {
            o.failures.push(resolver.mask(&f));
        }
    }
    for (var, path) in &r.save {
        match json.as_ref().and_then(|j| json_path(j, path)) {
            Some(v) => vars.set(var, json_text(v)),
            None => o.failures.push(format!("cannot save {var}: {path} is not in the response")),
        }
    }
    o
}

/// Run the requests in order (or only `only`). Saved variables flow to the next request.
pub fn run(c: &Collection, env: &[(String, String)], only: Option<&str>, resolver: &mut Resolver) -> Result<Vec<Outcome>, String> {
    let mut vars = Vars { values: c.variables.clone() };
    vars.values.extend(env.iter().cloned()); // the profile wins over the collection's defaults
    if let Some(n) = only {
        if !c.requests.iter().any(|r| r.name == n) {
            return Err(format!("no request named '{n}' in {}", c.name));
        }
    }
    Ok(c.requests.iter().filter(|r| only.is_none_or(|n| r.name == n)).map(|r| run_request(r, &mut vars, resolver)).collect())
}

// --- Postman import ----------------------------------------------------------------------------------

// --- a simple load test -------------------------------------------------------------------------------

/// Most requests and most connections at once that `load` accepts: this is a smoke test of latency and
/// errors, not a stress tool.
pub const LOAD_MAX_REQUESTS: usize = 100_000;
pub const LOAD_MAX_CONCURRENCY: usize = 64;

#[derive(Debug)]
pub struct Load {
    pub requests: usize,
    /// (status, count), sorted by status; a request that got no answer is counted in `failed`
    pub statuses: Vec<(u16, usize)>,
    pub failed: usize,
    pub wall_ms: f64,
    /// latency of every request that got an answer, in ms
    pub latencies: Vec<f64>,
}

impl Load {
    /// Requests that did not get a 2xx or 3xx answer, as a percent of all.
    pub fn error_percent(&self) -> f64 {
        let bad = self.failed + self.statuses.iter().filter(|(s, _)| *s >= 400).map(|(_, n)| n).sum::<usize>();
        bad as f64 * 100.0 / self.requests.max(1) as f64
    }

    pub fn per_second(&self) -> f64 {
        self.requests as f64 * 1000.0 / self.wall_ms.max(1.0)
    }
}

/// Send the same prepared request `n` times with `c` workers at once and collect status codes and latencies.
pub fn load(method: &str, prepared: &Prepared, n: usize, c: usize) -> Load {
    let (url, headers, body) = prepared;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let started = Instant::now();
    let parts: Vec<(Vec<(u16, f64)>, usize)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..c.clamp(1, LOAD_MAX_CONCURRENCY))
            .map(|_| {
                s.spawn(|| {
                    let (mut done, mut failed) = (Vec::new(), 0usize);
                    while next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < n {
                        let t = Instant::now();
                        match httpc::send(method, url, headers, body, Duration::from_secs(30)) {
                            Ok(r) => done.push((r.status, t.elapsed().as_secs_f64() * 1000.0)),
                            Err(_) => failed += 1,
                        }
                    }
                    (done, failed)
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap_or_default()).collect()
    });
    let wall_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut statuses: Vec<(u16, usize)> = Vec::new();
    let (mut latencies, mut failed) = (Vec::new(), 0);
    for (done, f) in parts {
        failed += f;
        for (status, ms) in done {
            latencies.push(ms);
            match statuses.iter_mut().find(|(s, _)| *s == status) {
                Some(slot) => slot.1 += 1,
                None => statuses.push((status, 1)),
            }
        }
    }
    statuses.sort();
    Load { requests: n, statuses, failed, wall_ms, latencies }
}

pub struct Imported {
    pub collection: Json,
    pub warnings: Vec<String>,
}

fn flatten(items: &[Json], prefix: &str, auth: Option<&Json>, out: &mut Vec<(String, Json, Option<Json>)>) {
    for it in items {
        let name = it.get("name").and_then(Json::as_str).unwrap_or("request");
        let full = if prefix.is_empty() { name.to_string() } else { format!("{prefix} / {name}") };
        let auth_here = it.get("auth").cloned().or_else(|| auth.cloned());
        if let Some(children) = it.get("item").and_then(Json::as_array) {
            flatten(children, &full, auth_here.as_ref(), out);
        } else if let Some(req) = it.get("request") {
            let mut merged = req.clone();
            if merged.get("auth").is_none() {
                if let Some(a) = &auth_here {
                    merged.set("auth", a.clone());
                }
            }
            if it.get("event").and_then(Json::as_array).is_some_and(|e| !e.is_empty()) {
                merged.set("__scripts", true.into());
            }
            out.push((full, merged, None));
        }
    }
}

pub fn import_postman(j: &Json) -> Result<Imported, String> {
    let items = j.get("item").and_then(Json::as_array).ok_or("not a Postman v2.x collection: no 'item' array")?;
    let mut warnings = Vec::new();
    let mut secrets = 0;
    let mut guard = |value: &str, what: &str, warnings: &mut Vec<String>| -> String {
        if crate::detect::scan(value).is_empty() {
            return value.to_string();
        }
        secrets += 1;
        warnings.push(format!("{what} looked like a secret; replaced by secret:imported-{secrets}. Store it: aisdlc vault set imported-{secrets}"));
        format!("secret:imported-{secrets}")
    };
    let mut variables = Vec::new();
    for v in j.get("variable").and_then(Json::as_array).unwrap_or(&[]) {
        if let Some(k) = v.get("key").and_then(Json::as_str) {
            let val = guard(&json_text(v.get("value").unwrap_or(&Json::Null)), &format!("variable {k}"), &mut warnings);
            variables.push((k.to_string(), Json::Str(val)));
        }
    }
    let mut flat = Vec::new();
    flatten(items, "", j.get("auth"), &mut flat);
    let mut requests = Vec::new();
    let mut scripts = 0;
    for (name, req, _) in flat {
        let url = match req.get("url") {
            Some(Json::Str(s)) => s.clone(),
            Some(u) => u.get("raw").and_then(Json::as_str).unwrap_or("").to_string(),
            None => String::new(),
        };
        if url.is_empty() {
            warnings.push(format!("'{name}' has no URL and was skipped"));
            continue;
        }
        let mut headers: Vec<(String, Json)> = Vec::new();
        for h in req.get("header").and_then(Json::as_array).unwrap_or(&[]) {
            if h.get("disabled").and_then(Json::as_bool) == Some(true) {
                continue;
            }
            if let (Some(k), Some(v)) = (h.get("key").and_then(Json::as_str), h.get("value").and_then(Json::as_str)) {
                headers.push((k.to_string(), Json::Str(guard(v, &format!("header {k} of '{name}'"), &mut warnings))));
            }
        }
        if let Some(a) = req.get("auth") {
            match a.get("type").and_then(Json::as_str) {
                Some("bearer") => {
                    let token = a.get("bearer").and_then(Json::as_array).and_then(|l| l.iter().find(|e| e.get("key").and_then(Json::as_str) == Some("token"))).and_then(|e| e.get("value")).map(json_text).unwrap_or_default();
                    headers.push(("Authorization".into(), Json::Str(format!("Bearer {}", guard(&token, &format!("bearer token of '{name}'"), &mut warnings)))));
                }
                Some("noauth") | None => {}
                Some(other) => warnings.push(format!("'{name}': auth type '{other}' was not converted; set the header yourself")),
            }
        }
        let body = match req.get("body") {
            Some(b) if b.get("mode").and_then(Json::as_str) == Some("raw") => {
                let raw = b.get("raw").and_then(Json::as_str).unwrap_or("").to_string();
                let looks_json = b.get("options").and_then(|o| o.get("raw")).and_then(|r| r.get("language")).and_then(Json::as_str) == Some("json");
                if looks_json && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
                    headers.push(("Content-Type".into(), "application/json".into()));
                }
                Some(Json::Str(guard(&raw, &format!("body of '{name}'"), &mut warnings)))
            }
            Some(b) if b.get("mode").and_then(Json::as_str).is_some_and(|m| m != "raw") => {
                warnings.push(format!("'{name}': body mode '{}' was not converted", b.get("mode").and_then(Json::as_str).unwrap_or("")));
                None
            }
            _ => None,
        };
        if req.get("__scripts").is_some() {
            scripts += 1;
        }
        let mut r = vec![
            ("name".to_string(), Json::Str(name)),
            ("method".to_string(), Json::Str(req.get("method").and_then(Json::as_str).unwrap_or("GET").to_string())),
            ("url".to_string(), Json::Str(guard(&url, "a URL", &mut warnings))),
            ("headers".to_string(), Json::Obj(headers)),
        ];
        if let Some(b) = body {
            r.push(("body".into(), b));
        }
        r.push(("assert".into(), Json::Arr(vec![Json::obj([("status", "2xx".into())])])));
        requests.push(Json::Obj(r));
    }
    if scripts > 0 {
        warnings.push(format!("{scripts} request(s) have Postman scripts (pre-request or tests); they were not converted. Each got the assertion status 2xx instead."));
    }
    let collection = Json::obj([
        ("name", j.get("info").and_then(|i| i.get("name")).and_then(Json::as_str).unwrap_or("imported").into()),
        ("variables", Json::Obj(variables)),
        ("requests", Json::Arr(requests)),
    ]);
    Ok(Imported { collection, warnings })
}

#[cfg(test)]
mod tests;
