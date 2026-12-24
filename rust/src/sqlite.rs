//! Minimal hand-written binding to the system SQLite library (RS1: no binding crate).
//!
//! Windows ships `winsqlite3.dll` in System32, linked here with `raw-dylib` so no import library or
//! C compiler is needed. Elsewhere the system `libsqlite3` is used.
use std::ffi::{c_char, c_int, CStr, CString};
use std::fmt;
use std::path::Path;
use std::ptr;

#[repr(C)]
struct RawDb {
    _private: [u8; 0],
}
#[repr(C)]
struct RawStmt {
    _private: [u8; 0],
}

const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const OPEN_READONLY: c_int = 0x0000_0001;
const OPEN_READWRITE: c_int = 0x0000_0002;
const OPEN_CREATE: c_int = 0x0000_0004;
const OPEN_FULLMUTEX: c_int = 0x0001_0000;
const TYPE_INTEGER: c_int = 1;
const TYPE_NULL: c_int = 5;
/// SQLITE_TRANSIENT: SQLite copies the bound value before the call returns.
const TRANSIENT: isize = -1;

#[cfg_attr(windows, link(name = "winsqlite3", kind = "raw-dylib"))]
#[cfg_attr(not(windows), link(name = "sqlite3"))]
extern "C" {
    fn sqlite3_open_v2(name: *const c_char, db: *mut *mut RawDb, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut RawDb) -> c_int;
    fn sqlite3_errmsg(db: *mut RawDb) -> *const c_char;
    fn sqlite3_busy_timeout(db: *mut RawDb, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut RawDb,
        sql: *const c_char,
        bytes: c_int,
        stmt: *mut *mut RawStmt,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut RawStmt) -> c_int;
    fn sqlite3_finalize(stmt: *mut RawStmt) -> c_int;
    fn sqlite3_bind_text(stmt: *mut RawStmt, index: c_int, text: *const c_char, bytes: c_int, free: isize) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut RawStmt, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_null(stmt: *mut RawStmt, index: c_int) -> c_int;
    fn sqlite3_column_count(stmt: *mut RawStmt) -> c_int;
    fn sqlite3_column_name(stmt: *mut RawStmt, col: c_int) -> *const c_char;
    fn sqlite3_column_type(stmt: *mut RawStmt, col: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut RawStmt, col: c_int) -> i64;
    fn sqlite3_column_text(stmt: *mut RawStmt, col: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut RawStmt, col: c_int) -> c_int;
    fn sqlite3_changes(db: *mut RawDb) -> c_int;
    fn sqlite3_last_insert_rowid(db: *mut RawDb) -> i64;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Text(String),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Text(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Text(s)
    }
}
impl From<i64> for Value {
    fn from(i: i64) -> Self {
        Value::Int(i)
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Db {
    raw: *mut RawDb,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Db::open_with(path, OPEN_READWRITE | OPEN_CREATE)
    }

    /// Opens an existing file that the connection can only read: the engine refuses every write.
    pub fn open_readonly(path: &Path) -> Result<Db> {
        if !path.is_file() {
            return Err(Error(format!("{} does not exist", path.display())));
        }
        let db = Db::open_with(path, OPEN_READONLY)?;
        db.exec_batch("PRAGMA query_only = ON")?;
        Ok(db)
    }

    fn open_with(path: &Path, mode: c_int) -> Result<Db> {
        let name = path.to_str().ok_or_else(|| Error("path is not UTF-8".into()))?;
        let name = CString::new(name).map_err(|_| Error("path contains NUL".into()))?;
        let mut raw = ptr::null_mut();
        let rc = unsafe { sqlite3_open_v2(name.as_ptr(), &mut raw, mode | OPEN_FULLMUTEX, ptr::null()) };
        let db = Db { raw }; // closed by Drop even when open failed
        if rc != OK {
            return Err(db.error());
        }
        unsafe { sqlite3_busy_timeout(db.raw, 30_000) }; // hooks and servers of several processes share one file
        Ok(db)
    }

    fn error(&self) -> Error {
        if self.raw.is_null() {
            return Error("out of memory".into());
        }
        let msg = unsafe { CStr::from_ptr(sqlite3_errmsg(self.raw)) };
        Error(format!("sqlite: {}", msg.to_string_lossy()))
    }

    /// Run every statement in `sql` (no parameters), e.g. a schema migration.
    pub fn exec_batch(&self, sql: &str) -> Result<()> {
        let text = CString::new(sql).map_err(|_| Error("SQL contains NUL".into()))?;
        let mut rest: *const c_char = text.as_ptr();
        loop {
            let mut stmt = ptr::null_mut();
            let mut tail = ptr::null();
            let rc = unsafe { sqlite3_prepare_v2(self.raw, rest, -1, &mut stmt, &mut tail) };
            if rc != OK {
                return Err(self.error());
            }
            if stmt.is_null() {
                return Ok(()); // only whitespace or comments left
            }
            let step = unsafe { sqlite3_step(stmt) };
            unsafe { sqlite3_finalize(stmt) };
            if step != DONE && step != ROW {
                return Err(self.error());
            }
            rest = tail;
        }
    }

    /// Run one statement; returns the number of changed rows.
    pub fn execute(&self, sql: &str, params: &[Value]) -> Result<usize> {
        let stmt = self.prepare(sql, params)?;
        let rc = unsafe { sqlite3_step(stmt.0) };
        if rc != DONE && rc != ROW {
            return Err(self.error());
        }
        Ok(unsafe { sqlite3_changes(self.raw) } as usize)
    }

    pub fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>> {
        let stmt = self.prepare(sql, params)?;
        let cols = unsafe { sqlite3_column_count(stmt.0) };
        let mut rows = Vec::new();
        loop {
            match unsafe { sqlite3_step(stmt.0) } {
                ROW => rows.push((0..cols).map(|c| unsafe { column(stmt.0, c) }).collect()),
                DONE => return Ok(rows),
                _ => return Err(self.error()),
            }
        }
    }

    /// Like `query`, with the column names, and at most `max_rows` rows (the flag says rows were left out).
    pub fn query_named(&self, sql: &str, params: &[Value], max_rows: usize) -> Result<(Vec<String>, Vec<Vec<Value>>, bool)> {
        let stmt = self.prepare(sql, params)?;
        let cols = unsafe { sqlite3_column_count(stmt.0) };
        let names = (0..cols)
            .map(|c| unsafe {
                let p = sqlite3_column_name(stmt.0, c);
                if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
            })
            .collect();
        let mut rows = Vec::new();
        loop {
            match unsafe { sqlite3_step(stmt.0) } {
                ROW if rows.len() >= max_rows => return Ok((names, rows, true)),
                ROW => rows.push((0..cols).map(|c| unsafe { column(stmt.0, c) }).collect()),
                DONE => return Ok((names, rows, false)),
                _ => return Err(self.error()),
            }
        }
    }

    pub fn last_insert_rowid(&self) -> i64 {
        unsafe { sqlite3_last_insert_rowid(self.raw) }
    }

    fn prepare(&self, sql: &str, params: &[Value]) -> Result<Stmt> {
        let text = CString::new(sql).map_err(|_| Error("SQL contains NUL".into()))?;
        let mut raw = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(self.raw, text.as_ptr(), -1, &mut raw, ptr::null_mut()) } != OK {
            return Err(self.error());
        }
        let stmt = Stmt(raw);
        for (i, value) in params.iter().enumerate() {
            let index = (i + 1) as c_int;
            let rc = match value {
                Value::Null => unsafe { sqlite3_bind_null(raw, index) },
                Value::Int(n) => unsafe { sqlite3_bind_int64(raw, index, *n) },
                Value::Text(s) => {
                    let len = c_int::try_from(s.len()).map_err(|_| Error("text too long".into()))?;
                    unsafe { sqlite3_bind_text(raw, index, s.as_ptr() as *const c_char, len, TRANSIENT) }
                }
            };
            if rc != OK {
                return Err(self.error());
            }
        }
        Ok(stmt)
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { sqlite3_close_v2(self.raw) };
        }
    }
}

