//! The toolbox: small tools for a person and for AI agents. A tool is declared once and is then an MCP tool, an
//! `aisdlc tool` command and a page of the console. Every tool reads inside the project only, writes nothing,
//! runs no program except read-only `git`, never uses the network beyond this machine, and its output is masked.
use crate::detect;
use crate::json::Json;
use std::path::{Path, PathBuf};

mod api;
mod calc;
mod data;
mod database;
mod git;
mod infra;
mod observe;
mod project;
mod quality;
mod text;

#[cfg(test)]
mod tests;

/// The most one answer holds; the rest is cut with a note.
const MAX_OUTPUT: usize = 60_000;
const MAX_LINE: usize = 1_000;
const MAX_AREA: usize = 200_000;
/// Files larger than this are listed but not read.
const MAX_READ: u64 = 1_000_000;
const MAX_LISTED: usize = 20_000;
const SKIP_DIRS: [&str; 17] = [".git", "node_modules", "target", ".venv", "venv", "build", "dist", "__pycache__", ".idea", ".gradle", "vendor", ".mypy_cache", ".pytest_cache", ".tox", "out", ".next", ".ai-sdlc"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Line,
    Area,
    Number,
    Flag,
    Choice(&'static [&'static str]),
}

pub struct Field {
    pub name: &'static str,
    /// Vietnamese, shown on the page
    pub label: &'static str,
    /// a value that works, shown as the hint of the input and used by "fill the example"
    pub example: &'static str,
    pub kind: Kind,
    pub required: bool,
}

/// A required field.
pub const fn need(name: &'static str, label: &'static str, example: &'static str, kind: Kind) -> Field {
    Field { name, label, example, kind, required: true }
}

/// An optional field.
pub const fn opt(name: &'static str, label: &'static str, example: &'static str, kind: Kind) -> Field {
    Field { name, label, example, kind, required: false }
}

pub struct Tool {
    pub name: &'static str,
    /// Vietnamese
    pub title: &'static str,
    /// Vietnamese: what it is for and how to read the answer
    pub help: &'static str,
    /// English, what an AI agent reads
    pub about: &'static str,
    pub fields: &'static [Field],
    pub run: fn(&Path, &Args) -> Result<String, String>,
}

pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
    pub help: &'static str,
    pub tools: &'static [Tool],
}

pub const GROUPS: &[Group] = &[
    Group { id: "git", title: "Git", help: "Xem lịch sử và thay đổi của repo. Chỉ đọc: không commit, không đổi nhánh.", tools: git::TOOLS },
    Group { id: "files", title: "File và tìm kiếm", help: "Liệt kê, tìm và đọc file trong project. Bỏ qua node_modules, target, .git và file chứa secret.", tools: project::TOOLS },
    Group { id: "quality", title: "Chất lượng mã", help: "Chỗ nên xem khi review: hàm quá dài, lồng quá sâu, đoạn lặp, file thiếu test.", tools: quality::TOOLS },
    Group { id: "api", title: "API", help: "Đọc route trong mã, đọc và so sánh OpenAPI, tra mã trạng thái HTTP.", tools: api::TOOLS },
    Group { id: "database", title: "Database và SQL", help: "Kiểm câu SQL, thư mục migration và xem schema của kết nối mở cho AI.", tools: database::TOOLS },
    Group { id: "infra", title: "Hạ tầng và CI/CD", help: "Soi Dockerfile, Compose, Kubernetes và pipeline CI để tìm cấu hình rủi ro.", tools: infra::TOOLS },
    Group { id: "security", title: "Bảo mật", help: "Tìm secret viết thẳng vào file, mẫu mã hay gây lỗ hổng và file quyền quá rộng. Chỉ báo vị trí.", tools: observe::SECURITY },
    Group { id: "data", title: "Dữ liệu", help: "Định dạng, truy vấn, so sánh và đổi qua lại JSON, YAML, CSV.", tools: data::TOOLS },
    Group { id: "text", title: "Văn bản và tài liệu", help: "So sánh văn bản, đổi kiểu chữ, mã hóa, kiểm tài liệu Markdown.", tools: text::TOOLS },
    Group { id: "calc", title: "Thời gian, mạng, số", help: "Đổi thời gian, đọc lịch cron, tính dải mạng, so phiên bản, đổi cơ số.", tools: calc::TOOLS },
    Group { id: "observe", title: "Quan sát khi chạy", help: "Đọc log, trace, mail thử và lịch sử test mà project đã thu trên máy này.", tools: observe::TOOLS },
];

