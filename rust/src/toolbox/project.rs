//! Files of the project: list, find, search, read.
use super::{lines_or, listing, need, opt, read, short, Args, Kind::*, Tool};
use sha2::{Digest, Sha256};
use std::path::Path;

/// `*` any run of characters, `?` one character.
pub(crate) fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1_000_000 => format!("{:.1} MB", b as f64 / 1_000_000.0),
        b if b >= 1_000 => format!("{:.1} kB", b as f64 / 1_000.0),
        b => format!("{b} B"),
    }
}

fn tree(root: &Path, a: &Args) -> Result<String, String> {
    let depth = a.number("depth", 3, 1, 10)?;
    let under = a.get("under").trim_end_matches('/');
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for e in listing(root, under)? {
        let rel = e.rel.strip_prefix(under).map_or(e.rel.as_str(), |r| r.trim_start_matches('/'));
        let parts: Vec<&str> = rel.split('/').collect();
        for level in 0..parts.len().min(depth) {
            let key = parts[..=level].join("/");
            if !seen.contains(&key) {
                seen.push(key);
                let folder = level + 1 < parts.len();
                out.push(format!("{}{}{}", "  ".repeat(level), parts[level], if folder { "/".to_string() } else { format!("  ({})", size(e.size)) }));
            }
        }
        if out.len() >= 800 {
            out.push("... (còn nữa: chọn một thư mục con)".into());
            break;
        }
    }
    Ok(lines_or(out, "thư mục trống"))
}

fn find(root: &Path, a: &Args) -> Result<String, String> {
    let pattern = a.get("pattern").to_lowercase();
    let whole = pattern.contains('/');
    let found: Vec<String> = listing(root, a.get("under"))?
        .into_iter()
        .filter(|e| glob(&pattern, &if whole { e.rel.to_lowercase() } else { e.name().to_lowercase() }))
        .take(300)
        .map(|e| format!("{}  ({})", e.rel, size(e.size)))
        .collect();
    Ok(lines_or(found, "không có file nào khớp"))
}

fn grep(root: &Path, a: &Args) -> Result<String, String> {
    let ignore = a.flag("ignore_case");
    let want = if ignore { a.get("text").to_lowercase() } else { a.get("text").to_string() };
    let pattern = a.get("files");
    let mut found = Vec::new();
    for e in listing(root, a.get("under"))? {
        if !pattern.is_empty() && !glob(pattern, e.name()) {
            continue;
        }
        let Some(text) = e.text() else { continue };
        for (i, line) in text.lines().enumerate() {
            if if ignore { line.to_lowercase().contains(&want) } else { line.contains(&want) } {
                found.push(format!("{}:{}: {}", e.rel, i + 1, short(line)));
                if found.len() >= 200 {
                    found.push("... (dừng ở 200 chỗ: thu hẹp lại)".into());
                    return Ok(lines_or(found, ""));
                }
            }
        }
    }
    Ok(lines_or(found, "không tìm thấy"))
}

fn show(root: &Path, a: &Args) -> Result<String, String> {
    let text = read(root, a.get("path"))?;
    let start = a.number("start", 1, 1, 10_000_000)?;
    let count = a.number("lines", 200, 1, 1000)?;
    let total = text.lines().count();
    let body: String = text.lines().enumerate().skip(start - 1).take(count).map(|(i, l)| format!("{:>6}  {l}\n", i + 1)).collect();
    Ok(format!("{} ({total} dòng)\n{body}", a.get("path")))
}

fn largest(root: &Path, a: &Args) -> Result<String, String> {
    let mut all = listing(root, a.get("under"))?;
    all.sort_by_key(|e| std::cmp::Reverse(e.size));
    Ok(lines_or(all.iter().take(a.number("limit", 20, 1, 100)?).map(|e| format!("{:>10}  {}", size(e.size), e.rel)).collect(), "thư mục trống"))
}

fn duplicates(root: &Path, a: &Args) -> Result<String, String> {
    let mut by_size: std::collections::BTreeMap<u64, Vec<super::Entry>> = Default::default();
    for e in listing(root, a.get("under"))? {
        if e.size > 0 && e.size <= super::MAX_READ {
            by_size.entry(e.size).or_default().push(e);
        }
    }
    let mut groups = Vec::new();
    for (bytes, files) in by_size.into_iter().rev().filter(|(_, f)| f.len() > 1) {
        let mut by_hash: std::collections::BTreeMap<Vec<u8>, Vec<String>> = Default::default();
        for f in files {
            if let Ok(data) = std::fs::read(&f.path) {
                by_hash.entry(Sha256::digest(&data).to_vec()).or_default().push(f.rel);
            }
        }
        for same in by_hash.into_values().filter(|v| v.len() > 1) {
            groups.push(format!("{} file giống hệt ({} mỗi file):\n  {}", same.len(), size(bytes), same.join("\n  ")));
        }
        if groups.len() >= 30 {
            break;
        }
    }
    Ok(lines_or(groups, "không có file nào trùng nội dung"))
}

