//! `aisdlc db`: a database client (docs/roadmap.md section 8). SQLite and PostgreSQL. Read-only by default:
//! a statement must be a single SELECT-like statement, SQLite opens the file read-only, PostgreSQL runs it
//! inside `BEGIN READ ONLY` on a session whose default is read-only. The statement check is a second line:
//! the real limit is the database account, so give the connection an account that can only read.
//! Connections live in `.ai-sdlc/db/connections.json`; a password is only ever `secret:<name>`.
use crate::json::Json;
use crate::pg;
use crate::secretref::Resolver;
use crate::sqlite::{Db, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FORBIDDEN: [&str; 36] = [
    "insert", "update", "delete", "merge", "drop", "alter", "create", "truncate", "grant", "revoke", "copy", "call", "do", "execute", "vacuum", "reindex", "cluster", "lock", "refresh", "comment", "security", "prepare", "listen", "notify", "unlisten", "discard",
    "reset", "set", "attach", "detach", "into", "replace", "begin", "commit", "rollback", "savepoint",
];
const FORBIDDEN_FUNCTIONS: [&str; 12] = ["pg_read_file", "pg_read_binary_file", "pg_ls_dir", "pg_terminate_backend", "pg_cancel_backend", "lo_import", "lo_export", "dblink", "pg_reload_conf", "set_config", "pg_file_write", "load_extension"];
const READ_PRAGMAS: [&str; 11] = ["table_info", "table_xinfo", "table_list", "index_list", "index_info", "index_xinfo", "foreign_key_list", "database_list", "collation_list", "function_list", "compile_options"];

/// The statement with comments removed and the inside of every string and quoted name blanked out.
pub fn skeleton(sql: &str) -> Result<String, String> {
    let c: Vec<char> = sql.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '-' if c.get(i + 1) == Some(&'-') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut depth = 1;
                i += 2;
                while i < c.len() && depth > 0 {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 1;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 1;
                    }
                    i += 1;
                }
                if depth > 0 {
                    return Err("a comment is not closed".into());
                }
                out.push(' ');
            }
            q @ ('\'' | '"' | '`') => {
                i += 1;
                loop {
                    match c.get(i) {
                        None => return Err("a quoted string or name is not closed".into()),
                        Some(&x) if x == q && c.get(i + 1) == Some(&q) => i += 2,
                        Some(&x) if x == q => break,
                        Some(_) => i += 1,
                    }
                }
                out.push_str(&format!("{q}{q}"));
                i += 1;
            }
            '$' if c.get(i + 1).is_some_and(|x| *x == '$' || x.is_alphabetic() || *x == '_') => {
                // PostgreSQL dollar quoting: $tag$ ... $tag$
                let tag_end = c[i + 1..].iter().position(|&x| x == '$').map(|p| i + 1 + p);
                match tag_end.filter(|&e| c[i + 1..e].iter().all(|x| x.is_alphanumeric() || *x == '_')) {
                    Some(e) => {
                        let tag: String = c[i..=e].iter().collect();
                        let rest: String = c[e + 1..].iter().collect();
                        let end = rest.find(&tag).ok_or("a $-quoted string is not closed")?;
                        i = e + 1 + rest[..end].chars().count() + tag.chars().count();
                        out.push_str("''");
                    }
                    None => {
                        out.push('$');
                        i += 1;
                    }
                }
            }
            x => {
                out.push(x);
                i += 1;
            }
        }
    }
    Ok(out)
}

