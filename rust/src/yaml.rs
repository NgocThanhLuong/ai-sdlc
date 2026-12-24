//! A reader for the part of YAML that OpenAPI files use, written by hand (RS1: no library). It gives the same
//! `Json` the JSON reader gives. Supported: block maps and lists (a list may sit at the indent of its key),
//! plain, 'single' and "double quoted" scalars, `null`/`~`, booleans, numbers, one-line flow lists and maps,
//! block scalars (`|`, `>`, with `-` or `+`), comments, a leading `---`. Refused with a clear message: anchors
//! (`&a`), aliases (`*a`), tags (`!!str`), several documents, tabs as indent, and a `key: value` that spans lines.
use crate::json::Json;

type Res<T> = Result<T, String>;

struct Line {
    indent: usize,
    text: String,
    /// the line as written, with its indent, for block scalars
    raw: String,
    no: usize,
}

const MAX_DEPTH: usize = 100;

pub fn parse(src: &str) -> Res<Json> {
    let mut lines: Vec<Line> = Vec::new();
    let mut seen_doc = false;
    for (i, raw) in src.trim_start_matches('\u{feff}').lines().enumerate() {
        let no = i + 1;
        if raw.trim_end() == "---" || raw.starts_with("--- ") {
            if seen_doc || lines.iter().any(|l| !l.text.is_empty()) {
                return Err(format!("line {no}: several YAML documents in one file are not supported"));
            }
            seen_doc = true;
            continue;
        }
        if raw.trim_end() == "..." {
            continue;
        }
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        if raw[indent..].starts_with('\t') {
            return Err(format!("line {no}: a tab is not allowed as indent"));
        }
        lines.push(Line { indent, text: strip_comment(raw[indent..].trim_end()), raw: raw.to_string(), no });
    }
    let mut at = 0;
    skip_blank(&lines, &mut at);
    if at >= lines.len() {
        return Ok(Json::Null);
    }
    let first = lines[at].indent;
    let v = block(&mut lines, &mut at, first, 0)?;
    skip_blank(&lines, &mut at);
    match lines.get(at) {
        None => Ok(v),
        Some(l) => Err(format!("line {}: unexpected text at this indent", l.no)),
    }
}

fn skip_blank(lines: &[Line], at: &mut usize) {
    while *at < lines.len() && lines[*at].text.is_empty() {
        *at += 1;
    }
}

