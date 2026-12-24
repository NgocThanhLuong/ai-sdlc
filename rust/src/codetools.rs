//! Offline tools that let an AI worker read a project without opening every file: outline of a file, search by
//! symbol name, size by language, TODO list, release notes from git, list of dependencies. Read only.
use crate::code::{is_secret_file, read_text, walk};
use crate::detect;
use crate::json::Json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const MODIFIERS: [&str; 22] = ["pub", "public", "private", "protected", "internal", "fileprivate", "open", "static", "final", "abstract", "async", "export", "default", "override", "mutating", "unsafe", "inline", "sealed", "virtual", "synchronized", "suspend", "data"];
const NOT_A_TYPE: [&str; 16] = ["if", "for", "while", "switch", "catch", "return", "new", "else", "do", "try", "throw", "case", "await", "yield", "assert", "let"];

#[derive(Debug, PartialEq)]
pub struct Symbol {
    pub line: usize,
    pub indent: usize,
    pub kind: &'static str,
    pub name: String,
}

fn language(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()? {
        "rs" => "rust",
        "py" => "python",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" => "typescript",
        "go" => "go",
        "swift" => "swift",
        "cs" => "csharp",
        "c" | "h" | "cpp" | "cc" | "hpp" => "c",
        "sql" => "sql",
        "sh" => "shell",
        "md" => "markdown",
        _ => return None,
    })
}

fn ident(s: &str) -> String {
    s.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect()
}

fn declared(line: &str, lang: &str) -> Option<(&'static str, String)> {
    if lang == "markdown" {
        let level = line.chars().take_while(|c| *c == '#').count();
        return (level > 0 && line.chars().nth(level) == Some(' ')).then(|| ("heading", line[level + 1..].trim().to_string()));
    }
    let mut rest = line;
    loop {
        if rest.starts_with('@') {
            rest = rest.split_once(' ').map_or("", |(_, r)| r).trim_start();
            continue;
        }
        let (word, tail) = rest.split_once(' ').unwrap_or((rest, ""));
        if !MODIFIERS.contains(&word) && !word.starts_with("pub(") && !(word == "const" && tail.starts_with("fn ")) {
            break;
        }
        rest = tail.trim_start();
    }
    let keywords: [(&str, &str); 14] = [
        ("fn", "function"), ("def", "function"), ("func", "function"), ("fun", "function"), ("function", "function"), ("class", "class"), ("struct", "struct"),
        ("enum", "enum"), ("trait", "trait"), ("interface", "interface"), ("protocol", "protocol"), ("record", "record"), ("extension", "extension"), ("type", "type"),
    ];
    let (first, tail) = rest.split_once(' ').unwrap_or((rest, ""));
    if first == "impl" || first.starts_with("impl<") {
        let name = rest.trim_end_matches('{').trim().to_string();
        return Some(("impl", name));
    }
    if lang == "sql" {
        let mut w = line.split_whitespace();
        return (w.next()?.eq_ignore_ascii_case("create")).then(|| w.filter(|x| !["or", "replace", "table", "view", "index", "unique", "if", "not", "exists", "function", "procedure", "trigger"].contains(&x.to_lowercase().as_str())).map(|x| ("object", x.split('(').next().unwrap_or(x).to_string())).next()).flatten();
    }
    if lang == "shell" {
        let name = ident(line);
        return (!name.is_empty() && line[name.len()..].trim_start().starts_with("()")).then_some(("function", name));
    }
    if let Some((_, kind)) = keywords.iter().find(|(k, _)| *k == first) {
        let mut tail = tail.trim_start();
        // Go methods: `func (r *Repo) Save(`
        if first == "func" && tail.starts_with('(') {
            tail = tail.split_once(") ").map_or("", |(_, r)| r);
        }
        let name = ident(tail.trim_start_matches('*'));
        return (!name.is_empty()).then_some((*kind, name));
    }
    if matches!(lang, "javascript" | "typescript") && (first == "const" || first == "let") {
        let name = ident(tail);
        let value = tail.split_once('=').map(|(_, v)| v.trim())?;
        return (!name.is_empty() && (value.contains("=>") || value.starts_with("function") || value.starts_with("async"))).then_some(("function", name));
    }
    // `Type name(args) {` of Java, C#, C
    if matches!(lang, "java" | "csharp" | "c") && !line.ends_with(';') {
        let head = rest.split_once('(')?.0;
        if head.contains('=') || head.contains('.') {
            return None;
        }
        let words: Vec<&str> = head.split_whitespace().collect();
        let name = words.last()?.trim_start_matches('*').to_string();
        if words.len() >= 2 && !NOT_A_TYPE.contains(&words[0]) && !name.is_empty() && ident(&name) == name {
            return Some(("method", name));
        }
    }
    None
}

