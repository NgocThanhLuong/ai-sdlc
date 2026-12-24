//! `aisdlc research docs`: fetch the official documentation page of a library and keep a dated snapshot in the
//! knowledge base. The page is fetched directly (over TLS, certificate and name checked); nothing goes through
//! a third-party service. The snapshot is turned into plain Markdown, secrets in it are masked, and it says where
//! and when it was taken and that nobody has checked its claims yet. It is saved on its own branch (`kb/research-...`)
//! with one commit, like every other knowledge base change; this is a command for a person, not an MCP tool, because
//! a tool that fetches any URL for an agent is a channel for prompt injection and for sending data out.
use crate::httpc;
use crate::json::Json;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub const MAX_TEXT: usize = 400_000;

pub struct Registries {
    pub crates: String,
    pub pypi: String,
    pub npm: String,
}

impl Default for Registries {
    fn default() -> Registries {
        Registries { crates: "https://crates.io".into(), pypi: "https://pypi.org".into(), npm: "https://registry.npmjs.org".into() }
    }
}

fn get_json(tls: Option<&crate::tls::Tls>, url: &str) -> Result<Json, String> {
    let r = httpc::send_with(tls, "GET", url, &[("Accept".into(), "application/json".into())], b"", Duration::from_secs(30))?;
    if r.status != 200 {
        return Err(format!("{url} answered {}", r.status));
    }
    Json::parse(&r.text())
}

fn good_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 100 && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@/".contains(c)) && !n.contains("..")
}

/// A URL, or `crate:serde`, `py:requests`, `npm:express`: the registry names the official documentation page.
pub fn resolve(spec: &str, reg: &Registries, tls: Option<&crate::tls::Tls>) -> Result<String, String> {
    if spec.starts_with("http://") || spec.starts_with("https://") {
        return Ok(spec.to_string());
    }
    let (kind, name) = spec.split_once(':').ok_or("give a URL, or crate:NAME, py:NAME or npm:NAME")?;
    if !good_name(name) {
        return Err(format!("'{name}' is not a package name"));
    }
    let nonempty = |s: Option<&str>| s.filter(|s| s.starts_with("http")).map(str::to_string);
    match kind {
        "crate" => {
            let j = get_json(tls, &format!("{}/api/v1/crates/{name}", reg.crates.trim_end_matches('/')))?;
            let c = j.get("crate").ok_or("crates.io has no such crate")?;
            Ok(nonempty(c.get("documentation").and_then(Json::as_str)).or_else(|| nonempty(c.get("homepage").and_then(Json::as_str))).unwrap_or_else(|| format!("https://docs.rs/{name}")))
        }
        "py" => {
            let j = get_json(tls, &format!("{}/pypi/{name}/json", reg.pypi.trim_end_matches('/')))?;
            let info = j.get("info").ok_or("PyPI has no such project")?;
            let urls = info.get("project_urls");
            let doc = match urls {
                Some(Json::Obj(items)) => items.iter().find(|(k, _)| k.to_lowercase().contains("doc")).and_then(|(_, v)| v.as_str()),
                _ => None,
            };
            nonempty(doc).or_else(|| nonempty(info.get("home_page").and_then(Json::as_str))).or_else(|| nonempty(info.get("package_url").and_then(Json::as_str))).ok_or_else(|| "PyPI lists no documentation or home page for this project".into())
        }
        "npm" => {
            let j = get_json(tls, &format!("{}/{}", reg.npm.trim_end_matches('/'), name.replace('/', "%2F")))?;
            nonempty(j.get("homepage").and_then(Json::as_str)).ok_or_else(|| "npm lists no homepage for this package".into())
        }
        other => Err(format!("'{other}:' is not crate:, py: or npm:")),
    }
}

// --- HTML to Markdown ------------------------------------------------------------------------------------

