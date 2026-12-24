//! Small offline helpers for people and AI workers: JSON query, diff and contract check, encodings, waiting for a
//! service, fake test data, and reading JUnit reports with a history that shows flaky tests.
use crate::json::Json;
use crate::sqlite::Db;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// --- JSON ------------------------------------------------------------------------------------------

/// `$.a.b[0]`, `a.b.0` and `$` itself.
pub fn json_get<'a>(value: &'a Json, path: &str) -> Option<&'a Json> {
    let path = path.trim().trim_start_matches('$').replace('[', ".").replace(']', "");
    path.split('.').filter(|p| !p.is_empty()).try_fold(value, |at, part| match at {
        Json::Arr(items) => items.get(part.parse::<usize>().ok()?),
        _ => at.get(part),
    })
}

fn short(v: &Json) -> String {
    let t = v.to_string();
    if t.chars().count() > 80 {
        t.chars().take(77).collect::<String>() + "..."
    } else {
        t
    }
}

fn diff_at(path: &str, a: &Json, b: &Json, out: &mut Vec<String>) {
    match (a, b) {
        (Json::Obj(x), Json::Obj(y)) => {
            for (k, v) in x {
                match y.iter().find(|(n, _)| n == k) {
                    Some((_, w)) => diff_at(&format!("{path}.{k}"), v, w, out),
                    None => out.push(format!("- {path}.{k} = {}", short(v))),
                }
            }
            for (k, w) in y.iter().filter(|(k, _)| !x.iter().any(|(n, _)| n == k)) {
                out.push(format!("+ {path}.{k} = {}", short(w)));
            }
        }
        (Json::Arr(x), Json::Arr(y)) => {
            for i in 0..x.len().max(y.len()) {
                match (x.get(i), y.get(i)) {
                    (Some(v), Some(w)) => diff_at(&format!("{path}[{i}]"), v, w, out),
                    (Some(v), None) => out.push(format!("- {path}[{i}] = {}", short(v))),
                    (None, Some(w)) => out.push(format!("+ {path}[{i}] = {}", short(w))),
                    (None, None) => {}
                }
            }
        }
        _ => {
            if a.to_string() != b.to_string() {
                out.push(format!("~ {path}: {} -> {}", short(a), short(b)));
            }
        }
    }
}

pub fn json_diff(a: &Json, b: &Json) -> Vec<String> {
    let mut out = Vec::new();
    diff_at("$", a, b, &mut out);
    out
}

fn type_is(v: &Json, name: &str) -> bool {
    match (name, v) {
        ("object", Json::Obj(_)) | ("array", Json::Arr(_)) | ("string", Json::Str(_)) | ("boolean", Json::Bool(_)) | ("null", Json::Null) | ("number", Json::Num(_)) => true,
        ("integer", Json::Num(n)) => n.fract() == 0.0,
        _ => false,
    }
}

const KNOWN: [&str; 14] = ["type", "required", "properties", "additionalProperties", "items", "enum", "minimum", "maximum", "minLength", "maxLength", "minItems", "title", "description", "$schema"];