fn words(skel: &str) -> Vec<String> {
    skel.split(|ch: char| !(ch.is_alphanumeric() || ch == '_')).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// Ok when the text is one statement that only reads.
pub fn check_read_only(sql: &str) -> Result<(), String> {
    let skel = skeleton(sql)?;
    let body = skel.trim().trim_end_matches(';').trim();
    if body.is_empty() {
        return Err("the statement is empty".into());
    }
    if body.contains(';') {
        return Err("one statement at a time".into());
    }
    let w = words(body);
    let mut rest: &[String] = &w;
    let mut explained = false;
    if rest.first().map(String::as_str) == Some("explain") {
        explained = true;
        rest = &rest[1..];
        while rest.first().is_some_and(|x| ["analyze", "verbose", "query", "plan", "costs", "buffers", "format", "json", "text", "yaml", "xml", "true", "false", "on", "off", "timing", "summary", "settings", "wal"].contains(&x.as_str())) {
            rest = &rest[1..];
        }
    }
    let first = rest.first().map(String::as_str).unwrap_or("");
    if first == "pragma" {
        let name = rest.get(1).map(String::as_str).unwrap_or("");
        return if !body.contains('=') && READ_PRAGMAS.contains(&name) { Ok(()) } else { Err(format!("PRAGMA {name} is not one of the read-only ones: {}", READ_PRAGMAS.join(", "))) };
    }
    if explained && !["select", "with", "values", "table"].contains(&first) {
        return Err("EXPLAIN is only allowed in front of a SELECT".into());
    }
    if !["select", "with", "show", "values", "table", "describe", "desc"].contains(&first) {
        return Err(format!("'{first}' is not a read-only statement: only SELECT, WITH, SHOW, VALUES, TABLE, EXPLAIN SELECT and a few PRAGMAs are allowed (use --write on a local or dev database)"));
    }
    if let Some(bad) = rest.iter().skip(1).find(|x| FORBIDDEN.contains(&x.as_str())) {
        return Err(format!("the word '{bad}' is not allowed in a read-only statement"));
    }
    if let Some(bad) = w.iter().find(|x| FORBIDDEN_FUNCTIONS.contains(&x.as_str())) {
        return Err(format!("the function '{bad}' is not allowed in a read-only statement"));
    }
    Ok(())
}

// --- connections -------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Kind {
    Sqlite { path: PathBuf },
    /// `tls`: encrypt and check the server certificate and name (`sslmode: verify-full`); `ca` is an extra PEM file of trusted roots.
    Postgres { host: String, port: u16, database: String, user: String, password: String, tls: bool, ca: Option<PathBuf> },
}

#[derive(Debug, Clone)]
pub struct Connection {
    pub name: String,
    pub kind: Kind,
    pub env: String,
    pub mcp: bool,
}

pub fn parse_connections(j: &Json, base: &Path) -> Result<Vec<Connection>, String> {
    let Json::Obj(items) = j else { return Err("connections.json must be an object: {\"name\": {...}}".into()) };
    items
        .iter()
        .map(|(name, c)| {
            let at = |m: &str| format!("connection '{name}': {m}");
            if !crate::vault::valid_name(name) {
                return Err(at("the name may have letters, digits, '-' and '_' only"));
            }
            let get = |k: &str| c.get(k).and_then(Json::as_str);
            let env = get("env").unwrap_or("local").to_string();
            if !["local", "dev", "stg", "prod"].contains(&env.as_str()) {
                return Err(at("env must be local, dev, stg or prod"));
            }
            let kind = match get("kind") {
                Some("sqlite") => Kind::Sqlite { path: base.join(get("path").ok_or_else(|| at("a sqlite connection needs 'path'"))?) },
                Some("postgres") => {
                    let password = get("password").unwrap_or("").to_string();
                    if !password.is_empty() && crate::secretref::parse_ref(&password).is_none() {
                        return Err(at("the password must be secret:<name> (a vault secret), never the password itself"));
                    }
                    let host = get("host").unwrap_or("localhost").to_string();
                    let loopback = ["localhost", "127.0.0.1", "::1"].contains(&host.as_str());
                    let tls = match get("sslmode") {
                        None => !loopback,
                        Some("verify-full") => true,
                        Some("disable") => false,
                        Some(other) => return Err(at(&format!("sslmode '{other}' is not verify-full or disable (a connection that is encrypted but not checked is not offered)"))),
                    };
                    Kind::Postgres {
                        tls,
                        ca: get("sslrootcert").map(|p| base.join(p)),
                        host,
                        port: c.get("port").and_then(Json::as_i64).filter(|p| (1..65536).contains(p)).unwrap_or(5432) as u16,
                        database: get("database").ok_or_else(|| at("needs 'database'"))?.to_string(),
                        user: get("user").ok_or_else(|| at("needs 'user'"))?.to_string(),
                        password,
                    }
                }
                _ => return Err(at("kind must be sqlite or postgres")),
            };
            Ok(Connection { name: name.clone(), kind, env, mcp: c.get("mcp").and_then(Json::as_bool).unwrap_or(false) })
        })
        .collect()
}

