//! The hub of the worker agents (docs/design/ai-sdlc-workers.md): tasks, leases, questions, evidence,
//! reports, all in `.ai-sdlc/agents.db`. Every rule lives here, in code, because the leader is an AI and
//! can be wrong or be talked into something: a call that breaks a rule is refused and written to the audit
//! log. There is no function here to approve a plan as a worker, merge, change a policy or add evidence on
//! a worker's word. Time comes from an injected clock, so every rule is tested without waiting.
use crate::json::Json;
use crate::sqlite::{Db, Value};
use crate::util::{hex, unhex};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

pub mod job;
pub mod launcher;
mod questions;
mod reports;
#[cfg(feature = "tls")]
pub mod runner;
pub mod schedule;
mod spec;
pub mod tools;

pub const ROLES: [&str; 6] = ["implementer", "test-writer", "reviewer", "integrator", "spec-writer", "planner"];
/// How long a person may pause a worker in a CI job before its token ends.
const MAX_PAUSE: i64 = 4 * 3600;
const ACTIVE: [&str; 4] = ["Assigned", "Claimed", "InReview", "ChangesRequested"];
const DEP_OK: [&str; 4] = ["Verified", "Integrated", "ReadyForHumanReview", "Done"];

pub const SCHEMA: &str = "\
PRAGMA journal_mode=WAL;\
CREATE TABLE IF NOT EXISTS task (id TEXT PRIMARY KEY, req TEXT NOT NULL, title TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL, role TEXT NOT NULL DEFAULT '', tool TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '', priority INTEGER NOT NULL DEFAULT 5, paths TEXT NOT NULL, plan_paths TEXT NOT NULL, depends TEXT NOT NULL, parent TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '', budget_minutes INTEGER NOT NULL, retries INTEGER NOT NULL DEFAULT 0, assignee TEXT NOT NULL DEFAULT '', lease_expires INTEGER NOT NULL DEFAULT 0, commit_sha TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '', spec_rev TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, updated INTEGER NOT NULL);\
CREATE TABLE IF NOT EXISTS agent (id TEXT PRIMARY KEY, role TEXT NOT NULL, tool TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', task TEXT NOT NULL DEFAULT '', status TEXT NOT NULL, desired TEXT NOT NULL DEFAULT 'run', heartbeat INTEGER NOT NULL DEFAULT 0, turns INTEGER NOT NULL DEFAULT 0, cost_cents INTEGER NOT NULL DEFAULT 0, started INTEGER NOT NULL);\
CREATE TABLE IF NOT EXISTS question (id INTEGER PRIMARY KEY AUTOINCREMENT, thread INTEGER NOT NULL, turn INTEGER NOT NULL, task TEXT NOT NULL, from_agent TEXT NOT NULL, to_agent TEXT NOT NULL, level TEXT NOT NULL, text TEXT NOT NULL, refs TEXT NOT NULL, answer TEXT NOT NULL DEFAULT '', answer_refs TEXT NOT NULL DEFAULT '', answered_by TEXT NOT NULL DEFAULT '', status TEXT NOT NULL, deadline INTEGER NOT NULL, created INTEGER NOT NULL, answered INTEGER NOT NULL DEFAULT 0);\
CREATE TABLE IF NOT EXISTS run (id INTEGER PRIMARY KEY AUTOINCREMENT, task TEXT NOT NULL, agent TEXT NOT NULL, step TEXT NOT NULL, started INTEGER NOT NULL, ended INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL, max_minutes INTEGER NOT NULL);\
CREATE TABLE IF NOT EXISTS evidence (id INTEGER PRIMARY KEY AUTOINCREMENT, task TEXT NOT NULL, check_name TEXT NOT NULL, result TEXT NOT NULL, commit_sha TEXT NOT NULL, detail TEXT NOT NULL, ts INTEGER NOT NULL, sig TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS report (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, author TEXT NOT NULL, day TEXT NOT NULL, slot INTEGER NOT NULL DEFAULT 0, body TEXT NOT NULL, ts INTEGER NOT NULL);\
CREATE TABLE IF NOT EXISTS event (id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, task TEXT NOT NULL, what TEXT NOT NULL, detail TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);";

#[derive(Debug, Clone)]
pub struct Config {
    pub max_workers: usize,
    pub lease_ttl: i64,
    pub question_deadline: i64,
    pub max_turns: i64,
    pub max_retry: i64,
    pub tools: Vec<String>,
    pub required_checks: Vec<String>,
    pub schedule: schedule::Schedule,
    /// No new run starts once the runs of the day have cost this much; 0 means no limit.
    pub daily_budget_cents: i64,
    /// `agents.runner` is `ci`: the workers are CI jobs, the supervisor starts none.
    pub ci_runner: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config { max_workers: 2, lease_ttl: 3600, question_deadline: 600, max_turns: 3, max_retry: 2, tools: vec!["claude".into(), "codex".into()], required_checks: vec!["test".into()], schedule: schedule::Schedule::default(), daily_budget_cents: 0, ci_runner: false }
    }
}

impl Config {
    /// Read `agents` from `.ai-sdlc/project.json`; anything missing keeps its default.
    pub fn load(root: &Path) -> Result<Config, String> {
        let mut c = Config::default();
        let Ok(text) = std::fs::read_to_string(root.join(".ai-sdlc/project.json")) else { return Ok(c) };
        let j = Json::parse(&text)?;
        let Some(a) = j.get("agents") else { return Ok(c) };
        let num = |k: &str, d: i64| -> Result<i64, String> { a.get(k).map_or(Ok(d), |v| v.as_i64().filter(|n| *n > 0).ok_or(format!("agents.{k} must be a positive number"))) };
        c.max_workers = num("max_workers", 2)? as usize;
        c.lease_ttl = num("lease_ttl_secs", 3600)?;
        c.question_deadline = num("question_deadline_secs", 600)?;
        c.max_turns = num("max_turns", 3)?;
        c.max_retry = num("max_retry", 2)?;
        let list = |k: &str| a.get(k).and_then(Json::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>());
        if let Some(t) = list("tools").filter(|t| !t.is_empty()) {
            c.tools = t;
        }
        if let Some(t) = list("required_checks").filter(|t| !t.is_empty()) {
            c.required_checks = t;
        }
        if let Some(v) = a.get("daily_budget_usd") {
            let usd = match v {
                Json::Num(n) if *n > 0.0 => *n,
                _ => return Err("agents.daily_budget_usd must be a positive number".into()),
            };
            c.daily_budget_cents = (usd * 100.0).round() as i64;
        }
        c.ci_runner = match a.get("runner").map(Json::as_str) {
            None | Some(Some("local")) => false,
            Some(Some("ci")) => true,
            _ => return Err("agents.runner is local or ci".into()),
        };
        if let Some(s) = a.get("schedule") {
            c.schedule = schedule::Schedule::parse(s)?;
        }
        Ok(c)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub req: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub role: String,
    pub tool: String,
    pub model: String,
    pub priority: i64,
    pub paths: Vec<String>,
    pub plan_paths: Vec<String>,
    pub depends: Vec<String>,
    pub parent: String,
    pub branch: String,
    pub budget_minutes: i64,
    pub retries: i64,
    pub assignee: String,
    pub lease_expires: i64,
    pub commit_sha: String,
    pub summary: String,
    pub spec_rev: String,
}

impl Task {
    /// A reviewer and a planner look at one commit and change nothing.
    pub fn reads_only(&self) -> bool {
        ["review", "plan"].contains(&self.kind.as_str())
    }

