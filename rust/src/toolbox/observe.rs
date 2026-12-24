//! What the project collected while running: logs, traces, caught mail, test history. Also the checks for
//! secrets and risky code, which report places and never values.
use super::{is_source, lines_or, listing, need, opt, short, Args, Kind::*, Tool};
use crate::{logs, mail, trace};
use std::path::Path;

/// The database exists: a read tool never creates one.
fn have(root: &Path, file: &str) -> bool {
    root.join(".ai-sdlc").join(file).exists()
}

fn since(text: &str, default: &str) -> Result<String, String> {
    let secs = logs::parse_duration(if text.is_empty() { default } else { text }).map_err(|e| e.0)?;
    Ok(logs::ago(secs))
}

fn log_search(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "logs.db") {
        return Ok("chưa thu log nào (trang Dịch vụ → Gom log container, hoặc nạp log từ văn bản)\n".into());
    }
    let some = |name: &str| Some(a.get(name).to_string()).filter(|v| !v.is_empty());
    let q = logs::Query {
        text: a.get("words").split_whitespace().map(str::to_string).collect(),
        container: some("container"),
        level: some("level"),
        trace: None,
        since: Some(since(a.get("since"), "24h")?),
        after_id: None,
        limit: a.number("limit", 100, 1, 500)?,
    };
    let rows = logs::Store::open(root).and_then(|s| s.search(&q)).map_err(|e| e.0)?;
    Ok(lines_or(rows.iter().map(|r| format!("{} {:<5} {}  {}", r.entry.ts, r.entry.level, r.entry.container, short(&r.entry.message))).collect(), "không có dòng log nào khớp"))
}

fn log_errors(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "logs.db") {
        return Ok("chưa thu log nào\n".into());
    }
    let groups = logs::Store::open(root).and_then(|s| s.errors(&since(a.get("since"), "24h").unwrap_or_default())).map_err(|e| e.0)?;
    Ok(lines_or(groups.iter().map(|g| format!("{:>5} lần  lần cuối {}  [{}]\n      {}", g.count, g.last, g.containers, short(&g.example))).collect(), "không có lỗi nào"))
}

fn trace_recent(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "trace.db") {
        return Ok("chưa nhận trace nào (bật Bộ nhận trace ở trang Dịch vụ)\n".into());
    }
    let db = trace::open(root).map_err(|e| e.0)?;
    let list = trace::recent(&db, a.number("limit", 30, 1, 200)?, a.get("service"), a.flag("errors_only")).map_err(|e| e.0)?;
    Ok(lines_or(list.iter().map(|t| format!("{}  {:>9.1} ms  {:>3} span  {} lỗi  {}  {}", t.trace_id, t.ms, t.spans, t.errors, t.service, t.root)).collect(), "không có trace nào"))
}

fn trace_show(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "trace.db") {
        return Ok("chưa nhận trace nào\n".into());
    }
    let db = trace::open(root).map_err(|e| e.0)?;
    let spans = trace::spans_of(&db, a.get("trace_id")).map_err(|e| e.0)?;
    if spans.is_empty() {
        return Err("không có trace này".into());
    }
    Ok(trace::waterfall(&spans))
}

fn mail_inbox(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "mail.db") {
        return Ok("chưa nhận mail nào (bật Máy nhận mail giả ở trang Dịch vụ)\n".into());
    }
    let db = mail::open(root).map_err(|e| e.0)?;
    let list = mail::list(&db, a.number("limit", 30, 1, 200)?).map_err(|e| e.0)?;
    Ok(lines_or(list.iter().map(|m| format!("#{}  {}  {} → {}  {}", m.id, m.ts, m.from, m.to.join(", "), m.subject)).collect(), "hộp thư trống"))
}

fn mail_read(root: &Path, a: &Args) -> Result<String, String> {
    if !have(root, "mail.db") {
        return Err("chưa nhận mail nào".into());
    }
    let id = a.number("id", 0, 1, usize::MAX)? as i64;
    let db = mail::open(root).map_err(|e| e.0)?;
    let m = mail::get(&db, id).map_err(|e| e.0)?.ok_or("không có mail số này")?;
    Ok(format!("Từ: {}\nTới: {}\nTiêu đề: {}\n\n{}\n", m.from, m.to.join(", "), m.subject, m.body))
}