fn hygiene(root: &Path, a: &Args) -> Result<String, String> {
    let mut found = Vec::new();
    for e in listing(root, a.get("under"))? {
        let Some(text) = e.text() else { continue };
        if text.is_empty() {
            continue;
        }
        let mut problems = Vec::new();
        let crlf = text.matches("\r\n").count();
        let lf = text.matches('\n').count() - crlf;
        if crlf > 0 && lf > 0 {
            problems.push("lẫn CRLF và LF".to_string());
        }
        let trailing = text.lines().filter(|l| l.ends_with(' ') || l.ends_with('\t')).count();
        if trailing > 0 && e.ext() != "md" {
            problems.push(format!("{trailing} dòng thừa khoảng trắng cuối"));
        }
        if !text.ends_with('\n') {
            problems.push("thiếu xuống dòng ở cuối".into());
        }
        if text.lines().any(|l| l.starts_with('\t')) && text.lines().any(|l| l.starts_with("    ")) {
            problems.push("thụt lề lẫn tab và dấu cách".into());
        }
        if text.starts_with('\u{feff}') {
            problems.push("có BOM".into());
        }
        if text.lines().any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ")) {
            problems.push("CÒN DẤU XUNG ĐỘT GIT".into());
        }
        if !problems.is_empty() {
            found.push(format!("{}: {}", e.rel, problems.join(", ")));
        }
        if found.len() >= 200 {
            break;
        }
    }
    Ok(lines_or(found, "không có vấn đề định dạng"))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "file_tree", title: "Cây thư mục", help: "Xem project gồm những thư mục và file nào, kèm kích thước. Bắt đầu từ đây khi mới vào một repo lạ.", about: "Folder tree of the project with file sizes.", fields: &[opt("under", "Thư mục", "src", Line), opt("depth", "Độ sâu (1-10)", "3", Number)], run: tree },
    Tool { name: "file_find", title: "Tìm file theo tên", help: "Dùng * cho một đoạn bất kỳ và ? cho một ký tự. Ví dụ *.java, *Test*, src/*/config.yml.", about: "Find files by a glob on the name, or on the whole path when the pattern holds a slash.", fields: &[need("pattern", "Mẫu tên", "*.md", Line), opt("under", "Thư mục", "docs", Line)], run: find },
    Tool { name: "file_grep", title: "Tìm chữ trong file", help: "Tìm đúng chuỗi bạn gõ trong mọi file văn bản. Kết quả dạng file:dòng: nội dung.", about: "Search a literal text in the project files; returns file:line matches.", fields: &[need("text", "Chuỗi cần tìm", "TODO", Line), opt("under", "Thư mục", "src", Line), opt("files", "Chỉ file tên khớp", "*.rs", Line), opt("ignore_case", "Không phân biệt hoa thường", "", Flag)], run: grep },
    Tool { name: "file_read", title: "Đọc một đoạn file", help: "Đọc một số dòng của file, có đánh số dòng. File chứa secret như .env không đọc được.", about: "Read numbered lines of one text file.", fields: &[need("path", "File", "README.md", Line), opt("start", "Từ dòng", "1", Number), opt("lines", "Số dòng (1-1000)", "200", Number)], run: show },
    Tool { name: "file_largest", title: "File lớn nhất", help: "Tìm file chiếm nhiều chỗ, thường là file sinh ra bị commit nhầm.", about: "The largest files of the project.", fields: &[opt("under", "Thư mục", ".", Line), opt("limit", "Số file (1-100)", "20", Number)], run: largest },
    Tool { name: "file_duplicates", title: "File trùng nội dung", help: "Các file giống nhau từng byte (so bằng SHA-256).", about: "Groups of files with identical content.", fields: &[opt("under", "Thư mục", ".", Line)], run: duplicates },
    Tool { name: "file_hygiene", title: "Kiểm định dạng file", help: "Tìm lỗi hay làm diff rối: lẫn CRLF và LF, khoảng trắng cuối dòng, thiếu dòng cuối, còn dấu xung đột git.", about: "Mixed line endings, trailing blanks, missing final newline, leftover merge conflict marks.", fields: &[opt("under", "Thư mục", "src", Line)], run: hygiene },
];