    pub fn to_json(&self) -> Json {
        let arr = |v: &[String]| Json::Arr(v.iter().map(|s| s.as_str().into()).collect());
        Json::obj([
            ("id", self.id.as_str().into()),
            ("req", self.req.as_str().into()),
            ("title", self.title.as_str().into()),
            ("kind", self.kind.as_str().into()),
            ("status", self.status.as_str().into()),
            ("role", self.role.as_str().into()),
            ("tool", self.tool.as_str().into()),
            ("priority", self.priority.into()),
            ("paths", arr(&self.paths)),
            ("depends", arr(&self.depends)),
            ("parent", self.parent.as_str().into()),
            ("branch", self.branch.as_str().into()),
            ("budget_minutes", self.budget_minutes.into()),
            ("retries", self.retries.into()),
            ("assignee", self.assignee.as_str().into()),
            ("commit", self.commit_sha.as_str().into()),
            ("summary", self.summary.as_str().into()),
            ("spec_rev", self.spec_rev.as_str().into()),
        ])
    }
}

const TASK_COLS: &str = "id, req, title, kind, status, role, tool, model, priority, paths, plan_paths, depends, parent, branch, budget_minutes, retries, assignee, lease_expires, commit_sha, summary, spec_rev";

fn strings(text: &str) -> Vec<String> {
    Json::parse(text).ok().and_then(|j| j.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())).unwrap_or_default()
}

fn to_text(v: &[String]) -> String {
    Json::Arr(v.iter().map(|s| s.as_str().into()).collect()).to_string()
}

fn task_of(r: &[Value]) -> Task {
    let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
    let n = |i: usize| r[i].as_i64().unwrap_or(0);
    Task { id: s(0), req: s(1), title: s(2), kind: s(3), status: s(4), role: s(5), tool: s(6), model: s(7), priority: n(8), paths: strings(&s(9)), plan_paths: strings(&s(10)), depends: strings(&s(11)), parent: s(12), branch: s(13), budget_minutes: n(14), retries: n(15), assignee: s(16), lease_expires: n(17), commit_sha: s(18), summary: s(19), spec_rev: s(20) }
}

pub fn valid_id(s: &str) -> bool {
    // an id names a folder and a branch: it starts with a letter or digit and has no `..` or trailing dot
    s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.len() <= 40 && !s.contains("..") && !s.ends_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn components(p: &str) -> Vec<String> {
    crate::rules::parts_of(p)
}

/// Two scopes overlap when one folder contains the other.
pub fn overlaps(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| {
        let cx = components(x);
        b.iter().any(|y| {
            let cy = components(y);
            cx.starts_with(&cy) || cy.starts_with(&cx)
        })
    })
}

fn within(p: &str, scopes: &[String]) -> bool {
    let c = components(p);
    scopes.iter().any(|s| c.starts_with(&components(s)))
}

fn safe_path(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.starts_with('\\') && !p.contains(':') && !p.replace('\\', "/").split('/').any(|c| c == "..")
}

/// What a worker changed between two commits or trees: only inside its paths, no repository inside, no
/// credential and no switched-off check. Returns the number of changed files.
fn check_change(git: &dyn Fn(&[&str]) -> Result<String, String>, old: &str, new: &str, paths: &[String]) -> Result<usize, String> {
    // `:<old mode> <new mode> <old id> <new id> <status>` NUL `<path>` NUL
    let raw = git(&["diff-tree", "-r", "-z", "--no-renames", old, new])?;
    let mut fields = raw.split('\0');
    let mut changed = Vec::new();
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        let mode = meta.split(' ').nth(1).unwrap_or("");
        if mode == "160000" {
            return Err("there is a git repository inside the worktree: remove it, nothing is committed".into());
        }
        changed.push((mode, path));
    }
    let outside: Vec<&str> = changed.iter().map(|c| c.1).filter(|p| !within(p, paths)).take(5).collect();
    if !outside.is_empty() {
        return Err(format!("files outside the task's paths changed: {}; revert them or ask for a wider scope", outside.join(", ")));
    }
    if !crate::detect::scan(&changed.iter().map(|c| c.1).collect::<Vec<_>>().join("\n")).is_empty() {
        return Err("a file name holds a credential".into());
    }
    let diff = git(&["diff-tree", "-r", "-p", "-U0", "--no-renames", "--no-color", "--no-ext-diff", "--no-textconv", "--text", old, new])?;
    let mut findings: Vec<String> = crate::hooks::scan_diff_strict(&diff).iter().map(|f| f.to_string()).collect();
    // by name too: an empty file has no added line, and a diff header can quote or pad a name
    let policy = crate::rules::Policy::default();
    findings.extend(changed.iter().filter(|(mode, p)| *mode != "000000" && crate::rules::is_secret_path(&policy, p)).map(|(_, p)| format!("{p}: secret-file (this file name holds credentials and must not be committed)")));
    if findings.is_empty() {
        Ok(changed.len())
    } else {
        Err(format!("the change has problems (no values are printed):\n{}", findings.join("\n")))
    }
}

/// Workers whose hand-in or test runs now. The checkout, the container and git are the hub's: one at a time each.
static BUSY: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

pub(crate) struct Busy(String);

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&self.0);
    }
}

/// actor, action, target, allowed, detail: written after the transaction ends.
type PendingAudit = (String, String, String, bool, String);

#[derive(Debug, Clone)]
pub struct Evidence {
    pub id: i64,
    pub check: String,
    pub result: String,
    pub commit: String,
    pub detail: String,
}

pub struct Fleet {
    pub(crate) db: Db,
    pub cfg: Config,
    pub root: PathBuf,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    key: Vec<u8>,
    in_tx: Cell<bool>,
    pending: RefCell<Vec<PendingAudit>>,
}

impl Fleet {
    pub fn open(root: &Path, cfg: Config) -> Result<Fleet, String> {
        Fleet::open_with(root, cfg, Box::new(crate::util::now_secs))
    }

    pub fn open_with(root: &Path, cfg: Config, clock: Box<dyn Fn() -> i64 + Send + Sync>) -> Result<Fleet, String> {
        let dir = root.join(".ai-sdlc");
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let ignore = dir.join(".gitignore");
        let current = std::fs::read_to_string(&ignore).unwrap_or_default();
        if !current.contains("agents.db") {
            let _ = std::fs::write(&ignore, format!("{current}{}agents.db\nagents.db-wal\nagents.db-shm\nwork/\nruns/\n", if current.is_empty() || current.ends_with('\n') { "" } else { "\n" }));
        }
        let db = Db::open(&dir.join("agents.db")).map_err(|e| e.to_string())?;
        db.exec_batch(SCHEMA).map_err(|e| e.to_string())?;
        db.exec_batch(crate::audit::SCHEMA).map_err(|e| e.to_string())?;
        // unit tests never touch the user's real hub key: they set their own
        let key = if cfg!(test) { Vec::new() } else { crate::vault::home().ok().and_then(|h| crate::cmd::hub_key(&h).ok()).unwrap_or_default() };
        Ok(Fleet { db, cfg, root: root.to_path_buf(), clock, key, in_tx: Cell::new(false), pending: RefCell::new(Vec::new()) })
    }

