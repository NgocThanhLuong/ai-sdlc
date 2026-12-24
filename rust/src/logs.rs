//! `aisdlc logs`: central logs for local development (docs/roadmap.md section 8). Lines come from
//! `docker logs` of every container (or from a file or stdin), are split into level, message and trace id
//! (JSON logs and plain text), stored in `.ai-sdlc/logs.db` with a retention limit, and searched by text,
//! container, level, time and `trace_id`. Secrets are masked before anything is stored.
use crate::detect;
use crate::json::Json;
use crate::sqlite::{Db, Error, Result, Value};
use std::path::Path;

pub const SCHEMA: &str = "\
PRAGMA journal_mode=WAL;\
CREATE TABLE IF NOT EXISTS log (id INTEGER PRIMARY KEY AUTOINCREMENT, ts TEXT NOT NULL, container TEXT NOT NULL, level TEXT NOT NULL, message TEXT NOT NULL, trace_id TEXT NOT NULL, fingerprint TEXT NOT NULL, raw TEXT NOT NULL);\
CREATE INDEX IF NOT EXISTS log_ts ON log (ts);\
CREATE INDEX IF NOT EXISTS log_trace ON log (trace_id);\
CREATE INDEX IF NOT EXISTS log_container ON log (container, ts);";

const MAX_MESSAGE: usize = 4000;
const MAX_RAW: usize = 8000;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub ts: String,
    pub container: String,
    pub level: String,
    pub message: String,
    pub trace_id: String,
    pub raw: String,
}

fn mask(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for f in detect::scan(text) {
        if f.start < at {
            continue;
        }
        out.push_str(&text[at..f.start]);
        out.push_str("***");
        at = f.end;
    }
    out.push_str(&text[at..]);
    out
}

fn cut(s: &str, max: usize) -> String {
    let mut end = max.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

pub fn normalize_level(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "err" | "error" | "severe" | "fatal" | "critical" | "crit" | "panic" | "emerg" | "alert" => "error",
        "warn" | "warning" => "warn",
        "info" | "information" | "notice" => "info",
        "debug" | "trace" | "fine" | "finer" | "finest" | "verbose" => "debug",
        _ => "info",
    }
    .to_string()
}

fn guess_level(line: &str) -> String {
    let head: String = line.chars().take(160).collect();
    let up = head.to_ascii_uppercase();
    for (word, level) in [("FATAL", "error"), ("ERROR", "error"), ("EXCEPTION", "error"), ("TRACEBACK", "error"), ("PANIC", "error"), ("WARN", "warn"), ("DEBUG", "debug"), ("INFO", "info")] {
        if up.contains(word) {
            return level.to_string();
        }
    }
    "info".to_string()
}

const TRACE_KEYS: [&str; 8] = ["trace_id", "traceid", "trace.id", "x_request_id", "x-request-id", "request_id", "correlation_id", "dd.trace_id"];

fn trace_in_json(j: &Json) -> Option<String> {
    let Json::Obj(items) = j else { return None };
    for (k, v) in items {
        if TRACE_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
            if let Some(s) = v.as_str().filter(|s| !s.is_empty()).map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string())) {
                return Some(s);
            }
        }
    }
    items.iter().filter(|(k, _)| ["mdc", "context", "extra", "fields", "labels"].contains(&k.as_str())).find_map(|(_, v)| trace_in_json(v))
}

/// `trace_id=abc`, `trace_id: abc`, `"traceId":"abc"`, `[trace=abc]` in plain text.
fn trace_in_text(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    for key in ["trace_id", "traceid", "trace-id", "request_id", "x-request-id"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(key) {
            let after = &line[from + i + key.len()..];
            let value: String = after.trim_start_matches(['=', ':', '"', '\'', ' ', ']']).chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            if value.len() >= 6 {
                return Some(value);
            }
            from += i + key.len();
        }
    }
    None
}