fn check_at(path: &str, v: &Json, schema: &Json, errors: &mut Vec<String>) {
    let Json::Obj(rules) = schema else {
        errors.push(format!("{path}: the schema here is not an object, so nothing was checked"));
        return;
    };
    // an unknown rule is an error: silence would read as "this passed"
    for (k, _) in rules.iter().filter(|(k, _)| !KNOWN.contains(&k.as_str())) {
        errors.push(format!("{path}: the rule '{k}' is not supported and was not checked"));
    }
    if let Some(t) = schema.get("type") {
        let wanted: Vec<&str> = t.as_str().map(|s| vec![s]).unwrap_or_else(|| t.as_array().unwrap_or(&[]).iter().filter_map(Json::as_str).collect());
        if !wanted.iter().any(|w| type_is(v, w)) {
            errors.push(format!("{path}: should be {}, is {}", wanted.join(" or "), short(v)));
            return;
        }
    }
    if let Some(list) = schema.get("enum").and_then(Json::as_array) {
        if !list.iter().any(|x| x.to_string() == v.to_string()) {
            errors.push(format!("{path}: {} is not one of the allowed values", short(v)));
        }
    }
    let bound = |k: &str| schema.get(k).and_then(|x| if let Json::Num(n) = x { Some(*n) } else { None });
    let limits = |size: f64, low: &str, high: &str, what: &str, errors: &mut Vec<String>| {
        if bound(low).is_some_and(|m| size < m) {
            errors.push(format!("{path}: {what} is under {low}"));
        }
        if bound(high).is_some_and(|m| size > m) {
            errors.push(format!("{path}: {what} is over {high}"));
        }
    };
    match v {
        Json::Num(n) => limits(*n, "minimum", "maximum", "the value", errors),
        Json::Str(s) => limits(s.chars().count() as f64, "minLength", "maxLength", "the length", errors),
        Json::Arr(items) => {
            limits(items.len() as f64, "minItems", "maxItems", "the number of items", errors);
            if let Some(each) = schema.get("items") {
                for (i, item) in items.iter().enumerate() {
                    check_at(&format!("{path}[{i}]"), item, each, errors);
                }
            }
        }
        Json::Obj(fields) => {
            for need in schema.get("required").and_then(Json::as_array).unwrap_or(&[]).iter().filter_map(Json::as_str) {
                if v.get(need).is_none() {
                    errors.push(format!("{path}: '{need}' is missing"));
                }
            }
            let props = schema.get("properties");
            for (k, value) in fields {
                match props.and_then(|p| p.get(k)) {
                    Some(rule) => check_at(&format!("{path}.{k}"), value, rule, errors),
                    None if schema.get("additionalProperties").and_then(Json::as_bool) == Some(false) => errors.push(format!("{path}: '{k}' is not allowed")),
                    None => {}
                }
            }
        }
        _ => {}
    }
}

/// Contract check against a subset of JSON Schema.
pub fn json_check(value: &Json, schema: &Json) -> Vec<String> {
    let mut errors = Vec::new();
    check_at("$", value, schema, &mut errors);
    errors
}

// --- encodings -------------------------------------------------------------------------------------

pub const KIT: [&str; 10] = ["base64", "base64-decode", "url", "url-decode", "hex", "hex-decode", "sha256", "jwt", "uuid", "time"];

fn random_uuid() -> String {
    let h = crate::util::random_hex(16);
    let variant = ["8", "9", "a", "b"][usize::from_str_radix(&h[16..17], 16).unwrap_or(0) % 4];
    format!("{}-{}-4{}-{}{}-{}", &h[0..8], &h[8..12], &h[13..16], variant, &h[17..20], &h[20..32])
}

pub fn kit(op: &str, input: &str) -> Result<String, String> {
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).map_err(|_| "the result is not text".to_string());
    Ok(match op {
        "base64" => crate::pg::b64_encode(input.as_bytes()),
        "base64-decode" => text(crate::pg::b64_decode(input.trim()).ok_or("not base64")?)?,
        "url" => crate::web::url_encode(input),
        "url-decode" => crate::web::url_decode(input),
        "hex" => crate::util::hex(input.as_bytes()),
        "hex-decode" => text(crate::util::unhex(input.trim()).ok_or("not hex")?)?,
        "sha256" => crate::util::hex(&Sha256::digest(input.as_bytes())),
        "uuid" => random_uuid(),
        // decode only: the signature is NOT verified
        "jwt" => {
            let mut parts = input.trim().split('.');
            let mut decode = |name: &str| -> Result<String, String> {
                let mut p = parts.next().ok_or("a JWT has three parts")?.replace('-', "+").replace('_', "/");
                while p.len() % 4 != 0 {
                    p.push('=');
                }
                let raw = text(crate::pg::b64_decode(&p).ok_or("not base64")?)?;
                Ok(format!("{name}: {}\n", Json::parse(&raw)?.pretty()))
            };
            let (head, body) = (decode("header")?, decode("payload")?);
            format!("{head}{body}chữ ký CHƯA được kiểm")
        }
        "time" => {
            let t = input.trim();
            if t.is_empty() {
                format!("{} ({})", crate::util::now_secs(), crate::clock::now_utc())
            } else if let Ok(secs) = t.parse::<i64>() {
                // 13 digits is milliseconds
                let secs = if secs.abs() > 100_000_000_000 { secs / 1000 } else { secs };
                crate::clock::format_utc(secs, 0)
            } else {
                let days = t.get(..10).and_then(crate::util::days_of_date).ok_or("give seconds or a date like 2026-12-24T09:30:00Z")?;
                let mut hms = t.get(11..19).unwrap_or("00:00:00").split(':').map(|x| x.parse::<i64>().unwrap_or(0));
                let (h, m, s) = (hms.next().unwrap_or(0), hms.next().unwrap_or(0), hms.next().unwrap_or(0));
                (days * 86_400 + h * 3600 + m * 60 + s).to_string()
            }
        }
        _ => return Err(format!("use one of: {}", KIT.join(", "))),
    })
}