    /// The key that signs evidence (the hub key by default; tests set their own).
    #[cfg(test)]
    pub fn set_key(&mut self, key: Vec<u8>) {
        self.key = key;
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    pub(crate) fn q(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, String> {
        self.db.query(sql, params).map_err(|e| e.to_string())
    }

    pub(crate) fn x(&self, sql: &str, params: &[Value]) -> Result<usize, String> {
        self.db.execute(sql, params).map_err(|e| e.to_string())
    }

    /// Run `f` inside one write transaction: every rule check and its change are atomic across processes.
    pub(crate) fn tx<T>(&self, f: impl FnOnce(&Fleet) -> Result<T, String>) -> Result<T, String> {
        if self.in_tx.get() {
            return f(self); // a call made from inside a transaction joins it
        }
        self.db.exec_batch("BEGIN IMMEDIATE").map_err(|e| e.to_string())?;
        self.in_tx.set(true);
        let result = f(self);
        self.in_tx.set(false);
        let outcome = match result {
            Ok(v) => self.db.exec_batch("COMMIT").map_err(|e| e.to_string()).map(|()| v),
            Err(e) => {
                let _ = self.db.exec_batch("ROLLBACK");
                Err(e)
            }
        };
        // audit rows are written after the transaction ends, so a refused call (rolled back) still leaves its record
        let pending: Vec<_> = self.pending.borrow_mut().drain(..).collect();
        for (actor, action, target, allow, detail) in pending {
            let _ = crate::audit::append(&self.db, &actor, &action, &target, if allow { "allow" } else { "deny" }, &detail);
        }
        outcome
    }

    pub(crate) fn audit(&self, actor: &str, action: &str, target: &str, allow: bool, detail: &str) {
        let d: String = detail.chars().take(200).collect();
        if self.in_tx.get() {
            self.pending.borrow_mut().push((actor.into(), action.into(), target.into(), allow, d));
        } else {
            let _ = crate::audit::append(&self.db, actor, action, target, if allow { "allow" } else { "deny" }, &d);
        }
    }

    /// Refuse and record: every refused call is evidence of an attempt.
    pub(crate) fn deny<T>(&self, actor: &str, action: &str, target: &str, why: String) -> Result<T, String> {
        self.audit(actor, action, target, false, &why);
        Err(why)
    }

    pub(crate) fn event(&self, task: &str, what: &str, detail: &str) {
        let _ = self.x("INSERT INTO event (ts, task, what, detail) VALUES (?1,?2,?3,?4)", &[self.now().into(), task.into(), what.into(), detail.into()]);
    }

    pub fn task(&self, id: &str) -> Result<Task, String> {
        self.q(&format!("SELECT {TASK_COLS} FROM task WHERE id = ?1"), &[id.into()])?.first().map(|r| task_of(r)).ok_or_else(|| format!("no task '{id}'"))
    }

    pub fn tasks(&self) -> Result<Vec<Task>, String> {
        Ok(self.q(&format!("SELECT {TASK_COLS} FROM task ORDER BY priority, created, id"), &[])?.iter().map(|r| task_of(r)).collect())
    }

    fn set_status(&self, id: &str, status: &str) -> Result<(), String> {
        self.x("UPDATE task SET status = ?1, updated = ?2 WHERE id = ?3", &[status.into(), self.now().into(), id.into()])?;
        self.event(id, "status", status);
        Ok(())
    }

    // --- plan --------------------------------------------------------------------------------------

    /// Import a plan: `{"tasks":[{id, req, title, kind?, paths, depends?, budget_minutes?, spec_rev?}]}`. Tasks start as `Draft`.
    pub fn plan_import(&self, plan: &Json, actor: &str) -> Result<Vec<String>, String> {
        let list = plan.get("tasks").and_then(Json::as_array).ok_or("the plan needs a 'tasks' array")?;
        self.tx(|f| {
            let mut ids: Vec<String> = Vec::new();
            for (i, t) in list.iter().enumerate() {
                let get = |k: &str| t.get(k).and_then(Json::as_str).unwrap_or("").to_string();
                let id = get("id");
                if !valid_id(&id) {
                    return f.deny(actor, "plan.import", &id, format!("task {}: the id must be letters, digits, '.', '_' or '-' (at most 40)", i + 1));
                }
                // Windows and macOS would give `a` and `A` one folder
                if ids.iter().any(|i| i.eq_ignore_ascii_case(&id)) || !f.q("SELECT 1 FROM task WHERE id = ?1 COLLATE NOCASE", &[id.as_str().into()])?.is_empty() {
                    return f.deny(actor, "plan.import", &id, format!("task '{id}' already exists (upper and lower case count as the same id)"));
                }
                let kind = if get("kind").is_empty() { "implement".to_string() } else { get("kind") };
                if !["implement", "test", "integrate"].contains(&kind.as_str()) {
                    return f.deny(actor, "plan.import", &id, format!("task '{id}': kind must be implement, test or integrate (review tasks are made by the hub)"));
                }
                let paths = t.get("paths").and_then(Json::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
                if kind != "integrate" && (paths.is_empty() || paths.iter().any(|p| !safe_path(p))) {
                    return f.deny(actor, "plan.import", &id, format!("task '{id}': needs paths, each a relative path without '..'"));
                }
                let depends = t.get("depends").and_then(Json::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
                let budget = t.get("budget_minutes").and_then(Json::as_i64).filter(|n| *n > 0).unwrap_or(60);
                let (req, title) = (get("req"), get("title"));
                if !valid_id(&req) || title.is_empty() {
                    return f.deny(actor, "plan.import", &id, format!("task '{id}': needs a 'req' (the requirement id) and a 'title'"));
                }
                let now = f.now();
                f.x(
                    "INSERT INTO task (id, req, title, kind, status, paths, plan_paths, depends, budget_minutes, spec_rev, created, updated) VALUES (?1,?2,?3,?4,'Draft',?5,?5,?6,?7,?8,?9,?9)",
                    &[id.as_str().into(), req.into(), title.into(), kind.into(), to_text(&paths).into(), to_text(&depends).into(), budget.into(), get("spec_rev").into(), now.into()],
                )?;
                ids.push(id);
            }
            for id in &ids {
                for d in f.task(id)?.depends {
                    if f.task(&d).is_err() {
                        return f.deny(actor, "plan.import", id, format!("task '{id}' depends on '{d}', which is not in the plan"));
                    }
                }
            }
            if let Some(cycle) = f.find_cycle()? {
                return f.deny(actor, "plan.import", &cycle, format!("the dependencies of '{cycle}' form a loop"));
            }
            f.audit(actor, "plan.import", &ids.join(","), true, &format!("{} tasks", ids.len()));
            Ok(ids)
        })
    }

    fn find_cycle(&self) -> Result<Option<String>, String> {
        let tasks = self.tasks()?;
        for t in &tasks {
            let mut seen = vec![t.id.clone()];
            let mut frontier = t.depends.clone();
            while let Some(d) = frontier.pop() {
                if d == t.id {
                    return Ok(Some(t.id.clone()));
                }
                if seen.contains(&d) {
                    continue;
                }
                seen.push(d.clone());
                if let Some(n) = tasks.iter().find(|x| x.id == d) {
                    frontier.extend(n.depends.clone());
                }
            }
        }
        Ok(None)
    }

    /// A person approves the plan for one task: `Draft` to `Ready`. For a spec that waits, see `spec.rs`.
    pub fn task_approve(&self, id: &str, who: &str) -> Result<(), String> {
        if self.task(id)?.kind == "spec" {
            return self.spec_approve(id, who);
        }
        self.tx(|f| {
            let t = f.task(id)?;
            if t.status != "Draft" {
                return f.deny(who, "task.approve", id, format!("task '{id}' is {}, only a Draft is approved", t.status));
            }
            f.set_status(id, "Ready")?;
            f.audit(who, "task.approve", id, true, "");
            Ok(())
        })
    }

    /// What a person decides on when approving `t`: changes when any of it does.
    pub fn seen(&self, t: &Task) -> String {
        let all = format!("{:?}", (&t.id, &t.req, &t.title, &t.kind, &t.status, &t.plan_paths, &t.depends, t.budget_minutes, &t.commit_sha, &t.spec_rev, &t.parent));
        hex(&crate::engine::hmac(&self.key, all.as_bytes())[..16])
    }

    /// From a page that may be old: a plan can be sent back and proposed again under the same ids.
    pub fn task_approve_seen(&self, id: &str, seen: &str, who: &str) -> Result<(), String> {
        self.tx(|f| {
            if f.seen(&f.task(id)?) != seen {
                return f.deny(who, "task.approve", id, format!("'{id}' changed after this page was opened: read it again"));
            }
            f.task_approve(id, who)
        })
    }

    pub fn task_priority(&self, id: &str, priority: i64, who: &str) -> Result<(), String> {
        if !(1..=9).contains(&priority) {
            return Err("priority is from 1 (first) to 9".into());
        }
        self.task(id)?;
        self.x("UPDATE task SET priority = ?1, updated = ?2 WHERE id = ?3", &[priority.into(), self.now().into(), id.into()])?;
        self.audit(who, "task.priority", id, true, &priority.to_string());
        Ok(())
    }

    // --- assignment --------------------------------------------------------------------------------

    fn active_workers(&self) -> Result<usize, String> {
        Ok(self.q("SELECT count(*) FROM task WHERE status IN ('Assigned','Claimed')", &[])?[0][0].as_i64().unwrap_or(0) as usize)
    }

    /// The leader gives a task to a role on a tool. The hub checks every rule and refuses what breaks one.
    pub fn task_assign(&self, actor: &str, id: &str, role: &str, tool: &str, model: &str) -> Result<Task, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            let now = f.now();
            let fail = |why: String| f.deny(actor, "task.assign", id, why);
            if !f.cfg.schedule.is_working(now) {
                return fail("outside working hours: no new task is assigned (the current ones finish)".into());
            }
            if !["Ready", "ChangesRequested"].contains(&t.status.as_str()) {
                return fail(format!("task '{id}' is {}: only a Ready task or one with requested changes is assigned", t.status));
            }
            if !ROLES.contains(&role) {
                return fail(format!("role '{role}' is unknown: {}", ROLES.join(", ")));
            }
            let expected = match t.kind.as_str() {
                "review" => "reviewer",
                "integrate" => "integrator",
                "spec" => "spec-writer",
                "plan" => "planner",
                _ => "",
            };
            if (!expected.is_empty() && role != expected) || (expected.is_empty() && !["implementer", "test-writer"].contains(&role)) {
                return fail(format!("a {} task goes to {}", t.kind, if expected.is_empty() { "an implementer or a test-writer" } else { expected }));
            }
            if !f.cfg.tools.iter().any(|x| x == tool) {
                return fail(format!("tool '{tool}' is not configured: {}", f.cfg.tools.join(", ")));
            }
            if let Some(q) = f.waits_for(id)? {
                return fail(format!("task '{id}' waits for the answer to question {q}"));
            }
            for d in &t.depends {
                let dep = f.task(d)?;
                if !DEP_OK.contains(&dep.status.as_str()) {
                    return fail(format!("task '{id}' waits for '{d}' (now {})", dep.status));
                }
            }
            if t.kind == "review" {
                let parent = f.task(&t.parent)?;
                if parent.tool == tool && f.cfg.tools.len() > 1 {
                    return fail(format!("the reviewer must use another tool than the implementer ({})", parent.tool));
                }
            } else if !t.paths.is_empty() {
                for o in f.tasks()?.iter().filter(|o| o.id != t.id && ACTIVE.contains(&o.status.as_str()) && o.kind != "review" && !o.paths.is_empty()) {
                    if overlaps(&t.paths, &o.paths) {
                        return fail(format!("the paths of '{id}' overlap with '{}' ({}), which is {}", o.id, o.paths.join(", "), o.status));
                    }
                }
            }
            if f.active_workers()? >= f.cfg.max_workers {
                return fail(format!("{} workers are already assigned (agents.max_workers)", f.cfg.max_workers));
            }
            let branch = match t.kind.as_str() {
                "review" => f.task(&t.parent)?.branch,
                "integrate" => format!("feature/{}", t.req.to_lowercase()),
                _ => format!("feature/{}-{}", t.req.to_lowercase(), t.id.to_lowercase()),
            };
            if t.branch.is_empty() && t.kind != "review" {
                // the worker's commits move this branch: it must not be a person's, or another requirement's
                let same = |o: &Task| o.id != t.id && o.kind != "review" && o.branch == branch;
                let owner = f.tasks()?.into_iter().find(same);
                let again = owner.as_ref().is_some_and(|o| t.kind == "integrate" && o.kind == "integrate" && o.req == t.req);
                if !again && (owner.is_some() || f.commit_of(&format!("refs/heads/{branch}")).is_some()) {
                    return fail(format!("branch {branch} already exists{}: rename or delete it, or use another id", owner.map_or(String::new(), |o| format!(" for '{}'", o.id))));
                }
            }
            f.x("UPDATE task SET status = 'Assigned', role = ?1, tool = ?2, model = ?3, branch = ?4, assignee = '', updated = ?5 WHERE id = ?6", &[role.into(), tool.into(), model.into(), branch.into(), now.into(), id.into()])?;
            f.event(id, "assigned", &format!("{role} on {tool}"));
            f.audit(actor, "task.assign", id, true, &format!("{role} on {tool}"));
            f.task(id)
        })
    }

    /// The leader may narrow a task, never widen it past the approved plan.
    pub fn task_rescope(&self, actor: &str, id: &str, paths: &[String]) -> Result<(), String> {
        self.tx(|f| {
            let t = f.task(id)?;
            if !["Ready", "Assigned", "ChangesRequested"].contains(&t.status.as_str()) {
                return f.deny(actor, "task.rescope", id, format!("task '{id}' is {}: a running task is not rescoped", t.status));
            }
            if paths.is_empty() || paths.iter().any(|p| !safe_path(p) || !within(p, &t.plan_paths)) {
                return f.deny(actor, "task.rescope", id, format!("every path must stay inside the approved plan ({})", t.plan_paths.join(", ")));
            }
            f.x("UPDATE task SET paths = ?1, updated = ?2 WHERE id = ?3", &[to_text(paths).into(), f.now().into(), id.into()])?;
            f.event(id, "rescoped", &paths.join(", "));
            f.audit(actor, "task.rescope", id, true, &paths.join(", "));
            Ok(())
        })
    }

    // --- claim, heartbeat, report --------------------------------------------------------------------

    pub fn register_agent(&self, id: &str, role: &str, tool: &str, model: &str) -> Result<(), String> {
        let now = self.now();
        self.x("INSERT INTO agent (id, role, tool, model, status, heartbeat, started) VALUES (?1,?2,?3,?4,'idle',?5,?5) ON CONFLICT(id) DO UPDATE SET role = ?2, tool = ?3, model = ?4, status = 'idle', desired = 'run', heartbeat = ?5", &[id.into(), role.into(), tool.into(), model.into(), now.into()])?;
        Ok(())
    }

    /// One worker wins: the update only matches while the task is still `Assigned`.
    pub fn task_claim(&self, agent: &str, role: &str, tool: &str, id: &str) -> Result<Task, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            let now = f.now();
            let fail = |why: String| f.deny(agent, "task.claim", id, why);
            if !f.cfg.schedule.is_working(now) {
                return fail("outside working hours: no new task is claimed".into());
            }
            if f.q("SELECT desired FROM agent WHERE id = ?1", &[agent.into()])?.first().is_some_and(|r| r[0].as_str() == Some("stop")) || f.stopped()? {
                return fail("the hub is stopped".into());
            }
            if f.paused()? || f.agent_paused(agent) {
                return fail("paused by a person: no new task is claimed".into());
            }
            if t.status != "Assigned" {
                return fail(format!("task '{id}' is {}: it is not waiting for a worker", t.status));
            }
            if t.role != role || t.tool != tool {
                return fail(format!("task '{id}' is for {} on {}, not {role} on {tool}", t.role, t.tool));
            }
            let n = f.x("UPDATE task SET status = 'Claimed', assignee = ?1, lease_expires = ?2, updated = ?3 WHERE id = ?4 AND status = 'Assigned'", &[agent.into(), (now + f.cfg.lease_ttl).into(), now.into(), id.into()])?;
            if n != 1 {
                return fail(format!("task '{id}' was claimed by another worker"));
            }
            f.x("UPDATE agent SET task = ?1, status = 'working', heartbeat = ?2 WHERE id = ?3", &[id.into(), now.into(), agent.into()])?;
            f.event(id, "claimed", agent);
            f.audit(agent, "task.claim", id, true, "");
            f.task(id)
        })
    }

    pub fn task_heartbeat(&self, agent: &str, id: &str) -> Result<i64, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            if t.status != "Claimed" || t.assignee != agent {
                return f.deny(agent, "task.heartbeat", id, format!("task '{id}' is not claimed by {agent}"));
            }
            let (now, until) = (f.now(), f.now() + f.cfg.lease_ttl);
            f.x("UPDATE task SET lease_expires = ?1 WHERE id = ?2", &[until.into(), id.into()])?;
            f.x("UPDATE agent SET heartbeat = ?1, turns = turns + 1 WHERE id = ?2", &[now.into(), agent.into()])?;
            Ok(until)
        })
    }

    pub fn stopped(&self) -> Result<bool, String> {
        Ok(self.q("SELECT value FROM meta WHERE key = 'stop'", &[])?.first().is_some_and(|r| r[0].as_str() == Some("1")))
    }

    /// A soft pause: no new task is claimed or started, but nothing running is killed (`stop` kills).
    pub fn paused(&self) -> Result<bool, String> {
        Ok(self.q("SELECT value FROM meta WHERE key = 'pause'", &[])?.first().is_some_and(|r| r[0].as_str() == Some("1")))
    }

    /// One worker paused by a person: it keeps its lease and its process, but the hub and the file hook refuse
    /// its writes and reports until the person lets it run again. `stop` is the only one that kills.
    pub fn agent_paused(&self, agent: &str) -> bool {
        self.q("SELECT desired FROM agent WHERE id = ?1", &[agent.into()]).ok().and_then(|r| r.first().map(|r| r[0].as_str() == Some("pause"))).unwrap_or(false)
    }

    /// What a person's order means for the writes of this agent. A CI job cannot be killed from here, so a stop
    /// has to hold without that.
    pub fn may_write(&self, agent: &str) -> Result<(), String> {
        let desired = self.q("SELECT desired FROM agent WHERE id = ?1", &[agent.into()])?.first().and_then(|r| r[0].as_str().map(str::to_string));
        if desired.as_deref() == Some("stop") || self.stopped()? {
            return Err("a person stopped you: nothing more is taken, end your session".into());
        }
        if desired.as_deref() == Some("pause") {
            return Err("you are paused by a person: make no change, keep calling task_heartbeat until the pause is lifted".into());
        }
        Ok(())
    }

    fn busy(&self, agent: &str) -> Result<Busy, String> {
        let key = format!("{}\0{agent}", self.root.display());
        if BUSY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.clone()) {
            Ok(Busy(key))
        } else {
            Err("your last task_test or hand-in is still running: wait for its answer".into())
        }
    }

    pub fn set_paused(&self, pause: bool, who: &str) -> Result<(), String> {
        self.x("INSERT INTO meta (key, value) VALUES ('pause', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1", &[(if pause { "1" } else { "0" }).into()])?;
        self.audit(who, if pause { "agents.pause" } else { "agents.unpause" }, "all", true, "");
        Ok(())
    }

    // --- evidence ------------------------------------------------------------------------------------

    fn sign(&self, task: &str, check: &str, result: &str, commit: &str, ts: i64) -> String {
        hex(&crate::engine::hmac(&self.key, format!("{task}\n{check}\n{result}\n{commit}\n{ts}").as_bytes()))
    }

    /// Written by the sandbox runner, never by a worker's tool call (there is no MCP tool for it).
    pub fn evidence_add(&self, task: &str, check: &str, result: &str, commit: &str, detail: &str) -> Result<(), String> {
        if !["pass", "fail"].contains(&result) {
            return Err("result must be pass or fail".into());
        }
        self.task(task)?;
        let ts = self.now();
        let sig = self.sign(task, check, result, commit, ts);
        self.x("INSERT INTO evidence (task, check_name, result, commit_sha, detail, ts, sig) VALUES (?1,?2,?3,?4,?5,?6,?7)", &[task.into(), check.into(), result.into(), commit.into(), detail.chars().take(500).collect::<String>().into(), ts.into(), sig.into()])?;
        self.audit("sandbox", "evidence.add", task, true, &format!("{check} {result} {commit}"));
        Ok(())
    }

    /// Evidence rows whose signature is valid: a row written by hand into the database does not count.
    pub fn evidence(&self, task: &str) -> Result<Vec<Evidence>, String> {
        let rows = self.q("SELECT id, check_name, result, commit_sha, detail, ts, sig FROM evidence WHERE task = ?1 ORDER BY id", &[task.into()])?;
        Ok(rows
            .iter()
            .filter(|r| {
                let s = |i: usize| r[i].as_str().unwrap_or("");
                !self.key.is_empty() && unhex(s(6)).is_some() && self.sign(task, s(1), s(2), s(3), r[5].as_i64().unwrap_or(0)) == s(6)
            })
            .map(|r| Evidence { id: r[0].as_i64().unwrap_or(0), check: r[1].as_str().unwrap_or("").into(), result: r[2].as_str().unwrap_or("").into(), commit: r[3].as_str().unwrap_or("").into(), detail: r[4].as_str().unwrap_or("").into() })
            .collect())
    }

    // --- what git says, not what a worker says -------------------------------------------------------

    /// Output of a read-only git command on the hub's repository; `None` when git refuses.
    fn git(&self, args: &[&str]) -> Option<String> {
        let o = std::process::Command::new("git").arg("-C").arg(&self.root).args(["-c", "core.fsmonitor=false"]).args(args).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    }

    fn commit_of(&self, rev: &str) -> Option<String> {
        self.git(&["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")]).map(|s| s.trim().to_string())
    }

    fn only_in(&self, branch: &str, paths: &[String]) -> Result<(), String> {
        let changed = self.git(&["diff", "--name-only", "--no-renames", "-z", &format!("HEAD...refs/heads/{branch}"), "--"]).ok_or_else(|| format!("cannot compare {branch} with HEAD"))?;
        let outside: Vec<&str> = changed.split('\0').filter(|p| !p.is_empty() && !within(p, paths)).take(5).collect();
        if outside.is_empty() {
            Ok(())
        } else {
            Err(format!("branch {branch} changes files outside the task's paths: {}; revert them or ask for a wider scope", outside.join(", ")))
        }
    }

    /// The reported commit is the head of the task branch and the whole branch stays inside the task's paths (a
    /// shell command can write anywhere, so the hook alone cannot). Returns the full hash of the commit.
    fn branch_in_scope(&self, task: &Task, commit: &str) -> Result<String, String> {
        // No repository or no such branch: there is nothing that could be merged.
        let Some(head) = self.commit_of(&format!("refs/heads/{}", task.branch)) else { return Ok(commit.to_string()) };
        if self.commit_of(commit).as_ref() != Some(&head) {
            return Err(format!("commit {commit} is not the head of {}: commit everything and report the head; nothing is added after it", task.branch));
        }
        self.only_in(&task.branch, &task.paths)?;
        Ok(head)
    }

    /// The work task this worker holds.
    fn held(&self, agent: &str, id: &str) -> Result<Task, String> {
        let t = self.task(id)?;
        if t.status != "Claimed" || t.assignee != agent || t.reads_only() {
            return Err(format!("task '{id}' is not a work task claimed by {agent}"));
        }
        Ok(t)
    }

    /// The administrative folder of a task's worktree in the hub's repository, found by what git recorded in it:
    /// with another worktree of the same name, git gives this one a numbered folder.
    fn worktree_git_dir(&self, dir: &Path) -> Result<std::path::PathBuf, String> {
        let common = self.git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]).ok_or("the project is not a git repository")?;
        let want = dir.canonicalize().map_err(|e| format!("cannot open {}: {e}", dir.display()))?;
        let all = std::fs::read_dir(Path::new(common.trim()).join("worktrees")).map_err(|e| format!("no worktree is registered: {e}"))?;
        all.flatten()
            .map(|e| e.path())
            .find(|admin| std::fs::read_to_string(admin.join("gitdir")).ok().and_then(|p| admin.join(p.trim()).parent()?.canonicalize().ok()).as_ref() == Some(&want))
            .ok_or_else(|| format!("{} is not a worktree of this repository", dir.display()))
    }

    /// Git on a task's worktree. The worker can rewrite the `.git` in that folder, so the git folder is named
    /// from the hub's repository; nothing in the tree says what gets executed, and hooks and fsmonitor are off.
    pub(crate) fn worktree_git(&self, id: &str, index: Option<&Path>, args: &[&str]) -> Result<String, String> {
        let dir = self.root.join(".ai-sdlc/work").join(id);
        let mut cmd = std::process::Command::new("git");
        cmd.arg("--git-dir").arg(self.worktree_git_dir(&dir)?).arg("--work-tree").arg(&dir).args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "core.quotePath=false"]).args(args).current_dir(&dir);
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let out = cmd.output().map_err(|e| format!("cannot run git: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    /// Commits what a worker changed, for a tool whose sandbox keeps `.git` read-only. Only files inside the
    /// task's paths, after the secret scan.
    pub fn task_commit(&self, agent: &str, id: &str, message: &str) -> Result<String, String> {
        let task = self.held(agent, id)?;
        let dir = self.root.join(".ai-sdlc/work").join(&task.id);
        if !dir.is_dir() {
            return Err(format!("task '{id}' has no worktree here"));
        }
        if !crate::detect::scan(message).is_empty() {
            return Err("the commit message holds a credential: nothing is committed".into());
        }
        // an index for this commit alone, in the hub's git folder, where the worker cannot touch it
        let index = self.worktree_git_dir(&dir)?.join(format!("aisdlc-index-{}", crate::util::random_hex(8)));
        let committed = self.commit_tree_of(&task, &index, message);
        let _ = std::fs::remove_file(&index);
        let commit = committed?;
        // the worktree's own index follows the new head
        self.worktree_git(&task.id, None, &["read-tree", &commit])?;
        self.audit(agent, "task.commit", id, true, &commit);
        Ok(commit)
    }

    /// Writes the worktree into a tree object, checks that object and commits that object: files that change
    /// meanwhile change neither what was checked nor what is committed.
    fn commit_tree_of(&self, task: &Task, index: &Path, message: &str) -> Result<String, String> {
        let git = |args: &[&str]| self.worktree_git(&task.id, Some(index), args);
        let branch = format!("refs/heads/{}", task.branch);
        if git(&["symbolic-ref", "HEAD"])?.trim() != branch {
            return Err(format!("the worktree is not on {}: nothing is committed", task.branch));
        }
        let old = git(&["rev-parse", "HEAD"])?.trim().to_string();
        git(&["read-tree", &old])?;
        // a submodule is left as it is: `add` would run git inside it, with the submodule's configuration
        let entries = git(&["ls-files", "-s", "-z"])?;
        let skip: Vec<String> = entries.split('\0').filter(|e| e.starts_with("160000 ")).filter_map(|e| e.split_once('\t')).map(|(_, p)| format!(":(exclude,literal){p}")).collect();
        let mut add = vec!["add", "-A", "--", "."];
        add.extend(skip.iter().map(String::as_str));
        git(&add)?;
        let tree = git(&["write-tree"])?.trim().to_string();
        if check_change(&git, &old, &tree, &task.paths)? == 0 {
            return Err("nothing to commit".into());
        }
        let commit = git(&["commit-tree", &tree, "-p", &old, "-m", message])?.trim().to_string();
        // only if the branch is still where it was: of two commits at once, one is refused
        git(&["update-ref", "-m", "aisdlc task_commit", &branch, &commit, &old])?;
        Ok(commit)
    }

    /// Runs the project's tests on a worker's worktree in the container sandbox and records the evidence, for
    /// a tool whose own sandbox cannot start containers or write the hub. The worker names no command.
    pub fn task_test(&self, agent: &str, id: &str, exe: &Path) -> Result<String, String> {
        let task = self.held(agent, id)?;
        let _one = self.busy(agent)?;
        let out = std::process::Command::new(exe).args(["run", "--sandbox", "--task", &task.id]).current_dir(&self.root).env("AISDLC_ROOT", &self.root).stdin(std::process::Stdio::null()).output().map_err(|e| format!("cannot start the sandbox: {e}"))?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let tail: Vec<char> = text.chars().rev().take(4000).collect();
        Ok(format!("exit {}\n{}", out.status.code().unwrap_or(-1), tail.into_iter().rev().collect::<String>()))
    }

    /// The integration branch holds every reviewed commit, no task branch moved since its review, nothing is
    /// outside the tasks' paths and the required checks passed on the merged result.
    // ponytail: a conflict resolution inside those paths is only covered by the checks and the human MR review.
    fn integration_ok(&self, task: &Task, commit: &str) -> Result<String, String> {
        if self.git(&["rev-parse", "--git-dir"]).is_none() {
            return Ok(commit.to_string());
        }
        let head = self.commit_of(&format!("refs/heads/{}", task.branch)).ok_or_else(|| format!("branch {} does not exist: nothing was integrated", task.branch))?;
        if self.commit_of(commit).as_ref() != Some(&head) {
            return Err(format!("commit {commit} is not the head of {}", task.branch));
        }
        let mut paths = Vec::new();
        for p in self.tasks()?.into_iter().filter(|p| p.req == task.req && p.id != task.id && p.kind != "review" && DEP_OK.contains(&p.status.as_str())) {
            if p.status == "Verified" {
                if self.commit_of(&format!("refs/heads/{}", p.branch)).as_ref() != Some(&p.commit_sha) {
                    return Err(format!("the branch of '{}' changed after its review", p.id));
                }
                if self.git(&["merge-base", "--is-ancestor", &p.commit_sha, &head]).is_none() {
                    return Err(format!("{} does not contain the reviewed commit of '{}'", task.branch, p.id));
                }
            }
            paths.extend(p.paths);
        }
        self.only_in(&task.branch, &paths)?;
        self.evidence_ok(&Task { commit_sha: head.clone(), ..task.clone() })?;
        Ok(head)
    }

    /// Before a push: nothing was added to the integration branch after the hub checked it.
    pub fn ready_to_push(&self, req: &str) -> Result<(), String> {
        for t in self.tasks()?.into_iter().filter(|t| t.req == req && t.kind == "integrate" && t.status == "Integrated") {
            if self.commit_of(&format!("refs/heads/{}", t.branch)).is_some_and(|head| head != t.commit_sha) {
                return Err(format!("{} changed after the integration was checked: do not push it, look at the new commits", t.branch));
            }
        }
        Ok(())
    }

    fn evidence_ok(&self, task: &Task) -> Result<(), String> {
        if task.commit_sha.is_empty() {
            return Err("the worker reported no commit".into());
        }
        let ev = self.evidence(&task.id)?;
        for check in &self.cfg.required_checks {
            // the newest row for this check on this commit decides
            match ev.iter().rev().find(|e| e.check == *check && e.commit == task.commit_sha) {
                Some(e) if e.result == "pass" => {}
                Some(_) => return Err(format!("the sandbox ran '{check}' on {} and it failed", task.commit_sha)),
                None => return Err(format!("no sandbox evidence for '{check}' on commit {}: a worker's word is not evidence", task.commit_sha)),
            }
        }
        Ok(())
    }

    /// The worker submits its result. `result` is `{"status":"done"|"failed","summary":..,"commit":..}` for work
    /// tasks and `{"verdict":"approve"|"changes","findings":[..]}` for review tasks.
    pub fn task_report(&self, agent: &str, id: &str, result: &Json) -> Result<String, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            let fail = |why: String| f.deny(agent, "task.report", id, why);
            if t.status != "Claimed" || t.assignee != agent {
                return fail(format!("task '{id}' is not claimed by {agent}"));
            }
            let text = |k: &str| result.get(k).and_then(Json::as_str).unwrap_or("").chars().take(2000).collect::<String>();
            let now = f.now();
            if t.kind == "review" {
                let parent = f.task(&t.parent)?;
                return match text("verdict").as_str() {
                    "approve" => {
                        if parent.status != "InReview" {
                            return fail(format!("'{}' is {}, not waiting for review", parent.id, parent.status));
                        }
                        if let Err(why) = f.evidence_ok(&parent).and_then(|()| f.branch_in_scope(&parent, &parent.commit_sha).map(drop)) {
                            return fail(format!("cannot verify '{}': {why}", parent.id));
                        }
                        f.set_status(&parent.id, "Verified")?;
                        f.finish_work(&t, "Done", &text("summary"))?;
                        f.audit(agent, "task.report", id, true, &format!("approve {}", parent.id));
                        Ok(format!("'{}' is Verified", parent.id))
                    }
                    "changes" => {
                        let blocking = result.get("findings").and_then(Json::as_array).map_or(0, <[Json]>::len);
                        if blocking == 0 {
                            return fail("a 'changes' verdict needs at least one finding".into());
                        }
                        let retries = parent.retries + 1;
                        // The next implementer reads these in its handoff: without them it cannot know what to fix.
                        let mut review = text("summary");
                        for finding in result.get("findings").and_then(Json::as_array).unwrap_or_default() {
                            review.push_str("\n- ");
                            review.push_str(&finding.as_str().map_or_else(|| finding.to_string(), str::to_string));
                        }
                        let review: String = review.chars().take(4000).collect();
                        f.x("UPDATE task SET retries = ?1, summary = ?2, updated = ?3 WHERE id = ?4", &[retries.into(), review.into(), now.into(), parent.id.as_str().into()])?;
                        if retries > f.cfg.max_retry {
                            f.set_status(&parent.id, "Blocked")?;
                            f.human_question(&parent.id, "hub", &format!("task '{}' still has blocking findings after {} rounds: decide how to go on", parent.id, f.cfg.max_retry), now)?;
                        } else {
                            f.set_status(&parent.id, "ChangesRequested")?;
                        }
                        f.finish_work(&t, "Done", &text("summary"))?;
                        f.audit(agent, "task.report", id, true, &format!("changes {}", parent.id));
                        Ok(format!("'{}' needs changes (round {retries})", parent.id))
                    }
                    other => fail(format!("verdict '{other}' is not approve or changes")),
                };
            }
            match text("status").as_str() {
                "done" if t.kind == "plan" => {
                    if f.proposed(id)?.is_empty() {
                        return fail("the plan has no task yet: call plan_propose first".into());
                    }
                    f.finish_work(&t, "Done", &text("summary"))?;
                    f.audit(agent, "task.report", id, true, "done");
                    Ok("submitted: a person approves the tasks".into())
                }
                "done" => {
                    let commit = text("commit");
                    if commit.is_empty() || !commit.chars().all(|c| c.is_ascii_hexdigit()) || commit.len() < 7 {
                        return fail("a finished task reports the commit (hex, at least 7 characters)".into());
                    }
                    let checked = if t.kind == "integrate" { f.integration_ok(&t, &commit) } else { f.branch_in_scope(&t, &commit) };
                    let commit = match checked {
                        Ok(full) => full,
                        Err(why) => return fail(why),
                    };
                    if t.kind == "spec" {
                        match f.spec_at(&commit, &t.req) {
                            None => return fail(format!("{} is not in commit {commit}", spec::path_of(&t.req))),
                            Some(text) if text.len() > spec::MAX_SPEC => return fail(format!("the spec has more than {} KB: a person reads all of it, make it shorter", spec::MAX_SPEC / 1000)),
                            Some(text) if text.chars().any(crate::util::invisible) => return fail("the spec holds characters a person cannot see (control, zero-width or direction marks): remove them".into()),
                            Some(_) => {}
                        }
                    }
                    f.x("UPDATE task SET commit_sha = ?1, summary = ?2 WHERE id = ?3", &[commit.as_str().into(), text("summary").into(), id.into()])?;
                    if t.kind == "integrate" {
                        f.finish_work(&t, "Integrated", &text("summary"))?;
                        for p in f.tasks()?.iter().filter(|p| p.req == t.req && p.status == "Verified") {
                            f.set_status(&p.id, "Integrated")?;
                        }
                    } else {
                        f.finish_work(&t, "InReview", &text("summary"))?;
                        // a spec is read by a person, not by another AI
                        if t.kind != "spec" {
                            f.make_review_task(&f.task(id)?)?;
                        }
                    }
                    f.audit(agent, "task.report", id, true, "done");
                    Ok("submitted".into())
                }
                "failed" => {
                    f.finish_work(&t, "Failed", &text("summary"))?;
                    f.after_failure(&t)?;
                    f.audit(agent, "task.report", id, true, "failed");
                    Ok("recorded as failed".into())
                }
                other => fail(format!("status '{other}' is not done or failed")),
            }
        })
    }

    fn finish_work(&self, t: &Task, status: &str, summary: &str) -> Result<(), String> {
        self.x("UPDATE task SET assignee = '', lease_expires = 0, summary = ?1 WHERE id = ?2", &[summary.into(), t.id.as_str().into()])?;
        self.x("UPDATE agent SET task = '', status = 'idle' WHERE id = ?1", &[t.assignee.as_str().into()])?;
        self.set_status(&t.id, status)
    }

    /// A worker (or the leader) asks for a review of a task that is waiting for one. The hub makes the review
    /// task on another tool, as `task_report` does when a task is done; this is the way back when that review
    /// is gone (it failed and was not retried, or was lost). Never more than `max_retry + 2` reviews per task.
    pub fn review_request(&self, actor: &str, id: &str) -> Result<String, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            let fail = |why: String| f.deny(actor, "review.request", id, why);
            if ["review", "spec"].contains(&t.kind.as_str()) || t.status != "InReview" {
                return fail(format!("task '{id}' is {} ({}): only a work task that is InReview can be sent to review", t.status, t.kind));
            }
            let all: i64 = f.q("SELECT count(*) FROM task WHERE parent = ?1 AND kind = 'review'", &[id.into()])?[0][0].as_i64().unwrap_or(0);
            if all > f.cfg.max_retry + 2 {
                return fail(format!("task '{id}' already had {all} reviews: ask a person"));
            }
            let out = match f.make_review_task(&t)? {
                Some(rid) => format!("review task '{rid}' created"),
                None => "a review is already waiting for this task".to_string(),
            };
            f.audit(actor, "review.request", id, true, &out);
            Ok(out)
        })
    }

    fn make_review_task(&self, t: &Task) -> Result<Option<String>, String> {
        let n: i64 = self.q("SELECT count(*) FROM task WHERE parent = ?1 AND status NOT IN ('Done','Failed')", &[t.id.as_str().into()])?[0][0].as_i64().unwrap_or(0);
        if n > 0 {
            return Ok(None); // a review is already waiting
        }
        let rid = self.free_id(&format!("{}-review", t.id));
        let other = self.cfg.tools.iter().find(|x| **x != t.tool).unwrap_or(&t.tool).clone();
        let now = self.now();
        self.x(
            "INSERT INTO task (id, req, title, kind, status, role, tool, model, paths, plan_paths, depends, parent, branch, budget_minutes, created, updated, commit_sha, spec_rev) VALUES (?1,?2,?3,'review','Assigned','reviewer',?4,?5,'[]','[]','[]',?6,?7,30,?8,?8,?9,?10)",
            &[rid.as_str().into(), t.req.as_str().into(), format!("Review of {}", t.title).into(), other.as_str().into(), t.model.as_str().into(), t.id.as_str().into(), t.branch.as_str().into(), now.into(), t.commit_sha.as_str().into(), t.spec_rev.as_str().into()],
        )?;
        self.event(&rid, "created", &format!("review for {} on {other}", t.id));
        Ok(Some(rid))
    }

    /// A failed task is retried once by the leader; a second failure in a row blocks it for a person.
    fn after_failure(&self, t: &Task) -> Result<(), String> {
        let fails: i64 = self.q("SELECT count(*) FROM event WHERE task = ?1 AND what = 'status' AND detail = 'Failed'", &[t.id.as_str().into()])?[0][0].as_i64().unwrap_or(0);
        if fails >= 2 {
            self.set_status(&t.id, "Blocked")?;
            self.human_question(&t.id, "hub", &format!("task '{}' failed twice in a row: decide how to go on", t.id), self.now())?;
        } else {
            self.x("UPDATE task SET status = 'Ready' WHERE id = ?1", &[t.id.as_str().into()])?;
            self.event(&t.id, "status", "Ready (after a failure)");
        }
        Ok(())
    }

    // --- runs and time limits --------------------------------------------------------------------------

    pub fn run_start(&self, task: &str, agent: &str, step: &str, max_minutes: i64) -> Result<i64, String> {
        self.x("INSERT INTO run (task, agent, step, started, status, max_minutes) VALUES (?1,?2,?3,?4,'running',?5)", &[task.into(), agent.into(), step.into(), self.now().into(), max_minutes.into()])?;
        Ok(self.db.last_insert_rowid())
    }

    /// `status` is ok, timeout or crash. Two timeouts in a row on one step: `Failed`, then `Blocked` with a question for a person.
    pub fn run_end(&self, run: i64, status: &str) -> Result<(), String> {
        self.tx(|f| {
            let r = f.q("SELECT task, step FROM run WHERE id = ?1", &[run.into()])?;
            let Some(r) = r.first() else { return Err(format!("no run {run}")) };
            let (task, step) = (r[0].as_str().unwrap_or("").to_string(), r[1].as_str().unwrap_or("").to_string());
            f.x("UPDATE run SET ended = ?1, status = ?2 WHERE id = ?3", &[f.now().into(), status.into(), run.into()])?;
            if status == "timeout" {
                let last = f.q("SELECT status FROM run WHERE task = ?1 AND step = ?2 AND status != 'running' ORDER BY id DESC LIMIT 2", &[task.as_str().into(), step.as_str().into()])?;
                if last.len() == 2 && last.iter().all(|r| r[0].as_str() == Some("timeout")) {
                    let t = f.task(&task)?;
                    f.set_status(&task, "Failed")?;
                    f.set_status(&task, "Blocked")?;
                    f.x("UPDATE task SET assignee = '', lease_expires = 0 WHERE id = ?1", &[task.as_str().into()])?;
                    f.x("UPDATE agent SET task = '', status = 'idle' WHERE id = ?1", &[t.assignee.as_str().into()])?;
                    f.human_question(&task, "hub", &format!("task '{task}' ran past its time limit twice in step '{step}': decide how to go on"), f.now())?;
                    f.audit("hub", "task.timeout", &task, true, &step);
                }
            }
            Ok(())
        })
    }

    // --- decisions of a person -----------------------------------------------------------------------

    /// After the questions of a blocked task are answered, a person sends it back to `Ready`.
    pub fn unblock(&self, id: &str, who: &str) -> Result<(), String> {
        self.tx(|f| {
            let t = f.task(id)?;
            if t.status != "Blocked" {
                return f.deny(who, "task.unblock", id, format!("task '{id}' is {}, not Blocked", t.status));
            }
            let open: i64 = f.q("SELECT count(*) FROM question WHERE task = ?1 AND level = 'human' AND status = 'open'", &[id.into()])?[0][0].as_i64().unwrap_or(0);
            if open > 0 {
                return f.deny(who, "task.unblock", id, format!("{open} question(s) for a person are still open on '{id}'"));
            }
            f.x("UPDATE task SET retries = 0 WHERE id = ?1", &[id.into()])?;
            f.set_status(id, "Ready")?;
            f.audit(who, "task.unblock", id, true, "");
            Ok(())
        })
    }

    /// The launcher pushed the feature branch: the integrated tasks wait for a person.
    pub fn mark_pushed(&self, req: &str) -> Result<usize, String> {
        self.tx(|f| {
            let ids: Vec<String> = f.tasks()?.into_iter().filter(|t| t.req == req && t.status == "Integrated").map(|t| t.id).collect();
            for id in &ids {
                f.set_status(id, "ReadyForHumanReview")?;
            }
            f.audit("launcher", "branch.pushed", req, true, &ids.join(","));
            Ok(ids.len())
        })
    }

    /// A person merged the MR.
    pub fn merge_done(&self, req: &str, who: &str) -> Result<usize, String> {
        self.tx(|f| {
            let ids: Vec<String> = f.tasks()?.into_iter().filter(|t| t.req == req && t.status == "ReadyForHumanReview").map(|t| t.id).collect();
            if ids.is_empty() {
                return f.deny(who, "mr.merged", req, format!("no task of '{req}' is waiting for human review"));
            }
            for id in &ids {
                f.set_status(id, "Done")?;
            }
            f.audit(who, "mr.merged", req, true, &ids.join(","));
            Ok(ids.len())
        })
    }

    pub fn set_stopped(&self, stop: bool, who: &str) -> Result<(), String> {
        self.x("INSERT INTO meta (key, value) VALUES ('stop', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1", &[(if stop { "1" } else { "0" }).into()])?;
        self.audit(who, if stop { "agents.stop" } else { "agents.resume" }, "all", true, "");
        Ok(())
    }

    pub fn agent_control(&self, id: &str, desired: &str, who: &str) -> Result<(), String> {
        if !["run", "stop", "pause"].contains(&desired) {
            return Err("desired is run, pause or stop".into());
        }
        if self.x("UPDATE agent SET desired = ?1 WHERE id = ?2", &[desired.into(), id.into()])? == 0 {
            return Err(format!("no agent '{id}'"));
        }
        self.audit(who, &format!("agent.{desired}"), id, true, "");
        Ok(())
    }

    pub fn agents(&self) -> Result<Vec<Vec<Value>>, String> {
        self.q("SELECT id, role, tool, model, task, status, desired, heartbeat, turns, cost_cents FROM agent ORDER BY id", &[])
    }

    #[cfg(feature = "tls")]
    pub fn tool_of(&self, agent: &str) -> Option<String> {
        self.q("SELECT tool FROM agent WHERE id = ?1", &[agent.into()]).ok()?.first()?.first()?.as_str().map(str::to_string)
    }

    pub fn history(&self, task: &str) -> Result<Vec<(i64, String, String)>, String> {
        Ok(self.q("SELECT ts, what, detail FROM event WHERE task = ?1 ORDER BY id", &[task.into()])?.iter().map(|r| (r[0].as_i64().unwrap_or(0), r[1].as_str().unwrap_or("").into(), r[2].as_str().unwrap_or("").into())).collect())
    }
}

/// For the file hook of a worker: is this agent paused? Reads the hub read-only. Any doubt (no hub file, no row,
/// a busy database) means "no": a pause is a person's convenience, the boundary is the scope of the token.
pub fn agent_is_paused(root: &Path, agent: &str) -> bool {
    let path = root.join(".ai-sdlc/agents.db");
    path.is_file() && Db::open_readonly(&path).ok().and_then(|db| db.query("SELECT desired FROM agent WHERE id = ?1", &[agent.into()]).ok()).and_then(|r| r.first().map(|r| r[0].as_str() == Some("pause"))).unwrap_or(false)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_scope;