/// Split one `docker logs --timestamps` line (or a bare line) into an entry. `now` is used when the line has no timestamp.
pub fn parse_line(container: &str, line: &str, now: &str) -> Entry {
    let line = line.trim_end_matches(['\r', '\n']);
    let (ts, body) = match line.split_once(' ') {
        Some((t, rest)) if t.len() >= 20 && t.as_bytes()[4] == b'-' && t.as_bytes()[10] == b'T' && t.ends_with('Z') => (cut(t, 24).trim_end_matches('Z').to_string() + "Z", rest),
        _ => (now.to_string(), line),
    };
    let ts = if ts.len() > 24 { format!("{}Z", &ts[..23]) } else { ts }; // keep milliseconds: sorts as text
    let (mut level, mut message, mut trace) = (String::new(), body.to_string(), String::new());
    if body.trim_start().starts_with('{') {
        if let Ok(j @ Json::Obj(_)) = Json::parse(body.trim()) {
            let pick = |keys: &[&str]| keys.iter().find_map(|k| j.get(k).and_then(Json::as_str)).map(str::to_string);
            level = pick(&["level", "severity", "lvl", "log.level", "levelname"]).map(|l| normalize_level(&l)).unwrap_or_default();
            if let Some(m) = pick(&["message", "msg", "log", "event"]) {
                message = m;
            }
            trace = trace_in_json(&j).unwrap_or_default();
        }
    }
    if level.is_empty() {
        level = guess_level(&message);
    }
    if trace.is_empty() {
        trace = trace_in_text(body).unwrap_or_default();
    }
    Entry { ts, container: container.to_string(), level, message: cut(&mask(&message), MAX_MESSAGE), trace_id: trace, raw: cut(&mask(body), MAX_RAW) }
}

/// The line without a leading docker timestamp.
fn strip_ts(line: &str) -> &str {
    match line.split_once(' ') {
        Some((t, rest)) if t.len() >= 20 && t.ends_with('Z') && t.as_bytes()[4] == b'-' => rest,
        _ => line,
    }
}

fn is_continuation(line: &str) -> bool {
    let body = strip_ts(line);
    body.starts_with([' ', '\t']) || body.starts_with("Caused by:") || body.starts_with("... ") || body.starts_with("Traceback (most recent")
}

/// Parse a batch; stack trace lines are folded into the entry before them.
pub fn parse_batch(container: &str, lines: &[String], now: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for l in lines.iter().filter(|l| !l.trim().is_empty()) {
        if is_continuation(l) && !out.is_empty() {
            let last = out.last_mut().unwrap_or_else(|| unreachable!());
            let extra = mask(strip_ts(l).trim_end());
            if last.message.len() + extra.len() < MAX_MESSAGE {
                last.message.push('\n');
                last.message.push_str(&extra);
            }
            if last.level == "info" {
                last.level = guess_level(&last.message);
            }
        } else {
            out.push(parse_line(container, l, now));
        }
    }
    out
}

/// The same problem logged twice (different ids, numbers, times) gets the same fingerprint:
/// numbers, UUIDs and long hex strings become `#`.
pub fn fingerprint(message: &str) -> String {
    let first: String = message.lines().next().unwrap_or("").chars().take(200).collect();
    let mut out = String::new();
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if token.is_empty() {
            return;
        }
        let digits = token.chars().any(|c| c.is_ascii_digit());
        let numeric = token.chars().all(|c| c.is_ascii_digit() || c == '-');
        let hex = token.len() >= 8 && token.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        out.push_str(&if digits && (numeric || hex) { "#".to_string() } else { token.to_lowercase() });
        token.clear();
    };
    for c in first.chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            token.push(c);
        } else {
            flush(&mut token, &mut out);
            out.push(c);
        }
    }
    flush(&mut token, &mut out);
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}

pub fn parse_duration(s: &str) -> Result<i64> {
    let s = s.trim();
    let (n, unit) = s.split_at(s.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| Error(format!("'{s}' is not a duration like 90s, 10m, 2h, 1d")))?;
    let mult = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err(Error(format!("'{s}' is not a duration like 90s, 10m, 2h, 1d"))),
    };
    Ok(n * mult)
}

pub fn ago(secs: i64) -> String {
    crate::clock::format_utc(crate::util::now_secs() - secs, 0)
}