pub fn symbols_of(path: &Path, text: &str) -> Vec<Symbol> {
    let Some(lang) = language(path) else { return Vec::new() };
    let mut fence = false;
    text.lines()
        .enumerate()
        .filter_map(|(i, raw)| {
            let line = raw.trim();
            if line.starts_with("```") && lang == "markdown" {
                fence = !fence;
            }
            if fence || line.len() > 300 || line.starts_with("//") || line.starts_with('*') || line.starts_with("/*") || (lang != "markdown" && line.starts_with('#')) {
                return None;
            }
            let (kind, name) = declared(line, lang)?;
            Some(Symbol { line: i + 1, indent: raw.len() - raw.trim_start().len(), kind, name })
        })
        .collect()
}

/// A file named by a caller: inside `root`, not a file that holds secrets.
pub fn inside(root: &Path, file: &str) -> Result<PathBuf, String> {
    let base = root.canonicalize().map_err(|e| format!("cannot open {}: {e}", root.display()))?;
    let path = base.join(file).canonicalize().map_err(|_| format!("there is no file {file}"))?;
    if !path.starts_with(&base) {
        return Err(format!("{file} is outside the project"));
    }
    if is_secret_file(&path.file_name().unwrap_or_default().to_string_lossy()) {
        return Err(format!("{file} may hold secrets and is not read"));
    }
    Ok(path)
}

pub fn outline(root: &Path, file: &str) -> Result<String, String> {
    let path = inside(root, file)?;
    if path.metadata().map(|m| m.len()).unwrap_or(0) > 2_000_000 {
        return Err("the file is larger than 2 MB".into());
    }
    let text = read_text(&path).ok_or("not a text file")?;
    let found = symbols_of(&path, &text);
    let mut out = format!("{file}: {} lines, {} symbols\n", text.lines().count(), found.len());
    for s in found {
        out.push_str(&format!("{:>6}  {}{} {}\n", s.line, " ".repeat(s.indent.min(24)), s.kind, s.name));
    }
    Ok(out)
}

/// (relative path, text) of every readable source file under the project (or one folder of it).
fn files(root: &Path, under: &str) -> Result<Vec<(String, PathBuf, String)>, String> {
    let dir = inside(root, if under.is_empty() { "." } else { under })?;
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    walk(&dir, &mut paths, 0);
    Ok(paths
        .into_iter()
        .filter_map(|p| {
            let rel = p.strip_prefix(&base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            if rel.starts_with(".ai-sdlc/") {
                return None;
            }
            read_text(&p).map(|t| (rel, p, t))
        })
        .collect())
}

pub fn find_symbol(root: &Path, name: &str, under: &str, limit: usize) -> Result<String, String> {
    let want = name.to_lowercase();
    if want.is_empty() {
        return Err("give a symbol name".into());
    }
    let mut found = Vec::new();
    for (rel, path, text) in files(root, under)? {
        for s in symbols_of(&path, &text) {
            let have = s.name.to_lowercase();
            if have.contains(&want) {
                found.push((have != want, format!("{rel}:{}  {} {}", s.line, s.kind, s.name)));
            }
        }
    }
    found.sort_by_key(|(partial, _)| *partial);
    let total = found.len();
    let mut out: String = found.into_iter().take(limit).map(|(_, l)| l + "\n").collect();
    out.push_str(&format!("{total} symbol(s) match '{name}'\n"));
    Ok(out)
}

pub fn stats(root: &Path, under: &str) -> Result<String, String> {
    let mut by_lang: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut largest = Vec::new();
    for (rel, path, text) in files(root, under)? {
        let lines = text.lines().count();
        let entry = by_lang.entry(language(&path).unwrap_or("other")).or_default();
        entry.0 += 1;
        entry.1 += lines;
        largest.push((lines, rel));
    }
    let mut rows: Vec<_> = by_lang.into_iter().collect();
    rows.sort_by_key(|(_, (_, lines))| std::cmp::Reverse(*lines));
    let mut out = String::from("language        files     lines\n");
    for (lang, (n, lines)) in rows {
        out.push_str(&format!("{lang:<12} {n:>8} {lines:>9}\n"));
    }
    largest.sort_by(|a, b| b.cmp(a));
    out.push_str("\nlargest files\n");
    for (lines, rel) in largest.into_iter().take(10) {
        out.push_str(&format!("{lines:>7}  {rel}\n"));
    }
    Ok(out)
}

pub fn todos(root: &Path, under: &str, limit: usize) -> Result<String, String> {
    let (mut out, mut total) = (String::new(), 0);
    for (rel, _, text) in files(root, under)? {
        for (i, line) in text.lines().enumerate() {
            let marked = line.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| matches!(w, "TODO" | "FIXME" | "HACK" | "XXX"));
            if !marked {
                continue;
            }
            total += 1;
            if total <= limit {
                let shown = if detect::scan(line).is_empty() { line.trim().chars().take(160).collect() } else { "(line holds a secret: hidden)".to_string() };
                out.push_str(&format!("{rel}:{}  {shown}\n", i + 1));
            }
        }
    }
    out.push_str(&format!("{total} marker(s)\n"));
    Ok(out)
}