// --- wait for a service ------------------------------------------------------------------------------

fn loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

/// Waits until a TCP port accepts (`host:port`) or an `http://` URL answers below 500.
pub fn wait_for(target: &str, timeout: Duration, allow_remote: bool) -> Result<String, String> {
    let (address, path) = match target.strip_prefix("http://") {
        Some(rest) => {
            let (a, p) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
            (if a.contains(':') { a.to_string() } else { format!("{a}:80") }, Some(format!("/{p}")))
        }
        None if target.contains("://") => return Err("use http://... or host:port".into()),
        None => (target.to_string(), None),
    };
    let host = address.rsplit_once(':').ok_or("use host:port")?.0;
    if !allow_remote && !loopback(host) {
        return Err("only this machine by default: add --allow-remote for another host".into());
    }
    if path.as_deref().is_some_and(|p| p.chars().any(|c| c.is_control() || c == ' ')) {
        return Err("the URL holds a space or a control character".into());
    }
    let start = Instant::now();
    loop {
        let attempt = address.to_socket_addrs().map_err(|e| e.to_string()).and_then(|mut a| a.next().ok_or_else(|| "no address".into())).and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(1)).map_err(|e| e.to_string()));
        let ready = attempt.and_then(|mut s| {
            let Some(path) = &path else { return Ok("accepts connections".to_string()) };
            s.set_read_timeout(Some(Duration::from_secs(2))).map_err(|e| e.to_string())?;
            write!(s, "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
            let mut head = [0u8; 12];
            s.read_exact(&mut head).map_err(|e| e.to_string())?;
            let status: u16 = std::str::from_utf8(&head[9..]).ok().and_then(|x| x.parse().ok()).ok_or("not an HTTP answer")?;
            if status < 500 {
                Ok(format!("answers {status}"))
            } else {
                Err(format!("answers {status}"))
            }
        });
        match ready {
            Ok(how) => return Ok(format!("{target} {how} after {} ms", start.elapsed().as_millis())),
            Err(why) if start.elapsed() >= timeout => return Err(format!("{target} is not ready after {} s: {why}", timeout.as_secs())),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

// --- fake data -------------------------------------------------------------------------------------

const NAMES: [&str; 12] = ["An Nguyen", "Binh Tran", "Chi Le", "Dung Pham", "Giang Vo", "Ha Do", "Khoa Bui", "Lan Hoang", "Minh Dang", "Nga Ngo", "Phuc Vu", "Thao Ly"];
const WORDS: [&str; 12] = ["order", "invoice", "stock", "report", "customer", "payment", "ledger", "shipment", "refund", "quota", "branch", "audit"];

/// Deterministic for one seed, so a failing test can be run again with the same data.
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }
}