#[derive(Default, Debug)]
pub struct Query {
    pub text: Vec<String>,
    pub container: Option<String>,
    pub level: Option<String>,
    pub trace: Option<String>,
    pub since: Option<String>,
    pub after_id: Option<i64>,
    pub limit: usize,
}

#[derive(Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub entry: Entry,
}

#[derive(Debug)]
pub struct ErrorGroup {
    pub fingerprint: String,
    pub count: i64,
    pub last: String,
    pub example: String,
    pub containers: String,
}

pub struct Store {
    db: Db,
}

impl Store {
    pub fn open(root: &Path) -> Result<Store> {
        let dir = root.join(".ai-sdlc");
        std::fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
        let ignore = dir.join(".gitignore");
        let current = std::fs::read_to_string(&ignore).unwrap_or_default();
        if !current.contains("logs.db") {
            let _ = std::fs::write(&ignore, format!("{current}{}logs.db\nlogs.db-wal\nlogs.db-shm\n", if current.is_empty() || current.ends_with('\n') { "" } else { "\n" }));
        }
        Store::open_at(&dir.join("logs.db"))
    }

    pub fn open_at(path: &Path) -> Result<Store> {
        let db = Db::open(path)?;
        db.exec_batch(SCHEMA)?;
        Ok(Store { db })
    }

    pub fn insert_all(&self, entries: &[Entry]) -> Result<()> {
        self.db.exec_batch("BEGIN IMMEDIATE")?;
        for e in entries {
            let r = self.db.execute(
                "INSERT INTO log (ts, container, level, message, trace_id, fingerprint, raw) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                &[e.ts.as_str().into(), e.container.as_str().into(), e.level.as_str().into(), e.message.as_str().into(), e.trace_id.as_str().into(), fingerprint(&e.message).into(), e.raw.as_str().into()],
            );
            if let Err(err) = r {
                let _ = self.db.exec_batch("ROLLBACK");
                return Err(err);
            }
        }
        self.db.exec_batch("COMMIT")
    }

    pub fn search(&self, q: &Query) -> Result<Vec<Row>> {
        let mut sql = String::from("SELECT id, ts, container, level, message, trace_id, raw FROM log WHERE 1=1");
        let mut p: Vec<Value> = Vec::new();
        let mut add = |clause: &str, v: Value, sql: &mut String| {
            p.push(v);
            sql.push_str(&format!(" AND {clause}?{}", p.len()));
        };
        for t in &q.text {
            add("lower(message) LIKE ", format!("%{}%", t.to_lowercase().replace(['%', '_'], "")).into(), &mut sql);
        }
        if let Some(c) = &q.container {
            add("container = ", c.as_str().into(), &mut sql);
        }
        if let Some(l) = &q.level {
            add("level = ", normalize_level(l).into(), &mut sql);
        }
        if let Some(t) = &q.trace {
            add("trace_id = ", t.as_str().into(), &mut sql);
        }
        if let Some(s) = &q.since {
            add("ts >= ", s.as_str().into(), &mut sql);
        }
        if let Some(id) = q.after_id {
            add("id > ", id.into(), &mut sql);
        }
        let limit = if q.limit == 0 { 100 } else { q.limit.min(5000) } as i64;
        // newest first, except when following (after_id), which wants the order they arrived in
        sql.push_str(if q.after_id.is_some() { " ORDER BY id ASC" } else { " ORDER BY ts DESC, id DESC" });
        p.push(limit.into());
        sql.push_str(&format!(" LIMIT ?{}", p.len()));
        let rows = self.db.query(&sql, &p)?;
        Ok(rows.iter().map(|r| row(r)).collect())
    }

    /// Every line with this trace id, oldest first, across containers.
    pub fn trace(&self, id: &str) -> Result<Vec<Row>> {
        let rows = self.db.query("SELECT id, ts, container, level, message, trace_id, raw FROM log WHERE trace_id = ?1 ORDER BY ts ASC, id ASC LIMIT 5000", &[id.into()])?;
        Ok(rows.iter().map(|r| row(r)).collect())
    }