fn flaky(root: &Path, _: &Args) -> Result<String, String> {
    if !have(root, "tests.db") {
        return Ok("chưa lưu kết quả test nào (Đọc báo cáo test, chọn lưu)\n".into());
    }
    crate::utiltools::flaky(root)
}

fn secret_scan(root: &Path, a: &Args) -> Result<String, String> {
    let mut found = Vec::new();
    let mut files = 0;
    for e in listing(root, a.get("under"))? {
        let Some(text) = e.text() else { continue };
        files += 1;
        for hit in crate::detect::scan(&text) {
            found.push(format!("{}:{}: {}", e.rel, text[..hit.start].matches('\n').count() + 1, hit.kind));
        }
        if found.len() >= 200 {
            break;
        }
    }
    Ok(format!("Đã quét {files} file (không quét file .env, khóa và file chứa secret theo tên). Chỉ báo vị trí, không hiện giá trị.\n\n{}", lines_or(found, "không thấy chuỗi giống secret")))
}

/// `(text to look for, why)`; a line of code that holds it is worth a look.
const RISKY: &[(&str, &str)] = &[
    ("eval(", "chạy chuỗi như mã"),
    ("Runtime.getRuntime().exec", "chạy lệnh hệ điều hành"),
    ("new ProcessBuilder", "chạy lệnh hệ điều hành"),
    ("os.system(", "chạy lệnh qua shell"),
    ("shell=True", "chạy lệnh qua shell"),
    ("child_process", "chạy lệnh hệ điều hành"),
    ("pickle.load", "giải tuần tự dữ liệu lạ chạy được mã"),
    ("yaml.load(", "dùng yaml.safe_load"),
    ("ObjectInputStream", "giải tuần tự Java"),
    ("innerHTML", "chèn HTML: có thể XSS"),
    ("dangerouslySetInnerHTML", "chèn HTML: có thể XSS"),
    ("verify=False", "tắt kiểm chứng chỉ TLS"),
    ("InsecureSkipVerify", "tắt kiểm chứng chỉ TLS"),
    ("rejectUnauthorized: false", "tắt kiểm chứng chỉ TLS"),
    ("TrustAllCerts", "tin mọi chứng chỉ"),
    ("MessageDigest.getInstance(\"MD5\")", "MD5 không an toàn"),
    ("hashlib.md5", "MD5 không an toàn cho mật khẩu"),
    ("@CrossOrigin(\"*\")", "CORS mở cho mọi nguồn"),
    ("Access-Control-Allow-Origin\", \"*", "CORS mở cho mọi nguồn"),
    ("csrf().disable()", "tắt chống CSRF"),
    ("printStackTrace()", "lỗi nên ghi qua logger"),
    ("Math.random()", "không dùng cho mã bí mật"),
];

fn risky_code(root: &Path, a: &Args) -> Result<String, String> {
    let mut found = Vec::new();
    for e in listing(root, a.get("under"))?.into_iter().filter(|e| is_source(e.ext())) {
        let Some(text) = e.text() else { continue };
        for (i, line) in text.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") || t.starts_with('#') || t.starts_with('*') {
                continue;
            }
            // a mark inside a string literal of this very table is not a use of it
            if let Some((_, why)) = RISKY.iter().find(|(mark, _)| line.contains(mark) && !line.contains(&format!("\"{}", mark.replace('"', "\\\"")))) {
                found.push(format!("{}:{}: {why}\n    {}", e.rel, i + 1, short(line)));
            }
        }
        if found.len() >= 150 {
            break;
        }
    }
    Ok(lines_or(found, "không thấy mẫu rủi ro quen thuộc"))
}

