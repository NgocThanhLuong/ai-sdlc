//! The frame of every page: side navigation, title bar, and the "what is this page" panel. No script and no
//! inline style (the Content-Security-Policy refuses both); icons are inline SVG.
use super::*;

pub(super) fn icon(name: &str) -> String {
    let d = match name {
        "home" => "M3 11l9-8 9 8M5 10v10h5v-6h4v6h5V10",
        "board" => "M4 4h4v16H4zM10 4h4v10h-4zM16 4h4v13h-4z",
        "task" => "M9 6h11M9 12h11M9 18h11M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2",
        "question" => "M12 21a9 9 0 100-18 9 9 0 000 18zM9.5 9.5a2.5 2.5 0 114 2c-.9.6-1.5 1-1.5 2M12 17h.01",
        "report" => "M7 3h7l5 5v13H7zM14 3v5h5M10 13h6M10 17h6",
        "worker" => "M8 8h8v8H8zM4 10h4M4 14h4M16 10h4M16 14h4M10 4v4M14 4v4M10 16v4M14 16v4",
        "budget" => "M12 21a9 9 0 100-18 9 9 0 000 18zM12 7v5l3 2",
        "tools" => "M14 6a4 4 0 005 5l-8 8a2.8 2.8 0 01-4-4l8-8zM14 6l3-3 4 4-2 4",
        "service" => "M4 5h16v6H4zM4 13h16v6H4zM8 8h.01M8 16h.01",
        "config" => "M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4",
        "book" => "M5 4h13v16H7a2 2 0 01-2-2zM5 17a2 2 0 012-2h11",
        "lesson" => "M9 18h6M10 21h4M12 3a6 6 0 00-3.5 11c.6.5 1 1.2 1 2h5c0-.8.4-1.5 1-2A6 6 0 0012 3z",
        "log" => "M4 6h16M4 10h10M4 14h16M4 18h8",
        "audit" => "M12 3l8 3v6c0 5-3.5 8-8 9-4.500-1-8-4-8-9V6zM9 12l2 2 4-4",
        "info" => "M12 21a9 9 0 100-18 9 9 0 000 18zM12 11v6M12 7h.01",
        "warning" => "M12 4l9 16H3zM12 10v4M12 17h.01",
        "plus" => "M12 5v14M5 12h14",
        "shield" => "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
        "bolt" => "M13 3L5 14h6l-1 7 8-11h-6z",
        "git" => "M7 6a2 2 0 100-4 2 2 0 000 4zM7 22a2 2 0 100-4 2 2 0 000 4zM17 10a2 2 0 100-4 2 2 0 000 4zM7 6v12M17 10c0 4-4 5-10 6",
        "files" => "M3 6h6l2 2h10v11H3z",
        "quality" => "M12 3l2.6 5.6 6 .7-4.5 4.1 1.2 6-5.3-3-5.3 3 1.2-6L3.400 9.3l6-.7z",
        "api" => "M8 5l-6 7 6 7M16 5l6 7-6 7M14 4l-4 16",
        "database" => "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
        "infra" => "M12 3l8 4.500v9L12 21l-8-4.500v-9zM4 7.500l8 4.500 8-4.500M12 12v9",
        "security" => "M6 11h12v10H6zM8 11V8a4 4 0 018 0v3M12 15v3",
        "data" => "M9 4c-3 0-2 4-2 6s-3 2-3 2 3 0 3 2-1 6 2 6M15 4c3 0 2 4 2 6s3 2 3 2-3 0-3 2 1 6-2 6",
        "text" => "M4 6V4h16v2M12 4v16M9 20h6",
        "calc" => "M12 21a9 9 0 100-18 9 9 0 000 18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18",
        "observe" => "M3 12h4l3-8 4 16 3-8h4",
        "measure" => "M4 18a8 8 0 1116 0M12 18l4-6M4 18h16",
        "knowledge" => "M5 4h13v16H7a2 2 0 01-2-2zM5 17a2 2 0 012-2h11M9 8h5",
        _ => "M12 12h.01",
    };
    format!("<svg class=\"ico\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"{d}\"/></svg>")
}

