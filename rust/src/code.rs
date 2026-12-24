//! `aisdlc research code`: a full-text index over the source of one or many repositories, kept in
//! `.ai-sdlc/code.db` (FTS5, with a LIKE fallback). Files are cut into chunks of 40 lines, so a hit says
//! repository, path and line. Secret files are skipped and secret-looking text is masked before it is stored.
use crate::detect;
use crate::sqlite::{Db, Error, Result, Value};
use std::fs;
use std::path::{Path, PathBuf};

const CHUNK_LINES: usize = 40;
const MAX_FILE: u64 = 200_000;
const MAX_FILES: usize = 100_000;
const SKIP_DIRS: [&str; 16] = [".git", "node_modules", "target", ".venv", "venv", "build", "dist", "__pycache__", ".idea", ".gradle", "vendor", ".mypy_cache", ".pytest_cache", ".tox", "out", ".next"];

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub repo: String,
    pub path: String,
    pub line: i64,
    pub snippet: String,
}

pub struct Index {
    db: Db,
    fts: bool,
}

pub fn is_secret_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == ".env" || n.starts_with(".env.") && !n.ends_with(".example") && !n.ends_with(".sample") || [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx"].iter().any(|e| n.ends_with(e)) || n.starts_with("id_rsa") || n.starts_with("id_ed25519") || n == ".npmrc" || n == ".pypirc" || n == ".netrc" || n.starts_with("credentials") || n.starts_with("secrets.")
}

fn mask(line: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for f in detect::scan(line) {
        if f.start >= at {
            out.push_str(&line[at..f.start]);
            out.push_str("***");
            at = f.end;
        }
    }
    out.push_str(&line[at..]);
    out
}

pub(crate) fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 20 || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&e.path(), out, depth + 1);
            }
        } else if meta.is_file() && meta.len() <= MAX_FILE && !is_secret_file(&name) {
            out.push(e.path());
        }
    }
}

/// Text only: no NUL byte in the first 8 KB and valid UTF-8.
pub(crate) fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

impl Index {
    pub fn open(root: &Path) -> Result<Index> {
        let dir = root.join(".ai-sdlc");
        fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
        let ignore = dir.join(".gitignore");
        let current = fs::read_to_string(&ignore).unwrap_or_default();
        if !current.contains("code.db") {
            let _ = fs::write(&ignore, format!("{current}{}code.db\ncode.db-wal\ncode.db-shm\n", if current.is_empty() || current.ends_with('\n') { "" } else { "\n" }));
        }
        Index::open_at(&dir.join("code.db"), false)
    }

    pub fn open_at(path: &Path, plain: bool) -> Result<Index> {
        let db = Db::open(path)?;
        db.query("PRAGMA journal_mode=WAL", &[])?;
        let fts = !plain && db.exec_batch("CREATE VIRTUAL TABLE IF NOT EXISTS code_fts USING fts5(repo UNINDEXED, path UNINDEXED, line UNINDEXED, content, tokenize='unicode61 remove_diacritics 2')").is_ok();
        if !fts {
            db.exec_batch("CREATE TABLE IF NOT EXISTS code_plain (repo TEXT NOT NULL, path TEXT NOT NULL, line INTEGER NOT NULL, content TEXT NOT NULL)")?;
        }
        Ok(Index { db, fts })
    }