/// Remove a `# comment` (a `#` at the start or after a space, outside quotes).
fn strip_comment(s: &str) -> String {
    let (mut single, mut double, mut prev) = (false, false, ' ');
    for (i, c) in s.char_indices() {
        match c {
            '\'' if !double => single = !single,
            '"' if !single && prev != '\\' => double = !double,
            '#' if !single && !double && (i == 0 || prev == ' ') => return s[..i].trim_end().to_string(),
            _ => {}
        }
        prev = c;
    }
    s.to_string()
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn block(lines: &mut Vec<Line>, at: &mut usize, indent: usize, depth: usize) -> Res<Json> {
    if depth > MAX_DEPTH {
        return Err("the document is nested too deep".into());
    }
    skip_blank(lines, at);
    let Some(l) = lines.get(*at) else { return Ok(Json::Null) };
    if is_item(&l.text) {
        sequence(lines, at, indent, depth)
    } else if split_key(&l.text).is_some() {
        mapping(lines, at, indent, depth)
    } else {
        let (text, no) = (l.text.clone(), l.no);
        *at += 1;
        scalar_or_flow(&text, no)
    }
}

fn sequence(lines: &mut Vec<Line>, at: &mut usize, indent: usize, depth: usize) -> Res<Json> {
    let mut items = Vec::new();
    loop {
        skip_blank(lines, at);
        let Some(l) = lines.get(*at) else { break };
        if l.indent != indent || !is_item(&l.text) {
            if l.indent > indent {
                return Err(format!("line {}: wrong indent", l.no));
            }
            break;
        }
        let rest = l.text[1..].trim_start().to_string();
        let (no, offset) = (l.no, l.text.len() - rest.len());
        if rest.is_empty() {
            *at += 1;
            skip_blank(lines, at);
            match lines.get(*at) {
                Some(n) if n.indent > indent => {
                    let ni = n.indent;
                    items.push(block(lines, at, ni, depth + 1)?);
                }
                _ => items.push(Json::Null),
            }
        } else if is_item(&rest) || split_key(&rest).is_some() {
            // "- key: v" or "- - x": the rest of the line starts a nested block at its own column
            lines[*at] = Line { indent: indent + offset, text: rest, raw: String::new(), no };
            items.push(block(lines, at, indent + offset, depth + 1)?);
        } else {
            *at += 1;
            items.push(scalar_or_flow(&rest, no)?);
        }
    }
    Ok(Json::Arr(items))
}

fn mapping(lines: &mut Vec<Line>, at: &mut usize, indent: usize, depth: usize) -> Res<Json> {
    let mut out: Vec<(String, Json)> = Vec::new();
    loop {
        skip_blank(lines, at);
        let Some(l) = lines.get(*at) else { break };
        if l.indent != indent {
            if l.indent > indent {
                return Err(format!("line {}: wrong indent", l.no));
            }
            break;
        }
        let no = l.no;
        let Some((key, rest)) = split_key(&l.text) else { return Err(format!("line {no}: expected 'key: value'")) };
        let key = unquote_key(&key, no)?;
        if out.iter().any(|(k, _)| *k == key) {
            return Err(format!("line {no}: the key '{key}' is there twice"));
        }
        *at += 1;
        let value = if rest.is_empty() {
            skip_blank(lines, at);
            match lines.get(*at) {
                Some(n) if n.indent > indent => {
                    let ni = n.indent;
                    block(lines, at, ni, depth + 1)?
                }
                // a list may sit at the same indent as its key
                Some(n) if n.indent == indent && is_item(&n.text) => sequence(lines, at, indent, depth + 1)?,
                _ => Json::Null,
            }
        } else if rest.starts_with('|') || rest.starts_with('>') {
            block_scalar(lines, at, indent, &rest, no)?
        } else {
            scalar_or_flow(&rest, no)?
        };
        out.push((key, value));
    }
    Ok(Json::Obj(out))
}

/// `|` keeps the line breaks, `>` joins the lines with spaces; `-` removes the last break, `+` keeps all.
fn block_scalar(lines: &[Line], at: &mut usize, parent: usize, head: &str, no: usize) -> Res<Json> {
    let (fold, chomp) = (head.starts_with('>'), head[1..].trim());
    if !chomp.is_empty() && !["-", "+"].contains(&chomp) {
        return Err(format!("line {no}: '{head}' is not a block scalar header this reader knows"));
    }
    let mut body: Vec<&Line> = Vec::new();
    while let Some(l) = lines.get(*at) {
        if !l.raw.trim().is_empty() && l.indent <= parent {
            break;
        }
        body.push(l);
        *at += 1;
    }
    while body.last().is_some_and(|l| l.raw.trim().is_empty()) && chomp != "+" {
        body.pop();
    }
    let base = body.iter().filter(|l| !l.raw.trim().is_empty()).map(|l| l.indent).min().unwrap_or(0);
    let rows: Vec<String> = body.iter().map(|l| if l.raw.len() >= base { l.raw[base.min(l.raw.len())..].trim_end().to_string() } else { String::new() }).collect();
    let mut text = if fold { rows.join(" ").replace("  ", " ") } else { rows.join("\n") };
    if chomp != "-" && !rows.is_empty() {
        text.push('\n');
    }
    Ok(Json::Str(text))
}

/// `key: value` split at the first colon that ends the key (followed by a space or the end), outside quotes.
fn split_key(text: &str) -> Option<(String, String)> {
    let b = text.as_bytes();
    if matches!(b.first(), Some(b'[' | b'{')) {
        return None;
    }
    let (mut single, mut double) = (false, false);
    for (i, c) in text.char_indices() {
        match c {
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            ':' if !single && !double && (i + 1 == text.len() || b[i + 1] == b' ') => return Some((text[..i].trim().to_string(), text[i + 1..].trim().to_string())),
            _ => {}
        }
    }
    None
}

fn unquote_key(k: &str, no: usize) -> Res<String> {
    match scalar_or_flow(k, no)? {
        Json::Str(s) => Ok(s),
        Json::Num(_) | Json::Bool(_) | Json::Null => Ok(k.trim_matches(['"', '\'']).to_string()),
        _ => Err(format!("line {no}: a key must be a plain word or a quoted string")),
    }
}

fn scalar_or_flow(t: &str, no: usize) -> Res<Json> {
    let t = t.trim();
    if t.starts_with('&') || t.starts_with('*') || t.starts_with('!') {
        return Err(format!("line {no}: anchors, aliases and tags are not supported"));
    }
    if t.starts_with('[') || t.starts_with('{') {
        let chars: Vec<char> = t.chars().collect();
        let mut i = 0;
        let v = flow(&chars, &mut i, no, 0)?;
        skip_ws(&chars, &mut i);
        return if i == chars.len() { Ok(v) } else { Err(format!("line {no}: text after the end of the flow value (flow values must fit on one line)")) };
    }
    scalar(t, no)
}

fn scalar(t: &str, no: usize) -> Res<Json> {
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        return unescape(&t[1..t.len() - 1], no).map(Json::Str);
    }
    if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') {
        return Ok(Json::Str(t[1..t.len() - 1].replace("''", "'")));
    }
    if t.starts_with('"') || t.starts_with('\'') {
        return Err(format!("line {no}: a quoted text that does not end on the same line"));
    }
    Ok(match t {
        "" | "~" | "null" | "Null" | "NULL" => Json::Null,
        "true" | "True" | "TRUE" => Json::Bool(true),
        "false" | "False" | "FALSE" => Json::Bool(false),
        _ => match t.parse::<f64>() {
            Ok(n) if n.is_finite() && !t.starts_with('+') && !t.ends_with('.') && !t.contains(['n', 'N', 'i', 'I']) && !(t.len() > 1 && t.starts_with('0') && t.chars().all(|c| c.is_ascii_digit())) => Json::Num(n),
            _ => Json::Str(t.to_string()),
        },
    })
}