type Link = (&'static str, &'static str, &'static str);

const NAV: &[(&str, &[Link])] = &[
    ("", &[("/", "Tổng quan", "home")]),
    ("Công việc", &[("/board", "Bảng việc", "board"), ("/tasks", "Task AI", "task"), ("/questions", "Câu hỏi", "question"), ("/reports", "Báo cáo", "report"), ("/workers", "Worker", "worker"), ("/budget", "Ngân sách", "budget")]),
    ("Công cụ", &[("/tools", "Công cụ", "tools"), ("/services", "Dịch vụ", "service"), ("/files", "Cấu hình", "config")]),
    ("Tri thức", &[("/kb", "Kho tri thức", "book"), ("/lessons", "Bài học", "lesson")]),
    ("Theo dõi", &[("/logs", "Log", "log"), ("/audit", "Audit", "audit")]),
];

const KB_NAV: &[(&str, &[Link])] = &[("Tri thức", &[("/kb", "Kho tri thức", "book")])];

/// Where the help panel and the name of the project go: filled in after the page is built, the help before the
/// body, so nothing a project wrote can take its place.
const HELP: &str = "<!--help-->";
const PROJECT: &str = "<!--project-->";
/// A page that opens with a banner ends it with this, and the help goes below the banner.
pub(super) const BANNER_END: &str = "<!--banner-->";

const LOGO: &str = "<span class=\"mark\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M12 3l9 5-9 5-9-5zM3 13l9 5 9-5\"/></svg></span>";

/// An icon on a tinted square; `tint` picks one of the eight colors of the style sheet.
pub(super) fn tile(name: &str, tint: usize) -> String {
    format!("<span class=\"tile t{tint}\">{}</span>", icon(name))
}

/// The page shown to somebody who is not signed in.
fn welcome(head: &str, title: &str, body: &str) -> String {
    let points: String = [("board", "Bảng việc và AI worker: người duyệt, AI làm."), ("tools", "Hơn trăm công cụ chạy ngay trên máy bạn."), ("shield", "Không gửi dữ liệu ra ngoài, mọi thao tác đều ghi audit.")]
        .iter()
        .map(|(name, text)| format!("<li>{}<span>{text}</span></li>", icon(name)))
        .collect();
    format!("{head}<body class=\"plain\"><main class=\"login\"><section class=\"pitch\"><div class=\"brand\">{LOGO}<span>ai-sdlc</span></div><h2>Quy trình phát triển phần mềm có AI, trong tầm kiểm soát.</h2><ul>{points}</ul></section><section class=\"center\"><h1>{}</h1>{body}</section></main></body></html>", escape(title))
}

pub(super) fn page(status: u16, title: &str, session: Option<&Session>, active: &str, body: &str) -> Response {
    let head = format!(
        "<!doctype html><html lang=\"vi\"><head><meta charset=\"utf-8\"><title>{} · ai-sdlc</title><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"stylesheet\" href=\"/app.css\"></head>",
        escape(title)
    );
    let (banner, body) = body.split_once(BANNER_END).unwrap_or(("", body));
    let html = match session {
        None => welcome(&head, title, body),
        Some(s) => {
            let links: String = if active == "kb" { KB_NAV } else { NAV }
                .iter()
                .map(|(group, items)| {
                    let label = if group.is_empty() { String::new() } else { format!("<p class=\"nav-group\">{group}</p>") };
                    let items: String = items.iter().map(|(href, text, name)| format!("<a href=\"{href}\">{}<span>{text}</span></a>", icon(name))).collect();
                    label + &items
                })
                .collect();
            let initial = s.user.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            format!(
                "{head}<body><div class=\"shell\"><aside class=\"side\"><div class=\"brand\">{LOGO}<span>ai-sdlc<small>{PROJECT}</small></span></div><nav>{links}</nav><p class=\"side-foot\">{}<span>Chỉ chạy trên máy này</span></p></aside><div class=\"content\"><header class=\"top\"><h1>{}</h1><div class=\"user\"><span class=\"avatar\">{}</span><span class=\"who\">{}</span><form method=\"post\" action=\"/logout\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><button class=\"ghost\">Thoát</button></form></div></header><main>{banner}{HELP}{body}</main></div></div></body></html>",
                icon("shield"),
                escape(title),
                escape(&initial),
                escape(&s.user),
                escape(&s.csrf)
            )
        }
    };
    Response::html(status, html)
}

/// The route whose menu entry and help a path belongs to.
fn section(path: &str) -> &str {
    match path {
        "/issue" | "/issue/new" | "/issue/save" | "/issue/comment" | "/issue/move" | "/issue/agent" => "/board",
        "/tools/run" => "/tools",
        "/files/edit" | "/files/save" => "/files",
        p if p.starts_with("/kb/") => "/kb",
        p if p.starts_with("/services/") => "/services",
        p if p.starts_with("/lessons/") => "/lessons",
        p if p.starts_with("/tasks/") => "/tasks",
        p if p.starts_with("/agents/") => "/workers",
        p if p.starts_with("/questions/") => "/questions",
        p => p,
    }
}

fn panel(path: &str) -> String {
    let Some((_, what, steps, terms)) = help::PAGES.iter().find(|p| p.0 == path).or_else(|| help::PAGES.iter().find(|p| p.0 == section(path))) else { return String::new() };
    let steps: String = steps.iter().map(|s| format!("<li><span>{s}</span></li>")).collect();
    let terms: String = terms.iter().map(|(word, meaning)| format!("<div><dt>{word}</dt><dd>{meaning}</dd></div>")).collect();
    let terms = if terms.is_empty() { terms } else { format!("<dl>{terms}</dl>") };
    format!("<section class=\"help\"><p class=\"lead\">{what}</p><details open><summary>{}Cách dùng trang này</summary><ol>{steps}</ol>{terms}</details></section>", icon("info"))
}

/// Marks the menu entry of the current page, names the project and puts the help above the content.
pub(super) fn decorate(response: &mut Response, path: &str, root: &Path) {
    if !response.headers.iter().any(|(k, v)| k == "Content-Type" && v.starts_with("text/html")) {
        return;
    }
    let Ok(html) = std::str::from_utf8(&response.body) else { return };
    let here = section(path);
    let project = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let html = html.replacen(PROJECT, &escape(&project), 1).replacen(&format!("<a href=\"{here}\"><svg"), &format!("<a class=\"on\" aria-current=\"page\" href=\"{here}\"><svg"), 1).replacen(HELP, &panel(path), 1);
    response.body = html.into_bytes();
}

/// Shown where a list has nothing yet.
pub(super) fn empty(what: &str, how: &str) -> String {
    format!("<div class=\"empty\"><b>{what}</b><p>{how}</p></div>")
}
