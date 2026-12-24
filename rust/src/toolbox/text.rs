//! Text and Markdown documents.
use super::{lines_or, listing, need, opt, read, Args, Kind::*, Tool};
use std::path::Path;

/// Line diff by the longest common subsequence.
fn diff(_: &Path, a: &Args) -> Result<String, String> {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.get("a").lines().collect(), a.get("b").lines().collect());
    if x.len() > 2000 || y.len() > 2000 {
        return Err("at most 2000 lines on each side".into());
    }
    let mut table = vec![0u16; (x.len() + 1) * (y.len() + 1)];
    let at = |i: usize, j: usize| i * (y.len() + 1) + j;
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            table[at(i, j)] = if x[i] == y[j] { table[at(i + 1, j + 1)] + 1 } else { table[at(i + 1, j)].max(table[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j, mut out, mut changed) = (0, 0, String::new(), false);
    while i < x.len() || j < y.len() {
        if i < x.len() && j < y.len() && x[i] == y[j] {
            out.push_str(&format!("  {}\n", x[i]));
            i += 1;
            j += 1;
        } else if i < x.len() && (j == y.len() || table[at(i + 1, j)] >= table[at(i, j + 1)]) {
            out.push_str(&format!("- {}\n", x[i]));
            i += 1;
            changed = true;
        } else {
            out.push_str(&format!("+ {}\n", y[j]));
            j += 1;
            changed = true;
        }
    }
    Ok(if changed { out } else { "hai đoạn giống nhau\n".into() })
}

fn stats(_: &Path, a: &Args) -> Result<String, String> {
    let t = a.get("text");
    let (lines, words, chars) = (t.lines().count(), t.split_whitespace().count(), t.chars().count());
    Ok(format!("{lines} dòng\n{words} từ\n{chars} ký tự\n{} byte\nkhoảng {} đơn vị chữ của AI (ước lượng 4 byte một đơn vị)\n", t.len(), t.len().div_ceil(4)))
}

/// The words of a name in any style: spaces, `_`, `-`, `.` or capital letters.
fn words(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            out.push(String::new());
            continue;
        }
        let hump = c.is_uppercase() && i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_numeric() || chars[i - 1].is_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_lowercase()));
        if hump {
            out.push(String::new());
        }
        out.last_mut().expect("not empty").extend(c.to_lowercase());
    }
    out.retain(|w| !w.is_empty());
    out
}

fn case(_: &Path, a: &Args) -> Result<String, String> {
    let title = |w: &String| w.chars().next().map(|c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..]).unwrap_or_default();
    let convert = |line: &str| {
        let w = words(line);
        format!(
            "camelCase   {}\nPascalCase  {}\nsnake_case  {}\nkebab-case  {}\nCONSTANT    {}\n",
            w.iter().enumerate().map(|(i, w)| if i == 0 { w.clone() } else { title(w) }).collect::<String>(),
            w.iter().map(title).collect::<String>(),
            w.join("_"),
            w.join("-"),
            w.join("_").to_uppercase()
        )
    };
    Ok(a.get("text").lines().filter(|l| !l.trim().is_empty()).take(100).map(convert).collect::<Vec<_>>().join("\n"))
}

fn sort_lines(_: &Path, a: &Args) -> Result<String, String> {
    let mut lines: Vec<&str> = a.get("text").lines().collect();
    let total = lines.len();
    lines.sort_unstable();
    if a.flag("unique") {
        lines.dedup();
    }
    if a.flag("reverse") {
        lines.reverse();
    }
    Ok(format!("{}\n({total} dòng vào, {} dòng ra)\n", lines.join("\n"), lines.len()))
}

fn encode(_: &Path, a: &Args) -> Result<String, String> {
    crate::utiltools::kit(a.get("operation"), a.get("input")).map(|t| t + "\n")
}

/// `(level, title, line)` of every heading outside code blocks.
fn headings(text: &str) -> Vec<(usize, String, usize)> {
    let mut code = false;
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            if l.trim_start().starts_with("```") {
                code = !code;
            }
            let level = l.chars().take_while(|c| *c == '#').count();
            (!code && (1..=6).contains(&level) && l[level..].starts_with(' ')).then(|| (level, l[level..].trim().to_string(), i + 1))
        })
        .collect()
}

/// The anchor a Git host gives a heading.
fn anchor(title: &str) -> String {
    title.to_lowercase().chars().filter_map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { Some(c) } else { (c == ' ').then_some('-') }).collect()
}

fn toc(root: &Path, a: &Args) -> Result<String, String> {
    let text = read(root, a.get("path"))?;
    Ok(lines_or(headings(&text).iter().map(|(level, title, _)| format!("{}- [{title}](#{})", "  ".repeat(level - 1), anchor(title))).collect(), "không có tiêu đề nào"))
}

