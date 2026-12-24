//! Markdown to HTML for the knowledge base pages: headings, paragraphs, lists, fenced code, `code`,
//! **bold** and links. Every piece of text is escaped first, so a page cannot inject markup or script;
//! raw HTML in a page is shown as text. Links are kept only for http(s), mailto, and relative paths.

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn safe_link(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    if u.is_empty() || u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    match u.split_once(':') {
        Some((scheme, _)) if !scheme.contains('/') => ["http", "https", "mailto"].contains(&scheme),
        _ => !u.starts_with("//"), // relative, never protocol-relative
    }
}

fn inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // copied only where it can start something, and never the whole of a very long line
        let rest: String = if matches!(chars[i], '*' | '[') { chars[i..].iter().take(4000).collect() } else { String::new() };
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                out.push_str(&format!("<code>{}</code>", escape(&code)));
                i += end + 2;
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                out.push_str(&format!("<strong>{}</strong>", escape(&after[..end])));
                i += rest[..2 + end + 2].chars().count();
                continue;
            }
        }
        if chars[i] == '[' {
            if let Some(mid) = rest.find("](") {
                if let Some(close) = rest[mid + 2..].find(')') {
                    let (label, url) = (&rest[1..mid], &rest[mid + 2..mid + 2 + close]);
                    if !label.contains('[') && safe_link(url) {
                        out.push_str(&format!("<a href=\"{}\" rel=\"noopener noreferrer\">{}</a>", escape(url.trim()), escape(label)));
                        i += rest[..mid + 2 + close + 1].chars().count();
                        continue;
                    }
                }
            }
        }
        out.push_str(&escape(&chars[i].to_string()));
        i += 1;
    }
    out
}

pub fn render(src: &str) -> String {
    let mut out = String::new();
    let mut para: Vec<&str> = Vec::new();
    let mut list = false;
    let mut code = false;
    let flush = |out: &mut String, para: &mut Vec<&str>| {
        if !para.is_empty() {
            out.push_str(&format!("<p>{}</p>\n", inline(&para.join(" "))));
            para.clear();
        }
    };
    let close_list = |out: &mut String, list: &mut bool| {
        if *list {
            out.push_str("</ul>\n");
            *list = false;
        }
    };
    for line in src.lines() {
        if line.trim_start().starts_with("```") {
            flush(&mut out, &mut para);
            close_list(&mut out, &mut list);
            out.push_str(if code { "</pre>\n" } else { "<pre>" });
            code = !code;
            continue;
        }
        if code {
            out.push_str(&escape(line));
            out.push('\n');
            continue;
        }
        let t = line.trim();
        if t.is_empty() {
            flush(&mut out, &mut para);
            close_list(&mut out, &mut list);
        } else if let Some((level, text)) = heading(t) {
            flush(&mut out, &mut para);
            close_list(&mut out, &mut list);
            out.push_str(&format!("<h{level}>{}</h{level}>\n", inline(text)));
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut out, &mut para);
            if !list {
                out.push_str("<ul>\n");
                list = true;
            }
            out.push_str(&format!("<li>{}</li>\n", inline(item)));
        } else if t.starts_with("<!--") && t.ends_with("-->") {
            continue; // the header comment of a proposal
        } else {
            close_list(&mut out, &mut list);
            para.push(t);
        }
    }
    flush(&mut out, &mut para);
    close_list(&mut out, &mut list);
    if code {
        out.push_str("</pre>\n");
    }
    out
}

fn heading(t: &str) -> Option<(usize, &str)> {
    let level = t.chars().take_while(|&c| c == '#').count();
    (1..=4).contains(&level).then(|| t[level..].strip_prefix(' ').map(|x| (level + 1, x.trim()))).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_markup() {
        let html = render("# Title\n\nSome **bold** and `a<b` text with [a link](https://x.test/a?b=1&c=2).\n\n- one\n- two\n\n```\nx < y\n```\n");
        assert!(html.contains("<h2>Title</h2>"), "{html}");
        assert!(html.contains("<strong>bold</strong>") && html.contains("<code>a&lt;b</code>"), "{html}");
        assert!(html.contains("<a href=\"https://x.test/a?b=1&amp;c=2\" rel=\"noopener noreferrer\">a link</a>"), "{html}");
        assert!(html.contains("<ul>\n<li>one</li>\n<li>two</li>\n</ul>"), "{html}");
        assert!(html.contains("<pre>x &lt; y\n</pre>"), "{html}");
    }

    #[test]
    fn nothing_from_a_page_can_run() {
        let html = render("<script>alert(1)</script>\n\n[x](javascript:alert(1)) [y](JaVaScRiPt:alert(1)) [z](data:text/html,x) [w](//evil.test) [v](java\tscript:x)\n\n<img src=x onerror=alert(1)>\n\n**<b>x</b>**\n\n# <i>h</i>\n");
        assert!(!html.contains("<script") && !html.contains("<img") && !html.contains("<i>") && !html.contains("<b>"), "{html}");
        for bad in ["href=\"javascript", "href=\"JaVa", "href=\"data:", "href=\"//evil"] {
            assert!(!html.contains(bad), "{bad} in {html}");
        }
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn relative_and_mail_links_are_kept() {
        let html = render("[a](design/a.md) [m](mailto:x@y.test)");
        assert!(html.contains("href=\"design/a.md\"") && html.contains("href=\"mailto:x@y.test\""), "{html}");
    }

    #[test]
    fn unterminated_constructs_do_not_loop_or_panic() {
        for s in ["**bold", "`code", "[a](b", "[a](", "```\nopen", "- ", "# ", "####### x", "[[a]](b)", "é**é"] {
            let _ = render(s);
        }
    }

    #[test]
    fn proposal_header_comment_is_hidden() {
        assert!(!render("<!-- proposed by x -->\n# T").contains("proposed"));
    }
}
