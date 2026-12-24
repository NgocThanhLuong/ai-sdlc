//! `aisdlc trace`: receives OpenTelemetry traces (OTLP over HTTP, `POST /v1/traces`, in JSON or protobuf),
//! keeps the spans in `.ai-sdlc/trace.db` and draws the waterfall of one trace. The `trace_id` is the same one
//! `aisdlc logs` searches by, so a slow trace leads to its log lines. The protobuf reader is hand-written and
//! reads only what a span needs; everything else in the message is skipped. Not supported: gzip bodies and
//! requests over 1 MB (lower the batch size of the exporter).
use crate::json::Json;
use crate::sqlite::{Db, Error, Result, Value};
use crate::web::{Request, Response};
use std::path::Path;

const KEEP: i64 = 50_000;
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS span (id INTEGER PRIMARY KEY AUTOINCREMENT, trace_id TEXT NOT NULL, span_id TEXT NOT NULL, parent_id TEXT NOT NULL, service TEXT NOT NULL, name TEXT NOT NULL, kind INTEGER NOT NULL, start_ns INTEGER NOT NULL, end_ns INTEGER NOT NULL, status INTEGER NOT NULL, message TEXT NOT NULL, attrs TEXT NOT NULL);\
CREATE INDEX IF NOT EXISTS span_trace ON span (trace_id);";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub trace_id: String,
    pub span_id: String,
    pub parent_id: String,
    pub service: String,
    pub name: String,
    pub kind: i64,
    pub start_ns: i64,
    pub end_ns: i64,
    /// 0 unset, 1 ok, 2 error
    pub status: i64,
    pub message: String,
    pub attrs: String,
}

pub fn open(root: &Path) -> Result<Db> {
    let dir = root.join(".ai-sdlc");
    std::fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
    let ignore = dir.join(".gitignore");
    let current = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !current.contains("trace.db") {
        let _ = std::fs::write(&ignore, format!("{current}{}trace.db\ntrace.db-wal\ntrace.db-shm\n", if current.is_empty() || current.ends_with('\n') { "" } else { "\n" }));
    }
    open_at(&dir.join("trace.db"))
}

pub fn open_at(path: &Path) -> Result<Db> {
    let db = Db::open(path)?;
    db.exec_batch(SCHEMA)?;
    Ok(db)
}

// --- protobuf ------------------------------------------------------------------------------------------

enum Wire<'a> {
    Varint(u64),
    Fixed64(u64),
    Len(&'a [u8]),
    Skip,
}