fn entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match tail.find(';').filter(|j| *j <= 10) {
            Some(j) => {
                let e = &tail[1..j];
                let ch = match e {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" | "#39" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => e.strip_prefix('#').and_then(|n| if let Some(h) = n.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { n.parse().ok() }).and_then(char::from_u32),
                };
                match ch {
                    Some(c) => {
                        out.push(c);
                        rest = &tail[j + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &tail[1..];
                    }
                }
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let (quote, body) = match rest.chars().next()? {
        q @ ('"' | '\'') => (Some(q), &rest[1..]),
        _ => (None, rest),
    };
    let end = match quote {
        Some(q) => body.find(q)?,
        None => body.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(body.len()),
    };
    Some(entities(&body[..end]))
}

/// (title, Markdown) of an HTML page. Scripts, styles, navigation and forms are dropped; headings, lists,
/// code and links are kept. Links are made absolute and only http(s) and mailto links stay links.
pub fn html_to_markdown(html: &str, base: &str) -> (String, String) {
    let skip = ["script", "style", "nav", "footer", "header", "aside", "form", "svg", "noscript", "head", "template", "iframe", "button"];
    let (mut out, mut title) = (String::new(), String::new());
    let (mut i, mut skipping, mut in_pre, mut in_title, mut code_open) = (0, Vec::<String>::new(), false, false, false);
    let mut links: Vec<Option<String>> = Vec::new();
    let b = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    if let Some(a) = lower.find("<title") {
        if let Some(open) = lower[a..].find('>') {
            let from = a + open + 1;
            if let Some(len) = lower[from..].find("</title") {
                title = entities(html[from..from + len].trim()).split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
    }
    let main_start = ["<main", "<article"].iter().filter_map(|t| html.to_ascii_lowercase().find(t)).min();
    if let Some(m) = main_start {
        i = m;
    }
    while i < b.len() {
        if b[i] == b'<' {
            if html[i..].starts_with("<!--") {
                i = html[i..].find("-->").map_or(b.len(), |j| i + j + 3);
                continue;
            }
            let Some(end) = html[i..].find('>') else { break };
            let tag = &html[i + 1..i + end];
            i += end + 1;
            let closing = tag.starts_with('/');
            let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
            if name == "title" {
                in_title = false; // the title was read above
                continue;
            }
            if skip.contains(&name.as_str()) && !tag.ends_with('/') {
                if closing {
                    if let Some(p) = skipping.iter().rposition(|s| *s == name) {
                        skipping.truncate(p);
                    }
                } else {
                    skipping.push(name);
                }
                continue;
            }
            if !skipping.is_empty() {
                continue;
            }
            match (name.as_str(), closing) {
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                    let level = name[1..].parse::<usize>().unwrap_or(2);
                    out.push_str(&format!("\n\n{} ", "#".repeat(level)));
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "ul" | "ol" | "table" | "section" | "blockquote", _) => out.push_str("\n\n"),
                ("li", false) => out.push_str("\n- "),
                ("br" | "tr", _) => out.push('\n'),
                ("pre", false) => {
                    in_pre = true;
                    out.push_str("\n\n```\n");
                }
                ("pre", true) => {
                    in_pre = false;
                    out.push_str("\n```\n\n");
                }
                ("code", _) if !in_pre => {
                    code_open = !closing;
                    out.push('`');
                }
                ("a", false) => {
                    let href = attr(tag, "href").and_then(|h| httpc::resolve(base, &h).ok().or(Some(h))).filter(|h| h.starts_with("http") || h.starts_with("mailto:"));
                    out.push_str(if href.is_some() { "[" } else { "" });
                    links.push(href);
                }
                ("a", true) => {
                    if let Some(Some(h)) = links.pop() {
                        out.push_str(&format!("]({h})"));
                    }
                }
                ("td" | "th", _) => out.push_str(" | "),
                _ => {}
            }
            continue;
        }
        let next = html[i..].find('<').map_or(b.len(), |j| i + j);
        let text = entities(&html[i..next]);
        i = next;
        if !skipping.is_empty() {
            continue;
        }
        if in_title {
            title.push_str(text.trim());
        } else if in_pre {
            out.push_str(&text);
        } else {
            let squashed = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !squashed.is_empty() {
                if text.starts_with(char::is_whitespace) && !out.ends_with(['\n', ' ', '[']) && !(code_open && out.ends_with('`')) {
                    out.push(' ');
                }
                out.push_str(&squashed);
                if text.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
            }
        }
    }
    let mut md = String::new();
    let mut blank = 0;
    for line in out.lines() {
        let l = line.trim_end();
        if l.trim().is_empty() {
            blank += 1;
            if blank <= 1 && !md.is_empty() {
                md.push('\n');
            }
        } else {
            blank = 0;
            md.push_str(l.trim_start_matches(' '));
            md.push('\n');
        }
    }
    let mut md = md.trim().to_string();
    if md.len() > MAX_TEXT {
        let mut cut = MAX_TEXT;
        while !md.is_char_boundary(cut) {
            cut -= 1;
        }
        md.truncate(cut);
        md.push_str("\n\n[cut: the page is longer than 400 KB]");
    }
    (title.trim().to_string(), md)
}

#[derive(Debug)]
pub struct Snapshot {
    pub url: String,
    pub title: String,
    pub markdown: String,
}

/// Fetch a page (up to 5 redirects) and render the snapshot text.
pub fn fetch(spec: &str, reg: &Registries, tls: Option<&crate::tls::Tls>, today: &str) -> Result<Snapshot, String> {
    let start = resolve(spec, reg, tls)?;
    let (resp, url) = httpc::get_following(tls, &start, &[("Accept".into(), "text/html,text/markdown,text/plain".into())], 5, Duration::from_secs(30))?;
    if resp.status != 200 {
        return Err(format!("{url} answered {}", resp.status));
    }
    let kind = resp.header("content-type").unwrap_or("").to_ascii_lowercase();
    let raw = resp.text();
    let (title, body) = if kind.contains("html") || raw.trim_start().starts_with('<') {
        html_to_markdown(&raw, &url)
    } else if kind.is_empty() || kind.starts_with("text/") {
        (String::new(), raw.chars().take(MAX_TEXT).collect())
    } else {
        return Err(format!("{url} is {kind}, not text"));
    };
    if body.trim().len() < 40 {
        return Err(format!("{url} gave almost no text ({} characters): a page that needs JavaScript cannot be read this way", body.trim().len()));
    }
    let mut body = body;
    for f in crate::detect::scan(&body).into_iter().rev() {
        body.replace_range(f.start..f.end.min(body.len()), "***");
    }
    let sha = crate::util::hex(&Sha256::digest(resp.body.as_slice()));
    let title = if title.is_empty() { url.clone() } else { title };
    let markdown = format!("# {title}\n\n> Source: {url}\n> Fetched: {today} by `aisdlc research docs`\n> SHA-256 of the page as served: {sha}\n> Status: raw snapshot. Nobody has checked the claims below; mark what you verified before you rely on it.\n\n{body}\n");
    Ok(Snapshot { url, title, markdown })
}

/// `serde docs` -> `research/serde-docs-20261223.md`
pub fn page_name(title: &str, url: &str, today: &str) -> String {
    let source = if title.is_empty() { url } else { title };
    let slug: String = source.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect::<String>().split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    format!("research/{}-{}.md", &slug[..slug.len().min(50)], today.replace('-', ""))
}

#[cfg(test)]
mod tests;