fn unescape(s: &str, no: usize) -> Res<String> {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some('u') => {
                let hex: String = it.by_ref().take(4).collect();
                out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).ok_or_else(|| format!("line {no}: bad \\u escape"))?);
            }
            Some(o) => return Err(format!("line {no}: the escape \\{o} is not supported")),
            None => return Err(format!("line {no}: a quoted text ends with a backslash")),
        }
    }
    Ok(out)
}

fn skip_ws(c: &[char], i: &mut usize) {
    while *i < c.len() && c[*i] == ' ' {
        *i += 1;
    }
}

fn flow(c: &[char], i: &mut usize, no: usize, depth: usize) -> Res<Json> {
    if depth > MAX_DEPTH {
        return Err(format!("line {no}: the flow value is nested too deep"));
    }
    skip_ws(c, i);
    match c.get(*i) {
        Some('[') => {
            *i += 1;
            let mut items = Vec::new();
            loop {
                skip_ws(c, i);
                match c.get(*i) {
                    Some(']') => {
                        *i += 1;
                        return Ok(Json::Arr(items));
                    }
                    Some(',') => *i += 1,
                    None => return Err(format!("line {no}: '[' is not closed on this line")),
                    _ => items.push(flow(c, i, no, depth + 1)?),
                }
            }
        }
        Some('{') => {
            *i += 1;
            let mut out: Vec<(String, Json)> = Vec::new();
            loop {
                skip_ws(c, i);
                match c.get(*i) {
                    Some('}') => {
                        *i += 1;
                        return Ok(Json::Obj(out));
                    }
                    Some(',') => *i += 1,
                    None => return Err(format!("line {no}: '{{' is not closed on this line")),
                    _ => {
                        let key = flow_word(c, i, no, &[':', ',', '}'])?;
                        skip_ws(c, i);
                        if c.get(*i) != Some(&':') {
                            return Err(format!("line {no}: expected ':' after '{key}' in a flow map"));
                        }
                        *i += 1;
                        let v = flow(c, i, no, depth + 1)?;
                        out.push((key.trim_matches(['"', '\'']).to_string(), v));
                    }
                }
            }
        }
        Some(_) => {
            let w = flow_word(c, i, no, &[',', ']', '}'])?;
            scalar(w.trim(), no)
        }
        None => Err(format!("line {no}: a value is missing")),
    }
}

/// A quoted text, or plain characters up to one of `stops`.
fn flow_word(c: &[char], i: &mut usize, no: usize, stops: &[char]) -> Res<String> {
    skip_ws(c, i);
    let start = *i;
    if let Some(q @ ('"' | '\'')) = c.get(*i).copied() {
        *i += 1;
        while *i < c.len() && !(c[*i] == q && !(q == '"' && c[*i - 1] == '\\') && !(q == '\'' && c.get(*i + 1) == Some(&'\''))) {
            if q == '\'' && c[*i] == '\'' {
                *i += 1; // the second quote of ''
            }
            *i += 1;
        }
        if *i >= c.len() {
            return Err(format!("line {no}: a quoted text is not closed"));
        }
        *i += 1;
        return Ok(c[start..*i].iter().collect());
    }
    while *i < c.len() && !stops.contains(&c[*i]) {
        *i += 1;
    }
    Ok(c[start..*i].iter().collect())
}

#[cfg(test)]
mod tests;