pub fn load_connections(root: &Path) -> Result<Vec<Connection>, String> {
    let path = root.join(".ai-sdlc/db/connections.json");
    let text = std::fs::read_to_string(&path).map_err(|_| format!("{} is missing: define the connections there", path.display()))?;
    parse_connections(&Json::parse(&text)?, root)
}

pub fn find(root: &Path, name: &str) -> Result<Connection, String> {
    load_connections(root)?.into_iter().find(|c| c.name == name).ok_or_else(|| format!("no connection named '{name}' in .ai-sdlc/db/connections.json"))
}

// --- running -----------------------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
    pub tag: String,
}

impl Table {
    pub fn to_json(&self) -> Json {
        Json::obj([
            ("columns", Json::Arr(self.columns.iter().map(|c| c.as_str().into()).collect())),
            ("rows", Json::Arr(self.rows.iter().map(|r| Json::Arr(r.iter().map(|v| v.clone().into()).collect())).collect())),
            ("truncated", self.truncated.into()),
        ])
    }

    pub fn render(&self) -> String {
        if self.columns.is_empty() {
            return format!("{}\n", if self.tag.is_empty() { "OK" } else { &self.tag });
        }
        let cell = |v: &Option<String>| v.as_deref().map_or("NULL".to_string(), |s| s.replace('\n', "\\n").chars().take(60).collect());
        let mut width: Vec<usize> = self.columns.iter().map(|c| c.chars().count()).collect();
        for r in &self.rows {
            for (i, v) in r.iter().enumerate() {
                width[i] = width[i].max(cell(v).chars().count());
            }
        }
        let line = |cells: Vec<String>| cells.iter().enumerate().map(|(i, c)| format!("{c:<w$}", w = width[i])).collect::<Vec<_>>().join(" | ").trim_end().to_string();
        let mut out = line(self.columns.clone()) + "\n" + &width.iter().map(|w| "-".repeat(*w)).collect::<Vec<_>>().join("-+-") + "\n";
        for r in &self.rows {
            out.push_str(&line(r.iter().map(cell).collect()));
            out.push('\n');
        }
        out.push_str(&format!("({} row{}{})\n", self.rows.len(), if self.rows.len() == 1 { "" } else { "s" }, if self.truncated { ", more rows were left out" } else { "" }));
        out
    }
}

pub struct Run<'a> {
    pub sql: &'a str,
    pub write: bool,
    pub max_rows: usize,
}

fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Int(i) => Some(i.to_string()),
        Value::Text(s) => Some(s.clone()),
    }
}

pub fn execute(c: &Connection, r: &Run, resolver: &mut Resolver) -> Result<Table, String> {
    if !r.write {
        check_read_only(r.sql)?;
    } else if !["local", "dev"].contains(&c.env.as_str()) {
        return Err(format!("--write is only allowed on local and dev connections ('{}' is {})", c.name, c.env));
    }
    match &c.kind {
        Kind::Sqlite { path } => {
            let db = if r.write { Db::open(path) } else { Db::open_readonly(path) }.map_err(|e| e.to_string())?;
            let (columns, rows, truncated) = db.query_named(r.sql, &[], r.max_rows).map_err(|e| e.to_string())?;
            Ok(Table { columns, rows: rows.iter().map(|row| row.iter().map(text_of).collect()).collect(), truncated, tag: String::new() })
        }
        Kind::Postgres { host, port, database, user, password, tls, ca } => {
            let secret = if password.is_empty() { String::new() } else { resolver.value(password).map_err(|e| e.to_string())? };
            let connector = if *tls { Some(crate::tls::connector(ca.clone().or_else(|| std::env::var_os("AISDLC_CA_FILE").map(PathBuf::from)).as_deref())?) } else { None };
            let mut client = pg::Client::connect(&pg::Settings { tls: connector.as_ref(), host, port: *port, database, user, password: &secret, read_only: !r.write, timeout: Duration::from_secs(30) }).map_err(|e| resolver.mask(&e))?;
            let result = (|| {
                if !r.write {
                    client.query("BEGIN READ ONLY", 0)?;
                }
                let sets = client.query(r.sql, r.max_rows);
                if !r.write {
                    let _ = client.query("ROLLBACK", 0);
                }
                sets
            })();
            client.close();
            let set = result.map_err(|e| resolver.mask(&e))?.into_iter().next().unwrap_or_default();
            Ok(Table { columns: set.columns, rows: set.rows, truncated: set.truncated, tag: set.tag })
        }
    }
}