    /// Error lines grouped by fingerprint.
    pub fn errors(&self, since: &str) -> Result<Vec<ErrorGroup>> {
        let rows = self.db.query(
            "SELECT fingerprint, count(*), max(ts), (SELECT message FROM log l2 WHERE l2.fingerprint = l.fingerprint AND l2.level = 'error' ORDER BY id DESC LIMIT 1), group_concat(DISTINCT container) FROM log l WHERE level = 'error' AND ts >= ?1 GROUP BY fingerprint ORDER BY count(*) DESC, max(ts) DESC LIMIT 50",
            &[since.into()],
        )?;
        Ok(rows.iter().map(|r| ErrorGroup { fingerprint: r[0].as_str().unwrap_or("").into(), count: r[1].as_i64().unwrap_or(0), last: r[2].as_str().unwrap_or("").into(), example: r[3].as_str().unwrap_or("").lines().next().unwrap_or("").into(), containers: r[4].as_str().unwrap_or("").into() }).collect())
    }

    pub fn count(&self) -> Result<i64> {
        Ok(self.db.query("SELECT count(*) FROM log", &[])?[0][0].as_i64().unwrap_or(0))
    }

    pub fn containers(&self) -> Result<Vec<(String, i64)>> {
        let rows = self.db.query("SELECT container, count(*) FROM log GROUP BY container ORDER BY container", &[])?;
        Ok(rows.iter().map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_i64().unwrap_or(0))).collect())
    }

    /// The newest stored time of each container, so a restart does not store the same lines again.
    pub fn last_times(&self) -> Result<Vec<(String, String)>> {
        let rows = self.db.query("SELECT container, max(ts) FROM log GROUP BY container", &[])?;
        Ok(rows.iter().map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_str().unwrap_or("").to_string())).collect())
    }

    /// Delete lines older than `before` (a timestamp) and, beyond that, the oldest ones over `max_rows`.
    pub fn purge(&self, before: &str, max_rows: i64) -> Result<usize> {
        let a = self.db.execute("DELETE FROM log WHERE ts < ?1", &[before.into()])?;
        let b = self.db.execute("DELETE FROM log WHERE id <= (SELECT id FROM log ORDER BY id DESC LIMIT 1 OFFSET ?1)", &[max_rows.max(1).into()])?;
        Ok(a + b)
    }
}

fn row(r: &[Value]) -> Row {
    let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
    Row { id: r[0].as_i64().unwrap_or(0), entry: Entry { ts: s(1), container: s(2), level: s(3), message: s(4), trace_id: s(5), raw: s(6) } }
}

// --- collecting from docker --------------------------------------------------------------------------

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub fn docker_program() -> String {
    std::env::var("AISDLC_DOCKER").unwrap_or_else(|_| "docker".into())
}

/// What reaches the shell of another machine, so only characters no shell reads as syntax.
fn remote_safe(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-@:+".contains(c))
}

/// `docker ...` here, or `ssh host docker ...`. SSH uses the user's keys and never prompts for a password.
fn docker_command(docker: &str, ssh: Option<&str>) -> Result<Command> {
    let Some(host) = ssh else { return Ok(Command::new(docker)) };
    if !remote_safe(host) || host.contains([':', '+']) {
        return Err(Error("--ssh takes user@host or a host of your ssh config".into()));
    }
    let mut c = Command::new(std::env::var("AISDLC_SSH").unwrap_or_else(|_| "ssh".into()));
    c.args(["-o", "BatchMode=yes", "--", host, "docker"]);
    Ok(c)
}

