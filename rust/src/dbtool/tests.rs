use super::*;

fn ok(sql: &str) {
    assert_eq!(check_read_only(sql), Ok(()), "{sql}");
}

fn refused(sql: &str) {
    assert!(check_read_only(sql).is_err(), "must be refused: {sql}");
}

#[test]
fn reads_are_allowed() {
    for sql in [
        "SELECT 1",
        "select * from users where id = 3;",
        "  WITH a AS (SELECT 1) SELECT * FROM a",
        "SHOW search_path",
        "VALUES (1), (2)",
        "TABLE users",
        "EXPLAIN SELECT * FROM t",
        "EXPLAIN (ANALYZE, BUFFERS) SELECT * FROM t",
        "EXPLAIN QUERY PLAN SELECT * FROM t",
        "PRAGMA table_info(users)",
        "SELECT 'drop table x; --' AS text",
        "SELECT \"update\", \"delete\" FROM t",
        "SELECT updated_at, created_by, offset_value FROM t -- delete everything",
        "SELECT $$a;b$$",
        "SELECT $tag$ drop ; table $tag$",
        "/* a comment ; */ SELECT 1",
        "SELECT 'it''s; fine'",
    ] {
        ok(sql);
    }
}

#[test]
fn anything_that_writes_or_hides_a_second_statement_is_refused() {
    for sql in [
        "",
        "   ",
        ";",
        "SELECT 1; DROP TABLE users",
        "SELECT 1;DROP TABLE users;",
        "DROP TABLE users",
        "delete from users",
        "UPDATE users SET a = 1",
        "INSERT INTO t VALUES (1)",
        "CREATE TABLE t (a int)",
        "TRUNCATE users",
        "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d",
        "WITH d AS (INSERT INTO t VALUES (1) RETURNING *) SELECT * FROM d",
        "SELECT * INTO backup FROM t",
        "EXPLAIN ANALYZE DELETE FROM t",
        "EXPLAIN DELETE FROM t",
        "EXPLAIN",
        "PRAGMA writable_schema = 1",
        "PRAGMA journal_mode",
        "PRAGMA table_info(t) = 1",
        "VACUUM INTO 'x.db'",
        "ATTACH DATABASE 'x' AS y",
        "COPY t TO '/tmp/x'",
        "CALL proc()",
        "DO $$ begin end $$",
        "SET default_transaction_read_only = off",
        "BEGIN",
        "COMMIT",
        "GRANT ALL ON t TO x",
        "SELECT pg_read_file('/etc/passwd')",
        "SELECT pg_terminate_backend(1)",
        "SELECT set_config('a','b',false)",
        "SELECT load_extension('x')",
        "SELECT dblink('x','y')",
        "LOCK TABLE t",
        "REPLACE INTO t VALUES (1)",
        "SELECT 'unterminated",
        "SELECT \"unterminated",
        "SELECT 1 /* never closed",
        "SELECT $$ never closed",
    ] {
        refused(sql);
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-db-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sqlite_conn(dir: &Path, env: &str) -> Connection {
    let path = dir.join("app.db");
    if !path.exists() {
        let db = Db::open(&path).unwrap();
        db.exec_batch("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, note TEXT); INSERT INTO users (name, note) VALUES ('ann', NULL), ('bob', 'x'), ('cy', 'y'); CREATE VIEW v AS SELECT name FROM users;").unwrap();
    }
    Connection { name: "app".into(), kind: Kind::Sqlite { path }, env: env.into(), mcp: false }
}

fn resolver() -> Resolver {
    Resolver::new("db", "app")
}

#[test]
fn sqlite_reads_with_columns_nulls_and_a_row_limit() {
    let c = sqlite_conn(&tmp("read"), "local");
    let t = execute(&c, &Run { sql: "SELECT id, name, note FROM users ORDER BY id", write: false, max_rows: 100 }, &mut resolver()).unwrap();
    assert_eq!(t.columns, ["id", "name", "note"]);
    assert_eq!(t.rows[0], [Some("1".into()), Some("ann".into()), None]);
    assert_eq!(t.rows.len(), 3);
    let t = execute(&c, &Run { sql: "SELECT * FROM users", write: false, max_rows: 2 }, &mut resolver()).unwrap();
    assert_eq!((t.rows.len(), t.truncated), (2, true));
    assert!(t.render().contains("more rows were left out"));
    assert!(execute(&c, &Run { sql: "SELECT * FROM nope", write: false, max_rows: 2 }, &mut resolver()).unwrap_err().contains("no such table"));
}

#[test]
fn the_engine_itself_refuses_writes_on_a_read_only_connection() {
    let dir = tmp("engine");
    let c = sqlite_conn(&dir, "local");
    let Kind::Sqlite { path } = &c.kind else { unreachable!() };
    // even if the statement check were bypassed, the file is opened read-only
    let ro = Db::open_readonly(path).unwrap();
    assert!(ro.exec_batch("INSERT INTO users (name) VALUES ('mallory')").is_err());
    assert!(ro.exec_batch("DROP TABLE users").is_err());
    assert!(Db::open_readonly(&dir.join("missing.db")).is_err(), "no file is created by a read-only open");
    assert!(!dir.join("missing.db").exists());
    let t = execute(&c, &Run { sql: "SELECT count(*) FROM users", write: false, max_rows: 5 }, &mut resolver()).unwrap();
    assert_eq!(t.rows[0][0].as_deref(), Some("3"), "nothing was written");
    assert!(execute(&c, &Run { sql: "DELETE FROM users", write: false, max_rows: 5 }, &mut resolver()).is_err());
}

#[test]
fn write_mode_exists_only_on_local_and_dev() {
    let dir = tmp("write");
    for env in ["local", "dev"] {
        let c = sqlite_conn(&dir, env);
        execute(&c, &Run { sql: "INSERT INTO users (name) VALUES ('new')", write: true, max_rows: 5 }, &mut resolver()).unwrap();
    }
    for env in ["stg", "prod"] {
        let c = sqlite_conn(&dir, env);
        let e = execute(&c, &Run { sql: "INSERT INTO users (name) VALUES ('no')", write: true, max_rows: 5 }, &mut resolver()).unwrap_err();
        assert!(e.contains("only allowed on local and dev"), "{e}");
    }
    let c = sqlite_conn(&dir, "local");
    let t = execute(&c, &Run { sql: "SELECT count(*) FROM users", write: false, max_rows: 5 }, &mut resolver()).unwrap();
    assert_eq!(t.rows[0][0].as_deref(), Some("5"), "two inserts only");
}

#[test]
fn schema_and_explain() {
    let c = sqlite_conn(&tmp("schema"), "local");
    let all = schema(&c, None, &mut resolver()).unwrap();
    assert!(all.rows.iter().any(|r| r[0].as_deref() == Some("users") && r[1].as_deref() == Some("name") && r[3].as_deref() == Some("1")), "{all:?}");
    assert!(all.rows.iter().any(|r| r[0].as_deref() == Some("v")), "views too");
    let one = schema(&c, Some("users"), &mut resolver()).unwrap();
    assert_eq!(one.rows.len(), 3);
    for bad in ["users'; DROP TABLE users; --", "a b", "", "x\"y"] {
        assert!(schema(&c, Some(bad), &mut resolver()).is_err(), "{bad}");
    }
    let plan = explain(&c, "SELECT * FROM users WHERE id = 1", false, &mut resolver()).unwrap();
    assert!(plan.rows.iter().any(|r| r.iter().flatten().any(|v| v.contains("SEARCH") || v.contains("SCAN"))), "{plan:?}");
    assert!(explain(&c, "DELETE FROM users", false, &mut resolver()).is_err());
    assert!(explain(&c, "SELECT 1", true, &mut resolver()).unwrap_err().contains("PostgreSQL"));
}

#[test]
fn connection_files_never_hold_a_password() {
    let base = Path::new("/p");
    let good = Json::parse(r#"{"local":{"kind":"sqlite","path":"a.db"},"dev":{"kind":"postgres","host":"db","database":"shop","user":"ro","password":"secret:shop-ro","env":"dev","mcp":true}}"#).unwrap();
    let c = parse_connections(&good, base).unwrap();
    assert_eq!(c.len(), 2);
    assert!(c[1].mcp && !c[0].mcp);
    assert!(matches!(&c[0].kind, Kind::Sqlite { path } if path == &PathBuf::from("/p/a.db")));
    let c = parse_connections(&Json::parse(r#"{"loop":{"kind":"postgres","database":"d","user":"u"},"far":{"kind":"postgres","host":"db.example","database":"d","user":"u"},"plain":{"kind":"postgres","host":"db","database":"d","user":"u","sslmode":"disable"},"ca":{"kind":"postgres","host":"db","database":"d","user":"u","sslrootcert":"certs/ca.pem"}}"#).unwrap(), base).unwrap();
    let tls_of = |i: usize| match &c[i].kind {
        Kind::Postgres { tls, ca, .. } => (*tls, ca.clone()),
        _ => unreachable!(),
    };
    assert_eq!(tls_of(0), (false, None), "localhost: plain by default");
    assert_eq!(tls_of(1), (true, None), "any other host: TLS by default");
    assert_eq!(tls_of(2), (false, None), "and only an explicit sslmode turns it off");
    assert_eq!(tls_of(3), (true, Some(PathBuf::from("/p/certs/ca.pem"))));
    for bad in [
        r#"{"x":{"kind":"postgres","database":"d","user":"u","sslmode":"require"}}"#,
        r#"{"x":{"kind":"postgres","database":"d","user":"u","password":"hunter2"}}"#,
        r#"{"x":{"kind":"mysql"}}"#,
        r#"{"x":{"kind":"sqlite"}}"#,
        r#"{"x":{"kind":"sqlite","path":"a","env":"qa"}}"#,
        r#"{"../x":{"kind":"sqlite","path":"a"}}"#,
        r#"{"x":{"kind":"postgres","user":"u"}}"#,
        r#"[]"#,
    ] {
        assert!(parse_connections(&Json::parse(bad).unwrap(), base).is_err(), "{bad}");
    }
}

#[test]
fn a_postgres_connection_asks_the_vault_only_for_its_own_secret() {
    // nothing listens on port 1: the error must come from the connection, after the vault said yes
    let home = crate::secretref::tests::vault_with("shop-ro", "pw-123456", &["db:app"]);
    std::env::set_var("AISDLC_VAULT_PASSPHRASE", "pw");
    let c = Connection { name: "app".into(), kind: Kind::Postgres { host: "127.0.0.1".into(), port: 1, database: "d".into(), user: "u".into(), password: "secret:shop-ro".into(), tls: false, ca: None }, env: "dev".into(), mcp: false };
    let e = execute(&c, &Run { sql: "SELECT 1", write: false, max_rows: 5 }, &mut Resolver::new("db", "app").with_home(home.clone())).unwrap_err();
    assert!(e.contains("cannot connect"), "{e}");
    let e = execute(&c, &Run { sql: "SELECT 1", write: false, max_rows: 5 }, &mut Resolver::new("db", "other").with_home(home)).unwrap_err();
    assert!(e.contains("not allowed"), "{e}");
}

#[test]
fn the_table_prints_nulls_and_long_cells() {
    let t = Table { columns: vec!["a".into(), "bb".into()], rows: vec![vec![Some("1".into()), None], vec![Some("x".repeat(100)), Some("l1\nl2".into())]], truncated: false, tag: String::new() };
    let r = t.render();
    assert!(r.contains("NULL") && r.contains("l1\\nl2") && r.contains("(2 rows)"), "{r}");
    assert!(r.lines().all(|l| l.chars().count() < 90));
    assert_eq!(Table { tag: "UPDATE 3".into(), ..Table::default() }.render(), "UPDATE 3\n");
}

#[test]
fn history_keeps_statements_without_secrets_and_is_bounded() {
    let root = tmp("history");
    let token = format!("ghp_{}", "a1B2".repeat(9));
    record_history(&root, "app", &format!("SELECT '{token}'"), 1, 5, true, "cli");
    record_history(&root, "app", "SELECT broken", 0, 1, false, "mcp:codex");
    let h = crate::hub::Hub::open(&root).unwrap().history(10).unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!((h[0].sql.as_str(), h[0].ok), ("SELECT broken", false));
    assert!(!h[1].sql.contains(&token[..12]) && h[1].sql.contains("***"), "{}", h[1].sql);
}

fn col(t: &str, c: &str, ty: &str, nullable: bool) -> Col {
    Col { table: t.into(), column: c.into(), ty: ty.into(), nullable }
}

#[test]
fn diff_finds_missing_tables_missing_columns_and_changed_definitions() {
    let a = vec![col("users", "id", "integer", false), col("users", "name", "text", false), col("users", "old", "text", true), col("orders", "id", "integer", false), col("only_a", "x", "text", true)];
    let b = vec![col("users", "id", "integer", false), col("users", "name", "text", true), col("users", "email", "text", true), col("orders", "id", "bigint", false), col("only_b", "y", "text", true)];
    let d = diff(&a, &b, false);
    assert_eq!(d.only_in_a, ["only_a"]);
    assert_eq!(d.only_in_b, ["only_b"]);
    assert_eq!(d.columns, [("users".to_string(), "email".to_string(), 'b'), ("users".to_string(), "old".to_string(), 'a')]);
    assert_eq!(d.changed, [("orders".to_string(), "id".to_string(), "integer not null".to_string(), "bigint not null".to_string()), ("users".to_string(), "name".to_string(), "text not null".to_string(), "text".to_string())]);
    assert!(!d.is_empty());
    // two engines: type names are left out, but not null still counts
    let d = diff(&a, &b, true);
    assert_eq!(d.changed, [("users".to_string(), "name".to_string(), "not null".to_string(), String::new())], "orders.id differs only by type");
    assert!(diff(&a, &a, false).is_empty());
    assert!(diff(&[], &[], false).is_empty());
}

#[test]
fn two_sqlite_files_are_compared_through_their_real_schema() {
    let (d1, d2) = (tmp("diff-a"), tmp("diff-b"));
    let a = sqlite_conn(&d1, "dev");
    let b = sqlite_conn(&d2, "dev");
    assert!(diff(&columns(&a, &mut resolver()).unwrap(), &columns(&b, &mut resolver()).unwrap(), false).is_empty(), "same seed, same schema");
    Db::open(&d2.join("app.db")).unwrap().exec_batch("ALTER TABLE users ADD COLUMN email TEXT; CREATE TABLE extra (k TEXT NOT NULL);").unwrap();
    let ca = columns(&a, &mut resolver()).unwrap();
    assert!(ca.contains(&col("users", "name", "text", false)) && ca.contains(&col("users", "note", "text", true)), "{ca:?}");
    let d = diff(&ca, &columns(&b, &mut resolver()).unwrap(), false);
    assert_eq!(d.only_in_b, ["extra"]);
    assert_eq!(d.columns, [("users".to_string(), "email".to_string(), 'b')]);
}

#[test]
fn indexes_and_foreign_keys_are_compared_by_definition_not_by_name() {
    let base = "CREATE TABLE p (id INTEGER PRIMARY KEY); CREATE TABLE c (p INTEGER REFERENCES p(id), k TEXT);";
    let make = |name: &str, extra: &str| {
        let d = tmp(name);
        let c = sqlite_conn(&d, "dev");
        Db::open(&d.join("app.db")).unwrap().exec_batch(&format!("{base}{extra}")).unwrap();
        keys(&c, &mut resolver()).unwrap()
    };
    let a = make("keys-a", "CREATE UNIQUE INDEX ix_one ON c (k); ");
    let same = make("keys-same", "CREATE UNIQUE INDEX other_name ON c (k); ");
    let b = make("keys-b", "CREATE INDEX ix_one ON c (k);");
    let mut d = Diff::default();
    diff_keys(&mut d, &a, &same);
    assert!(d.is_empty(), "{d:?}");
    assert!(a.iter().any(|(t, k)| t == "c" && k.starts_with("foreign key") && k.contains("references p (p) -> (id)")), "{a:?}");
    diff_keys(&mut d, &a, &b);
    assert_eq!(d.keys, [("c".to_string(), "index (k)".to_string(), 'b'), ("c".to_string(), "unique index (k)".to_string(), 'a')]);
}

#[test]
fn the_diff_command_exits_1_on_a_difference_and_refuses_two_engines_without_a_flag() {
    let (d1, d2) = (tmp("diffcmd-a"), tmp("diffcmd-b"));
    sqlite_conn(&d1, "dev");
    sqlite_conn(&d2, "dev");
    Db::open(&d2.join("app.db")).unwrap().exec_batch("CREATE TABLE extra (k TEXT);").unwrap();
    let root = tmp("diffcmd-root");
    std::fs::create_dir_all(root.join(".ai-sdlc/db")).unwrap();
    let cfg = format!(r#"{{"one":{{"kind":"sqlite","path":{:?},"env":"dev"}},"two":{{"kind":"sqlite","path":{:?},"env":"dev"}},"pg":{{"kind":"postgres","host":"127.0.0.1","port":1,"database":"d","user":"u","password":"secret:x","env":"dev"}}}}"#, d1.join("app.db").to_string_lossy(), d2.join("app.db").to_string_lossy());
    std::fs::write(root.join(".ai-sdlc/db/connections.json"), cfg).unwrap();
    let r = root.to_string_lossy().to_string();
    let run = |args: &[&str]| crate::devcmd::db_cmd(&[&["--root", r.as_str()], args].concat());
    let code = |args: &[&str]| format!("{:?}", run(args).ok());
    assert_eq!(code(&["diff", "one", "one"]), format!("{:?}", Some(std::process::ExitCode::SUCCESS)));
    assert_eq!(code(&["diff", "one", "two"]), format!("{:?}", Some(std::process::ExitCode::from(1))));
    // a SQLite file against PostgreSQL needs --ignore-types; refused before the secret of `pg` is asked for
    let e = run(&["diff", "one", "pg"]).unwrap_err().to_string();
    assert!(e.contains("two different engines"), "{e}");
}