/// A listing of tables and columns. `table` limits it to one table (letters, digits, `_`, `.`).
pub fn schema(c: &Connection, table: Option<&str>, resolver: &mut Resolver) -> Result<Table, String> {
    if let Some(t) = table {
        if t.is_empty() || !t.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.') {
            return Err("a table name has letters, digits, '_' and '.' only".into());
        }
    }
    let sql = match (&c.kind, table) {
        (Kind::Sqlite { .. }, None) => "SELECT m.name AS \"table\", p.name AS \"column\", p.type AS type, p.\"notnull\" AS not_null, p.pk AS pk FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type IN ('table','view') AND m.name NOT LIKE 'sqlite_%' ORDER BY m.name, p.cid".to_string(),
        (Kind::Sqlite { .. }, Some(t)) => format!("SELECT m.name AS \"table\", p.name AS \"column\", p.type AS type, p.\"notnull\" AS not_null, p.pk AS pk FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type IN ('table','view') AND m.name = '{t}' ORDER BY p.cid"),
        (Kind::Postgres { .. }, None) => "SELECT table_schema, table_name, column_name, data_type, is_nullable FROM information_schema.columns WHERE table_schema NOT IN ('pg_catalog','information_schema') ORDER BY table_schema, table_name, ordinal_position".to_string(),
        (Kind::Postgres { .. }, Some(t)) => format!("SELECT table_schema, table_name, column_name, data_type, is_nullable FROM information_schema.columns WHERE table_schema NOT IN ('pg_catalog','information_schema') AND (table_name = '{t}' OR table_schema || '.' || table_name = '{t}') ORDER BY table_schema, table_name, ordinal_position"),
    };
    execute(c, &Run { sql: &sql, write: false, max_rows: 5000 }, resolver)
}

// --- comparing two schemas ------------------------------------------------------------------------------

/// One column, the same shape for every engine.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Col {
    /// `table`, or `schema.table` on PostgreSQL
    pub table: String,
    pub column: String,
    pub ty: String,
    pub nullable: bool,
}

/// Every column of every table and view of a connection (read-only, through `schema`).
pub fn columns(c: &Connection, resolver: &mut Resolver) -> Result<Vec<Col>, String> {
    let t = schema(c, None, resolver)?;
    let get = |r: &[Option<String>], i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    Ok(t.rows
        .iter()
        .map(|r| match c.kind {
            // table, column, type, not_null, pk
            Kind::Sqlite { .. } => Col { table: get(r, 0), column: get(r, 1), ty: get(r, 2).to_lowercase(), nullable: get(r, 3) != "1" },
            // table_schema, table_name, column_name, data_type, is_nullable
            Kind::Postgres { .. } => Col { table: format!("{}.{}", get(r, 0), get(r, 1)), column: get(r, 2), ty: get(r, 3).to_lowercase(), nullable: get(r, 4) == "YES" },
        })
        .collect())
}

/// (table, object) -> (kind, columns, referenced columns)
type Groups = std::collections::BTreeMap<(String, String), (String, Vec<String>, Vec<String>)>;