struct Stmt(*mut RawStmt);

impl Drop for Stmt {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0) };
    }
}

unsafe fn column(stmt: *mut RawStmt, col: c_int) -> Value {
    match sqlite3_column_type(stmt, col) {
        TYPE_NULL => Value::Null,
        TYPE_INTEGER => Value::Int(sqlite3_column_int64(stmt, col)),
        _ => {
            let ptr = sqlite3_column_text(stmt, col);
            if ptr.is_null() {
                return Value::Null;
            }
            let len = sqlite3_column_bytes(stmt, col) as usize;
            Value::Text(String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("aisdlc-test-{}-{}.db", name, std::process::id()));
        let _ = std::fs::remove_file(&path);
        (Db::open(&path).unwrap(), path)
    }

    #[test]
    fn round_trip_values() {
        let (db, path) = temp_db("values");
        db.exec_batch("CREATE TABLE t (a INTEGER, b TEXT, c TEXT); -- comment\n").unwrap();
        let n = db.execute("INSERT INTO t VALUES (?, ?, ?)", &[42.into(), "xin chào".into(), Value::Null]).unwrap();
        assert_eq!(n, 1);
        let rows = db.query("SELECT a, b, c FROM t", &[]).unwrap();
        assert_eq!(rows, vec![vec![Value::Int(42), Value::Text("xin chào".into()), Value::Null]]);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn errors_carry_the_message() {
        let (db, path) = temp_db("errors");
        let err = db.execute("SELECT * FROM missing", &[]).unwrap_err();
        assert!(err.0.contains("missing"), "{}", err);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn text_with_quotes_is_bound_not_spliced() {
        let (db, path) = temp_db("inject");
        db.exec_batch("CREATE TABLE t (b TEXT)").unwrap();
        db.execute("INSERT INTO t VALUES (?)", &["x'); DROP TABLE t; --".into()]).unwrap();
        assert_eq!(db.query("SELECT count(*) FROM t", &[]).unwrap()[0][0], Value::Int(1));
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
