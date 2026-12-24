//! Hub: the project's `.ai-sdlc/state.db`, shared with the Python engine (`sdlc_learn.py` owns the
//! `incident` and `counter` tables, this file owns the search index). Lessons (`.ai-sdlc/lessons/*.json`)
//! and the knowledge base (`.ai-sdlc/kb/**/*.md`) stay the source of truth, in git; the index is rebuilt
//! when their file list or sizes or times change. Search uses FTS5 when the SQLite build has it, else LIKE.
use crate::json::Json;
use crate::sqlite::{Db, Error, Result, Value};
use crate::util::hex;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS incident (id TEXT PRIMARY KEY, last_seen TEXT, data TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS counter (id TEXT PRIMARY KEY, recurred INTEGER NOT NULL);\
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS query_history (id INTEGER PRIMARY KEY AUTOINCREMENT, ts TEXT NOT NULL, conn TEXT NOT NULL, sql TEXT NOT NULL, rows INTEGER NOT NULL, ms INTEGER NOT NULL, ok INTEGER NOT NULL, actor TEXT NOT NULL);";

const MAX_LESSON_BYTES: u64 = 20_000;
const MAX_KB_BYTES: u64 = 200_000;
const MAX_DEPTH: usize = 6;

#[derive(Debug)]
pub struct HistoryRow {
    pub ts: String,
    pub conn: String,
    pub sql: String,
    pub rows: i64,
    pub ms: i64,
    pub ok: bool,
}

pub struct Hub {
    db: Db,
    pub root: PathBuf,
    fts: bool,
}

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub kind: String,
    pub id: String,
    pub status: String,
    pub title: String,
    pub snippet: String,
}

impl Hit {
    pub fn to_json(&self) -> Json {
        Json::obj([
            ("kind", self.kind.as_str().into()),
            ("id", self.id.as_str().into()),
            ("status", self.status.as_str().into()),
            ("title", self.title.as_str().into()),
            ("snippet", self.snippet.as_str().into()),
        ])
    }
}

struct Doc {
    kind: &'static str,
    id: String,
    status: String,
    title: String,
    body: String,
}

pub fn data_dir(root: &Path) -> PathBuf {
    root.join(".ai-sdlc")
}

impl Hub {
    pub fn open(root: &Path) -> Result<Hub> {
        Hub::open_with(root, std::env::var("AISDLC_NO_FTS").is_ok_and(|v| v == "1"))
    }

    /// `plain` skips FTS5 and searches with LIKE (also the fallback when the SQLite build has no FTS5).
    pub fn open_with(root: &Path, plain: bool) -> Result<Hub> {
        let dir = data_dir(root);
        fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
        let ignore = dir.join(".gitignore");
        if !ignore.exists() {
            let _ = fs::write(&ignore, "state.db\nstate.db-wal\nstate.db-shm\n");
        }
        let db = Db::open(&dir.join("state.db"))?;
        db.query("PRAGMA journal_mode=WAL", &[])?;
        db.exec_batch(SCHEMA)?;
        let fts = !plain
            && db
                .exec_batch(
                    "CREATE VIRTUAL TABLE IF NOT EXISTS doc_fts USING fts5(kind UNINDEXED, id UNINDEXED, status UNINDEXED, \
                     title, body, tokenize='unicode61 remove_diacritics 2')",
                )
                .is_ok();
        if !fts {
            db.exec_batch("CREATE TABLE IF NOT EXISTS doc_plain (kind TEXT NOT NULL, id TEXT NOT NULL, status TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL)")?;
        }
        Ok(Hub { db, root: root.to_path_buf(), fts })
    }

    pub fn uses_fts(&self) -> bool {
        self.fts
    }