    fn table(&self) -> &'static str {
        if self.fts {
            "code_fts"
        } else {
            "code_plain"
        }
    }

    /// Replace the index of repository `name` with the files under `dir`. Returns (files, chunks).
    pub fn index_repo(&self, name: &str, dir: &Path) -> Result<(usize, usize)> {
        let mut files = Vec::new();
        walk(dir, &mut files, 0);
        let table = self.table();
        self.db.exec_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<(usize, usize)> {
            self.db.execute(&format!("DELETE FROM {table} WHERE repo = ?1"), &[name.into()])?;
            let (mut nfiles, mut nchunks) = (0, 0);
            for f in &files {
                let Some(text) = read_text(f) else { continue };
                let rel = f.strip_prefix(dir).unwrap_or(f).to_string_lossy().replace('\\', "/");
                let lines: Vec<&str> = text.lines().collect();
                nfiles += 1;
                for (i, chunk) in lines.chunks(CHUNK_LINES).enumerate() {
                    let content: String = chunk.iter().map(|l| mask(l)).collect::<Vec<_>>().join("\n");
                    if content.trim().is_empty() {
                        continue;
                    }
                    let content = format!("{rel}\n{content}"); // the path is searchable too
                    self.db.execute(&format!("INSERT INTO {table} (repo, path, line, content) VALUES (?1, ?2, ?3, ?4)"), &[name.into(), rel.as_str().into(), ((i * CHUNK_LINES + 1) as i64).into(), content.into()])?;
                    nchunks += 1;
                }
            }
            Ok((nfiles, nchunks))
        })();
        match result {
            Ok(r) => {
                self.db.exec_batch("COMMIT")?;
                Ok(r)
            }
            Err(e) => {
                let _ = self.db.exec_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    pub fn repos(&self) -> Result<Vec<(String, i64)>> {
        let rows = self.db.query(&format!("SELECT repo, count(*) FROM {} GROUP BY repo ORDER BY repo", self.table()), &[])?;
        Ok(rows.iter().map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_i64().unwrap_or(0))).collect())
    }

    pub fn search(&self, query: &str, repo: Option<&str>, limit: usize) -> Result<Vec<Hit>> {
        let words = crate::hub::tokens(query);
        if words.is_empty() {
            return Err(Error("the query has no searchable word".into()));
        }
        let limit = limit.clamp(1, 50) as i64;
        let repo_clause = if repo.is_some() { " AND repo = ?2" } else { "" };
        let rows = if self.fts {
            let expr = words.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" ");
            let sql = format!("SELECT repo, path, line, content FROM code_fts WHERE code_fts MATCH ?1{repo_clause} ORDER BY bm25(code_fts) LIMIT ?{}", if repo.is_some() { 3 } else { 2 });
            let mut p: Vec<Value> = vec![expr.into()];
            if let Some(r) = repo {
                p.push(r.into());
            }
            p.push(limit.into());
            self.db.query(&sql, &p)?
        } else {
            let mut p: Vec<Value> = vec![repo.unwrap_or("").into()];
            let mut sql = "SELECT repo, path, line, content FROM code_plain WHERE (?1 = '' OR repo = ?1)".to_string();
            for w in &words {
                p.push(format!("%{w}%").into());
                sql.push_str(&format!(" AND lower(content) LIKE ?{}", p.len()));
            }
            p.push(limit.into());
            sql.push_str(&format!(" ORDER BY repo, path, line LIMIT ?{}", p.len()));
            self.db.query(&sql, &p)?
        };
        Ok(rows
            .iter()
            .map(|r| {
                let content = r[3].as_str().unwrap_or("");
                let start = r[2].as_i64().unwrap_or(1);
                // the first line of the chunk after the path line that has a searched word
                let (offset, text) = content.lines().skip(1).enumerate().find(|(_, l)| words.iter().any(|w| l.to_lowercase().contains(w.as_str()))).unwrap_or((0, content.lines().nth(1).unwrap_or("")));
                Hit { repo: r[0].as_str().unwrap_or("").into(), path: r[1].as_str().unwrap_or("").into(), line: start + offset as i64, snippet: text.trim().chars().take(160).collect() }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aisdlc-code-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src/main")).unwrap();
        fs::create_dir_all(d.join("node_modules/x")).unwrap();
        fs::create_dir_all(d.join(".git")).unwrap();
        fs::write(d.join("src/main/Order.java"), "package shop;\n\npublic class OrderService {\n    public void cancelOrder(long id) {\n        // cancel the order and release stock\n    }\n}\n").unwrap();
        fs::write(d.join("src/main/pay.py"), "def refund_payment(order):\n    return gateway.refund(order)\n").unwrap();
        fs::write(d.join("node_modules/x/index.js"), "function cancelOrder() {}").unwrap();
        fs::write(d.join(".git/config"), "cancelOrder").unwrap();
        fs::write(d.join(".env"), "DB_PASSWORD=cancelOrder-secret-12345").unwrap();
        fs::write(d.join("server.pem"), "cancelOrder").unwrap();
        fs::write(d.join("blob.bin"), b"cancelOrder\0\x01\x02").unwrap();
        fs::write(d.join("config.yml"), format!("token: ghp_{}\nname: cancelOrder-config\n", "a1B2".repeat(9))).unwrap();
        d
    }

    fn index(name: &str, plain: bool) -> Index {
        let p = std::env::temp_dir().join(format!("aisdlc-codeidx-{name}-{}.db", std::process::id()));
        let _ = fs::remove_file(&p);
        Index::open_at(&p, plain).unwrap()
    }

    #[test]
    fn indexes_source_and_skips_what_it_must() {
        for plain in [false, true] {
            let (d, idx) = (tree(&format!("skip{plain}")), index(&format!("skip{plain}"), plain));
            let (files, chunks) = idx.index_repo("shop", &d).unwrap();
            assert_eq!((files, chunks), (3, 3), "Order.java, pay.py and config.yml only");
            let hits = idx.search("cancelOrder", None, 10).unwrap();
            let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
            assert!(paths.contains(&"src/main/Order.java") && paths.contains(&"config.yml"), "{paths:?}");
            for bad in ["node_modules", ".git", ".env", "server.pem", "blob.bin"] {
                assert!(!paths.iter().any(|p| p.contains(bad)), "{bad} was indexed: {paths:?}");
            }
        }
    }

    #[test]
    fn a_hit_names_the_line_and_the_text() {
        let (d, idx) = (tree("line"), index("line", false));
        idx.index_repo("shop", &d).unwrap();
        let h = &idx.search("release stock", None, 5).unwrap()[0];
        assert_eq!((h.repo.as_str(), h.path.as_str(), h.line), ("shop", "src/main/Order.java", 5));
        assert!(h.snippet.contains("release stock"));
        let by_path = idx.search("pay py", None, 5).unwrap();
        assert!(by_path.iter().any(|h| h.path == "src/main/pay.py"), "the path is searchable too");
    }

    #[test]
    fn secrets_are_masked_in_the_index() {
        let (d, idx) = (tree("mask"), index("mask", false));
        idx.index_repo("shop", &d).unwrap();
        assert!(idx.search("ghp_", None, 5).unwrap().is_empty() || idx.search("ghp_", None, 5).unwrap().iter().all(|h| !h.snippet.contains("a1B2a1B2")));
        let h = &idx.search("config", Some("shop"), 5).unwrap()[0];
        assert!(h.snippet.contains("***") || !h.snippet.contains("a1B2"), "{}", h.snippet);
    }

    #[test]
    fn many_repositories_one_index() {
        let (a, b, idx) = (tree("ra"), tree("rb"), index("repos", false));
        fs::write(b.join("src/main/only_b.py"), "def special_b_thing(): pass\n").unwrap();
        idx.index_repo("alpha", &a).unwrap();
        idx.index_repo("beta", &b).unwrap();
        assert_eq!(idx.repos().unwrap().iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["alpha", "beta"]);
        assert_eq!(idx.search("special_b_thing", None, 5).unwrap()[0].repo, "beta");
        assert!(idx.search("special_b_thing", Some("alpha"), 5).unwrap().is_empty());
        assert_eq!(idx.search("cancelOrder", Some("alpha"), 20).unwrap().iter().filter(|h| h.repo == "beta").count(), 0);
        fs::remove_file(b.join("src/main/only_b.py")).unwrap();
        idx.index_repo("beta", &b).unwrap();
        assert!(idx.search("special_b_thing", None, 5).unwrap().is_empty(), "re-indexing replaces the old rows");
    }

    #[test]
    fn queries_cannot_inject_and_empty_ones_fail() {
        let (d, idx) = (tree("inj"), index("inj", false));
        idx.index_repo("shop", &d).unwrap();
        assert!(idx.search("\"\" * ()", None, 5).is_err());
        assert!(idx.search("cancel\" OR repo:x NEAR(", None, 5).is_ok());
        assert!(idx.search("'; DROP TABLE code_fts; --", None, 5).is_ok());
        assert!(idx.search("cancelOrder", None, 5).is_ok(), "the table is still there");
    }

    #[test]
    fn secret_file_names() {
        for n in [".env", ".env.local", "a.pem", "id_rsa", "credentials.json", ".npmrc", "secrets.yml", "x.p12"] {
            assert!(is_secret_file(n), "{n}");
        }
        for n in [".env.example", "main.rs", "environment.md", "keyboard.rs"] {
            assert!(!is_secret_file(n), "{n}");
        }
    }
}
