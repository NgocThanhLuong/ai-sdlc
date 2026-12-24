//! `aisdlc mcp`: MCP server for every AI tool (stdio, one JSON-RPC 2.0 message per line).
//! Zero trust: a fixed list of tools, every argument checked, every call written to the audit log. There is
//! no tool to approve a lesson, unlock a secret or change a policy: proposals wait for a person.
use crate::detect;
use crate::hooks;
use crate::hub::{data_dir, Hub};
use crate::json::Json;
use std::fs;
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_LINE: usize = 1_000_000;
const MAX_OUTPUT: usize = 64_000;
const PYTHON_TIMEOUT: Duration = Duration::from_secs(120);
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const COMPONENTS: [&str; 8] = ["system-prompt", "guardrails", "memory", "tool-guidance", "subagents", "skills", "scripts", "plugins"];

/// name, description, input schema. The only tools there are.
const TOOLS: [(&str, &str, &str); 20] = [
    ("lessons_search", "Search the project's lessons (what went wrong before and what to do). Only active lessons unless include_pending is set.",
     r#"{"type":"object","properties":{"query":{"type":"string","maxLength":200},"limit":{"type":"integer","minimum":1,"maximum":20},"include_pending":{"type":"boolean"}},"required":["query"]}"#),
    ("kb_search", "Search the project knowledge base (Markdown pages under .ai-sdlc/kb).",
     r#"{"type":"object","properties":{"query":{"type":"string","maxLength":200},"limit":{"type":"integer","minimum":1,"maximum":20}},"required":["query"]}"#),
    ("kb_get", "Read one knowledge base page by its path relative to .ai-sdlc/kb.",
     r#"{"type":"object","properties":{"path":{"type":"string","maxLength":200}},"required":["path"]}"#),
    ("lesson_propose", "Propose a lesson. It is stored as needs-review; only a person can make it active.",
     r#"{"type":"object","properties":{"cue":{"type":"string","maxLength":200},"lesson":{"type":"string","maxLength":400},"component":{"type":"string"},"evidence_kind":{"type":"string","enum":["incident","user","review"]},"evidence":{"type":"string","maxLength":300},"note":{"type":"string","maxLength":300}},"required":["cue","lesson","evidence_kind","evidence"]}"#),
    ("kb_propose", "Propose a new knowledge base page or a corrected one. It is written under .ai-sdlc/kb/_proposed for a person to review.",
     r#"{"type":"object","properties":{"path":{"type":"string","maxLength":200},"content":{"type":"string","maxLength":64000},"reason":{"type":"string","maxLength":300}},"required":["path","content","reason"]}"#),
    ("incident_record", "Record one run of a build or test command, for tools without hooks. A failure is stored; a pass closes the open failure of the same command.",
     r#"{"type":"object","properties":{"command":{"type":"string","maxLength":500},"error":{"type":"string","maxLength":8000},"exit_code":{"type":"integer"},"passed":{"type":"boolean"},"session":{"type":"string","maxLength":80}},"required":["command"]}"#),
    ("review_plan", "List the review categories a change needs (read only).",
     r#"{"type":"object","properties":{"base":{"type":"string","maxLength":100},"head":{"type":"string","maxLength":100}}}"#),
    ("gate_status", "Say whether the checks and the review still match the current code (read only).",
     r#"{"type":"object","properties":{}}"#),
    ("code_search", "Search the indexed source code of the project's repositories (aisdlc research code index). Returns repository, path and line.",
     r#"{"type":"object","properties":{"query":{"type":"string","maxLength":200},"repo":{"type":"string","maxLength":80},"limit":{"type":"integer","minimum":1,"maximum":20}},"required":["query"]}"#),
    ("db_query", "Run one read-only SELECT on a database connection that the project marked \"mcp\": true (never a prod one). At most 200 rows.",
     r#"{"type":"object","properties":{"connection":{"type":"string","maxLength":60},"sql":{"type":"string","maxLength":4000},"limit":{"type":"integer","minimum":1,"maximum":200}},"required":["connection","sql"]}"#),
    ("hub_status", "Counts of indexed lessons, knowledge pages and recorded incidents (read only).",
     r#"{"type":"object","properties":{}}"#),
    ("issue_list", "List the project's issues (epics, stories, tasks, bugs), highest priority first.",
     r#"{"type":"object","properties":{"status":{"type":"string","enum":["backlog","todo","doing","review","done"]},"assignee":{"type":"string","maxLength":40},"query":{"type":"string","maxLength":200}}}"#),
    ("issue_get", "Read one issue with its comments.",
     r#"{"type":"object","properties":{"key":{"type":"string","maxLength":12}},"required":["key"]}"#),
    ("issue_create", "Create an issue (for example a bug found while working). It starts in the backlog.",
     r#"{"type":"object","properties":{"title":{"type":"string","maxLength":200},"body":{"type":"string","maxLength":8000},"kind":{"type":"string","enum":["task","story","bug","epic"]},"priority":{"type":"integer","minimum":1,"maximum":5},"parent":{"type":"string","maxLength":12},"labels":{"type":"string","maxLength":200}},"required":["title"]}"#),
    ("issue_update", "Move an issue or change who works on it. Only a person can set done: finish with review.",
     r#"{"type":"object","properties":{"key":{"type":"string","maxLength":12},"status":{"type":"string","enum":["backlog","todo","doing","review"]},"assignee":{"type":"string","maxLength":40},"priority":{"type":"integer","minimum":1,"maximum":5}},"required":["key"]}"#),
    ("issue_comment", "Add a comment to an issue.",
     r#"{"type":"object","properties":{"key":{"type":"string","maxLength":12},"text":{"type":"string","maxLength":8000}},"required":["key","text"]}"#),
    ("code_outline", "The functions and classes of one source file with their line numbers: read this before opening a large file.",
     r#"{"type":"object","properties":{"file":{"type":"string","maxLength":300}},"required":["file"]}"#),
    ("symbol_find", "Find where a function, class or type is declared, by part of its name.",
     r#"{"type":"object","properties":{"name":{"type":"string","maxLength":100},"under":{"type":"string","maxLength":200}},"required":["name"]}"#),
    ("test_report", "Summarise JUnit XML reports (file or folder): counts, failures with messages, slowest tests.",
     r#"{"type":"object","properties":{"path":{"type":"string","maxLength":300}},"required":["path"]}"#),
    ("json_check", "Check a JSON document against a JSON Schema (subset), for API and event contracts.",
     r#"{"type":"object","properties":{"schema":{"type":"string","maxLength":20000},"document":{"type":"string","maxLength":60000}},"required":["schema","document"]}"#),
];

pub struct Ctx {
    /// Set when the server runs for the leader or a worker (`AISDLC_TOKEN`): the hub tools appear and are checked by the token.
    pub session: Option<crate::agents::tools::Session>,
    pub root: PathBuf,
    pub home: PathBuf,
    /// Python interpreter for the engine (`AISDLC_PYTHON`, else python3 or python).
    pub python: Option<String>,
    pub actor: String,
    /// The caller is another machine (a worker's container): only the hub tools, nothing that reads this one.
    pub remote: bool,
}

type ToolResult = Result<String, String>;

fn error(id: Json, code: i64, message: &str) -> String {
    Json::obj([("jsonrpc", "2.0".into()), ("id", id), ("error", Json::obj([("code", code.into()), ("message", message.into())]))]).to_string()
}

fn reply(id: Json, result: Json) -> String {
    Json::obj([("jsonrpc", "2.0".into()), ("id", id), ("result", result)]).to_string()
}

fn text_result(text: String, is_error: bool) -> Json {
    let text = if text.len() > MAX_OUTPUT { format!("{}\n[output cut at {MAX_OUTPUT} bytes]", cut(&text, MAX_OUTPUT)) } else { text };
    Json::obj([
        ("content", Json::Arr(vec![Json::obj([("type", "text".into()), ("text", text.into())])])),
        ("isError", is_error.into()),
    ])
}

fn cut(s: &str, max: usize) -> &str {
    let mut end = max.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// One incoming line. `None` for a notification (no reply is due).
pub fn handle(ctx: &mut Ctx, line: &str) -> Option<String> {
    let msg = match Json::parse(line) {
        Ok(m) => m,
        Err(_) => return Some(error(Json::Null, -32700, "parse error")),
    };
    let id = msg.get("id").cloned();
    let Some(method) = msg.get("method").and_then(Json::as_str) else {
        return Some(error(id.unwrap_or(Json::Null), -32600, "invalid request"));
    };
    let id = id?; // notifications such as notifications/initialized
    let params = msg.get("params").cloned().unwrap_or(Json::Obj(vec![]));
    Some(match method {
        "initialize" => {
            if let Some(name) = params.get("clientInfo").and_then(|c| c.get("name")).and_then(Json::as_str) {
                let clean: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).take(40).collect();
                ctx.actor = format!("mcp:{}", if clean.is_empty() { "client" } else { &clean });
            }
            let asked = params.get("protocolVersion").and_then(Json::as_str).unwrap_or("");
            let version = if VERSIONS.contains(&asked) { asked } else { VERSIONS[0] };
            reply(
                id,
                Json::obj([
                    ("protocolVersion", version.into()),
                    ("capabilities", Json::obj([("tools", Json::obj([]))])),
                    ("serverInfo", Json::obj([("name", "ai-sdlc".into()), ("version", env!("CARGO_PKG_VERSION").into())])),
                ]),
            )
        }
        "ping" => reply(id, Json::obj([])),
        "tools/list" => {
            let hub: &[(&str, &str, &str)] = if ctx.session.is_some() { &crate::agents::tools::TOOLS } else { &[] };
            let tools = TOOLS
                .iter()
                .filter(|_| !ctx.remote)
                .chain(hub.iter())
                .map(|(n, d, s)| Json::obj([("name", (*n).into()), ("description", (*d).into()), ("inputSchema", Json::parse(s).unwrap_or(Json::Null))]))
                .chain(crate::toolbox::all().filter(|_| !ctx.remote).map(|t| Json::obj([("name", t.name.into()), ("description", t.about.into()), ("inputSchema", crate::toolbox::schema(t))])))
                .collect();
            reply(id, Json::obj([("tools", Json::Arr(tools))]))
        }
        "tools/call" => call(ctx, id, &params),
        _ => error(id, -32601, "method not found"),
    })
}

fn call(ctx: &mut Ctx, id: Json, params: &Json) -> String {
    let name = params.get("name").and_then(Json::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
    if ctx.session.is_some() && crate::agents::tools::is_hub_tool(name) {
        let outcome = hub_call(ctx, name, &args);
        audit(ctx, name, outcome.is_ok(), &args.to_string());
        return match outcome {
            Ok(text) => reply(id, text_result(text, false)),
            Err(text) => reply(id, text_result(text, true)),
        };
    }
    if !ctx.remote && crate::toolbox::find(name).is_some() {
        let outcome = crate::toolbox::pairs(&args).and_then(|p| crate::toolbox::run(&ctx.root, name, &p));
        audit(ctx, name, outcome.is_ok(), &args.to_string().chars().take(500).collect::<String>());
        return reply(id, match outcome {
            Ok(text) => text_result(text, false),
            Err(text) => text_result(text, true),
        });
    }
    if ctx.remote || !TOOLS.iter().any(|(n, _, _)| *n == name) {
        audit(ctx, name, false, "unknown tool");
        return error(id, -32602, "unknown tool");
    }
    let outcome = match name {
        "lessons_search" => search(ctx, "lesson", &args),
        "kb_search" => search(ctx, "kb", &args),
        "kb_get" => kb_get(ctx, &args),
        "lesson_propose" => lesson_propose(ctx, &args),
        "kb_propose" => kb_propose(ctx, &args),
        "incident_record" => incident_record(ctx, &args),
        "review_plan" => review_plan(ctx, &args),
        "gate_status" => engine(ctx, &["gate".to_string()]),
        "code_search" => code_search(ctx, &args),
        "db_query" => db_query(ctx, &args),
        "issue_list" | "issue_get" | "issue_create" | "issue_update" | "issue_comment" => issue(ctx, name, &args),
        "code_outline" => need(&args, "file", 300).and_then(|f| crate::codetools::outline(&ctx.root, &f)),
        "symbol_find" => need(&args, "name", 100).and_then(|n| crate::codetools::find_symbol(&ctx.root, &n, &text_arg(&args, "under", 200, false)?.unwrap_or_default(), 50)),
        "test_report" => need(&args, "path", 300).and_then(|p| {
            let path = crate::codetools::inside(&ctx.root, &p)?;
            crate::utiltools::test_report(&ctx.root, &path, false).map(|(text, _)| text)
        }),
        "json_check" => json_check(&args),
        _ => hub_status(ctx),
    };
    audit(ctx, name, outcome.is_ok(), &args.to_string());
    match outcome {
        Ok(text) => reply(id, text_result(text, false)),
        Err(text) => reply(id, text_result(text, true)),
    }
}

fn hub_call(ctx: &mut Ctx, name: &str, args: &Json) -> ToolResult {
    let cfg = crate::agents::Config::load(&ctx.root)?;
    let fleet = crate::agents::Fleet::open(&ctx.root, cfg)?;
    let session = ctx.session.as_mut().ok_or("no session")?;
    // read again: `aisdlc hub stop` replaces the key and voids the tokens of servers that are running
    if ctx.home.join("hub.key").exists() {
        session.key = crate::cmd::hub_key(&ctx.home).map_err(|e| e.0)?;
    }
    crate::agents::tools::call(&fleet, session, name, args)
}

fn audit(ctx: &Ctx, tool: &str, ok: bool, detail: &str) {
    hooks::log(&ctx.home, &ctx.actor, &format!("mcp.{tool}"), &ctx.root.to_string_lossy(), ok, detail);
}

fn json_check(args: &Json) -> ToolResult {
    let parse = |k: &str, max: usize| need(args, k, max).and_then(|t| Json::parse(&t).map_err(|e| format!("'{k}' is not JSON: {e}")));
    let errors = crate::utiltools::json_check(&parse("document", 60_000)?, &parse("schema", 20_000)?);
    Ok(if errors.is_empty() { "the document matches the schema".into() } else { errors.join("\n") })
}

fn issue(ctx: &Ctx, name: &str, args: &Json) -> ToolResult {
    use crate::tracker::{parse_key, Filter, Tracker};
    let tracker = Tracker::open(&ctx.root)?;
    // the fields this tool may set, each checked for size here and for content in the tracker
    let fields = |names: &[&'static str]| -> Result<Vec<(&'static str, String)>, String> {
        let mut out = Vec::new();
        for n in names {
            match args.get(n) {
                None | Some(Json::Null) => {}
                Some(Json::Num(_)) => out.push((*n, args.get(n).and_then(Json::as_i64).ok_or_else(|| format!("'{n}' must be a whole number"))?.to_string())),
                Some(_) => out.extend(text_arg(args, n, 8000, false)?.map(|v| (*n, v))),
            }
        }
        Ok(out)
    };
    let key = || need(args, "key", 12).and_then(|k| parse_key(&k));
    match name {
        "issue_list" => {
            let get = |k: &str| text_arg(args, k, 200, false);
            let found = tracker.list(&Filter { status: get("status")?, assignee: get("assignee")?, text: get("query")?, ..Default::default() })?;
            let lines: Vec<String> = found.iter().take(100).map(|i| format!("{} [{}] {} P{} {} {}", i.key(), i.status, i.kind, i.priority, i.assignee, i.title)).collect();
            Ok(format!("{}\n{} issue(s)", lines.join("\n"), found.len()))
        }
        "issue_get" => {
            let num = key()?;
            let mut issue = tracker.get(num)?.to_json();
            let talk = tracker.comments(num)?.into_iter().map(|[ts, who, text]| Json::obj([("ts", ts.into()), ("who", who.into()), ("text", text.into())])).collect();
            issue.set("comments", Json::Arr(talk));
            Ok(issue.to_string())
        }
        "issue_create" => {
            let owned = fields(&["title", "body", "kind", "priority", "parent", "labels"])?;
            let given: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
            Ok(format!("created T-{}", tracker.create(&given, &ctx.actor)?))
        }
        "issue_update" => {
            let owned = fields(&["status", "assignee", "priority"])?;
            if owned.iter().any(|(k, v)| *k == "status" && v == "done") {
                return Err("only a person can set done: move it to review".into());
            }
            let num = key()?;
            if tracker.get(num)?.status == "done" {
                return Err("this issue is done: a person decides whether to reopen it".into());
            }
            let given: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
            Ok(format!("{} field(s) changed", tracker.update(num, &given, &ctx.actor)?))
        }
        _ => {
            tracker.comment(key()?, &need(args, "text", 8000)?, &ctx.actor)?;
            Ok("comment added".into())
        }
    }
}

// --- argument checks -----------------------------------------------------------------------------

fn text_arg(args: &Json, key: &str, max: usize, required: bool) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Json::Null) if !required => Ok(None),
        Some(Json::Str(s)) if !s.trim().is_empty() && s.chars().count() <= max && !s.contains('\0') => Ok(Some(s.clone())),
        Some(Json::Str(s)) if s.trim().is_empty() && !required => Ok(None),
        _ => Err(format!("'{key}' must be a non-empty string of at most {max} characters")),
    }
}

fn need(args: &Json, key: &str, max: usize) -> Result<String, String> {
    text_arg(args, key, max, true).map(|v| v.unwrap_or_default())
}

fn limit_arg(args: &Json) -> Result<usize, String> {
    match args.get("limit") {
        None | Some(Json::Null) => Ok(5),
        Some(v) => v.as_i64().filter(|n| (1..=20).contains(n)).map(|n| n as usize).ok_or_else(|| "'limit' must be an integer from 1 to 20".to_string()),
    }
}

/// Relative path of a Markdown page: letters, digits, `.`, `_`, `-`, `/`; no `..`, no leading slash.
pub(crate) fn page_path(raw: &str) -> Result<String, String> {
    let ok = !raw.is_empty()
        && raw.len() <= 200
        && raw.ends_with(".md")
        && !raw.starts_with('/')
        && raw.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
        && raw.split('/').all(|p| !p.is_empty() && p != "." && p != ".." && !p.starts_with('.'));
    if ok {
        Ok(raw.to_string())
    } else {
        Err("'path' must be a relative .md path of letters, digits, '.', '_', '-' and '/', without '..'".into())
    }
}

fn git_ref(raw: &str) -> Result<String, String> {
    let ok = !raw.is_empty() && raw.len() <= 100 && !raw.starts_with('-') && raw.chars().all(|c| c.is_ascii_alphanumeric() || "._/~^@{}-".contains(c));
    if ok {
        Ok(raw.to_string())
    } else {
        Err("a git ref may contain letters, digits and ._/~^@{}- only, and must not start with '-'".into())
    }
}

// --- tools ---------------------------------------------------------------------------------------

fn search(ctx: &Ctx, kind: &str, args: &Json) -> ToolResult {
    let query = need(args, "query", 200)?;
    let pending = kind == "lesson" && args.get("include_pending").and_then(Json::as_bool).unwrap_or(false);
    let hub = Hub::open(&ctx.root).map_err(|e| e.to_string())?;
    let hits = hub.search(kind, &query, limit_arg(args)?, pending).map_err(|e| e.to_string())?;
    let kb = data_dir(&ctx.root).join("kb");
    let items = hits
        .iter()
        .map(|h| {
            let mut j = h.to_json();
            // a page tracked in git also says which commit last changed it
            if kind == "kb" {
                if let Some(c) = crate::kbgit::last_commit(&kb, &h.id) {
                    j.set("commit", c.as_str().into());
                }
            }
            j
        })
        .collect();
    Ok(Json::Arr(items).to_string())
}

fn kb_get(ctx: &Ctx, args: &Json) -> ToolResult {
    let rel = page_path(&need(args, "path", 200)?)?;
    if rel.starts_with("_proposed/") {
        return Err("proposed pages are not part of the knowledge base until a person moves them".into());
    }
    let path = data_dir(&ctx.root).join("kb").join(&rel);
    let meta = fs::symlink_metadata(&path).map_err(|_| "no such page".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 200_000 {
        return Err("no such page".into());
    }
    let text = fs::read_to_string(&path).map_err(|_| "the page is not readable text".to_string())?;
    // when the page is tracked in git, say which commit last changed it, so a reader can judge how old it is
    Ok(match crate::kbgit::last_commit(&data_dir(&ctx.root).join("kb"), &rel) {
        Some(c) => format!("{text}\n\n<!-- last changed in commit {c} -->"),
        None => text,
    })
}

fn kb_propose(ctx: &Ctx, args: &Json) -> ToolResult {
    let rel = page_path(&need(args, "path", 200)?)?;
    let content = need(args, "content", 64_000)?;
    let reason = need(args, "reason", 300)?;
    if !detect::scan(&format!("{content}\n{reason}")).is_empty() {
        return Err("the page looks like it contains a secret; remove it and propose again".into());
    }
    let dest = data_dir(&ctx.root).join("kb/_proposed").join(&rel);
    if dest.exists() {
        return Err("a proposal with this path already exists; choose another path".into());
    }
    let parent = dest.parent().ok_or("bad path")?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create the folder: {e}"))?;
    let header = format!(
        "<!-- proposed by {} at {}; reason: {}; a person reviews it and moves it under .ai-sdlc/kb -->\n",
        ctx.actor,
        crate::clock::now_utc(),
        reason.replace("-->", "- ->").replace('\n', " ")
    );
    fs::write(&dest, format!("{header}{content}\n")).map_err(|e| format!("cannot write the proposal: {e}"))?;
    Ok(format!("proposal written to .ai-sdlc/kb/_proposed/{rel}; waiting for a person to review it"))
}

fn lesson_propose(ctx: &Ctx, args: &Json) -> ToolResult {
    let kind = need(args, "evidence_kind", 20)?;
    if !["incident", "user", "review"].contains(&kind.as_str()) {
        return Err("'evidence_kind' must be incident, user or review".into());
    }
    let mut argv: Vec<String> = vec![
        "learn".into(),
        "add".into(),
        "--propose".into(),
        format!("--cue={}", need(args, "cue", 200)?),
        format!("--lesson={}", need(args, "lesson", 400)?),
        format!("--{kind}={}", need(args, "evidence", 300)?),
    ];
    if let Some(c) = text_arg(args, "component", 40, false)? {
        if !COMPONENTS.contains(&c.as_str()) {
            return Err(format!("'component' must be one of: {}", COMPONENTS.join(", ")));
        }
        argv.push(format!("--component={c}"));
    }
    if let Some(n) = text_arg(args, "note", 300, false)? {
        argv.push(format!("--note={n}"));
    }
    engine(ctx, &argv)
}

fn incident_record(ctx: &Ctx, args: &Json) -> ToolResult {
    let mut argv: Vec<String> = vec!["learn".into(), "record".into(), format!("--command={}", need(args, "command", 500)?)];
    if args.get("passed").and_then(Json::as_bool).unwrap_or(false) {
        argv.push("--passed".into());
    } else {
        argv.push(format!("--error={}", text_arg(args, "error", 8000, false)?.unwrap_or_default()));
        let code = match args.get("exit_code") {
            None | Some(Json::Null) => 1,
            Some(v) => v.as_i64().filter(|n| (0..=255).contains(n)).ok_or("'exit_code' must be an integer from 0 to 255")?,
        };
        argv.push(format!("--exit-code={code}"));
    }
    if let Some(s) = text_arg(args, "session", 80, false)? {
        argv.push(format!("--session={s}"));
    }
    engine(ctx, &argv)
}

fn review_plan(ctx: &Ctx, args: &Json) -> ToolResult {
    let mut argv: Vec<String> = vec!["review-plan".into(), "--summary".into()];
    for key in ["base", "head"] {
        if let Some(v) = text_arg(args, key, 100, false)? {
            argv.push(format!("--{key}={}", git_ref(&v)?));
        }
    }
    engine(ctx, &argv)
}

fn code_search(ctx: &Ctx, args: &Json) -> ToolResult {
    let query = need(args, "query", 200)?;
    let repo = text_arg(args, "repo", 80, false)?;
    let idx = crate::code::Index::open(&ctx.root).map_err(|e| e.to_string())?;
    let hits = idx.search(&query, repo.as_deref(), limit_arg(args)?).map_err(|e| e.to_string())?;
    Ok(Json::Arr(hits.iter().map(|h| Json::obj([("repo", h.repo.as_str().into()), ("path", h.path.as_str().into()), ("line", h.line.into()), ("snippet", h.snippet.as_str().into())])).collect()).to_string())
}

/// Read-only, only on connections the project opened to AI, never prod, and at most 200 rows.
fn db_query(ctx: &Ctx, args: &Json) -> ToolResult {
    let name = need(args, "connection", 60)?;
    let sql = need(args, "sql", 4000)?;
    let max_rows = match args.get("limit") {
        None | Some(Json::Null) => 100,
        Some(v) => v.as_i64().filter(|n| (1..=200).contains(n)).map(|n| n as usize).ok_or("'limit' must be an integer from 1 to 200")?,
    };
    let conn = crate::dbtool::find(&ctx.root, &name)?;
    if !conn.mcp {
        return Err(format!("connection '{name}' is not open to AI: its owner must set \"mcp\": true in .ai-sdlc/db/connections.json"));
    }
    if conn.env == "prod" {
        return Err("a prod database is never open to AI".into());
    }
    let mut resolver = crate::secretref::Resolver::new("db", &name);
    let started = std::time::Instant::now();
    let result = crate::dbtool::execute(&conn, &crate::dbtool::Run { sql: &sql, write: false, max_rows }, &mut resolver);
    crate::dbtool::record_history(&ctx.root, &name, &sql, result.as_ref().map_or(0, |t| t.rows.len()), started.elapsed().as_millis() as u64, result.is_ok(), &ctx.actor);
    result.map(|t| t.to_json().to_string())
}

fn hub_status(ctx: &Ctx) -> ToolResult {
    let hub = Hub::open(&ctx.root).map_err(|e| e.to_string())?;
    hub.refresh().map_err(|e| e.to_string())?;
    let n = |r: Result<i64, crate::sqlite::Error>| r.map_err(|e| e.to_string());
    Ok(Json::obj([
        ("lessons_indexed", n(hub.count("lesson"))?.into()),
        ("kb_pages_indexed", n(hub.count("kb"))?.into()),
        ("incidents", n(hub.incidents())?.into()),
        ("search", (if hub.uses_fts() { "fts5" } else { "like" }).into()),
    ])
    .to_string())
}

// --- the Python engine ---------------------------------------------------------------------------

fn find_python() -> Option<String> {
    if let Ok(p) = std::env::var("AISDLC_PYTHON") {
        return Some(p);
    }
    ["python3", "python"].iter().find_map(|c| {
        let out = Command::new(c).arg("--version").stdin(Stdio::null()).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        (out.status.success() && text.starts_with("Python 3")).then(|| (*c).to_string())
    })
}

/// Run `scripts/sdlc.py --root <root> <args>`. The arguments are an argv, never a shell line.
fn engine(ctx: &Ctx, args: &[String]) -> ToolResult {
    let script = ctx.root.join("scripts/sdlc.py");
    if !script.is_file() {
        return Err("the ai-sdlc engine is not installed in this folder (scripts/sdlc.py is missing): run sdlc.py init".into());
    }
    let python = ctx.python.clone().or_else(find_python).ok_or("Python 3 was not found: install it or set AISDLC_PYTHON")?;
    let mut child = Command::new(&python)
        .arg("-I")
        .arg(&script)
        .arg("--root")
        .arg(&ctx.root)
        .args(args)
        .current_dir(&ctx.root)
        .env("PYTHONIOENCODING", "utf-8")
        .env_remove("CLAUDECODE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {python}: {e}"))?;
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.by_ref().take(4_000_000).read_to_end(&mut buf);
            buf
        })
    };
    let out = drain(Box::new(child.stdout.take().ok_or("no stdout")?));
    let err = drain(Box::new(child.stderr.take().ok_or("no stderr")?));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > PYTHON_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the engine did not finish in 120 s and was stopped".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let out = String::from_utf8_lossy(&out.join().unwrap_or_default()).trim().to_string();
    let err = String::from_utf8_lossy(&err.join().unwrap_or_default()).trim().to_string();
    let shown = [out, err].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    // `gate` and `review-plan` use a non-zero exit for "not satisfied": that is an answer, not a failure of the tool
    if status.success() || args.first().is_some_and(|a| a == "gate") {
        Ok(if status.success() { shown } else { format!("{shown}\n[exit code {}]", status.code().unwrap_or(-1)) })
    } else {
        Err(shown)
    }
}

// --- transport -----------------------------------------------------------------------------------

/// Read one line of at most MAX_LINE bytes. `Ok(None)` at end of input; `Err(())` when the line was too long (it is skipped).
fn read_line(input: &mut impl BufRead) -> std::io::Result<Option<Result<String, ()>>> {
    let mut buf = Vec::new();
    let n = input.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_LINE && buf.last() != Some(&b'\n') {
        loop {
            let mut skip = Vec::new();
            let m = input.by_ref().take(65_536).read_until(b'\n', &mut skip)?;
            if m == 0 || skip.last() == Some(&b'\n') {
                break;
            }
        }
        return Ok(Some(Err(())));
    }
    Ok(Some(Ok(String::from_utf8_lossy(&buf).trim().to_string())))
}

/// MCP over HTTP, for a client that cannot start a process: one JSON-RPC message per `POST /mcp`.
/// The caller binds a loopback address and passes a fresh key.
pub fn http_handler(ctx: Ctx, key: String) -> crate::web::Handler {
    use crate::web::{Request, Response};
    let ctx = std::sync::Mutex::new(ctx);
    let local = |v: &str| {
        let host = v.strip_prefix("http://").unwrap_or(v);
        let name = host.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map_or(host, |(name, _)| name);
        ["127.0.0.1", "localhost", "[::1]"].contains(&name)
    };
    std::sync::Arc::new(move |req: &Request| {
        let plain = |status: u16, text: &str| Response::new(status, "text/plain; charset=utf-8", text);
        // A web page in the user's browser can reach a loopback port: foreign Host and Origin are refused first.
        if !req.header("host").is_some_and(local) || req.header("origin").is_some_and(|o| !local(o)) {
            return plain(403, "forbidden");
        }
        if !req.header("authorization").and_then(|a| a.strip_prefix("Bearer ")).is_some_and(|t| crate::util::ct_eq(t.as_bytes(), key.as_bytes())) {
            return plain(401, "missing or wrong key");
        }
        match (req.path.as_str(), req.method.as_str()) {
            ("/mcp", "POST") => {}
            ("/mcp", _) => return plain(405, "POST one JSON-RPC message"),
            _ => return plain(404, "not found"),
        }
        let Ok(text) = std::str::from_utf8(&req.body) else { return plain(400, "not UTF-8") };
        let Ok(mut ctx) = ctx.lock() else { return plain(500, "server error") };
        match handle(&mut ctx, text) {
            Some(answer) => Response::new(200, "application/json", answer),
            None => plain(202, ""),
        }
    })
}

/// The hub for workers in containers: one JSON-RPC message per `POST /mcp`, each with the worker's own token.
/// The transport has already checked the client certificate (mutual TLS).
#[cfg(feature = "tls")]
pub fn worker_handler(root: PathBuf, home: PathBuf) -> crate::web::Handler {
    use crate::web::{Request, Response};
    std::sync::Arc::new(move |req: &Request| {
        let plain = |status: u16, text: &str| Response::new(status, "text/plain; charset=utf-8", text);
        let Some(token) = req.header("authorization").and_then(|a| a.strip_prefix("Bearer ")) else { return plain(401, "no token") };
        // the key of this moment: `aisdlc hub stop` voids every token at once
        let Ok(key) = crate::cmd::hub_key(&home) else { return plain(500, "server error") };
        let Ok(claims) = crate::engine::verify(&key, token, crate::util::now_secs()) else { return plain(401, "the token is not valid") };
        if req.method == "POST" && req.path.starts_with("/runner/") {
            return crate::agents::runner::handle(&root, &key, token, &claims, req);
        }
        if req.path != "/mcp" || req.method != "POST" {
            return plain(404, "not found");
        }
        let Ok(text) = std::str::from_utf8(&req.body) else { return plain(400, "not UTF-8") };
        // the tool is the one the hub registered for this agent, not what the caller says
        let tool = crate::agents::Fleet::open(&root, crate::agents::Config::load(&root).unwrap_or_default()).ok().and_then(|f| f.tool_of(&claims.sub)).unwrap_or_default();
        let session = crate::agents::tools::Session { token: token.to_string(), key, tool };
        let mut ctx = Ctx { session: Some(session), root: root.clone(), home: home.clone(), python: None, actor: format!("mcp:{}", claims.sub), remote: true };
        match handle(&mut ctx, text) {
            Some(answer) => Response::new(200, "application/json", answer),
            None => plain(202, ""),
        }
    })
}

/// `aisdlc mcp --connect`: what a tool in a container starts instead of the local server. It passes each
/// message to the hub, so the tool needs no TLS settings of its own. With `sync` (a CI job) the hub does not see
/// the worker's repository: commits are made here and handed in before a call that is about them.
pub fn bridge(url: &str, token: &str, tls: &crate::tls::Tls, sync: Option<&crate::agents::job::Sync>, input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    let base = url.trim_end_matches('/');
    if !base.starts_with("https://") {
        return Err("--connect needs an https URL".into());
    }
    let mut input = input;
    while let Some(line) = read_line(&mut input).map_err(|e| e.to_string())? {
        let answer = match line {
            Err(()) => Some(error(Json::Null, -32600, "message too large")),
            Ok(l) if l.is_empty() => None,
            Ok(l) => {
                let message = Json::parse(&l).unwrap_or(Json::Null);
                let id = message.get("id").cloned();
                if let Some(done) = sync.and_then(|s| synced(s, &message, base, token, tls)) {
                    writeln!(output, "{}", reply(id.unwrap_or(Json::Null), done)).and_then(|()| output.flush()).map_err(|e| e.to_string())?;
                    continue;
                }
                let headers = [("Authorization".to_string(), format!("Bearer {token}")), ("Content-Type".to_string(), "application/json".to_string())];
                // a test run on the hub takes minutes
                let failed = match crate::httpc::send_with(Some(tls), "POST", &format!("{base}/mcp"), &headers, l.as_bytes(), std::time::Duration::from_secs(1900)) {
                    Ok(r) if r.status == 200 => Ok(Some(String::from_utf8_lossy(&r.body).into_owned())),
                    Ok(r) if r.status == 202 => Ok(None),
                    Ok(r) => Err(format!("the hub answered {}", r.status)),
                    Err(e) => Err(e),
                };
                failed.unwrap_or_else(|e| id.map(|id| error(id, -32603, &e)))
            }
        };
        if let Some(a) = answer {
            writeln!(output, "{a}").and_then(|()| output.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// What the bridge of a CI job does itself. `Some` is the answer to the tool; `None`: pass the message on.
fn synced(sync: &crate::agents::job::Sync, message: &Json, hub: &str, token: &str, tls: &crate::tls::Tls) -> Option<Json> {
    let params = message.get("params").filter(|_| message.get("method").and_then(Json::as_str) == Some("tools/call"))?;
    let args = params.get("arguments").unwrap_or(&Json::Null);
    let answer = match params.get("name").and_then(Json::as_str)? {
        "task_commit" => sync.commit(args.get("message").and_then(Json::as_str).unwrap_or("")).and_then(|c| sync.push(hub, token, tls).map(|()| c)),
        // a worker that gives up need not have anything to hand in
        "task_report" if args.get("result").and_then(|r| r.get("status")).and_then(Json::as_str) != Some("done") => return None,
        "task_test" | "task_report" | "ask" => match sync.push(hub, token, tls) {
            Ok(()) => return None,
            Err(e) => Err(e),
        },
        _ => return None,
    };
    Some(match answer {
        Ok(text) => text_result(text, false),
        Err(why) => text_result(why, true),
    })
}

pub fn serve(ctx: &mut Ctx, mut input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    while let Some(line) = read_line(&mut input)? {
        let answer = match line {
            Err(()) => Some(error(Json::Null, -32600, "message too large")),
            Ok(l) if l.is_empty() => None,
            Ok(l) => handle(ctx, &l),
        };
        if let Some(a) = answer {
            writeln!(output, "{a}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// How many tools an MCP client is offered (without the hub tools of a worker).
pub fn tool_count() -> usize {
    TOOLS.len() + crate::toolbox::all().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(name: &str) -> Ctx {
        let base = std::env::temp_dir().join(format!("aisdlc-mcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("project");
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(root.join("scripts/sdlc.py"), "# stand-in\n").unwrap();
        fs::create_dir_all(base.join("home")).unwrap();
        Ctx { session: None, root, home: base.join("home"), python: Some("echo".into()), actor: "mcp:test".into(), remote: false }
    }

    /// Built here so no token-shaped text sits in the source.
    fn token() -> String {
        format!("ghp_{}", "a1B2".repeat(9))
    }

    fn ask(c: &mut Ctx, method: &str, params: &str) -> Json {
        let line = format!(r#"{{"jsonrpc":"2.0","id":7,"method":"{method}","params":{params}}}"#);
        Json::parse(&handle(c, &line).expect("a reply")).unwrap()
    }

    #[test]
    fn an_ai_files_and_moves_issues_but_cannot_finish_them() {
        let mut c = ctx("issues");
        let (bad, text) = call_text(&mut c, "issue_create", r#"{"title":"Retry twice","kind":"bug","priority":2}"#);
        assert!(!bad && text.contains("T-1"), "{text}");
        assert!(!call_text(&mut c, "issue_update", r#"{"key":"T-1","status":"review","assignee":"claude"}"#).0);
        assert!(call_text(&mut c, "issue_update", r#"{"key":"T-1","status":"done"}"#).0, "done is a person's decision");
        assert!(!call_text(&mut c, "issue_comment", r#"{"key":"T-1","text":"fixed"}"#).0);
        let (_, got) = call_text(&mut c, "issue_get", r#"{"key":"T-1"}"#);
        assert!(got.contains("review") && got.contains("fixed") && got.contains("mcp:test"), "{got}");
        crate::tracker::Tracker::open(&c.root).unwrap().update(1, &[("status", "done")], "ann").unwrap();
        assert!(call_text(&mut c, "issue_update", r#"{"key":"T-1","status":"doing"}"#).0, "nor reopened by an AI");
    }

    #[test]
    fn replacing_the_hub_key_voids_the_token_of_a_local_server() {
        let mut c = ctx("rotate-local");
        let key = crate::cmd::hub_key(&c.home).unwrap();
        let claims = crate::engine::Claims { sub: "l1".into(), role: "leader".into(), task: String::new(), paths: vec![], exp: crate::util::now_secs() + 60 };
        c.session = Some(crate::agents::tools::Session { token: crate::engine::issue(&key, &claims), key, tool: "claude".into() });
        assert!(!call_text(&mut c, "task_list", "{}").0);
        crate::cmd::rotate_hub_key(&c.home).unwrap();
        assert!(call_text(&mut c, "task_list", "{}").0);
    }

    #[cfg(feature = "tls")]
    #[test]
    fn replacing_the_hub_key_voids_tokens_of_a_running_server() {
        let c = ctx("rotate");
        let key = crate::cmd::hub_key(&c.home).unwrap();
        let claims = crate::engine::Claims { sub: "w1".into(), role: "implementer".into(), task: "A".into(), paths: vec![], exp: crate::util::now_secs() + 60 };
        let req = crate::web::Request { method: "POST".into(), path: "/mcp".into(), query: vec![], headers: vec![("authorization".into(), format!("Bearer {}", crate::engine::issue(&key, &claims)))], body: br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_vec() };
        let handler = worker_handler(c.root.clone(), c.home.clone());
        assert_eq!(handler(&req).status, 200);
        crate::cmd::rotate_hub_key(&c.home).unwrap();
        assert_eq!(handler(&req).status, 401);
    }

    fn call_text(c: &mut Ctx, tool: &str, args: &str) -> (bool, String) {
        let r = ask(c, "tools/call", &format!(r#"{{"name":"{tool}","arguments":{args}}}"#));
        let res = r.get("result").unwrap_or_else(|| panic!("no result: {r}"));
        let text = res.get("content").and_then(Json::as_array).and_then(|a| a[0].get("text")).and_then(Json::as_str).unwrap().to_string();
        (res.get("isError").and_then(Json::as_bool).unwrap(), text)
    }

    #[test]
    fn initialize_and_list_tools() {
        let mut c = ctx("init");
        let r = ask(&mut c, "initialize", r#"{"protocolVersion":"2025-03-26","clientInfo":{"name":"codex cli!"}}"#);
        assert_eq!(r.get("result").unwrap().get("protocolVersion").and_then(Json::as_str), Some("2025-03-26"));
        assert_eq!(c.actor, "mcp:codexcli");
        let r = ask(&mut c, "initialize", r#"{"protocolVersion":"1999-01-01"}"#);
        assert_eq!(r.get("result").unwrap().get("protocolVersion").and_then(Json::as_str), Some("2025-06-18"));
        let r = ask(&mut c, "tools/list", "{}");
        let names: Vec<String> = r.get("result").unwrap().get("tools").and_then(Json::as_array).unwrap().iter().map(|t| t.get("name").and_then(Json::as_str).unwrap().to_string()).collect();
        assert_eq!(names.len(), tool_count());
        assert_eq!(names.len() - crate::toolbox::all().count(), 20);
        for forbidden in ["approve", "unlock", "policy", "token", "vault", "reveal", "merge", "exec", "run"] {
            assert!(names.iter().all(|n| !n.contains(forbidden)), "a tool must not offer {forbidden}");
        }
        for t in r.get("result").unwrap().get("tools").and_then(Json::as_array).unwrap() {
            assert!(t.get("inputSchema").and_then(|s| s.get("type")).is_some(), "schema parses");
        }
    }

    #[test]
    fn protocol_errors() {
        let mut c = ctx("proto");
        assert!(handle(&mut c, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let r = Json::parse(&handle(&mut c, "{not json").unwrap()).unwrap();
        assert_eq!(r.get("error").unwrap().get("code").and_then(Json::as_i64), Some(-32700));
        let r = ask(&mut c, "resources/list", "{}");
        assert_eq!(r.get("error").unwrap().get("code").and_then(Json::as_i64), Some(-32601));
        let r = Json::parse(&handle(&mut c, r#"{"jsonrpc":"2.0","id":"x","foo":1}"#).unwrap()).unwrap();
        assert_eq!(r.get("error").unwrap().get("code").and_then(Json::as_i64), Some(-32600));
        assert_eq!(r.get("id").and_then(Json::as_str), Some("x"), "string ids are echoed");
        let r = ask(&mut c, "tools/call", r#"{"name":"vault_reveal","arguments":{}}"#);
        assert_eq!(r.get("error").unwrap().get("code").and_then(Json::as_i64), Some(-32602));
    }

    #[test]
    fn search_tools_read_the_project() {
        let mut c = ctx("search");
        let dir = c.root.join(".ai-sdlc/lessons");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("LES-0123456789.json"), r#"{"id":"LES-0123456789","cue":"Port refused","lesson":"Fix the port","component":"memory","status":"active"}"#).unwrap();
        let (err, text) = call_text(&mut c, "lessons_search", r#"{"query":"port"}"#);
        assert!(!err, "{text}");
        assert!(text.contains("LES-0123456789"), "{text}");
        let (err, _) = call_text(&mut c, "lessons_search", r#"{"query":"port","limit":99}"#);
        assert!(err, "limit out of range");
        let (err, _) = call_text(&mut c, "lessons_search", r#"{}"#);
        assert!(err, "missing query");
        let (_, status) = call_text(&mut c, "hub_status", "{}");
        assert!(status.contains("\"lessons_indexed\":1"), "{status}");
    }

    fn write_connections(c: &Ctx, json: &str) {
        fs::create_dir_all(c.root.join(".ai-sdlc/db")).unwrap();
        fs::write(c.root.join(".ai-sdlc/db/connections.json"), json).unwrap();
        let db = crate::sqlite::Db::open(&c.root.join("app.db")).unwrap();
        db.exec_batch("CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO users (name) VALUES ('ann'), ('bob');").unwrap();
    }

    #[test]
    fn db_query_is_read_only_and_only_on_connections_open_to_ai() {
        let mut c = ctx("dbq");
        write_connections(
            &c,
            r#"{"open":{"kind":"sqlite","path":"app.db","mcp":true,"env":"dev"},"closed":{"kind":"sqlite","path":"app.db"},"prod":{"kind":"sqlite","path":"app.db","mcp":true,"env":"prod"}}"#,
        );
        let (err, text) = call_text(&mut c, "db_query", r#"{"connection":"open","sql":"SELECT name FROM users ORDER BY id"}"#);
        assert!(!err, "{text}");
        assert!(text.contains(r#""rows":[["ann"],["bob"]]"#), "{text}");
        let (_, text) = call_text(&mut c, "db_query", r#"{"connection":"open","sql":"SELECT * FROM users","limit":1}"#);
        assert!(text.contains(r#""truncated":true"#), "{text}");
        for (conn, sql, want) in [
            ("open", "DELETE FROM users", "not a read-only"),
            ("open", "SELECT 1; DROP TABLE users", "one statement"),
            ("closed", "SELECT 1", "not open to AI"),
            ("prod", "SELECT 1", "never open to AI"),
            ("nope", "SELECT 1", "no connection"),
        ] {
            let (err, text) = call_text(&mut c, "db_query", &format!(r#"{{"connection":"{conn}","sql":"{sql}"}}"#));
            assert!(err && text.contains(want), "{conn} {sql}: {text}");
        }
        let (err, _) = call_text(&mut c, "db_query", r#"{"connection":"open","sql":"SELECT 1","limit":9999}"#);
        assert!(err);
        let (_, text) = call_text(&mut c, "db_query", r#"{"connection":"open","sql":"SELECT count(*) FROM users"}"#);
        assert!(text.contains(r#""rows":[["2"]]"#), "nothing was deleted: {text}");
    }

    #[test]
    fn code_search_reads_the_index() {
        let mut c = ctx("codes");
        let src = c.root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("Billing.java"), "class Billing {
  void chargeInvoice() {}
}
").unwrap();
        crate::code::Index::open(&c.root).unwrap().index_repo("shop", &c.root).unwrap();
        let (err, text) = call_text(&mut c, "code_search", r#"{"query":"chargeInvoice"}"#);
        assert!(!err && text.contains("Billing.java") && text.contains(r#""line":2"#), "{text}");
        let (_, text) = call_text(&mut c, "code_search", r#"{"query":"chargeInvoice","repo":"other"}"#);
        assert_eq!(text, "[]");
        assert!(call_text(&mut c, "code_search", r#"{"query":"***"}"#).0);
    }

    #[test]
    fn kb_get_stays_inside_the_kb() {
        let mut c = ctx("kbget");
        let kb = c.root.join(".ai-sdlc/kb");
        fs::create_dir_all(kb.join("_proposed")).unwrap();
        fs::write(kb.join("a.md"), "# A\nhello").unwrap();
        fs::write(kb.join("_proposed/p.md"), "draft").unwrap();
        fs::write(c.root.join("secret.md"), "outside").unwrap();
        assert_eq!(call_text(&mut c, "kb_get", r#"{"path":"a.md"}"#), (false, "# A\nhello".to_string()));
        for bad in ["../../secret.md", "/etc/passwd", "a/../../x.md", "a.txt", "", ".hidden.md", "a//b.md", "C:/x.md", "a\\\\b.md", "_proposed/p.md"] {
            let (err, text) = call_text(&mut c, "kb_get", &format!(r#"{{"path":"{bad}"}}"#));
            assert!(err, "{bad} must be refused, got {text}");
            assert!(!text.contains("outside") && !text.contains("draft"), "{bad} leaked");
        }
    }

    #[cfg(unix)]
    #[test]
    fn kb_get_names_the_commit_that_last_changed_a_tracked_page() {
        let mut c = ctx("kbcommit");
        let kb = c.root.join(".ai-sdlc/kb");
        fs::create_dir_all(&kb).unwrap();
        fs::write(kb.join("a.md"), "# A").unwrap();
        for args in [&["init", "-q"][..], &["add", "a.md"], &["-c", "user.name=t", "-c", "user.email=t@e.test", "commit", "-q", "-m", "page"]] {
            assert!(std::process::Command::new("git").args(args).current_dir(&kb).status().unwrap().success());
        }
        let (err, text) = call_text(&mut c, "kb_get", r#"{"path":"a.md"}"#);
        assert!(!err && text.starts_with("# A\n\n<!-- last changed in commit "), "{text}");
    }

    #[test]
    fn kb_get_does_not_follow_a_symlink() {
        let mut c = ctx("kblink");
        let kb = c.root.join(".ai-sdlc/kb");
        fs::create_dir_all(&kb).unwrap();
        fs::write(c.root.join("outside.md"), "outside").unwrap();
        std::os::unix::fs::symlink(c.root.join("outside.md"), kb.join("l.md")).unwrap();
        let (err, text) = call_text(&mut c, "kb_get", r#"{"path":"l.md"}"#);
        assert!(err && !text.contains("outside"));
    }

    #[test]
    fn kb_propose_goes_to_the_proposal_folder_only() {
        let mut c = ctx("kbprop");
        let (err, text) = call_text(&mut c, "kb_propose", r##"{"path":"design/outbox.md","content":"# Outbox\nWe keep events.","reason":"new page"}"##);
        assert!(!err, "{text}");
        let written = fs::read_to_string(c.root.join(".ai-sdlc/kb/_proposed/design/outbox.md")).unwrap();
        assert!(written.contains("proposed by mcp:test") && written.contains("# Outbox"));
        assert!(!c.root.join(".ai-sdlc/kb/design/outbox.md").exists());
        let (err, _) = call_text(&mut c, "kb_propose", r#"{"path":"design/outbox.md","content":"other","reason":"again"}"#);
        assert!(err, "no overwrite");
        let (err, text) = call_text(&mut c, "kb_propose", &format!(r#"{{"path":"x.md","content":"key {}","reason":"r"}}"#, token()));
        assert!(err && text.contains("secret"), "{text}");
        let (err, _) = call_text(&mut c, "kb_propose", r#"{"path":"../x.md","content":"c","reason":"r"}"#);
        assert!(err);
        let (_, listing) = call_text(&mut c, "kb_search", r#"{"query":"outbox"}"#);
        assert_eq!(listing, "[]", "a proposal is not knowledge yet");
    }

    #[test]
    fn kb_search_names_the_commit_of_a_tracked_page_and_only_that() {
        let mut c = ctx("kbsearchc");
        let kb = c.root.join(".ai-sdlc/kb");
        fs::create_dir_all(&kb).unwrap();
        fs::write(kb.join("tracked.md"), "# Tracked\nthe outbox keeps events").unwrap();
        fs::write(kb.join("loose.md"), "# Loose\nthe outbox is not in git yet").unwrap();
        for args in [&["init", "-q"][..], &["add", "tracked.md"], &["-c", "user.name=t", "-c", "user.email=t@e.test", "commit", "-q", "-m", "page"]] {
            assert!(std::process::Command::new("git").args(args).current_dir(&kb).status().unwrap().success());
        }
        let (err, text) = call_text(&mut c, "kb_search", r#"{"query":"outbox"}"#);
        assert!(!err, "{text}");
        let hits = Json::parse(&text).unwrap();
        let hits = hits.as_array().unwrap();
        assert_eq!(hits.len(), 2, "{text}");
        for h in hits {
            let id = h.get("id").and_then(Json::as_str).unwrap();
            assert_eq!(h.get("commit").is_some(), id == "tracked.md", "{id}: {text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn engine_tools_pass_an_argv_not_a_shell_line() {
        let mut c = ctx("engine");
        let (err, text) = call_text(&mut c, "lesson_propose", r#"{"cue":"when $(rm -rf /) runs","lesson":"never; echo hi","evidence_kind":"user","evidence":"he said `x`"}"#);
        assert!(!err, "{text}");
        assert!(text.contains("scripts/sdlc.py --root"), "{text}");
        assert!(text.contains("learn add --propose --cue=when $(rm -rf /) runs --lesson=never; echo hi --user=he said `x`"), "{text}");
        let (err, _) = call_text(&mut c, "lesson_propose", r#"{"cue":"c","lesson":"l","evidence_kind":"approve","evidence":"e"}"#);
        assert!(err, "only incident, user, review");
        let (err, _) = call_text(&mut c, "lesson_propose", r#"{"cue":"c","lesson":"l","evidence_kind":"user","evidence":"e","component":"../../x"}"#);
        assert!(err, "component is checked");
        let (_, text) = call_text(&mut c, "incident_record", r#"{"command":"pytest -q","error":"boom","exit_code":2,"session":"s1"}"#);
        assert!(text.contains("learn record --command=pytest -q --error=boom --exit-code=2 --session=s1"), "{text}");
        let (_, text) = call_text(&mut c, "incident_record", r#"{"command":"pytest -q","passed":true}"#);
        assert!(text.contains("learn record --command=pytest -q --passed"), "{text}");
        let (err, _) = call_text(&mut c, "incident_record", r#"{"command":"pytest","exit_code":999}"#);
        assert!(err);
        let (_, text) = call_text(&mut c, "review_plan", r#"{"base":"origin/develop","head":"HEAD"}"#);
        assert!(text.contains("review-plan --summary --base=origin/develop --head=HEAD"), "{text}");
        for bad in ["--output=x", "a b", "a;b", "$(x)", "-x"] {
            let (err, _) = call_text(&mut c, "review_plan", &format!(r#"{{"base":"{bad}"}}"#));
            assert!(err, "{bad}");
        }
        let (_, text) = call_text(&mut c, "gate_status", "{}");
        assert!(text.ends_with("gate"), "{text}");
    }

    #[test]
    fn engine_missing_is_an_error_not_a_crash() {
        let mut c = ctx("noengine");
        fs::remove_file(c.root.join("scripts/sdlc.py")).unwrap();
        let (err, text) = call_text(&mut c, "gate_status", "{}");
        assert!(err && text.contains("not installed"), "{text}");
    }

    #[test]
    fn every_call_is_audited_and_secrets_are_masked() {
        let mut c = ctx("audit");
        let _ = call_text(&mut c, "kb_get", r#"{"path":"a.md"}"#);
        let _ = call_text(&mut c, "kb_propose", &format!(r#"{{"path":"x.md","content":"{}","reason":"r"}}"#, token()));
        let _ = ask(&mut c, "tools/call", r#"{"name":"nope","arguments":{}}"#);
        let db = crate::sqlite::Db::open(&c.home.join("audit.db")).unwrap();
        let rows = db.query("SELECT actor, action, decision, detail FROM audit ORDER BY id", &[]).unwrap();
        let actions: Vec<_> = rows.iter().map(|r| (r[1].as_str().unwrap().to_string(), r[2].as_str().unwrap().to_string())).collect();
        assert_eq!(actions, [("mcp.kb_get".into(), "deny".into()), ("mcp.kb_propose".into(), "deny".into()), ("mcp.nope".into(), "deny".into())]);
        assert!(rows.iter().all(|r| r[0].as_str() == Some("mcp:test")));
        assert!(rows.iter().all(|r| !r[3].as_str().unwrap().contains(&token()[..16])), "token must be masked");
        assert_eq!(crate::audit::verify(&db).unwrap(), None);
    }

    #[test]
    fn http_needs_the_key_and_a_local_origin() {
        let handler = http_handler(ctx("http"), "k-test".into());
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let call = |method: &str, path: &str, headers: &[(&str, &str)], body: &str| {
            let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            handler(&crate::web::Request { method: method.into(), path: path.into(), headers, body: body.into(), ..Default::default() })
        };
        let good = [("host", "127.0.0.1:7777"), ("authorization", "Bearer k-test")];
        let ok = call("POST", "/mcp", &good, ping);
        assert_eq!(ok.status, 200);
        assert!(String::from_utf8_lossy(&ok.body).contains("\"id\":1"));
        assert_eq!(call("POST", "/mcp", &good, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).status, 202);
        assert_eq!(call("GET", "/mcp", &good, "").status, 405);
        assert_eq!(call("POST", "/other", &good, ping).status, 404);
        assert_eq!(call("POST", "/mcp", &good[..1], ping).status, 401);
        assert_eq!(call("POST", "/mcp", &[good[0], ("authorization", "Bearer k-tes")], ping).status, 401);
        for bad in [[("host", "evil.example"), good[1]], [("host", "localhost.evil.example:80"), good[1]]] {
            assert_eq!(call("POST", "/mcp", &bad, ping).status, 403);
        }
        assert_eq!(call("POST", "/mcp", &[good[0], good[1], ("origin", "http://evil.example")], ping).status, 403);
        assert_eq!(call("POST", "/mcp", &[good[0], good[1], ("origin", "http://localhost:3000")], ping).status, 200);
    }

    #[test]
    fn serve_reads_lines_and_survives_a_huge_one() {
        let mut c = ctx("serve");
        let mut input = String::new();
        input.push_str("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n");
        input.push_str(&"x".repeat(MAX_LINE + 10));
        input.push('\n');
        input.push_str("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
        let mut out = Vec::new();
        serve(&mut c, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<_> = String::from_utf8(out).unwrap().lines().map(str::to_string).collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].contains("\"id\":1"));
        assert!(lines[1].contains("message too large"));
        assert!(lines[2].contains("\"id\":2"));
    }

    #[test]
    fn hub_tools_exist_only_in_a_session_with_a_token() {
        let mut c = ctx("hubtools");
        let r = ask(&mut c, "tools/list", "{}");
        let names = |r: &Json| -> Vec<String> { r.get("result").unwrap().get("tools").and_then(Json::as_array).unwrap().iter().map(|t| t.get("name").and_then(Json::as_str).unwrap().to_string()).collect() };
        assert!(!names(&r).contains(&"task_assign".to_string()), "a plain session has no hub tools");
        let r = ask(&mut c, "tools/call", r#"{"name":"task_assign","arguments":{}}"#);
        assert_eq!(r.get("error").unwrap().get("code").and_then(Json::as_i64), Some(-32602), "unknown without a token");
        let key = b"0123456789abcdef0123456789abcdef";
        let claims = crate::engine::Claims { sub: "leader-1".into(), role: "leader".into(), task: "*".into(), paths: vec![], exp: crate::util::now_secs() + 900 };
        c.session = Some(crate::agents::tools::Session { token: crate::engine::issue(key, &claims), key: key.to_vec(), tool: "claude".into() });
        let all = names(&ask(&mut c, "tools/list", "{}"));
        for want in ["task_assign", "task_claim", "ask", "answer", "report_post"] {
            assert!(all.contains(&want.to_string()), "{want}");
        }
        for never in ["task_approve", "merge", "evidence_add", "unblock", "set_budget", "vault_reveal"] {
            assert!(!all.contains(&never.to_string()), "{never} must not exist");
        }
        let (err, text) = call_text(&mut c, "task_list", "{}");
        assert!(!err, "{text}");
        let (err, text) = call_text(&mut c, "task_claim", r#"{"task":"X"}"#);
        assert!(err && text.contains("never has"), "the leader cannot claim: {text}");
    }
}
