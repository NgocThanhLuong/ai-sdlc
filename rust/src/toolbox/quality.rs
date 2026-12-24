//! Places worth a look in a review. These are text heuristics, not a compiler: they point, a reader decides.
use super::{is_source, lines_or, listing, need, opt, short, Args, Entry, Kind::*, Tool};
use crate::codetools::symbols_of;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

fn sources(root: &Path, under: &str) -> Result<Vec<(Entry, String)>, String> {
    Ok(listing(root, under)?.into_iter().filter(|e| is_source(e.ext())).filter_map(|e| e.text().map(|t| (e, t))).collect())
}

fn indent(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// Lines from a declaration to the next line that is not deeper than it (and is not its closing bracket).
fn body_length(lines: &[&str], start: usize) -> usize {
    let own = indent(lines[start]);
    let mut end = start;
    let mut opened = false;
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if indent(line) > own {
            opened = true;
            end = i;
            continue;
        }
        if t.starts_with(['}', ')', ']']) || t == "end" {
            end = i;
            // `) -> X {` continues the signature
            if t.ends_with('{') || t.ends_with(':') {
                continue;
            }
        } else if t == "{" && !opened {
            continue;
        }
        break;
    }
    end - start + 1
}

fn long_functions(root: &Path, a: &Args) -> Result<String, String> {
    let min = a.number("lines", 60, 10, 5000)?;
    let mut found = Vec::new();
    for (e, text) in sources(root, a.get("under"))? {
        let lines: Vec<&str> = text.lines().collect();
        for s in symbols_of(&e.path, &text).into_iter().filter(|s| s.kind == "function" || s.kind == "method") {
            let n = body_length(&lines, s.line - 1);
            if n >= min {
                found.push((n, format!("{n:>5} dòng  {}:{}  {}", e.rel, s.line, s.name)));
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    Ok(lines_or(found.into_iter().take(50).map(|f| f.1).collect(), "không có hàm nào dài tới mức đó"))
}

fn deep_nesting(root: &Path, a: &Args) -> Result<String, String> {
    let limit = a.number("depth", 5, 3, 20)?;
    let mut found = Vec::new();
    for (e, text) in sources(root, a.get("under"))? {
        // the indent step of this file: the smallest one it uses
        let step = text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('*')).map(indent).filter(|n| *n >= 2).min().unwrap_or(4).max(2);
        let deep: Vec<(usize, usize, &str)> = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(i, l)| (indent(l) / step, i + 1, l)).filter(|(d, ..)| *d >= limit).collect();
        if let Some(worst) = deep.iter().max_by_key(|d| d.0) {
            found.push((worst.0, deep.len(), format!("mức {:>2}  {}:{}  ({} dòng sâu) {}", worst.0, e.rel, worst.1, deep.len(), short(worst.2))));
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse((f.0, f.1)));
    Ok(lines_or(found.into_iter().take(40).map(|f| f.2).collect(), "không có chỗ nào lồng sâu tới mức đó"))
}

fn duplicate_blocks(root: &Path, a: &Args) -> Result<String, String> {
    let size = a.number("lines", 8, 4, 100)?;
    let files = sources(root, a.get("under"))?;
    // meaningful lines only, so that brackets and imports do not count
    let trimmed: Vec<Vec<(usize, &str)>> = files
        .iter()
        .map(|(_, text)| text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| l.len() > 3 && !["import ", "use ", "package ", "from ", "#include", "//", "#", "*"].iter().any(|p| l.starts_with(p))).collect())
        .collect();
    let mut seen: BTreeMap<u64, Vec<(usize, usize)>> = BTreeMap::new();
    for (f, lines) in trimmed.iter().enumerate() {
        for w in 0..lines.len().saturating_sub(size - 1) {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            lines[w..w + size].iter().for_each(|l| l.1.hash(&mut hash));
            let key = hash.finish();
            seen.entry(key).or_default().push((f, w));
        }
    }
    let mut out = Vec::new();
    let mut used: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut blocks: Vec<&Vec<(usize, usize)>> = seen.values().filter(|v| v.len() > 1).collect();
    blocks.sort();
    for places in blocks {
        // one report for one long duplicate, not one per shifted window
        if places.iter().any(|p| used.contains(p)) {
            continue;
        }
        for &(f, w) in places {
            for k in 0..size {
                used.insert((f, w + k));
            }
        }
        let at: Vec<String> = places.iter().map(|&(f, w)| format!("{}:{}", files[f].0.rel, trimmed[f][w].0)).collect();
        out.push(format!("{} chỗ giống nhau: {}\n    {}", places.len(), at.join(", "), short(trimmed[places[0].0][places[0].1].1)));
        if out.len() >= 30 {
            break;
        }
    }
    Ok(lines_or(out, "không thấy đoạn lặp"))
}

/// Environment variable names read by one line of code.
fn env_names(line: &str, config: bool) -> Vec<String> {
    let mut out = Vec::new();
    let name = |rest: &str| -> String { rest.chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect() };
    for marker in ["process.env.", "process.env[\"", "process.env['", "os.environ[\"", "os.environ['", "os.environ.get(\"", "os.environ.get('", "os.getenv(\"", "os.getenv('", "getenv(\"", "System.getenv(\"", "os.Getenv(\"", "os.LookupEnv(\"", "env::var(\"", "env::var_os(\"", "GetEnvironmentVariable(\"", "import.meta.env.", "ENV[\"", "ENV['", "ProcessInfo.processInfo.environment[\""] {
        for (i, _) in line.match_indices(marker) {
            out.push(name(&line[i + marker.len()..]));
        }
    }
    if config {
        for (i, _) in line.match_indices("${") {
            let rest = &line[i + 2..];
            let n = name(rest);
            // `${{ secrets.X }}` of CI and `${lowercase}` of templates are not environment variables
            if !n.is_empty() && rest[n.len()..].starts_with(['}', ':']) {
                out.push(n);
            }
        }
    }
    out.retain(|n| n.len() > 1);
    out
}

fn env_usage(root: &Path, a: &Args) -> Result<String, String> {
    let mut used: BTreeMap<String, String> = BTreeMap::new();
    let mut declared: BTreeSet<String> = BTreeSet::new();
    for e in listing(root, a.get("under"))? {
        let Some(text) = e.text() else { continue };
        if [".env.example", ".env.sample", ".env.template"].contains(&e.name()) {
            declared.extend(text.lines().filter_map(|l| l.trim().trim_start_matches("export ").split_once('=')).map(|(k, _)| k.trim().to_string()).filter(|k| !k.starts_with('#')));
            continue;
        }
        let config = matches!(e.ext(), "yml" | "yaml" | "properties" | "xml" | "toml");
        if !config && !is_source(e.ext()) {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            for n in env_names(line, config) {
                used.entry(n).or_insert_with(|| format!("{}:{}", e.rel, i + 1));
            }
        }
    }
    let missing: Vec<String> = used.iter().filter(|(n, _)| !declared.contains(*n)).map(|(n, at)| format!("  {n}  (đọc ở {at})")).collect();
    let unused: Vec<String> = declared.iter().filter(|n| !used.contains_key(*n)).map(|n| format!("  {n}")).collect();
    Ok(format!(
        "{} biến được đọc trong mã, {} biến khai trong .env.example\n\nĐọc trong mã nhưng chưa khai trong .env.example:\n{}\nKhai trong .env.example nhưng không thấy mã đọc:\n{}",
        used.len(),
        declared.len(),
        lines_or(missing, "  (không có)"),
        lines_or(unused, "  (không có)")
    ))
}

fn is_test(rel: &str) -> bool {
    let low = rel.to_lowercase();
    low.split('/').any(|p| ["test", "tests", "__tests__", "spec", "testing"].contains(&p)) || {
        let stem = rel.rsplit('/').next().unwrap_or(rel).rsplit_once('.').map_or(rel, |(s, _)| s);
        stem.ends_with("Test") || stem.ends_with("Tests") || stem.ends_with("Spec") || stem.ends_with("IT") || stem.to_lowercase().starts_with("test_") || stem.to_lowercase().ends_with("_test") || stem.ends_with(".test") || stem.ends_with(".spec")
    }
}

fn untested(root: &Path, a: &Args) -> Result<String, String> {
    let all = sources(root, a.get("under"))?;
    let tests: Vec<String> = listing(root, "")?.into_iter().filter(|e| is_source(e.ext()) && is_test(&e.rel)).map(|e| e.rel.to_lowercase()).collect();
    let mut found = Vec::new();
    let mut covered = 0usize;
    for (e, text) in all.iter().filter(|(e, _)| !is_test(&e.rel)) {
        let stem = e.name().rsplit_once('.').map_or(e.name(), |(s, _)| s).to_lowercase();
        if ["mod", "lib", "main", "index", "__init__", "package-info"].contains(&stem.as_str()) {
            continue;
        }
        let tested = (e.ext() == "rs" && text.contains("#[cfg(test)]")) || tests.iter().any(|t| t.rsplit('/').next().is_some_and(|n| n.contains(&stem)) || t.contains(&format!("/{stem}/")));
        if tested {
            covered += 1;
        } else {
            found.push(format!("  {}  ({} dòng)", e.rel, text.lines().count()));
        }
    }
    let total = covered + found.len();
    Ok(format!("{covered}/{total} file mã có file test đi kèm (đoán theo tên file, không phải độ phủ thật)\n\nChưa thấy test:\n{}", lines_or(found.into_iter().take(200).collect(), "  (không có)")))
}

fn who_uses(root: &Path, a: &Args) -> Result<String, String> {
    let name = a.get("name").to_string();
    if !name.chars().all(|c| c.is_alphanumeric() || "_-./".contains(c)) {
        return Err("'name' must be a module, class or file name".into());
    }
    let mut found = Vec::new();
    for (e, text) in sources(root, a.get("under"))? {
        for (i, line) in text.lines().enumerate() {
            let t = line.trim_start();
            let imports = ["import ", "from ", "use ", "#include", "require(", "export "].iter().any(|p| t.starts_with(p)) || t.contains("require(") || t.starts_with("mod ") || t.starts_with("pub mod ");
            if imports && t.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).any(|w| w == name) {
                found.push(format!("{}:{}: {}", e.rel, i + 1, short(line)));
            }
        }
        if found.len() >= 200 {
            break;
        }
    }
    Ok(lines_or(found, "không thấy file nào import tên này"))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "code_long_functions", title: "Hàm quá dài", help: "Liệt kê hàm dài hơn số dòng bạn đặt, dài nhất ở trên. Hàm dài khó đọc và khó test, nên xem khi review.", about: "Functions longer than a number of lines, longest first (heuristic).", fields: &[opt("lines", "Dài từ bao nhiêu dòng", "60", Number), opt("under", "Thư mục", "src", Line)], run: long_functions },
    Tool { name: "code_deep_nesting", title: "Lồng quá sâu", help: "Chỗ if, for, try lồng nhiều tầng (đo theo thụt lề). Thường nên tách hàm hoặc trả về sớm.", about: "Files with deeply indented code.", fields: &[opt("depth", "Từ mức thụt lề (3-20)", "5", Number), opt("under", "Thư mục", "src", Line)], run: deep_nesting },
    Tool { name: "code_duplicates", title: "Đoạn mã lặp", help: "Các khối dòng giống hệt nhau (bỏ qua import, chú thích, ngoặc). Nhiều bản sao thì sửa một chỗ dễ quên chỗ khác.", about: "Identical blocks of code lines in several places.", fields: &[opt("lines", "Số dòng một khối (4-100)", "8", Number), opt("under", "Thư mục", "src", Line)], run: duplicate_blocks },
    Tool { name: "code_env_usage", title: "Biến môi trường", help: "So biến môi trường mã đang đọc với .env.example, để người mới không thiếu biến khi chạy. Không đọc file .env thật.", about: "Environment variables the code reads, compared with .env.example. The real .env is never read.", fields: &[opt("under", "Thư mục", ".", Line)], run: env_usage },
    Tool { name: "code_untested", title: "File chưa có test", help: "File mã không tìm thấy file test cùng tên. Đây là ước lượng theo tên, không thay cho công cụ đo độ phủ.", about: "Source files with no test file of a matching name (a naming heuristic, not coverage).", fields: &[opt("under", "Thư mục", "src", Line)], run: untested },
    Tool { name: "code_who_uses", title: "Ai đang import", help: "Trước khi đổi một module hay lớp, xem những file nào đang import nó.", about: "Files whose import lines name a module, class or file: what a change may break.", fields: &[need("name", "Tên module hoặc lớp", "json", Line), opt("under", "Thư mục", "src", Line)], run: who_uses },
];
