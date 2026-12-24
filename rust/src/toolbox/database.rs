//! SQL and migrations. Nothing here writes to a database; schemas are read only where the owner opened the
//! connection to AI.
use super::{lines_or, listing, need, opt, read, Args, Kind::*, Tool};
use crate::dbtool;
use std::path::Path;

/// Statements of a script, split outside strings and comments.
fn statements(sql: &str) -> Result<Vec<(usize, String)>, String> {
    let skeleton = dbtool::skeleton(sql)?;
    let mut out = Vec::new();
    let mut line = 1;
    for part in skeleton.split(';') {
        let lead = part.len() - part.trim_start().len();
        let start = line + part[..lead].matches('\n').count();
        if !part.trim().is_empty() {
            out.push((start, part.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()));
        }
        line += part.matches('\n').count();
    }
    Ok(out)
}

/// What is risky about one statement (already upper case, strings blanked).
fn risks(s: &str) -> Vec<&'static str> {
    let has = |w: &str| s.contains(w);
    let mut out = Vec::new();
    if (s.starts_with("DELETE ") || s.starts_with("UPDATE ")) && !has(" WHERE ") {
        out.push("không có WHERE: đụng mọi dòng");
    }
    if s.starts_with("DROP ") || has(" DROP COLUMN") || has(" DROP CONSTRAINT") {
        out.push("xóa cấu trúc: mã đang chạy có thể còn dùng");
    }
    if s.starts_with("TRUNCATE") {
        out.push("xóa sạch bảng");
    }
    if s.starts_with("CREATE ") && has("INDEX ") && !has("CONCURRENTLY") {
        out.push("tạo index khóa ghi trên PostgreSQL: cân nhắc CONCURRENTLY");
    }
    if s.starts_with("ALTER TABLE") && has(" ADD ") && has("NOT NULL") && !has("DEFAULT") {
        out.push("thêm cột NOT NULL không có DEFAULT: lỗi khi bảng đã có dữ liệu");
    }
    if s.starts_with("ALTER TABLE") && (has(" ALTER COLUMN") && has(" TYPE ") || has(" MODIFY ")) {
        out.push("đổi kiểu cột: có thể khóa bảng lâu");
    }
    if has(" RENAME ") {
        out.push("đổi tên: bản mã cũ sẽ hỏng khi triển khai dần");
    }
    if s.starts_with("SELECT *") {
        out.push("SELECT *: nên liệt kê cột");
    }
    if s.starts_with("GRANT ") {
        out.push("cấp quyền: kiểm lại phạm vi");
    }
    out
}

fn sql_check(root: &Path, a: &Args) -> Result<String, String> {
    let sql = match (a.get("sql"), a.get("path")) {
        ("", "") => return Err("give 'sql' or 'path'".into()),
        ("", file) => read(root, file)?,
        (text, _) => text.to_string(),
    };
    let all = statements(&sql)?;
    let found: Vec<String> = all.iter().flat_map(|(line, s)| risks(s).into_iter().map(move |r| format!("dòng {line}: {r}\n    {}", s.chars().take(100).collect::<String>()))).collect();
    Ok(format!("{} câu lệnh\n{}", all.len(), lines_or(found, "không thấy rủi ro quen thuộc")))
}

/// The version at the front of `V12__name.sql`, `0012_name.sql` or `20260101_name.sql`.
fn version(name: &str) -> Option<String> {
    let rest = name.strip_prefix(['V', 'v']).unwrap_or(name);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let digits = digits.trim_end_matches('.');
    (!digits.is_empty()).then(|| digits.split('.').map(|p| p.trim_start_matches('0')).collect::<Vec<_>>().join("."))
}