    fn table(&self) -> &'static str {
        if self.fts {
            "doc_fts"
        } else {
            "doc_plain"
        }
    }

    /// Hash of the names, sizes and times of every indexed file: cheap, reads no content.
    fn signature(&self) -> String {
        let mut h = Sha256::new();
        for (kind, path) in self.files() {
            if let Ok(m) = fs::metadata(&path) {
                let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
                h.update(format!("{kind}|{}|{}|{t}\n", path.display(), m.len()));
            }
        }
        h.update(if self.fts { "fts" } else { "plain" });
        hex(&h.finalize())
    }

    fn files(&self) -> Vec<(&'static str, PathBuf)> {
        let mut out = Vec::new();
        let mut lessons = Vec::new();
        walk(&data_dir(&self.root).join("lessons"), 1, "json", MAX_LESSON_BYTES, &mut lessons);
        out.extend(lessons.into_iter().map(|p| ("lesson", p)));
        let mut kb = Vec::new();
        walk(&data_dir(&self.root).join("kb"), MAX_DEPTH, "md", MAX_KB_BYTES, &mut kb);
        out.extend(kb.into_iter().map(|p| ("kb", p)));
        out.sort();
        out
    }

    fn read_docs(&self) -> Vec<Doc> {
        let kb_root = data_dir(&self.root).join("kb");
        let mut docs = Vec::new();
        for (kind, path) in self.files() {
            let Ok(text) = fs::read_to_string(&path) else { continue };
            if kind == "lesson" {
                let Ok(j) = Json::parse(&text) else { continue };
                let get = |k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
                let id = get("id");
                if id.is_empty() || path.file_stem().and_then(|s| s.to_str()) != Some(id.as_str()) {
                    continue; // same rule as the Python loader: the file name is the id
                }
                let mut body = format!("{} {} {}", get("cue"), get("lesson"), get("component"));
                if let Some(ev) = j.get("evidence").and_then(Json::as_array) {
                    for e in ev {
                        body.push(' ');
                        body.push_str(e.get("note").and_then(Json::as_str).unwrap_or(""));
                    }
                }
                docs.push(Doc { kind: "lesson", status: get("status"), title: format!("{id} {}", get("cue")), id, body });
            } else {
                let rel = path.strip_prefix(&kb_root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                if rel.starts_with("_proposed/") {
                    continue; // proposals are not knowledge until a person moves them
                }
                let title = text.lines().find_map(|l| l.strip_prefix("# ")).unwrap_or(rel.as_str()).trim().to_string();
                docs.push(Doc { kind: "kb", id: rel, status: "active".into(), title, body: text });
            }
        }
        docs
    }

    /// Rebuild the index when a source file changed. Safe to call from several processes at once.
    pub fn refresh(&self) -> Result<bool> {
        let sig = self.signature();
        if self.stored_signature()?.as_deref() == Some(sig.as_str()) {
            return Ok(false);
        }
        self.db.exec_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<bool> {
            if self.stored_signature()?.as_deref() == Some(sig.as_str()) {
                return Ok(false); // another process did it while we waited for the lock
            }
            let table = self.table();
            self.db.exec_batch(&format!("DELETE FROM {table}"))?;
            for d in self.read_docs() {
                self.db.execute(
                    &format!("INSERT INTO {table} (kind, id, status, title, body) VALUES (?1, ?2, ?3, ?4, ?5)"),
                    &[d.kind.into(), d.id.into(), d.status.into(), d.title.into(), d.body.into()],
                )?;
            }
            self.db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('index_sig', ?1)", &[sig.clone().into()])?;
            Ok(true)
        })();
        match result {
            Ok(v) => {
                self.db.exec_batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.db.exec_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    fn stored_signature(&self) -> Result<Option<String>> {
        let rows = self.db.query("SELECT value FROM meta WHERE key = 'index_sig'", &[])?;
        Ok(rows.first().and_then(|r| r[0].as_str()).map(str::to_string))
    }

    pub fn count(&self, kind: &str) -> Result<i64> {
        let rows = self.db.query(&format!("SELECT count(*) FROM {} WHERE kind = ?1", self.table()), &[kind.into()])?;
        Ok(rows[0][0].as_i64().unwrap_or(0))
    }

    pub fn record_query(&self, conn: &str, sql: &str, rows: usize, ms: u64, ok: bool, actor: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO query_history (ts, conn, sql, rows, ms, ok, actor) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            &[crate::clock::now_utc().into(), conn.into(), sql.into(), (rows as i64).into(), (ms as i64).into(), i64::from(ok).into(), actor.into()],
        )?;
        self.db.execute("DELETE FROM query_history WHERE id <= (SELECT max(id) FROM query_history) - 1000", &[])?;
        Ok(())
    }

    /// Newest first.
    pub fn history(&self, limit: usize) -> Result<Vec<HistoryRow>> {
        let rows = self.db.query("SELECT ts, conn, sql, rows, ms, ok FROM query_history ORDER BY id DESC LIMIT ?1", &[(limit as i64).into()])?;
        Ok(rows.iter().map(|r| HistoryRow { ts: r[0].as_str().unwrap_or("").into(), conn: r[1].as_str().unwrap_or("").into(), sql: r[2].as_str().unwrap_or("").into(), rows: r[3].as_i64().unwrap_or(0), ms: r[4].as_i64().unwrap_or(0), ok: r[5].as_i64() == Some(1) }).collect())
    }

    pub fn incidents(&self) -> Result<i64> {
        Ok(self.db.query("SELECT count(*) FROM incident", &[])?[0][0].as_i64().unwrap_or(0))
    }

    /// Search `kind` ("lesson" or "kb"). Lessons that are not `active` are hidden unless `pending` is set.
    pub fn search(&self, kind: &str, query: &str, limit: usize, pending: bool) -> Result<Vec<Hit>> {
        self.refresh()?;
        let words = tokens(query);
        if words.is_empty() {
            return Err(Error("the query has no searchable word".into()));
        }
        let status = if pending { "" } else { " AND status = 'active'" };
        let limit = limit.clamp(1, 50) as i64;
        let rows = if self.fts {
            let expr = words.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" ");
            self.db.query(
                &format!(
                    "SELECT kind, id, status, title, substr(body, 1, 240) FROM doc_fts \
                     WHERE doc_fts MATCH ?1 AND kind = ?2{status} ORDER BY bm25(doc_fts) LIMIT ?3"
                ),
                &[expr.into(), kind.into(), limit.into()],
            )?
        } else {
            let mut sql = format!("SELECT kind, id, status, title, substr(body, 1, 240) FROM doc_plain WHERE kind = ?1{status}");
            let mut params: Vec<Value> = vec![kind.into()];
            for w in &words {
                params.push(format!("%{w}%").into());
                sql.push_str(&format!(" AND lower(title || ' ' || body) LIKE ?{}", params.len()));
            }
            params.push(limit.into());
            sql.push_str(&format!(" ORDER BY id LIMIT ?{}", params.len()));
            self.db.query(&sql, &params)?
        };
        Ok(rows
            .iter()
            .map(|r| {
                let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
                Hit { kind: s(0), id: s(1), status: s(2), title: s(3), snippet: s(4).replace('\n', " ") }
            })
            .collect())
    }
}