/// `fields` is `name:type[:min:max]` separated by commas; `format` is json, csv or sql.
pub fn fake(fields: &str, rows: usize, format: &str, table: &str, seed: u64) -> Result<String, String> {
    let word = |s: &str| !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut spec = Vec::new();
    for field in fields.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        let mut p = field.split(':');
        let (name, kind) = (p.next().unwrap_or(""), p.next().unwrap_or("word"));
        if !word(name) || !["id", "int", "bool", "name", "email", "word", "sentence", "date", "uuid"].contains(&kind) {
            return Err(format!("'{field}': use name:type with type id, int, bool, name, email, word, sentence, date or uuid"));
        }
        let low: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let high: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(1000);
        if high < low {
            return Err(format!("'{field}': the maximum is under the minimum"));
        }
        spec.push((name.to_string(), kind.to_string(), low, high));
    }
    if spec.is_empty() || spec.len() > 40 || rows == 0 || rows > 10_000 {
        return Err("give 1 to 40 fields and 1 to 10000 rows".into());
    }
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let data: Vec<Vec<Json>> = (0..rows)
        .map(|row| {
            spec.iter()
                .map(|(_, kind, low, high)| match kind.as_str() {
                    "id" => (row as i64 + 1).into(),
                    "int" => (low + rng.next((high - low) as u64 + 1) as i64).into(),
                    "bool" => (rng.next(2) == 0).into(),
                    "name" => NAMES[rng.next(12) as usize].into(),
                    "email" => format!("user{}@example.test", row + 1).as_str().into(),
                    "word" => WORDS[rng.next(12) as usize].into(),
                    "sentence" => format!("{} {} {}", WORDS[rng.next(12) as usize], WORDS[rng.next(12) as usize], WORDS[rng.next(12) as usize]).as_str().into(),
                    "date" => crate::clock::date_of_days(20_089 + rng.next(730) as i64).as_str().into(),
                    _ => format!("{:08x}-0000-4000-8000-{:012x}", rng.next(u32::MAX as u64), rng.next(1 << 48)).as_str().into(),
                })
                .collect()
        })
        .collect();
    let plain = |v: &Json| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    let names: Vec<&str> = spec.iter().map(|s| s.0.as_str()).collect();
    Ok(match format {
        "json" => Json::Arr(data.into_iter().map(|row| Json::Obj(names.iter().map(|n| n.to_string()).zip(row).collect())).collect()).pretty() + "\n",
        "csv" => names.join(",") + "\n" + &data.iter().map(|r| r.iter().map(plain).collect::<Vec<_>>().join(",") + "\n").collect::<String>(),
        "sql" => {
            if !word(table) {
                return Err("sql needs a table name of letters, digits and '_'".into());
            }
            data.iter()
                .map(|r| {
                    let values: Vec<String> = r.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), |s| format!("'{}'", s.replace('\'', "''")))).collect();
                    format!("INSERT INTO {table} ({}) VALUES ({});\n", names.join(", "), values.join(", "))
                })
                .collect()
        }
        _ => return Err("format is json, csv or sql".into()),
    })
}

// --- test reports ------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub struct Case {
    pub name: String,
    pub status: &'static str,
    pub ms: i64,
    pub message: String,
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#10;", " ").replace("&amp;", "&")
}

fn attr(tag: &str, name: &str) -> String {
    for quote in ['"', '\''] {
        let key = format!("{name}={quote}");
        let mut from = 0;
        while let Some(at) = tag[from..].find(&key).map(|i| i + from) {
            // `name=` must not match inside `classname=`
            if at == 0 || tag.as_bytes()[at - 1].is_ascii_whitespace() {
                let value = &tag[at + key.len()..];
                return unescape(value.split(quote).next().unwrap_or(""));
            }
            from = at + key.len();
        }
    }
    String::new()
}

/// The test cases of a JUnit XML report (Surefire, pytest, Jest, cargo-nextest, Swift, Go tools).
pub fn parse_junit(text: &str) -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut open = false;
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        // comments and CDATA may hold '<' that is not a tag
        let skip = [("<!--", "-->"), ("<![CDATA[", "]]>")].iter().find(|(a, _)| rest.starts_with(a));
        if let Some((_, end)) = skip {
            rest = rest.split_once(end).map_or("", |(_, r)| r);
            continue;
        }
        let mut quote = None;
        let Some(end) = rest.bytes().position(|b| match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
                false
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                }
                b == b'>'
            }
        }) else {
            break;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let name = tag.split([' ', '/', '\n', '\t', '\r']).find(|s| !s.is_empty()).unwrap_or("");
        match name {
            "testcase" if !tag.starts_with('/') => {
                let class = attr(tag, "classname");
                let own = attr(tag, "name");
                let ms = attr(tag, "time").parse::<f64>().map_or(0, |s| (s * 1000.0) as i64);
                cases.push(Case { name: if class.is_empty() { own } else { format!("{class}.{own}") }, status: "pass", ms, message: String::new() });
                open = !tag.ends_with('/');
            }
            "testcase" => open = false,
            "failure" | "error" | "skipped" if open && !tag.starts_with('/') => {
                if let Some(c) = cases.last_mut() {
                    c.status = if name == "skipped" { "skip" } else { "fail" };
                    c.message = attr(tag, "message").chars().take(300).collect();
                }
            }
            _ => {}
        }
    }
    cases
}