pub fn all() -> impl Iterator<Item = &'static Tool> {
    GROUPS.iter().flat_map(|g| g.tools.iter())
}

pub fn find(name: &str) -> Option<&'static Tool> {
    all().find(|t| t.name == name)
}

pub fn group_of(name: &str) -> Option<&'static Group> {
    GROUPS.iter().find(|g| g.tools.iter().any(|t| t.name == name))
}

pub struct Args(Vec<(&'static str, String)>);

impl Args {
    /// The value, or "" when the field was left empty.
    pub fn get(&self, name: &str) -> &str {
        self.0.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v.as_str())
    }

    pub fn or<'a>(&'a self, name: &str, other: &'a str) -> &'a str {
        Some(self.get(name)).filter(|v| !v.is_empty()).unwrap_or(other)
    }

    pub fn flag(&self, name: &str) -> bool {
        matches!(self.get(name), "true" | "on" | "1" | "yes")
    }

    pub fn number(&self, name: &str, default: usize, min: usize, max: usize) -> Result<usize, String> {
        match self.get(name).trim() {
            "" => Ok(default),
            v => v.parse::<usize>().ok().filter(|n| (min..=max).contains(n)).ok_or_else(|| format!("'{name}' must be a whole number from {min} to {max}")),
        }
    }
}

/// Runs a tool with `(name, value)` pairs from a form, a command line or a JSON object.
pub fn run(root: &Path, name: &str, given: &[(String, String)]) -> Result<String, String> {
    let tool = find(name).ok_or_else(|| format!("there is no tool '{name}'"))?;
    let mut values = Vec::new();
    for (key, value) in given {
        let field = tool.fields.iter().find(|f| f.name == key).ok_or_else(|| format!("'{name}' has no argument '{key}'"))?;
        let value = value.replace("\r\n", "\n");
        let max = if field.kind == Kind::Area { MAX_AREA } else { MAX_LINE };
        if value.len() > max || value.contains('\0') {
            return Err(format!("'{key}' is too long (at most {max} bytes) or holds a NUL byte"));
        }
        if let Kind::Choice(options) = field.kind {
            if !value.is_empty() && !options.contains(&value.as_str()) {
                return Err(format!("'{key}' must be one of: {}", options.join(", ")));
            }
        }
        values.push((field.name, value));
    }
    let args = Args(values);
    if let Some(f) = tool.fields.iter().find(|f| f.required && args.get(f.name).trim().is_empty()) {
        return Err(format!("'{}' is required", f.name));
    }
    match (tool.run)(root, &args) {
        Ok(text) => Ok(finish(&text)),
        Err(text) => Err(finish(&text)),
    }
}

/// Hides what looks like a secret and cuts an answer that is too long.
fn finish(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for f in detect::scan(text) {
        if f.start >= at {
            out.push_str(&text[at..f.start]);
            out.push_str("***");
            at = f.end;
        }
    }
    out.push_str(&text[at..]);
    if out.len() > MAX_OUTPUT {
        let mut end = MAX_OUTPUT;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
        out.push_str("\n... (cut: narrow the request to see the rest)\n");
    }
    out
}

/// The MCP input schema of a tool.
pub fn schema(tool: &Tool) -> Json {
    let props: Vec<(String, Json)> = tool
        .fields
        .iter()
        .map(|f| {
            let spec = match f.kind {
                Kind::Line => Json::obj([("type", "string".into()), ("maxLength", (MAX_LINE as i64).into())]),
                Kind::Area => Json::obj([("type", "string".into()), ("maxLength", (MAX_AREA as i64).into())]),
                Kind::Number => Json::obj([("type", "integer".into())]),
                Kind::Flag => Json::obj([("type", "boolean".into())]),
                Kind::Choice(options) => Json::obj([("type", "string".into()), ("enum", Json::Arr(options.iter().map(|o| (*o).into()).collect()))]),
            };
            (f.name.to_string(), spec)
        })
        .collect();
    Json::obj([
        ("type", "object".into()),
        ("properties", Json::Obj(props)),
        ("required", Json::Arr(tool.fields.iter().filter(|f| f.required).map(|f| f.name.into()).collect())),
    ])
}

/// The arguments of an MCP call as `(name, text)` pairs.
pub fn pairs(args: &Json) -> Result<Vec<(String, String)>, String> {
    let Json::Obj(items) = args else { return Err("the arguments must be an object".into()) };
    items
        .iter()
        .filter(|(_, v)| !matches!(v, Json::Null))
        .map(|(k, v)| {
            let text = match v {
                Json::Str(s) => s.clone(),
                Json::Bool(b) => b.to_string(),
                other => other.as_i64().map(|n| n.to_string()).ok_or_else(|| format!("'{k}' must be a string, a whole number or true/false"))?,
            };
            Ok((k.clone(), text))
        })
        .collect()
}

// --- shared by the tools -----------------------------------------------------------------------------

pub(crate) struct Entry {
    pub rel: String,
    pub path: PathBuf,
    pub size: u64,
}

/// The folders of `.ai-sdlc` a tool may read. The rest holds databases, keys and the tokens of running workers.
const OPEN_DATA: [&str; 6] = ["kb", "lessons", "http", "mock", "env", "db"];

/// A file or folder named by a caller: inside the project, not a secret, not git's own folder, and of
/// `.ai-sdlc` only the parts that are meant to be read.
pub(crate) fn open(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = crate::codetools::inside(root, if name.is_empty() { "." } else { name })?;
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let rel = path.strip_prefix(&base).map_err(|_| format!("{name} is outside the project"))?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase()).collect();
    let closed = parts.iter().enumerate().any(|(i, part)| part == ".git" || part == ".ai-sdlc" && !parts.get(i + 1).is_some_and(|next| OPEN_DATA.contains(&next.as_str())));
    if closed {
        return Err(format!("{name} is not open to the tools"));
    }
    Ok(path)
}

