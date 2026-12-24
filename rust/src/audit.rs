//! Append-only audit log. Each row stores the hash of the previous row, so editing or deleting a row
//! breaks the chain and `verify` reports where (docs/design/ai-sdlc-zero-trust.md section 5).
use crate::clock;
use crate::sqlite::{Db, Result, Value};
use sha2::{Digest, Sha256};

pub const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts TEXT NOT NULL,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target TEXT NOT NULL,
  decision TEXT NOT NULL,
  detail TEXT NOT NULL,
  prev_hash TEXT NOT NULL,
  hash TEXT NOT NULL
);
CREATE TRIGGER IF NOT EXISTS audit_no_update BEFORE UPDATE ON audit
BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;
CREATE TRIGGER IF NOT EXISTS audit_no_delete BEFORE DELETE ON audit
BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;
";

const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn row_hash(prev: &str, ts: &str, actor: &str, action: &str, target: &str, decision: &str, detail: &str) -> String {
    let mut h = Sha256::new();
    // length-prefixed fields: ("a","bc") and ("ab","c") must not hash the same
    for part in [prev, ts, actor, action, target, decision, detail] {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// Add one row. `detail` must never contain a secret value; callers pass names only.
/// Reading the last hash and inserting the row happen under one write lock: hooks and MCP servers of
/// several processes append to the same file, and two rows must never claim the same predecessor.
pub fn append(db: &Db, actor: &str, action: &str, target: &str, decision: &str, detail: &str) -> Result<i64> {
    db.exec_batch("BEGIN IMMEDIATE")?;
    match append_locked(db, actor, action, target, decision, detail) {
        Ok(id) => {
            db.exec_batch("COMMIT")?;
            Ok(id)
        }
        Err(e) => {
            let _ = db.exec_batch("ROLLBACK");
            Err(e)
        }
    }
}

fn append_locked(db: &Db, actor: &str, action: &str, target: &str, decision: &str, detail: &str) -> Result<i64> {
    let prev = db
        .query("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", &[])?
        .first()
        .and_then(|r| r[0].as_str().map(str::to_string))
        .unwrap_or_else(|| GENESIS.to_string());
    let ts = clock::now_utc();
    let hash = row_hash(&prev, &ts, actor, action, target, decision, detail);
    db.execute(
        "INSERT INTO audit (ts, actor, action, target, decision, detail, prev_hash, hash) VALUES (?,?,?,?,?,?,?,?)",
        &[ts.into(), actor.into(), action.into(), target.into(), decision.into(), detail.into(), prev.into(), hash.into()],
    )?;
    Ok(db.last_insert_rowid())
}

/// `Ok(None)` when the chain is intact, `Ok(Some(id))` for the first row that does not match.
pub fn verify(db: &Db) -> Result<Option<i64>> {
    let rows = db.query("SELECT id, ts, actor, action, target, decision, detail, prev_hash, hash FROM audit ORDER BY id", &[])?;
    let mut prev = GENESIS.to_string();
    let mut last_id = 0;
    for r in &rows {
        let text = |i: usize| r[i].as_str().unwrap_or("");
        let id = r[0].as_i64().unwrap_or(0);
        let expected = row_hash(&prev, text(1), text(2), text(3), text(4), text(5), text(6));
        // a gap in ids means a row was removed even if the remaining rows chain correctly
        if text(7) != prev || text(8) != expected || (last_id != 0 && id != last_id + 1) {
            return Ok(Some(id));
        }
        prev = expected;
        last_id = id;
    }
    Ok(None)
}

pub fn count(db: &Db) -> Result<i64> {
    Ok(db.query("SELECT count(*) FROM audit", &[])?[0][0].as_i64().unwrap_or(0))
}

#[allow(dead_code)]
pub fn value(s: &str) -> Value {
    Value::Text(s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> (Db, PathBuf) {
        let path = std::env::temp_dir().join(format!("aisdlc-audit-{}-{}.db", name, std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        db.exec_batch(SCHEMA).unwrap();
        (db, path)
    }

    #[test]
    fn intact_chain_verifies() {
        let (db, path) = temp("ok");
        for i in 0..5 {
            append(&db, "worker-1", "task_claim", &format!("T-{}", i), "allow", "").unwrap();
        }
        assert_eq!(verify(&db).unwrap(), None);
        assert_eq!(count(&db).unwrap(), 5);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn triggers_block_update_and_delete() {
        let (db, path) = temp("triggers");
        append(&db, "a", "x", "y", "allow", "").unwrap();
        assert!(db.execute("UPDATE audit SET decision = 'deny'", &[]).is_err());
        assert!(db.execute("DELETE FROM audit", &[]).is_err());
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    /// ZT-05: someone with file access drops the triggers and edits a row; the chain reports it.
    #[test]
    fn tampering_is_detected() {
        let (db, path) = temp("tamper");
        for i in 0..4 {
            append(&db, "w", "act", &format!("t{}", i), "allow", "").unwrap();
        }
        db.exec_batch("DROP TRIGGER audit_no_update; DROP TRIGGER audit_no_delete;").unwrap();
        db.execute("UPDATE audit SET decision = 'allow-all' WHERE id = 2", &[]).unwrap();
        assert_eq!(verify(&db).unwrap(), Some(2));
        db.execute("UPDATE audit SET decision = 'allow' WHERE id = 2", &[]).unwrap();
        assert_eq!(verify(&db).unwrap(), None);
        db.execute("DELETE FROM audit WHERE id = 3", &[]).unwrap();
        assert_eq!(verify(&db).unwrap(), Some(4));
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn field_boundaries_change_the_hash() {
        assert_ne!(row_hash("p", "t", "a", "bc", "x", "y", ""), row_hash("p", "t", "ab", "c", "x", "y", ""));
    }

    #[test]
    fn processes_appending_at_once_keep_one_chain() {
        let path = std::env::temp_dir().join(format!("aisdlc-audit-race-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Db::open(&path).unwrap().exec_batch(SCHEMA).unwrap();
        // one connection per thread, like one process per hook
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let db = Db::open(&path).unwrap();
                    for n in 0..25 {
                        append(&db, "t", "act", &format!("{t}-{n}"), "allow", "").unwrap_or_else(|e| panic!("append failed: {e}"));
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(count(&db).unwrap(), 200);
        assert_eq!(verify(&db).unwrap(), None, "the chain must stay intact");
    }
}