fn links(root: &Path, a: &Args) -> Result<String, String> {
    let files: Vec<_> = listing(root, a.get("under"))?.into_iter().filter(|e| e.ext() == "md").collect();
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let (mut broken, mut checked) = (Vec::new(), 0);
    for f in &files {
        let Some(text) = f.text() else { continue };
        let mut code = false;
        for (i, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") {
                code = !code;
            }
            if code {
                continue;
            }
            for (at, _) in line.match_indices("](") {
                let Some(target) = line[at + 2..].split(')').next() else { continue };
                let target = target.split_whitespace().next().unwrap_or("");
                if target.is_empty() || target.contains("://") || target.starts_with("mailto:") || target.contains('<') {
                    continue;
                }
                checked += 1;
                let (file, part) = target.split_once('#').map_or((target, None), |(f, p)| (f, Some(p)));
                let path = if file.is_empty() { f.path.clone() } else if let Some(rest) = file.strip_prefix('/') { base.join(rest) } else { f.path.parent().unwrap_or(&base).join(file) };
                let problem = match path.canonicalize() {
                    Err(_) => Some("không có file"),
                    Ok(p) if !p.starts_with(&base) => Some("trỏ ra ngoài project"),
                    Ok(p) => part.filter(|_| p.extension().is_some_and(|e| e == "md")).filter(|part| crate::code::read_text(&p).is_some_and(|t| !headings(&t).iter().any(|h| anchor(&h.1) == *part))).map(|_| "không có mục này"),
                };
                if let Some(why) = problem {
                    broken.push(format!("{}:{}: {target}  ({why})", f.rel, i + 1));
                }
            }
        }
        if broken.len() >= 200 {
            break;
        }
    }
    Ok(format!("Đã kiểm {checked} link trong {} file Markdown (không mở link ra ngoài)\n\n{}", files.len(), lines_or(broken, "không có link hỏng")))
}

fn release_notes(root: &Path, a: &Args) -> Result<String, String> {
    crate::codetools::changelog(root, a.get("from"))
}

const OPERATIONS: super::Kind = Choice(&crate::utiltools::KIT);

pub const TOOLS: &[Tool] = &[
    Tool { name: "text_diff", title: "So hai đoạn văn bản", help: "So theo dòng. Dòng có - chỉ ở đoạn 1, dòng có + chỉ ở đoạn 2.", about: "Line diff of two texts.", fields: &[need("a", "Đoạn 1", "một\nhai\nba", Area), need("b", "Đoạn 2", "một\nhai mốt\nba", Area)], run: diff },
    Tool { name: "text_stats", title: "Đếm dòng, từ, ký tự", help: "Đếm độ dài văn bản và ước lượng tốn bao nhiêu đơn vị chữ khi đưa cho AI.", about: "Lines, words, characters, bytes and a rough context size of a text.", fields: &[need("text", "Văn bản", "Xin chào ai-sdlc", Area)], run: stats },
    Tool { name: "text_case", title: "Đổi kiểu đặt tên", help: "Đổi một tên sang camelCase, PascalCase, snake_case, kebab-case, CONSTANT. Mỗi dòng một tên.", about: "Convert names between camel, Pascal, snake, kebab and constant case.", fields: &[need("text", "Tên", "userAccountId", Area)], run: case },
    Tool { name: "text_sort_lines", title: "Sắp xếp và bỏ dòng trùng", help: "Sắp xếp các dòng theo thứ tự chữ, có thể bỏ dòng trùng.", about: "Sort lines and optionally drop repeats.", fields: &[need("text", "Các dòng", "b\na\nb", Area), opt("unique", "Bỏ dòng trùng", "", Flag), opt("reverse", "Đảo ngược", "", Flag)], run: sort_lines },
    Tool { name: "text_encode", title: "Mã hóa và giải mã", help: "base64, URL, hex, SHA-256, sinh UUID, đổi thời gian, đọc JWT (không kiểm chữ ký). Với uuid thì ô nội dung để trống.", about: "base64, url, hex, sha256, uuid, time and JWT reading (signature not verified).", fields: &[need("operation", "Phép", "base64", OPERATIONS), opt("input", "Nội dung", "xin chào", Area)], run: encode },
    Tool { name: "md_toc", title: "Tạo mục lục Markdown", help: "Sinh mục lục có link từ các tiêu đề của một file Markdown, để dán vào đầu file.", about: "Table of contents of a Markdown file.", fields: &[need("path", "File .md", "README.md", Line)], run: toc },
    Tool { name: "md_links", title: "Kiểm link trong tài liệu", help: "Tìm link tương đối trỏ tới file hoặc mục không còn. Link ra internet không được mở.", about: "Broken relative links and anchors in Markdown files.", fields: &[opt("under", "Thư mục hoặc file", "docs", Line)], run: links },
    Tool { name: "release_notes", title: "Nháp ghi chú phát hành", help: "Gom commit từ một tag hoặc commit tới giờ thành nhóm feat, fix… để viết CHANGELOG.", about: "Draft release notes from the git history since a tag or commit.", fields: &[opt("from", "Từ tag hoặc commit", "v0.7.0", Line)], run: release_notes },
];