/// Primary keys, indexes and foreign keys as (table, definition). Names are left out: they differ between
/// databases built by different migrations, while the definition is what matters.
pub fn keys(c: &Connection, resolver: &mut Resolver) -> Result<Vec<(String, String)>, String> {
    let mut rows = |sql: &str| execute(c, &Run { sql, write: false, max_rows: 5000 }, resolver).map(|t| t.rows);
    let get = |r: &[Option<String>], i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    let mut out = Vec::new();
    if matches!(c.kind, Kind::Postgres { .. }) {
        for r in rows("SELECT schemaname, tablename, indexname, indexdef FROM pg_indexes WHERE schemaname NOT IN ('pg_catalog','information_schema')")? {
            let (name, mut definition) = (get(&r, 2), get(&r, 3));
            for written in [format!(" INDEX {name} ON "), format!(" INDEX \"{name}\" ON ")] {
                definition = definition.replacen(&written, " INDEX ON ", 1);
            }
            out.push((format!("{}.{}", get(&r, 0), get(&r, 1)), definition));
        }
        for r in rows("SELECT n.nspname, c.relname, pg_get_constraintdef(o.oid) FROM pg_constraint o JOIN pg_class c ON c.oid = o.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname NOT IN ('pg_catalog','information_schema')")? {
            out.push((format!("{}.{}", get(&r, 0), get(&r, 1)), get(&r, 2)));
        }
    } else {
        let mut groups = Groups::new();
        for r in rows("SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND p.pk > 0 ORDER BY m.name, p.pk")? {
            groups.entry((get(&r, 0), "pk".into())).or_insert_with(|| ("primary key".into(), Vec::new(), Vec::new())).1.push(get(&r, 1));
        }
        for r in rows("SELECT m.name, l.name, l.\"unique\", l.partial, i.name FROM sqlite_master m, pragma_index_list(m.name) l, pragma_index_info(l.name) i WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND l.origin <> 'pk' ORDER BY m.name, l.name, i.seqno")? {
            let kind = format!("{}{}index", if get(&r, 3) == "1" { "partial " } else { "" }, if get(&r, 2) == "1" { "unique " } else { "" });
            let column = Some(get(&r, 4)).filter(|c| !c.is_empty()).unwrap_or_else(|| "<expression>".into());
            groups.entry((get(&r, 0), format!("index {}", get(&r, 1)))).or_insert_with(|| (kind, Vec::new(), Vec::new())).1.push(column);
        }
        for r in rows("SELECT m.name, f.id, f.\"table\", f.\"from\", f.\"to\", f.on_delete FROM sqlite_master m, pragma_foreign_key_list(m.name) f WHERE m.type = 'table' ORDER BY m.name, f.id, f.seq")? {
            let kind = format!("foreign key on delete {} references {}", get(&r, 5).to_lowercase(), get(&r, 2));
            let g = groups.entry((get(&r, 0), format!("fk {}", get(&r, 1)))).or_insert_with(|| (kind, Vec::new(), Vec::new()));
            g.1.push(get(&r, 3));
            g.2.push(get(&r, 4));
        }
        for ((table, _), (kind, columns, referenced)) in groups {
            let target = if referenced.is_empty() { String::new() } else { format!(" -> ({})", referenced.join(", ")) };
            out.push((table, format!("{kind} ({}){target}", columns.join(", "))));
        }
    }
    out.sort();
    Ok(out)
}

#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    pub only_in_a: Vec<String>,
    pub only_in_b: Vec<String>,
    /// `table.column` present on one side only: (table, column, side "a" or "b")
    pub columns: Vec<(String, String, char)>,
    /// same column, different definition: (table, column, a, b)
    pub changed: Vec<(String, String, String, String)>,
    /// a key or index on one side only: (table, definition, side)
    pub keys: Vec<(String, String, char)>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.only_in_a.is_empty() && self.only_in_b.is_empty() && self.columns.is_empty() && self.changed.is_empty() && self.keys.is_empty()
    }
}

fn describe(c: &Col, ignore_types: bool) -> String {
    format!("{}{}", if ignore_types { String::new() } else { c.ty.clone() }, if c.nullable { "" } else { " not null" }).trim().to_string()
}