fn xml_files(path: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if path.is_file() {
        out.push(path.to_path_buf());
    } else if depth < 6 {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() || p.extension().is_some_and(|x| x == "xml") {
                xml_files(&p, out, depth + 1);
            }
        }
    }
}

fn tests_db(root: &Path) -> Result<Db, String> {
    let dir = root.join(".ai-sdlc");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::tracker::ignore(&dir, "tests.db");
    let db = Db::open(&dir.join("tests.db")).map_err(|e| e.0)?;
    db.exec_batch("CREATE TABLE IF NOT EXISTS result (id INTEGER PRIMARY KEY AUTOINCREMENT, ts TEXT NOT NULL, name TEXT NOT NULL, status TEXT NOT NULL, ms INTEGER NOT NULL)").map_err(|e| e.0)?;
    Ok(db)
}

/// Summary of the reports at `path`; `true` when something failed. `save` keeps the results for `flaky`.
pub fn test_report(root: &Path, path: &Path, save: bool) -> Result<(String, bool), String> {
    let mut files = Vec::new();
    xml_files(path, &mut files, 0);
    let mut cases = Vec::new();
    for f in &files {
        if f.metadata().map(|m| m.len()).unwrap_or(u64::MAX) <= 20_000_000 {
            cases.extend(parse_junit(&String::from_utf8_lossy(&std::fs::read(f).map_err(|e| format!("cannot read {}: {e}", f.display()))?)));
        }
    }
    if cases.is_empty() {
        return Err(format!("no JUnit test case under {}", path.display()));
    }
    let count = |s: &str| cases.iter().filter(|c| c.status == s).count();
    let mask = |s: &str| if crate::detect::scan(s).is_empty() { s.to_string() } else { "(holds a secret: hidden)".to_string() };
    let mut out = format!("{} tests: {} passed, {} failed, {} skipped, {:.1} s\n", cases.len(), count("pass"), count("fail"), count("skip"), cases.iter().map(|c| c.ms).sum::<i64>() as f64 / 1000.0);
    for c in cases.iter().filter(|c| c.status == "fail").take(30) {
        out.push_str(&format!("FAIL {}\n     {}\n", c.name, mask(&c.message)));
    }
    let mut slow: Vec<&Case> = cases.iter().collect();
    slow.sort_by_key(|c| std::cmp::Reverse(c.ms));
    out.push_str("slowest:\n");
    for c in slow.iter().take(5) {
        out.push_str(&format!("{:>8} ms  {}\n", c.ms, c.name));
    }
    if save {
        let db = tests_db(root)?;
        let now = crate::clock::now_utc();
        db.exec_batch("BEGIN IMMEDIATE").map_err(|e| e.0)?;
        for c in &cases {
            db.execute("INSERT INTO result (ts, name, status, ms) VALUES (?1,?2,?3,?4)", &[now.as_str().into(), mask(&c.name).into(), c.status.into(), c.ms.into()]).map_err(|e| e.0)?;
        }
        db.exec_batch("DELETE FROM result WHERE id <= (SELECT max(id) FROM result) - 200000; COMMIT").map_err(|e| e.0)?;
        out.push_str("saved to the history\n");
    }
    let failed = count("fail") > 0;
    Ok((out, failed))
}