fn open_modes(root: &Path, a: &Args) -> Result<String, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let found = listing(root, a.get("under"))?
            .into_iter()
            .filter_map(|e| {
                let mode = e.path.metadata().ok()?.permissions().mode() & 0o7777;
                (mode & 0o6002 != 0).then(|| format!("{mode:o}  {}", e.rel))
            })
            .take(200)
            .collect();
        Ok(lines_or(found, "không file nào ai cũng ghi được hoặc có setuid"))
    }
    #[cfg(not(unix))]
    {
        let _ = (root, a);
        Ok("chỉ kiểm được trên macOS và Linux\n".into())
    }
}

const LEVELS: super::Kind = Choice(&["error", "warn", "info", "debug"]);

pub const TOOLS: &[Tool] = &[
    Tool { name: "log_search", title: "Tìm trong log", help: "Tìm trong log đã thu (mật khẩu đã che). Khoảng thời gian viết 30m, 24h, 7d.", about: "Search collected logs (secrets masked).", fields: &[opt("words", "Chữ cần có", "timeout", Line), opt("container", "Container", "api", Line), opt("level", "Mức", "", LEVELS), opt("since", "Trong khoảng", "24h", Line), opt("limit", "Số dòng (1-500)", "100", Number)], run: log_search },
    Tool { name: "log_errors", title: "Lỗi gộp nhóm", help: "Gộp các lỗi giống nhau, đếm số lần. Nhìn đây trước để biết lỗi nào đáng sửa nhất.", about: "Error lines of the collected logs grouped by fingerprint.", fields: &[opt("since", "Trong khoảng", "24h", Line)], run: log_errors },
    Tool { name: "trace_recent", title: "Trace gần đây", help: "Các request đã đi qua hệ thống (OTLP), thời gian và số lỗi. Lấy trace_id để xem chi tiết.", about: "Recent traces received over OTLP.", fields: &[opt("service", "Service", "api", Line), opt("errors_only", "Chỉ trace có lỗi", "", Flag), opt("limit", "Số trace (1-200)", "30", Number)], run: trace_recent },
    Tool { name: "trace_show", title: "Xem một trace", help: "Cây các bước của một request và thời gian từng bước: biết chậm ở đâu.", about: "The span tree of one trace.", fields: &[need("trace_id", "trace_id", "4bf92f3577b34da6a3ce929d0e0e4736", Line)], run: trace_show },
    Tool { name: "mail_inbox", title: "Mail ứng dụng đã gửi", help: "Mail mà ứng dụng gửi vào máy nhận giả khi chạy thử. Không mail nào ra internet.", about: "Mail caught by the local test SMTP server.", fields: &[opt("limit", "Số mail (1-200)", "30", Number)], run: mail_inbox },
    Tool { name: "mail_read", title: "Đọc một mail thử", help: "Nội dung một mail theo số ở danh sách.", about: "One caught mail by its number.", fields: &[need("id", "Số mail", "1", Number)], run: mail_read },
    Tool { name: "test_flaky", title: "Test chập chờn", help: "Test lúc đạt lúc hỏng trong 20 lần lưu gần nhất.", about: "Tests that both passed and failed in their last saved runs.", fields: &[], run: flaky },
];

pub const SECURITY: &[Tool] = &[
    Tool { name: "security_secret_scan", title: "Quét secret trong mã", help: "Tìm chuỗi giống mật khẩu, token, khóa bị viết vào file. Chỉ báo file và dòng.", about: "Places that look like hard-coded secrets (never the values).", fields: &[opt("under", "Thư mục", "src", Line)], run: secret_scan },
    Tool { name: "security_risky_code", title: "Mẫu mã rủi ro", help: "Tìm chỗ hay gây lỗ hổng: eval, chạy lệnh shell, tắt kiểm TLS, chèn HTML, MD5, tắt CSRF. Cần người đọc lại, không phải chỗ nào cũng là lỗi.", about: "Lines that use risky calls (eval, shell, disabled TLS checks, raw HTML, weak hashes).", fields: &[opt("under", "Thư mục", "src", Line)], run: risky_code },
    Tool { name: "security_open_files", title: "File quyền quá rộng", help: "File mà ai trên máy cũng ghi được, hoặc có setuid.", about: "World-writable or setuid files of the project.", fields: &[opt("under", "Thư mục", ".", Line)], run: open_modes },
];