/// Release notes from the commit subjects since `from` (a tag, branch or commit), grouped by conventional type.
pub fn changelog(root: &Path, from: &str) -> Result<String, String> {
    if from.starts_with('-') || !from.chars().all(|c| c.is_ascii_alphanumeric() || "._/~^-".contains(c)) {
        return Err("'from' must be a tag, branch or commit".into());
    }
    let mut cmd = Command::new("git");
    cmd.current_dir(root).args(["log", "--no-merges", "--pretty=%h%x09%s", "-n", "500"]);
    if !from.is_empty() {
        cmd.arg(format!("{from}..HEAD"));
    }
    let out = cmd.output().map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let groups = [("feat", "Thêm"), ("fix", "Sửa"), ("perf", "Tăng tốc"), ("refactor", "Tổ chức lại"), ("docs", "Tài liệu"), ("test", "Test"), ("", "Khác")];
    let mut found: Vec<Vec<String>> = vec![Vec::new(); groups.len()];
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let (hash, subject) = line.split_once('\t').unwrap_or(("", line));
        let kind = subject.split(['(', ':', '!']).next().unwrap_or("");
        let at = groups.iter().position(|(k, _)| *k == kind && subject.contains(':')).unwrap_or(groups.len() - 1);
        let text = if at + 1 == groups.len() { subject } else { subject.split_once(':').map_or(subject, |(_, s)| s.trim()) };
        found[at].push(format!("- {text} ({hash})"));
    }
    let body: String = groups.iter().zip(found).filter(|(_, items)| !items.is_empty()).map(|((_, title), items)| format!("### {title}\n{}\n\n", items.join("\n"))).collect();
    Ok(if body.is_empty() { "không có commit nào\n".into() } else { body })
}

/// Dependencies named by the lock files of a folder. No network: vulnerabilities are `research deps`.
pub fn sbom(root: &Path, under: &str, as_json: bool) -> Result<String, String> {
    let dir = inside(root, if under.is_empty() { "." } else { under })?;
    let found = crate::deps::scan(&dir);
    if as_json {
        let list = found.deps.iter().map(|d| Json::obj([("ecosystem", d.ecosystem.into()), ("name", d.name.as_str().into()), ("version", d.version.as_str().into()), ("file", d.file.as_str().into())])).collect();
        return Ok(Json::obj([("dependencies", Json::Arr(list)), ("not_read", found.unchecked.len().to_string().as_str().into())]).to_string() + "\n");
    }
    let mut out: String = found.deps.iter().map(|d| format!("{:<10} {:<40} {:<16} {}\n", d.ecosystem, d.name, d.version, d.file)).collect();
    out.push_str(&format!("{} dependencies\n", found.deps.len()));
    for u in &found.unchecked {
        out.push_str(&format!("not read: {u}\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(file: &str, text: &str) -> Vec<String> {
        symbols_of(Path::new(file), text).into_iter().map(|s| format!("{} {}", s.kind, s.name)).collect()
    }

    #[test]
    fn declarations_of_each_language() {
        assert_eq!(names("a.rs", "pub(crate) struct A;\nimpl A {\n    pub const fn b() {}\n}\n// fn no()\n"), ["struct A", "impl impl A", "function b"]);
        assert_eq!(names("a.py", "@x\nclass A:\n    async def b(self):\n        if b(1):\n            pass\n"), ["class A", "function b"]);
        assert_eq!(names("A.java", "public final class A {\n  public List<String> find(int id) {\n    return repo.get(id);\n  }\n  new Thread(run) {\n}\n"), ["class A", "method find"]);
        assert_eq!(names("a.ts", "export default function f() {}\nconst g = async (x) => x;\nconst h = 3;\ninterface I {}\n"), ["function f", "function g", "interface I"]);
        assert_eq!(names("a.go", "func (r *Repo) Save(x int) error {\ntype Repo struct {\n"), ["function Save", "type Repo"]);
        assert_eq!(names("a.swift", "@MainActor final class V {}\nprivate func load() {}\n"), ["class V", "function load"]);
        assert_eq!(names("a.md", "# Title\n```\n# not one\n```\n## Part\n"), ["heading Title", "heading Part"]);
    }

    #[test]
    fn outline_symbol_search_todo_and_stats_stay_inside_the_project() {
        let dir = std::env::temp_dir().join(format!("aisdlc-codetools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/pay.py"), "def charge():\n    pass  # TODO retry\ndef charge_back():\n    pass\n").unwrap();
        std::fs::write(dir.join(".env"), "TODO=1\n").unwrap();
        assert!(outline(&dir, "src/pay.py").unwrap().contains("function charge"));
        assert!(find_symbol(&dir, "charge", "", 10).unwrap().starts_with("src/pay.py:1  function charge\n"), "the exact name comes first");
        let todo = todos(&dir, "", 10).unwrap();
        assert!(todo.contains("src/pay.py:2") && todo.ends_with("1 marker(s)\n"), "{todo}");
        assert!(stats(&dir, "").unwrap().contains("python"));
        assert!(outline(&dir, ".env").unwrap_err().contains("secrets"));
        assert!(outline(&dir, "../").is_err());
        assert!(changelog(&dir, "--all").is_err());
    }
}