/// Tests that both passed and failed within their last 20 saved results.
pub fn flaky(root: &Path) -> Result<String, String> {
    let db = tests_db(root)?;
    let rows = db
        .query(
            "SELECT name, sum(status = 'fail'), count(*) FROM (SELECT name, status, row_number() OVER (PARTITION BY name ORDER BY id DESC) AS n FROM result WHERE status <> 'skip') \
             WHERE n <= 20 GROUP BY name HAVING sum(status = 'fail') > 0 AND sum(status = 'pass') > 0 ORDER BY 2 DESC LIMIT 50",
            &[],
        )
        .map_err(|e| e.0)?;
    let mut out: String = rows.iter().map(|r| format!("{}/{} failed  {}\n", r[1].as_i64().unwrap_or(0), r[2].as_i64().unwrap_or(0), r[0].as_str().unwrap_or(""))).collect();
    out.push_str(&format!("{} flaky test(s)\n", rows.len()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Json {
        Json::parse(s).unwrap()
    }

    #[test]
    fn json_query_diff_and_contract() {
        let a = j(r#"{"a":{"b":[1,2]},"c":"x"}"#);
        assert_eq!(json_get(&a, "$.a.b[1]").unwrap().to_string(), "2");
        assert!(json_get(&a, "a.z").is_none());
        let d = json_diff(&a, &j(r#"{"a":{"b":[1,3]},"d":true}"#)).join("\n");
        assert!(d.contains("~ $.a.b[1]") && d.contains("- $.c") && d.contains("+ $.d"), "{d}");
        let schema = j(r#"{"type":"object","required":["id"],"properties":{"id":{"type":"integer","minimum":1},"tags":{"type":"array","items":{"type":"string"}}},"additionalProperties":false}"#);
        assert!(json_check(&j(r#"{"id":3,"tags":["a"]}"#), &schema).is_empty());
        let e = json_check(&j(r#"{"id":0,"tags":[1],"x":1}"#), &schema).join("\n");
        assert!(e.contains("minimum") && e.contains("$.tags[0]") && e.contains("'x' is not allowed"), "{e}");
        assert!(json_check(&j("1"), &j(r#"{"oneOf":[]}"#))[0].contains("not supported"), "an unknown rule never passes quietly");
    }

    #[test]
    fn encodings() {
        assert_eq!(kit("base64-decode", &kit("base64", "Xin chào").unwrap()).unwrap(), "Xin chào");
        assert_eq!(kit("time", "0").unwrap(), "1970-01-01T00:00:00.000Z");
        assert_eq!(kit("time", "1970-01-02T00:00:01Z").unwrap(), "86401");
        let uuid = kit("uuid", "").unwrap();
        assert_eq!((uuid.len(), &uuid[14..15]), (36, "4"));
        let jwt = format!("{}.{}.sig", crate::pg::b64_encode(br#"{"alg":"none"}"#).trim_end_matches('='), crate::pg::b64_encode(br#"{"sub":"a"}"#).trim_end_matches('='));
        assert!(kit("jwt", &jwt).unwrap().contains("CHƯA được kiểm"));
        assert!(kit("rot13", "x").is_err());
    }

    #[test]
    fn waiting_is_local_unless_asked() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap().to_string();
        assert!(wait_for(&at, Duration::from_secs(2), false).unwrap().contains("accepts"));
        assert!(wait_for("example.com:80", Duration::from_secs(1), false).unwrap_err().contains("--allow-remote"));
        drop(listener);
        assert!(wait_for(&at, Duration::from_millis(300), false).is_err());
    }

    #[test]
    fn fake_data_is_the_same_for_one_seed() {
        let a = fake("id:id,who:name,n:int:5:5,mail:email", 3, "csv", "", 7).unwrap();
        assert_eq!(a, fake("id:id,who:name,n:int:5:5,mail:email", 3, "csv", "", 7).unwrap());
        assert!(a.starts_with("id,who,n,mail\n1,") && a.contains(",5,user3@example.test"), "{a}");
        assert!(fake("n:int", 1, "sql", "t; drop", 1).is_err());
        assert!(fake("x:blob", 1, "json", "", 1).is_err());
        assert!(fake("n:int:9:1", 1, "json", "", 1).is_err());
    }

    #[test]
    fn junit_reports_and_flaky_tests() {
        let xml = |fail: bool| format!("<?xml version=\"1.0\"?><testsuites><testsuite><!-- <testcase name=\"no\"/> --><testcase classname=\"a.B\" name=\"ok\" time=\"0.5\"/><testcase name=\"pay\" classname=\"a.B\" time=\"0.1\">{}</testcase></testsuite></testsuites>", if fail { "<failure message=\"expected &lt;1&gt;\">x</failure>" } else { "<system-out><![CDATA[<failure/>]]></system-out>" });
        let cases = parse_junit(&xml(true));
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[1], Case { name: "a.B.pay".into(), status: "fail", ms: 100, message: "expected <1>".into() });
        let dir = std::env::temp_dir().join(format!("aisdlc-junit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for fail in [true, false] {
            std::fs::write(dir.join("r.xml"), xml(fail)).unwrap();
            let (text, failed) = test_report(&dir, &dir.join("r.xml"), true).unwrap();
            assert_eq!(failed, fail, "{text}");
        }
        assert!(flaky(&dir).unwrap().contains("1/2 failed  a.B.pay"));
    }
}