struct Pb<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Pb<'a> {
    fn varint(&mut self) -> Result<u64> {
        let (mut v, mut shift) = (0u64, 0);
        loop {
            let byte = *self.b.get(self.i).ok_or_else(|| Error("protobuf ends inside a number".into()))?;
            self.i += 1;
            if shift >= 64 {
                return Err(Error("protobuf number too long".into()));
            }
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.i.checked_add(n).filter(|e| *e <= self.b.len()).ok_or_else(|| Error("protobuf field runs past the end".into()))?;
        let s = &self.b[self.i..end];
        self.i = end;
        Ok(s)
    }

    /// The next field: its number and value; `None` at the end.
    fn next(&mut self) -> Result<Option<(u32, Wire<'a>)>> {
        if self.i >= self.b.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let field = (key >> 3) as u32;
        Ok(Some((
            field,
            match key & 7 {
                0 => Wire::Varint(self.varint()?),
                1 => Wire::Fixed64(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| Error("short fixed64".into()))?)),
                2 => {
                    let n = self.varint()? as usize;
                    Wire::Len(self.take(n)?)
                }
                5 => {
                    self.take(4)?;
                    Wire::Skip
                }
                t => return Err(Error(format!("protobuf wire type {t} is not supported"))),
            },
        )))
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `key=value` of one `KeyValue` message.
fn key_value(b: &[u8]) -> Result<(String, String)> {
    let (mut key, mut val) = (String::new(), String::new());
    let mut p = Pb { b, i: 0 };
    while let Some((f, w)) = p.next()? {
        match (f, w) {
            (1, Wire::Len(k)) => key = text(k),
            (2, Wire::Len(any)) => {
                let mut q = Pb { b: any, i: 0 };
                while let Some((f, w)) = q.next()? {
                    match (f, w) {
                        (1, Wire::Len(s)) => val = text(s),
                        (2, Wire::Varint(v)) => val = (v != 0).to_string(),
                        (3, Wire::Varint(v)) => val = (v as i64).to_string(),
                        (4, Wire::Fixed64(v)) => val = f64::from_bits(v).to_string(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok((key, val))
}

fn attrs_text(list: &[(String, String)]) -> String {
    list.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
}

fn pb_span(b: &[u8], service: &str) -> Result<Span> {
    let mut s = Span { service: service.to_string(), ..Span::default() };
    let mut attrs = Vec::new();
    let mut p = Pb { b, i: 0 };
    while let Some((f, w)) = p.next()? {
        match (f, w) {
            (1, Wire::Len(x)) => s.trace_id = hex(x),
            (2, Wire::Len(x)) => s.span_id = hex(x),
            (4, Wire::Len(x)) => s.parent_id = hex(x),
            (5, Wire::Len(x)) => s.name = text(x),
            (6, Wire::Varint(v)) => s.kind = v as i64,
            (7, Wire::Fixed64(v)) => s.start_ns = v as i64,
            (8, Wire::Fixed64(v)) => s.end_ns = v as i64,
            (9, Wire::Len(x)) => attrs.push(key_value(x)?),
            (15, Wire::Len(st)) => {
                let mut q = Pb { b: st, i: 0 };
                while let Some((f, w)) = q.next()? {
                    match (f, w) {
                        (2, Wire::Len(m)) => s.message = text(m),
                        (3, Wire::Varint(c)) => s.status = c as i64,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    s.attrs = attrs_text(&attrs);
    Ok(s)
}

/// An `ExportTraceServiceRequest` in protobuf.
pub fn parse_protobuf(b: &[u8]) -> Result<Vec<Span>> {
    let mut spans = Vec::new();
    let mut top = Pb { b, i: 0 };
    while let Some((f, w)) = top.next()? {
        let (1, Wire::Len(rs)) = (f, w) else { continue };
        let (mut service, mut scopes) = (String::new(), Vec::new());
        let mut p = Pb { b: rs, i: 0 };
        while let Some((f, w)) = p.next()? {
            match (f, w) {
                (1, Wire::Len(res)) => {
                    let mut q = Pb { b: res, i: 0 };
                    while let Some((f, w)) = q.next()? {
                        if let (1, Wire::Len(kv)) = (f, w) {
                            let (k, v) = key_value(kv)?;
                            if k == "service.name" {
                                service = v;
                            }
                        }
                    }
                }
                (2, Wire::Len(ss)) => scopes.push(ss),
                _ => {}
            }
        }
        for ss in scopes {
            let mut q = Pb { b: ss, i: 0 };
            while let Some((f, w)) = q.next()? {
                if let (2, Wire::Len(sp)) = (f, w) {
                    spans.push(pb_span(sp, &service)?);
                }
            }
        }
    }
    Ok(spans)
}

// --- JSON ----------------------------------------------------------------------------------------------

fn j_str(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

fn j_int(j: &Json, k: &str) -> i64 {
    match j.get(k) {
        Some(Json::Str(s)) => s.parse().unwrap_or(0),
        Some(Json::Num(n)) => *n as i64, // a JSON number loses digits above 2^53: OTLP sends nanoseconds as strings
        _ => 0,
    }
}

fn j_attrs(j: Option<&Json>) -> Vec<(String, String)> {
    j.and_then(Json::as_array).unwrap_or(&[]).iter().map(|kv| {
        let v = kv.get("value");
        let val = v.and_then(|v| v.get("stringValue").and_then(Json::as_str).map(str::to_string).or_else(|| v.get("intValue").map(|x| match x { Json::Str(s) => s.clone(), Json::Num(n) => (*n as i64).to_string(), _ => String::new() })).or_else(|| v.get("boolValue").and_then(Json::as_bool).map(|b| b.to_string())).or_else(|| v.get("doubleValue").map(|x| match x { Json::Num(n) => n.to_string(), _ => String::new() })));
        (j_str(kv, "key"), val.unwrap_or_default())
    }).collect()
}

/// An `ExportTraceServiceRequest` in OTLP JSON (ids are hex strings).
pub fn parse_json(text: &str) -> Result<Vec<Span>> {
    let doc = Json::parse(text).map_err(Error)?;
    let mut spans = Vec::new();
    for rs in doc.get("resourceSpans").and_then(Json::as_array).unwrap_or(&[]) {
        let service = j_attrs(rs.get("resource").and_then(|r| r.get("attributes"))).into_iter().find(|(k, _)| k == "service.name").map(|(_, v)| v).unwrap_or_default();
        for ss in rs.get("scopeSpans").and_then(Json::as_array).unwrap_or(&[]) {
            for sp in ss.get("spans").and_then(Json::as_array).unwrap_or(&[]) {
                let status = sp.get("status");
                spans.push(Span {
                    trace_id: j_str(sp, "traceId").to_lowercase(),
                    span_id: j_str(sp, "spanId").to_lowercase(),
                    parent_id: j_str(sp, "parentSpanId").to_lowercase(),
                    service: service.clone(),
                    name: j_str(sp, "name"),
                    kind: j_int(sp, "kind"),
                    start_ns: j_int(sp, "startTimeUnixNano"),
                    end_ns: j_int(sp, "endTimeUnixNano"),
                    status: status.map_or(0, |s| j_int(s, "code")),
                    message: status.map(|s| j_str(s, "message")).unwrap_or_default(),
                    attrs: attrs_text(&j_attrs(sp.get("attributes"))),
                });
            }
        }
    }
    Ok(spans)
}

// --- storage and views ---------------------------------------------------------------------------------

pub fn insert(db: &Db, spans: &[Span]) -> Result<()> {
    db.exec_batch("BEGIN IMMEDIATE")?;
    let done = (|| {
        for s in spans.iter().filter(|s| !s.trace_id.is_empty() && !s.span_id.is_empty()) {
            db.execute(
                "INSERT INTO span (trace_id, span_id, parent_id, service, name, kind, start_ns, end_ns, status, message, attrs) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                &[s.trace_id.as_str().into(), s.span_id.as_str().into(), s.parent_id.as_str().into(), s.service.as_str().into(), s.name.as_str().into(), s.kind.into(), s.start_ns.into(), s.end_ns.into(), s.status.into(), s.message.as_str().into(), s.attrs.as_str().into()],
            )?;
        }
        db.execute("DELETE FROM span WHERE id <= (SELECT COALESCE(MAX(id), 0) FROM span) - ?1", &[KEEP.into()]).map(|_| ())
    })();
    db.exec_batch(if done.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    done
}

fn span_of(r: &[Value]) -> Span {
    let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
    let n = |i: usize| r[i].as_i64().unwrap_or(0);
    Span { trace_id: s(0), span_id: s(1), parent_id: s(2), service: s(3), name: s(4), kind: n(5), start_ns: n(6), end_ns: n(7), status: n(8), message: s(9), attrs: s(10) }
}

const COLS: &str = "trace_id, span_id, parent_id, service, name, kind, start_ns, end_ns, status, message, attrs";

pub fn spans_of(db: &Db, trace: &str) -> Result<Vec<Span>> {
    Ok(db.query(&format!("SELECT {COLS} FROM span WHERE trace_id = ?1 ORDER BY start_ns, id"), &[trace.to_lowercase().into()])?.iter().map(|r| span_of(r)).collect())
}

#[derive(Debug, PartialEq)]
pub struct Summary {
    pub trace_id: String,
    pub root: String,
    pub service: String,
    pub spans: i64,
    pub errors: i64,
    pub start_ns: i64,
    pub ms: f64,
}

/// The newest traces: root span (the one without a parent, else the first), size, errors, duration.
pub fn recent(db: &Db, limit: usize, service: &str, only_errors: bool) -> Result<Vec<Summary>> {
    let ids = db.query("SELECT trace_id, MAX(id) m FROM span GROUP BY trace_id ORDER BY m DESC LIMIT 500", &[])?;
    let mut out = Vec::new();
    for id in ids.iter().filter_map(|r| r[0].as_str()) {
        let spans = spans_of(db, id)?;
        let root = spans.iter().find(|s| s.parent_id.is_empty()).or(spans.first()).cloned().unwrap_or_default();
        let errors = spans.iter().filter(|s| s.status == 2).count() as i64;
        if (!service.is_empty() && !spans.iter().any(|s| s.service == service)) || (only_errors && errors == 0) {
            continue;
        }
        let (first, last) = (spans.iter().map(|s| s.start_ns).min().unwrap_or(0), spans.iter().map(|s| s.end_ns).max().unwrap_or(0));
        out.push(Summary { trace_id: id.to_string(), root: root.name, service: root.service, spans: spans.len() as i64, errors, start_ns: first, ms: (last - first).max(0) as f64 / 1e6 });
        if out.len() >= limit.clamp(1, 200) {
            break;
        }
    }
    Ok(out)
}

/// The waterfall of one trace: spans in tree order, indented by depth, with a bar scaled to the whole trace.
pub fn waterfall(spans: &[Span]) -> String {
    if spans.is_empty() {
        return String::new();
    }
    let first = spans.iter().map(|s| s.start_ns).min().unwrap_or(0);
    let total = (spans.iter().map(|s| s.end_ns).max().unwrap_or(first) - first).max(1);
    let mut order: Vec<(usize, &Span)> = Vec::new();
    fn walk<'a>(spans: &'a [Span], parent: &str, depth: usize, seen: &mut Vec<&'a str>, out: &mut Vec<(usize, &'a Span)>) {
        for s in spans.iter().filter(|s| s.parent_id == parent) {
            if seen.contains(&s.span_id.as_str()) || depth > 64 {
                continue; // a loop in the data, or absurdly deep
            }
            seen.push(&s.span_id);
            out.push((depth, s));
            walk(spans, &s.span_id, depth + 1, seen, out);
        }
    }
    let ids: Vec<&str> = spans.iter().map(|s| s.span_id.as_str()).collect();
    let mut seen = Vec::new();
    for root in spans.iter().filter(|s| s.parent_id.is_empty() || !ids.contains(&s.parent_id.as_str())) {
        if !seen.contains(&root.span_id.as_str()) {
            seen.push(&root.span_id);
            order.push((0, root));
            walk(spans, &root.span_id, 1, &mut seen, &mut order);
        }
    }
    let mut out = String::new();
    for (depth, s) in order {
        let (from, len) = (((s.start_ns - first).max(0) * 40 / total) as usize, (((s.end_ns - s.start_ns).max(0) * 40 / total) as usize).max(1));
        let bar: String = (0..40).map(|i| if i >= from && i < from + len { '#' } else { '.' }).collect();
        out.push_str(&format!("{:>9.1} ms {:>9.1} ms  {bar}  {}{} [{}]{}\n", (s.start_ns - first) as f64 / 1e6, (s.end_ns - s.start_ns).max(0) as f64 / 1e6, "  ".repeat(depth), s.name, s.service, if s.status == 2 { format!("  ERROR {}", s.message) } else { String::new() }));
    }
    out
}

// --- the OTLP endpoint ---------------------------------------------------------------------------------

pub fn handle(db_path: &Path, r: &Request) -> Response {
    if r.path != "/v1/traces" {
        return Response::new(404, "text/plain", "only POST /v1/traces is served here");
    }
    if r.method != "POST" {
        return Response::new(405, "text/plain", "POST only");
    }
    if r.header("content-encoding").is_some_and(|e| !e.eq_ignore_ascii_case("identity")) {
        return Response::new(415, "text/plain", "compressed bodies are not supported: set the exporter compression to none");
    }
    let json = r.header("content-type").is_some_and(|c| c.starts_with("application/json"));
    let parsed = if json { parse_json(&String::from_utf8_lossy(&r.body)) } else { parse_protobuf(&r.body) };
    match parsed.and_then(|spans| open_at(db_path).and_then(|db| insert(&db, &spans))) {
        Ok(()) if json => Response::new(200, "application/json", "{}"),
        Ok(()) => Response::new(200, "application/x-protobuf", Vec::new()),
        Err(e) => Response::new(400, "text/plain", format!("bad OTLP request: {e}")),
    }
}

#[cfg(test)]
mod tests;