/// Lower-case alphanumeric words, at most 12, each at most 40 characters: nothing a search engine could read as syntax.
pub fn tokens(query: &str) -> Vec<String> {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().take(40).collect::<String>().to_lowercase())
        .take(12)
        .collect()
}

/// Regular files with `ext` under `dir` (no symlinks, size capped), `depth` levels deep.
fn walk(dir: &Path, depth: usize, ext: &str, max: u64, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if depth > 1 {
                walk(&path, depth - 1, ext, max, out);
            }
        } else if meta.is_file() && meta.len() <= max && path.extension().and_then(|s| s.to_str()) == Some(ext) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("aisdlc-hub-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn lesson(root: &Path, id: &str, cue: &str, lesson: &str, status: &str) {
        let dir = root.join(".ai-sdlc/lessons");
        fs::create_dir_all(&dir).unwrap();
        let j = Json::obj([
            ("id", id.into()),
            ("cue", cue.into()),
            ("lesson", lesson.into()),
            ("component", "memory".into()),
            ("status", status.into()),
        ]);
        fs::write(dir.join(format!("{id}.json")), j.to_string()).unwrap();
    }

    fn kb(root: &Path, name: &str, text: &str) {
        let path = root.join(".ai-sdlc/kb").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn tokens_strip_syntax() {
        assert_eq!(tokens("Port \"refused\" OR 1=1; DROP*"), ["port", "refused", "or", "1", "1", "drop"]);
        assert!(tokens("\"\" () *").is_empty());
        assert_eq!(tokens(&"a ".repeat(40)).len(), 12);
        assert_eq!(tokens(&"x".repeat(100))[0].len(), 40);
    }

    fn both(name: &str, check: impl Fn(&Hub)) {
        for plain in [false, true] {
            let root = temp(&format!("{name}{plain}"));
            let hub = Hub::open_with(&root, plain).unwrap();
            assert!(!(plain && hub.uses_fts()), "plain mode must not use FTS5");
            check(&hub);
        }
    }

    #[test]
    fn lessons_are_found_and_only_active_ones_by_default() {
        both("les", |hub| {
            lesson(&hub.root, "LES-aaaaaaaaaa", "Port refused in tests", "Fix the port in .env.example", "active");
            lesson(&hub.root, "LES-bbbbbbbbbb", "Port refused again", "Maybe restart docker", "needs-review");
            let hits = hub.search("lesson", "port refused", 5, false).unwrap();
            assert_eq!(hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["LES-aaaaaaaaaa"]);
            let all = hub.search("lesson", "port refused", 5, true).unwrap();
            assert_eq!(all.len(), 2);
            assert!(hub.search("lesson", "nothing matches this", 5, true).unwrap().is_empty());
            assert!(hub.search("lesson", "\"\" *", 5, true).is_err());
        });
    }

    #[test]
    fn kb_pages_are_found_and_proposals_are_not() {
        both("kb", |hub| {
            kb(&hub.root, "arch/payments.md", "# Payments design\n\nThe outbox table keeps events.\n");
            kb(&hub.root, "_proposed/draft.md", "# Draft\n\noutbox secrets\n");
            let hits = hub.search("kb", "outbox", 5, false).unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!((hits[0].id.as_str(), hits[0].title.as_str()), ("arch/payments.md", "Payments design"));
            assert!(hub.search("lesson", "outbox", 5, true).unwrap().is_empty());
        });
    }

    #[test]
    fn index_follows_the_files() {
        both("fresh", |hub| {
            lesson(&hub.root, "LES-cccccccccc", "Alpha cue", "Do alpha", "active");
            assert_eq!(hub.search("lesson", "alpha", 5, false).unwrap().len(), 1);
            assert!(!hub.refresh().unwrap(), "nothing changed, no rebuild");
            lesson(&hub.root, "LES-dddddddddd", "Alpha again", "Do alpha twice", "active");
            assert_eq!(hub.search("lesson", "alpha", 5, false).unwrap().len(), 2);
            fs::remove_file(hub.root.join(".ai-sdlc/lessons/LES-cccccccccc.json")).unwrap();
            assert_eq!(hub.search("lesson", "alpha", 5, false).unwrap().len(), 1);
        });
    }

    #[test]
    fn a_lesson_whose_name_differs_from_its_id_is_ignored() {
        both("name", |hub| {
            lesson(&hub.root, "LES-eeeeeeeeee", "Beta cue", "Do beta", "active");
            let dir = hub.root.join(".ai-sdlc/lessons");
            fs::rename(dir.join("LES-eeeeeeeeee.json"), dir.join("LES-other.json")).unwrap();
            assert!(hub.search("lesson", "beta", 5, true).unwrap().is_empty());
        });
    }

    #[test]
    fn accents_do_not_break_search_in_plain_mode_for_ascii_and_fts_for_all() {
        let root = temp("accent");
        let hub = Hub::open_with(&root, false).unwrap();
        kb(&root, "vn.md", "# Kiến trúc\n\nBảng sự kiện dùng outbox.\n");
        if hub.uses_fts() {
            assert_eq!(hub.search("kb", "kien truc", 5, false).unwrap().len(), 1);
        }
        assert_eq!(hub.search("kb", "kiến trúc", 5, false).unwrap().len(), 1);
    }
}