/// The files of the project (or of one folder of it): no links, no build folders, no secret files.
pub(crate) fn listing(root: &Path, under: &str) -> Result<Vec<Entry>, String> {
    let dir = open(root, under)?;
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    walk(&dir, &base, &mut out, 0);
    Ok(out)
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<Entry>, depth: usize) {
    if depth > 20 || out.len() >= MAX_LISTED {
        return;
    }
    if dir.is_file() {
        push(dir, base, out);
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
        if meta.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&e.path(), base, out, depth + 1);
            }
        } else if meta.is_file() && !crate::code::is_secret_file(&name) && out.len() < MAX_LISTED {
            push(&e.path(), base, out);
        }
    }
}

fn push(path: &Path, base: &Path, out: &mut Vec<Entry>) {
    let rel = path.strip_prefix(base).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let size = path.metadata().map(|m| m.len()).unwrap_or(0);
    out.push(Entry { rel, path: path.to_path_buf(), size });
}

impl Entry {
    /// The text of a file that is small enough and is text.
    pub fn text(&self) -> Option<String> {
        (self.size <= MAX_READ).then(|| crate::code::read_text(&self.path)).flatten()
    }

    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }

    pub fn ext(&self) -> &str {
        self.name().rsplit_once('.').map_or("", |(_, e)| e)
    }
}

/// The text of one file named by the caller.
pub(crate) fn read(root: &Path, file: &str) -> Result<String, String> {
    let path = open(root, file)?;
    if path.metadata().map(|m| m.len()).unwrap_or(0) > MAX_READ {
        return Err(format!("{file} is larger than 1 MB"));
    }
    crate::code::read_text(&path).ok_or_else(|| format!("{file} is not a text file"))
}

/// Source code of the usual languages.
pub(crate) fn is_source(ext: &str) -> bool {
    matches!(ext, "rs" | "py" | "java" | "kt" | "kts" | "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "go" | "swift" | "cs" | "c" | "h" | "cpp" | "cc" | "hpp" | "rb" | "php" | "scala")
}

/// A short list, or a line that says there is nothing.
pub(crate) fn lines_or(found: Vec<String>, nothing: &str) -> String {
    if found.is_empty() {
        format!("{nothing}\n")
    } else {
        found.join("\n") + "\n"
    }
}

/// One line cut to a readable width.
pub(crate) fn short(line: &str) -> String {
    let t = line.trim();
    if t.chars().count() <= 160 {
        t.to_string()
    } else {
        t.chars().take(160).collect::<String>() + "…"
    }
}