/// Compare two column lists. `ignore_types` is for two different engines, whose type names never match
/// (SQLite `integer`, PostgreSQL `bigint`): only the tables, the columns and `not null` are compared then.
pub fn diff(a: &[Col], b: &[Col], ignore_types: bool) -> Diff {
    let tables = |x: &[Col]| -> Vec<String> {
        let mut t: Vec<String> = x.iter().map(|c| c.table.clone()).collect();
        t.sort();
        t.dedup();
        t
    };
    let (ta, tb) = (tables(a), tables(b));
    let mut d = Diff { only_in_a: ta.iter().filter(|t| !tb.contains(t)).cloned().collect(), only_in_b: tb.iter().filter(|t| !ta.contains(t)).cloned().collect(), ..Diff::default() };
    for ca in a.iter().filter(|c| tb.contains(&c.table)) {
        match b.iter().find(|cb| cb.table == ca.table && cb.column == ca.column) {
            None => d.columns.push((ca.table.clone(), ca.column.clone(), 'a')),
            Some(cb) if describe(ca, ignore_types) != describe(cb, ignore_types) => d.changed.push((ca.table.clone(), ca.column.clone(), describe(ca, ignore_types), describe(cb, ignore_types))),
            Some(_) => {}
        }
    }
    for cb in b.iter().filter(|c| ta.contains(&c.table)) {
        if !a.iter().any(|ca| ca.table == cb.table && ca.column == cb.column) {
            d.columns.push((cb.table.clone(), cb.column.clone(), 'b'));
        }
    }
    d.columns.sort();
    d.changed.sort();
    d
}

/// Add the keys and indexes that only one side has, for the tables both sides have.
pub fn diff_keys(d: &mut Diff, a: &[(String, String)], b: &[(String, String)]) {
    for (here, there, side) in [(a, b, 'a'), (b, a, 'b')] {
        let other = if side == 'a' { &d.only_in_a } else { &d.only_in_b };
        let mut left: Vec<&(String, String)> = there.iter().collect();
        for key in here.iter().filter(|k| !other.contains(&k.0)) {
            // one for one: two identical indexes on one side are a difference
            match left.iter().position(|k| *k == key) {
                Some(i) => drop(left.remove(i)),
                None => d.keys.push((key.0.clone(), key.1.clone(), side)),
            }
        }
    }
    d.keys.sort();
}

/// `EXPLAIN` of a read-only statement. `analyze` runs it (PostgreSQL only), which is why the statement must be a SELECT.
pub fn explain(c: &Connection, sql: &str, analyze: bool, resolver: &mut Resolver) -> Result<Table, String> {
    check_read_only(sql)?;
    let wrapped = match &c.kind {
        Kind::Sqlite { .. } => format!("EXPLAIN QUERY PLAN {}", sql.trim().trim_end_matches(';')),
        Kind::Postgres { .. } => format!("EXPLAIN {}{}", if analyze { "ANALYZE " } else { "" }, sql.trim().trim_end_matches(';')),
    };
    if analyze && matches!(c.kind, Kind::Sqlite { .. }) {
        return Err("--analyze is for PostgreSQL; SQLite has no such mode".into());
    }
    // the wrapped text starts with EXPLAIN, which `check_read_only` accepts in front of a SELECT
    execute(c, &Run { sql: &wrapped, write: false, max_rows: 500 }, resolver)
}

/// Remember a statement in the project's `state.db` (secrets masked, text shortened).
pub fn record_history(root: &Path, conn: &str, sql: &str, rows: usize, ms: u64, ok: bool, actor: &str) {
    let mut text: String = sql.chars().take(2000).collect();
    for f in crate::detect::scan(&text).into_iter().rev() {
        text.replace_range(f.start..f.end.min(text.len()), "***");
    }
    let write = || -> crate::sqlite::Result<()> {
        let hub = crate::hub::Hub::open(root)?;
        hub.record_query(conn, &text, rows, ms, ok, actor)
    };
    let _ = write();
}

#[cfg(test)]
mod tests;