/// Names of running containers whose name starts with one of `prefixes` (all when empty).
pub fn list_containers(docker: &str, ssh: Option<&str>, prefixes: &[String]) -> Result<Vec<String>> {
    let format = if ssh.is_some() { "'{{.Names}}'" } else { "{{.Names}}" };
    let out = docker_command(docker, ssh)?.args(["ps", "--format", format]).output().map_err(|e| Error(format!("cannot run {docker}: {e}")))?;
    if !out.status.success() {
        return Err(Error(format!("docker ps failed: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|n| !n.is_empty() && (ssh.is_none() || remote_safe(n)) && (prefixes.is_empty() || prefixes.iter().any(|p| n.starts_with(p.as_str())))).map(str::to_string).collect())
}

pub struct Collect<'a> {
    pub docker: &'a str,
    /// read the containers of this machine over SSH; their lines are stored as `name@host`
    pub ssh: Option<&'a str>,
    pub prefixes: &'a [String],
    pub since: &'a str,
    pub follow: bool,
    pub max_age_secs: i64,
    pub max_rows: i64,
}

/// Read the logs of every matching container into the store. Without `follow` it ends when every
/// `docker logs` ends. Returns the number of lines stored.
pub fn collect(root: &Path, c: &Collect, stop: &AtomicBool) -> Result<usize> {
    let store = Store::open(root)?;
    let mut last: HashMap<String, String> = store.last_times()?.into_iter().collect();
    let (tx, rx) = mpsc::channel::<(String, String)>();
    let live = Arc::new(AtomicUsize::new(0));
    let mut started: Vec<String> = Vec::new();
    let mut stored = 0;
    let mut pending: HashMap<String, Vec<String>> = HashMap::new();
    let (mut last_flush, mut last_purge, mut last_scan) = (Instant::now(), Instant::now(), Instant::now() - Duration::from_secs(3600));
    loop {
        if (last_scan.elapsed() > Duration::from_secs(10) && c.follow || started.is_empty()) && !stop.load(Ordering::Relaxed) {
            last_scan = Instant::now();
            for container in list_containers(c.docker, c.ssh, c.prefixes)? {
                let name = match c.ssh {
                    Some(host) => format!("{container}@{}", host.rsplit('@').next().unwrap_or(host)),
                    None => container.clone(),
                };
                if started.contains(&name) {
                    continue;
                }
                started.push(name.clone());
                let since = last.get(&name).cloned().unwrap_or_else(|| c.since.to_string());
                if c.ssh.is_some() && !remote_safe(&since) {
                    return Err(Error(format!("unusable --since '{since}' for a remote host")));
                }
                let mut cmd = docker_command(c.docker, c.ssh)?;
                cmd.args(["logs", "--timestamps", "--since", &since]);
                if c.follow {
                    cmd.arg("-f");
                }
                let mut child = cmd.arg(&container).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).spawn().map_err(|e| Error(format!("cannot run {}: {e}", c.docker)))?;
                let (out, err) = (child.stdout.take(), child.stderr.take());
                for pipe in [out.map(|o| Box::new(o) as Box<dyn std::io::Read + Send>), err.map(|e| Box::new(e) as Box<dyn std::io::Read + Send>)].into_iter().flatten() {
                    live.fetch_add(1, Ordering::SeqCst);
                    let (tx, live, name) = (tx.clone(), live.clone(), name.clone());
                    std::thread::spawn(move || {
                        for line in BufReader::new(pipe).split(b'\n').map_while(|l| l.ok()) {
                            if tx.send((name.clone(), String::from_utf8_lossy(&line).into_owned())).is_err() {
                                break;
                            }
                        }
                        live.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((name, line)) => pending.entry(name).or_default().push(line),
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {}
        }
        let done = stop.load(Ordering::Relaxed) || (!c.follow && live.load(Ordering::SeqCst) == 0 && !started.is_empty());
        if last_flush.elapsed() > Duration::from_millis(400) || done {
            while let Ok((name, line)) = rx.try_recv() {
                pending.entry(name).or_default().push(line);
            }
            let now = crate::clock::now_utc();
            for (name, lines) in pending.drain() {
                let floor = last.get(&name).cloned().unwrap_or_default();
                let entries: Vec<Entry> = parse_batch(&name, &lines, &now).into_iter().filter(|e| e.ts > floor).collect();
                if let Some(newest) = entries.iter().map(|e| e.ts.clone()).max() {
                    store.insert_all(&entries)?;
                    stored += entries.len();
                    last.insert(name, newest);
                }
            }
            last_flush = Instant::now();
        }
        if last_purge.elapsed() > Duration::from_secs(60) {
            store.purge(&ago(c.max_age_secs), c.max_rows)?;
            last_purge = Instant::now();
        }
        if done {
            store.purge(&ago(c.max_age_secs), c.max_rows)?;
            return Ok(stored);
        }
    }
}

#[cfg(test)]
mod tests;
