//! Issue tracker (`aisdlc issue`, the console's board, the `issue_*` MCP tools): epics, stories, tasks and bugs of
//! one project in `.ai-sdlc/tracker.db` (git ignores it). Every change is kept in the issue's history. An AI tool
//! may move work up to `review`; only a person sets `done`.
use crate::detect;
use crate::json::Json;
use crate::sqlite::{Db, Value};
use std::path::Path;

pub const KINDS: [&str; 4] = ["task", "story", "bug", "epic"];
pub const STATUSES: [&str; 5] = ["backlog", "todo", "doing", "review", "done"];
/// Fields that `update` accepts.
pub const FIELDS: [&str; 9] = ["title", "kind", "status", "priority", "assignee", "labels", "sprint", "parent", "body"];

const SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS issue (num INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL,\
 status TEXT NOT NULL, priority INTEGER NOT NULL, assignee TEXT NOT NULL, labels TEXT NOT NULL, sprint TEXT NOT NULL, parent INTEGER NOT NULL,\
 created TEXT NOT NULL, updated TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS comment (id INTEGER PRIMARY KEY AUTOINCREMENT, num INTEGER NOT NULL, ts TEXT NOT NULL, actor TEXT NOT NULL, text TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY AUTOINCREMENT, num INTEGER NOT NULL, ts TEXT NOT NULL, actor TEXT NOT NULL, field TEXT NOT NULL, old TEXT NOT NULL, new TEXT NOT NULL);";

#[derive(Debug, Clone)]
pub struct Issue {
    pub num: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub priority: i64,
    pub assignee: String,
    pub labels: String,
    pub sprint: String,
    pub parent: i64,
    pub updated: String,
}

impl Issue {
    pub fn key(&self) -> String {
        format!("T-{}", self.num)
    }

    pub fn to_json(&self) -> Json {
        Json::obj([
            ("key", self.key().as_str().into()),
            ("kind", self.kind.as_str().into()),
            ("title", self.title.as_str().into()),
            ("body", self.body.as_str().into()),
            ("status", self.status.as_str().into()),
            ("priority", self.priority.into()),
            ("assignee", self.assignee.as_str().into()),
            ("labels", self.labels.as_str().into()),
            ("sprint", self.sprint.as_str().into()),
            ("parent", if self.parent > 0 { format!("T-{}", self.parent) } else { String::new() }.as_str().into()),
            ("updated", self.updated.as_str().into()),
        ])
    }
}

#[derive(Default)]
pub struct Filter {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub assignee: Option<String>,
    pub sprint: Option<String>,
    pub text: Option<String>,
}

pub struct Tracker {
    db: Db,
}

/// `T-12`, `t-12` or `12`.
pub fn parse_key(s: &str) -> Result<i64, String> {
    let digits = s.trim().trim_start_matches(['T', 't']).trim_start_matches('-');
    digits.parse().ok().filter(|n| *n > 0).ok_or_else(|| format!("'{s}' is not an issue key such as T-12"))
}

fn clean(field: &str, value: &str) -> Result<String, String> {
    let v = if field == "body" { value.trim_end().to_string() } else { value.split_whitespace().collect::<Vec<_>>().join(" ") };
    let max = match field {
        "body" => 8000,
        "title" | "labels" => 200,
        _ => 40,
    };
    if v.chars().count() > max || v.contains('\0') {
        return Err(format!("'{field}' is longer than {max} characters"));
    }
    if !detect::scan(&v).is_empty() {
        return Err(format!("'{field}' looks like it holds a secret: keep it in the vault and name it instead"));
    }
    match field {
        "title" if v.is_empty() => Err("an issue needs a title".into()),
        "kind" if !KINDS.contains(&v.as_str()) => Err(format!("kind is one of {}", KINDS.join(", "))),
        "status" if !STATUSES.contains(&v.as_str()) => Err(format!("status is one of {}", STATUSES.join(", "))),
        "priority" if !v.parse::<i64>().is_ok_and(|p| (1..=5).contains(&p)) => Err("priority is 1 (highest) to 5".into()),
        _ => Ok(v),
    }
}

impl Tracker {
    pub fn open(root: &Path) -> Result<Tracker, String> {
        let dir = root.join(".ai-sdlc");
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        ignore(&dir, "tracker.db");
        let db = Db::open(&dir.join("tracker.db")).map_err(|e| e.0)?;
        db.exec_batch(SCHEMA).map_err(|e| e.0)?;
        Ok(Tracker { db })
    }

    fn now() -> String {
        crate::clock::now_utc()
    }

    fn rows(&self, tail: &str, params: &[Value]) -> Result<Vec<Issue>, String> {
        let sql = format!("SELECT num, kind, title, body, status, priority, assignee, labels, sprint, parent, updated FROM issue {tail}");
        Ok(self
            .db
            .query(&sql, params)
            .map_err(|e| e.0)?
            .into_iter()
            .map(|r| {
                let t = |i: usize| r[i].as_str().unwrap_or("").to_string();
                let n = |i: usize| r[i].as_i64().unwrap_or(0);
                Issue { num: n(0), kind: t(1), title: t(2), body: t(3), status: t(4), priority: n(5), assignee: t(6), labels: t(7), sprint: t(8), parent: n(9), updated: t(10) }
            })
            .collect())
    }

    pub fn get(&self, num: i64) -> Result<Issue, String> {
        self.rows("WHERE num = ?1", &[num.into()])?.pop().ok_or_else(|| format!("there is no issue T-{num}"))
    }

    /// Highest priority first, then the oldest.
    pub fn list(&self, f: &Filter) -> Result<Vec<Issue>, String> {
        let all = self.rows("ORDER BY priority, num LIMIT 2000", &[])?;
        let is = |want: &Option<String>, have: &str| want.as_deref().filter(|w| !w.is_empty()).is_none_or(|w| w == have);
        let text = f.text.as_deref().unwrap_or("").to_lowercase();
        Ok(all
            .into_iter()
            .filter(|i| is(&f.status, &i.status) && is(&f.kind, &i.kind) && is(&f.assignee, &i.assignee) && is(&f.sprint, &i.sprint))
            .filter(|i| text.is_empty() || format!("{} {} {} {}", i.key(), i.title, i.body, i.labels).to_lowercase().contains(&text))
            .collect())
    }

    fn parent_of(&self, value: &str, child: i64) -> Result<i64, String> {
        if value.is_empty() || value == "0" {
            return Ok(0);
        }
        let parent = parse_key(value)?;
        let mut at = parent;
        for _ in 0..50 {
            if at == child {
                return Err("an issue cannot be under itself".into());
            }
            at = self.get(at)?.parent;
            if at == 0 {
                return Ok(parent);
            }
        }
        Err("the parents form a loop or are too deep".into())
    }

    pub fn create(&self, fields: &[(&str, &str)], actor: &str) -> Result<i64, String> {
        let mut v: Vec<(&str, String)> = [("kind", "task"), ("title", ""), ("body", ""), ("status", "backlog"), ("priority", "3"), ("assignee", ""), ("labels", ""), ("sprint", ""), ("parent", "")]
            .iter()
            .map(|(k, d)| (*k, d.to_string()))
            .collect();
        for (k, value) in fields {
            let slot = v.iter_mut().find(|(n, _)| n == k).ok_or_else(|| format!("unknown field '{k}'"))?;
            if !value.trim().is_empty() {
                slot.1 = value.to_string();
            }
        }
        for (k, value) in &mut v {
            if *k != "parent" {
                *value = clean(k, value)?;
            }
        }
        let parent = self.parent_of(v[8].1.trim(), 0)?;
        let now = Self::now();
        let text = |i: usize| Value::from(v[i].1.as_str());
        self.db
            .execute(
                "INSERT INTO issue (kind, title, body, status, priority, assignee, labels, sprint, parent, created, updated) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)",
                &[text(0), text(1), text(2), text(3), v[4].1.parse::<i64>().unwrap_or(3).into(), text(5), text(6), text(7), parent.into(), now.as_str().into()],
            )
            .map_err(|e| e.0)?;
        let num = self.db.query("SELECT last_insert_rowid()", &[]).map_err(|e| e.0)?[0][0].as_i64().unwrap_or(0);
        self.log(num, actor, "created", "", &v[1].1)?;
        Ok(num)
    }

    fn log(&self, num: i64, actor: &str, field: &str, old: &str, new: &str) -> Result<(), String> {
        let short = |s: &str| s.chars().take(200).collect::<String>();
        self.db
            .execute("INSERT INTO history (num, ts, actor, field, old, new) VALUES (?1,?2,?3,?4,?5,?6)", &[num.into(), Self::now().as_str().into(), actor.into(), field.into(), short(old).as_str().into(), short(new).as_str().into()])
            .map(|_| ())
            .map_err(|e| e.0)
    }

    /// Changes only the named fields; returns how many differed. Nothing is written when one value is bad.
    pub fn update(&self, num: i64, changes: &[(&str, &str)], actor: &str) -> Result<usize, String> {
        let before = self.get(num)?;
        let mut todo = Vec::new();
        for (field, value) in changes {
            if !FIELDS.contains(field) {
                return Err(format!("unknown field '{field}'"));
            }
            let (old, new) = if *field == "parent" {
                (before.parent.to_string(), self.parent_of(value.trim(), num)?.to_string())
            } else {
                let old = match *field {
                    "title" => before.title.clone(),
                    "kind" => before.kind.clone(),
                    "status" => before.status.clone(),
                    "priority" => before.priority.to_string(),
                    "assignee" => before.assignee.clone(),
                    "labels" => before.labels.clone(),
                    "sprint" => before.sprint.clone(),
                    _ => before.body.clone(),
                };
                (old, clean(field, value)?)
            };
            if old != new {
                todo.push((*field, old, new));
            }
        }
        for (field, old, new) in &todo {
            // `field` is one of FIELDS, checked above
            let value: Value = if matches!(*field, "priority" | "parent") { new.parse::<i64>().unwrap_or(0).into() } else { new.as_str().into() };
            self.db.execute(&format!("UPDATE issue SET {field} = ?1, updated = ?2 WHERE num = ?3"), &[value, Self::now().as_str().into(), num.into()]).map_err(|e| e.0)?;
            self.log(num, actor, field, old, new)?;
        }
        Ok(todo.len())
    }

    pub fn comment(&self, num: i64, text: &str, actor: &str) -> Result<(), String> {
        self.get(num)?;
        let text = clean("body", text)?;
        if text.is_empty() {
            return Err("the comment is empty".into());
        }
        self.db.execute("INSERT INTO comment (num, ts, actor, text) VALUES (?1,?2,?3,?4)", &[num.into(), Self::now().as_str().into(), actor.into(), text.as_str().into()]).map(|_| ()).map_err(|e| e.0)
    }

    /// (time, who, text), oldest first.
    pub fn comments(&self, num: i64) -> Result<Vec<[String; 3]>, String> {
        let rows = self.db.query("SELECT ts, actor, text FROM comment WHERE num = ?1 ORDER BY id", &[num.into()]).map_err(|e| e.0)?;
        Ok(rows.into_iter().map(|r| [0, 1, 2].map(|i| r[i].as_str().unwrap_or("").to_string())).collect())
    }

    /// (time, who, field, old, new), newest first.
    pub fn history(&self, num: i64) -> Result<Vec<[String; 5]>, String> {
        let rows = self.db.query("SELECT ts, actor, field, old, new FROM history WHERE num = ?1 ORDER BY id DESC LIMIT 100", &[num.into()]).map_err(|e| e.0)?;
        Ok(rows.into_iter().map(|r| [0, 1, 2, 3, 4].map(|i| r[i].as_str().unwrap_or("").to_string())).collect())
    }
}

/// Keeps runtime files of a tool out of git: adds `name` (and its SQLite side files) to `.ai-sdlc/.gitignore`.
pub fn ignore(dir: &Path, name: &str) {
    let file = dir.join(".gitignore");
    let mut text = std::fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|l| l.trim() == name) {
        return;
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{name}\n{name}-wal\n{name}-shm\n"));
    let _ = std::fs::write(file, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker(name: &str) -> Tracker {
        let dir = std::env::temp_dir().join(format!("aisdlc-tracker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Tracker::open(&dir).unwrap()
    }

    #[test]
    fn create_move_comment_and_keep_the_history() {
        let t = tracker("flow");
        let epic = t.create(&[("title", "Payments"), ("kind", "epic")], "ann").unwrap();
        let task = t.create(&[("title", "  Retry   once "), ("parent", "T-1"), ("priority", "1")], "ann").unwrap();
        assert_eq!(t.get(task).unwrap().title, "Retry once");
        assert_eq!(t.update(task, &[("status", "doing"), ("assignee", "claude"), ("priority", "1")], "ann").unwrap(), 2);
        t.comment(task, "started", "claude").unwrap();
        assert_eq!(t.comments(task).unwrap()[0][2], "started");
        assert_eq!(t.history(task).unwrap().len(), 3);
        assert_eq!(t.list(&Filter { status: Some("doing".into()), text: Some("retry".into()), ..Default::default() }).unwrap().len(), 1);
        assert!(t.update(epic, &[("parent", "T-2")], "ann").unwrap_err().contains("itself"), "no loops");
    }

    #[test]
    fn bad_values_and_secrets_change_nothing() {
        let t = tracker("bad");
        let n = t.create(&[("title", "x")], "ann").unwrap();
        for (field, value) in [("status", "closed"), ("priority", "9"), ("kind", "chore"), ("title", " "), ("parent", "T-99")] {
            assert!(t.update(n, &[("assignee", "bob"), (field, value)], "ann").is_err(), "{field}={value}");
        }
        let key = format!("ghp_{}", "a1B2".repeat(9));
        assert!(t.create(&[("title", &key)], "ann").unwrap_err().contains("secret"));
        assert!(t.comment(n, &key, "ann").is_err());
        assert_eq!(t.get(n).unwrap().assignee, "");
        assert!(parse_key("T-0").is_err() && parse_key("x").is_err());
        assert_eq!(parse_key("t-7").unwrap(), 7);
    }
}