fn migrations(root: &Path, a: &Args) -> Result<String, String> {
    let files: Vec<_> = listing(root, a.get("folder"))?.into_iter().filter(|e| e.ext() == "sql").collect();
    let mut seen: std::collections::BTreeMap<(String, String), String> = Default::default();
    let mut problems = Vec::new();
    for f in &files {
        let folder = f.rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
        match version(f.name()) {
            _ if f.name().starts_with("R__") || f.name().ends_with(".down.sql") => {}
            Some(v) => {
                if let Some(other) = seen.insert((folder, v.clone()), f.rel.clone()) {
                    problems.push(format!("trùng phiên bản {v}: {other} và {}", f.rel));
                }
            }
            None => problems.push(format!("{}: tên không bắt đầu bằng số phiên bản", f.rel)),
        }
        let Some(text) = f.text() else { continue };
        match statements(&text) {
            Ok(list) => problems.extend(list.iter().flat_map(|(line, s)| risks(s).into_iter().map(move |r| format!("{}:{line}: {r}", f.rel)))),
            Err(e) => problems.push(format!("{}: {e}", f.rel)),
        }
        if problems.len() >= 200 {
            break;
        }
    }
    Ok(format!("{} file SQL\n{}", files.len(), lines_or(problems, "không thấy vấn đề")))
}

/// A connection the project's owner opened to AI, never a prod one.
fn open(root: &Path, name: &str) -> Result<dbtool::Connection, String> {
    let c = dbtool::find(root, name)?;
    if !c.mcp {
        return Err(format!("connection '{name}' is not open to AI: its owner must set \"mcp\": true in .ai-sdlc/db/connections.json"));
    }
    if c.env == "prod" {
        return Err("a prod database is never open to AI".into());
    }
    Ok(c)
}

fn connections(root: &Path, _: &Args) -> Result<String, String> {
    if !root.join(".ai-sdlc/db/connections.json").exists() {
        return Ok("chưa khai kết nối nào (file .ai-sdlc/db/connections.json)\n".into());
    }
    let lines: Vec<String> = dbtool::load_connections(root)?.iter().map(|c| format!("{}  env={}  {}", c.name, if c.env.is_empty() { "?" } else { &c.env }, if c.mcp && c.env != "prod" { "mở cho AI" } else { "đóng với AI" })).collect();
    Ok(lines_or(lines, "chưa khai kết nối nào"))
}

fn schema(root: &Path, a: &Args) -> Result<String, String> {
    let c = open(root, a.get("connection"))?;
    let mut resolver = crate::secretref::Resolver::new("db", a.get("connection"));
    let table = Some(a.get("table")).filter(|t| !t.is_empty());
    dbtool::schema(&c, table, &mut resolver).map(|t| t.render())
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "sql_check", title: "Soi câu SQL", help: "Dán SQL (hoặc chỉ file) để tìm câu rủi ro: DELETE không WHERE, DROP, index khóa bảng, cột NOT NULL không DEFAULT, SELECT *. Không chạy câu nào.", about: "Risky statements in a SQL text or file (nothing is executed).", fields: &[opt("sql", "SQL", "DELETE FROM orders;", Area), opt("path", "hoặc file .sql", "db/migration/V1__init.sql", Line)], run: sql_check },
    Tool { name: "sql_migrations", title: "Kiểm thư mục migration", help: "Tìm số phiên bản trùng, tên sai mẫu và câu lệnh rủi ro trong thư mục migration (Flyway, Liquibase SQL, dbmate).", about: "Duplicate versions, bad names and risky statements in a migrations folder.", fields: &[opt("folder", "Thư mục", "db/migration", Line)], run: migrations },
    Tool { name: "db_connections", title: "Kết nối database", help: "Các kết nối project đã khai và kết nối nào AI được dùng. Không hiện mật khẩu.", about: "Names of the project's database connections and which are open to AI.", fields: &[], run: connections },
    Tool { name: "db_schema", title: "Xem bảng và cột", help: "Danh sách bảng, cột, kiểu của một kết nối có \"mcp\": true. Kết nối prod không bao giờ mở cho AI.", about: "Tables and columns of a connection marked \"mcp\": true (never a prod one).", fields: &[need("connection", "Tên kết nối", "dev", Line), opt("table", "Chỉ một bảng", "users", Line)], run: schema },
];
