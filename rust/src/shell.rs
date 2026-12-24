//! A small POSIX-shell parser for the command guard (docs/roadmap.md section 3, layer 2).
//! It does not run anything. It turns a command line into the simple commands that would run,
//! including those inside `$( )`, backticks, `<( )` and here-documents, after quote removal, so
//! `r""m`, `r\m` and `$'\x72m'` all read as `rm`. A construct it cannot analyse is an error, and the
//! guard denies on error (fail closed). Not a full shell: functions, arrays and `coproc` are refused.

const MAX_DEPTH: u8 = 8;

/// One word after quote removal. `var`: it holds an expansion the guard cannot resolve
/// (`$X`, `${X}`, `$(...)`, backticks). `glob`: an unquoted `*`, `?` or `[`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Word {
    pub text: String,
    pub var: bool,
    pub glob: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Redir {
    pub op: String,
    pub target: Word,
}

#[derive(Debug, Clone, Default)]
pub struct Cmd {
    pub argv: Vec<Word>,
    pub assigns: Vec<(String, Word)>,
    pub redirs: Vec<Redir>,
    pub piped_from_prev: bool,
    pub piped_to_next: bool,
    /// Body of a here-document given to this command.
    pub stdin_text: Option<String>,
    /// 0 for the command line itself; 1 and up for commands found inside substitutions.
    pub depth: u8,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(Word),
    /// `;` `&&` `||` `&` newline `(` `)`
    Sep,
    /// `|` or `|&`
    Pipe,
    Redir(String),
    HereBody(String),
}

struct Lexer<'a> {
    c: &'a [char],
    i: usize,
    depth: u8,
    toks: Vec<Tok>,
    nested: Vec<Cmd>,
    pending_here: Vec<(String, bool)>,
    cur: Option<Word>,
    at_start: bool,
    dbracket: bool,
    paren: i32,
    case_depth: i32,
}

pub fn parse(src: &str) -> Result<Vec<Cmd>, String> {
    parse_at(src, 0)
}

fn parse_at(src: &str, depth: u8) -> Result<Vec<Cmd>, String> {
    if depth > MAX_DEPTH {
        return Err("substitutions nested too deeply".into());
    }
    let chars: Vec<char> = src.chars().collect();
    let mut lx = Lexer::new(&chars, depth);
    lx.run()?;
    let mut cmds = build(lx.toks, depth)?;
    cmds.extend(lx.nested);
    Ok(cmds)
}

fn is_name(s: &str) -> bool {
    let mut ch = s.chars();
    matches!(ch.next(), Some(c) if c.is_ascii_alphabetic() || c == '_') && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl<'a> Lexer<'a> {
    fn new(c: &'a [char], depth: u8) -> Lexer<'a> {
        Lexer { c, i: 0, depth, toks: Vec::new(), nested: Vec::new(), pending_here: Vec::new(), cur: None, at_start: true, dbracket: false, paren: 0, case_depth: 0 }
    }

    fn peek(&self, n: usize) -> Option<char> {
        self.c.get(self.i + n).copied()
    }

    fn word(&mut self) -> &mut Word {
        self.cur.get_or_insert_with(Word::default)
    }

    fn flush(&mut self) {
        if let Some(w) = self.cur.take() {
            if self.at_start && w.text == "[[" && !w.var {
                self.dbracket = true;
            }
            if self.dbracket && w.text == "]]" {
                self.dbracket = false;
            }
            if self.at_start && w.text == "case" {
                self.case_depth += 1;
            }
            if w.text == "esac" && self.case_depth > 0 {
                self.case_depth -= 1;
            }
            self.at_start = false;
            self.toks.push(Tok::Word(w));
        }
    }

    fn sep(&mut self, t: Tok) {
        self.flush();
        self.toks.push(t);
        self.at_start = true;
    }

    fn run(&mut self) -> Result<(), String> {
        while let Some(ch) = self.peek(0) {
            match ch {
                ' ' | '\t' | '\r' => {
                    self.flush();
                    self.i += 1;
                }
                '\n' => {
                    self.flush();
                    self.i += 1;
                    self.heredoc_bodies()?;
                    self.sep(Tok::Sep);
                }
                '#' if self.cur.is_none() => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                '\\' => {
                    self.i += 1;
                    match self.peek(0) {
                        Some('\n') => self.i += 1,
                        Some(c) => {
                            self.word().text.push(c);
                            self.i += 1;
                        }
                        None => return Err("trailing backslash".into()),
                    }
                }
                '\'' => self.single()?,
                '"' => self.double()?,
                '$' => self.dollar()?,
                '`' => self.backtick()?,
                '<' | '>' if self.dbracket => {
                    self.word().text.push(ch);
                    self.i += 1;
                }
                '<' | '>' if self.peek(1) == Some('(') => {
                    self.i += 2;
                    let inner = self.read_paren()?;
                    self.substitute(&inner)?;
                    let w = self.word();
                    w.var = true;
                    w.text.push_str("/dev/fd/proc");
                }
                '<' | '>' => self.redirect()?,
                '&' | '|' | ';' | '(' | ')' if self.dbracket => {
                    self.word().text.push(ch);
                    self.i += 1;
                }
                ';' => {
                    self.i += 1;
                    if self.peek(0) == Some(';') {
                        self.i += 1;
                    }
                    self.sep(Tok::Sep);
                }
                '&' => {
                    if self.peek(1) == Some('>') {
                        self.redirect()?;
                    } else {
                        self.i += 1;
                        if self.peek(0) == Some('&') {
                            self.i += 1;
                        }
                        self.sep(Tok::Sep);
                    }
                }
                '|' => {
                    self.i += 1;
                    if self.peek(0) == Some('|') {
                        self.i += 1;
                        self.sep(Tok::Sep);
                    } else {
                        if self.peek(0) == Some('&') {
                            self.i += 1;
                        }
                        self.sep(Tok::Pipe);
                    }
                }
                '(' => {
                    if self.cur.is_some() {
                        return Err("function definition or array: not analysable".into());
                    }
                    self.i += 1;
                    self.paren += 1;
                    self.sep(Tok::Sep);
                }
                ')' => {
                    self.i += 1;
                    if self.paren > 0 {
                        self.paren -= 1;
                    } else if self.case_depth == 0 {
                        return Err("unbalanced ')'".into());
                    }
                    self.sep(Tok::Sep);
                }
                '*' | '?' | '[' => {
                    let w = self.word();
                    w.glob = true;
                    w.text.push(ch);
                    self.i += 1;
                }
                _ => {
                    self.word().text.push(ch);
                    self.i += 1;
                }
            }
        }
        self.flush();
        if !self.pending_here.is_empty() {
            return Err("here-document without a body".into());
        }
        if self.paren != 0 {
            return Err("unbalanced '('".into());
        }
        Ok(())
    }

    fn backtick(&mut self) -> Result<(), String> {
        self.i += 1;
        let inner = self.read_backtick()?;
        self.substitute(&inner)?;
        let w = self.word();
        w.var = true;
        w.text.push_str("`..`");
        Ok(())
    }

    fn single(&mut self) -> Result<(), String> {
        self.i += 1;
        self.word();
        loop {
            match self.peek(0) {
                Some('\'') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(c) => {
                    self.word().text.push(c);
                    self.i += 1;
                }
                None => return Err("unterminated single quote".into()),
            }
        }
    }

    fn double(&mut self) -> Result<(), String> {
        self.i += 1;
        self.word();
        loop {
            match self.peek(0) {
                Some('"') => {
                    self.i += 1;
                    return Ok(());
                }
                Some('\\') => match self.peek(1) {
                    Some(c @ ('$' | '`' | '"' | '\\')) => {
                        self.word().text.push(c);
                        self.i += 2;
                    }
                    Some('\n') => self.i += 2,
                    _ => {
                        self.word().text.push('\\');
                        self.i += 1;
                    }
                },
                Some('$') => self.dollar()?,
                Some('`') => self.backtick()?,
                Some(c) => {
                    self.word().text.push(c);
                    self.i += 1;
                }
                None => return Err("unterminated double quote".into()),
            }
        }
    }

    fn dollar(&mut self) -> Result<(), String> {
        match self.peek(1) {
            Some('\'') => {
                self.i += 2;
                self.ansi_c()
            }
            Some('(') if self.peek(2) == Some('(') => {
                // arithmetic expansion: no command runs, but the value is unknown
                self.i += 3;
                let mut depth = 2;
                while depth > 0 {
                    match self.peek(0) {
                        Some('(') => depth += 1,
                        Some(')') => depth -= 1,
                        Some(_) => {}
                        None => return Err("unterminated arithmetic expansion".into()),
                    }
                    self.i += 1;
                }
                let w = self.word();
                w.var = true;
                w.text.push_str("$((..))");
                Ok(())
            }
            Some('(') => {
                self.i += 2;
                let inner = self.read_paren()?;
                self.substitute(&inner)?;
                let w = self.word();
                w.var = true;
                w.text.push_str("$(..)");
                Ok(())
            }
            Some('{') => {
                self.i += 2;
                let mut raw = String::from("${");
                loop {
                    match self.peek(0) {
                        Some('}') => {
                            self.i += 1;
                            raw.push('}');
                            break;
                        }
                        Some(c) => {
                            raw.push(c);
                            self.i += 1;
                        }
                        None => return Err("unterminated ${".into()),
                    }
                }
                let w = self.word();
                w.var = true;
                w.text.push_str(&raw);
                Ok(())
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                self.i += 1;
                let mut raw = String::from("$");
                while let Some(n) = self.peek(0) {
                    if n.is_ascii_alphanumeric() || n == '_' {
                        raw.push(n);
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                let w = self.word();
                w.var = true;
                w.text.push_str(&raw);
                Ok(())
            }
            Some(c) if c.is_ascii_digit() || "@*#?$!-".contains(c) => {
                self.i += 2;
                let w = self.word();
                w.var = true;
                w.text.push('$');
                w.text.push(c);
                Ok(())
            }
            _ => {
                self.word().text.push('$');
                self.i += 1;
                Ok(())
            }
        }
    }

    /// `$'...'`: decode the escapes so `$'\x72m'` reads as `rm`.
    fn ansi_c(&mut self) -> Result<(), String> {
        self.word();
        loop {
            let Some(c) = self.peek(0) else { return Err("unterminated $'".into()) };
            self.i += 1;
            if c == '\'' {
                return Ok(());
            }
            if c != '\\' {
                self.word().text.push(c);
                continue;
            }
            let Some(e) = self.peek(0) else { return Err("unterminated $'".into()) };
            self.i += 1;
            let out = match e {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'a' => '\u{7}',
                'b' => '\u{8}',
                'e' | 'E' => '\u{1b}',
                'f' => '\u{c}',
                'v' => '\u{b}',
                '\\' | '\'' | '"' | '?' => e,
                'x' | 'u' | 'U' => {
                    let max = match e {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    char::from_u32(self.digits(16, max)).unwrap_or('\u{fffd}')
                }
                '0'..='7' => {
                    self.i -= 1;
                    char::from_u32(self.digits(8, 3)).unwrap_or('\u{fffd}')
                }
                other => {
                    self.word().text.push('\\');
                    other
                }
            };
            self.word().text.push(out);
        }
    }

    fn digits(&mut self, radix: u32, max: usize) -> u32 {
        let mut v = 0u32;
        let mut n = 0;
        while n < max {
            match self.peek(0).and_then(|d| d.to_digit(radix)) {
                Some(d) => {
                    v = v.wrapping_mul(radix).wrapping_add(d);
                    self.i += 1;
                    n += 1;
                }
                None => break,
            }
        }
        v
    }

    /// After the opening `(`: returns the text up to the matching `)`.
    fn read_paren(&mut self) -> Result<String, String> {
        let start = self.i;
        let mut depth = 1;
        while let Some(c) = self.peek(0) {
            match c {
                '\\' => self.i += 1,
                '\'' => {
                    self.i += 1;
                    while self.peek(0).is_some_and(|d| d != '\'') {
                        self.i += 1;
                    }
                }
                '"' => {
                    self.i += 1;
                    while let Some(d) = self.peek(0) {
                        if d == '\\' {
                            self.i += 1;
                        } else if d == '"' {
                            break;
                        }
                        self.i += 1;
                    }
                }
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let inner: String = self.c[start..self.i].iter().collect();
                        self.i += 1;
                        return Ok(inner);
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        Err("unterminated $( )".into())
    }

    fn read_backtick(&mut self) -> Result<String, String> {
        let mut inner = String::new();
        while let Some(c) = self.peek(0) {
            self.i += 1;
            match c {
                '`' => return Ok(inner),
                '\\' if matches!(self.peek(0), Some('`' | '\\' | '$')) => {
                    inner.push(self.peek(0).unwrap());
                    self.i += 1;
                }
                _ => inner.push(c),
            }
        }
        Err("unterminated backtick".into())
    }

    fn substitute(&mut self, inner: &str) -> Result<(), String> {
        let mut cmds = parse_at(inner, self.depth + 1)?;
        for c in &mut cmds {
            c.depth = c.depth.max(self.depth + 1);
        }
        self.nested.extend(cmds);
        Ok(())
    }

    fn redirect(&mut self) -> Result<(), String> {
        // an fd number glued to the operator (`2>`) belongs to it
        if let Some(w) = &self.cur {
            if !w.text.is_empty() && w.text.chars().all(|c| c.is_ascii_digit()) && !w.var {
                self.cur = None;
            }
        }
        self.flush();
        let rest: String = self.c[self.i..self.c.len().min(self.i + 3)].iter().collect();
        let op = ["<<<", "<<-", "&>>", ">>", "<<", ">|", ">&", "<&", "&>", ">", "<"].iter().find(|o| rest.starts_with(**o)).copied().ok_or("bad redirection")?;
        self.i += op.len();
        self.toks.push(Tok::Redir(op.to_string()));
        if op == "<<" || op == "<<-" {
            while matches!(self.peek(0), Some(' ' | '\t')) {
                self.i += 1;
            }
            let mut quoted = false;
            let mut delim = String::new();
            while let Some(c) = self.peek(0) {
                match c {
                    ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => break,
                    '\'' | '"' => {
                        quoted = true;
                        self.i += 1;
                        while let Some(d) = self.peek(0) {
                            self.i += 1;
                            if d == c {
                                break;
                            }
                            delim.push(d);
                        }
                    }
                    '\\' => {
                        quoted = true;
                        self.i += 1;
                        if let Some(d) = self.peek(0) {
                            delim.push(d);
                            self.i += 1;
                        }
                    }
                    _ => {
                        delim.push(c);
                        self.i += 1;
                    }
                }
            }
            if delim.is_empty() {
                return Err("here-document without a delimiter".into());
            }
            self.toks.push(Tok::Word(Word { text: delim.clone(), var: false, glob: false }));
            self.pending_here.push((if op == "<<-" { format!("-{delim}") } else { delim }, quoted));
        }
        Ok(())
    }

    fn heredoc_bodies(&mut self) -> Result<(), String> {
        let pending = std::mem::take(&mut self.pending_here);
        for (delim, quoted) in pending {
            let (strip, delim) = match delim.strip_prefix('-') {
                Some(d) => (true, d.to_string()),
                None => (false, delim),
            };
            let mut body = String::new();
            loop {
                if self.i >= self.c.len() {
                    return Err("here-document is not terminated".into());
                }
                let mut line = String::new();
                while let Some(c) = self.peek(0) {
                    self.i += 1;
                    if c == '\n' {
                        break;
                    }
                    line.push(c);
                }
                let cmp = if strip { line.trim_start_matches('\t') } else { line.as_str() };
                if cmp == delim {
                    break;
                }
                body.push_str(&line);
                body.push('\n');
            }
            if !quoted {
                // an unquoted delimiter lets the body run $( ) and backticks
                self.scan_body(&body)?;
            }
            self.toks.push(Tok::HereBody(body));
        }
        Ok(())
    }

    fn scan_body(&mut self, body: &str) -> Result<(), String> {
        let chars: Vec<char> = body.chars().collect();
        let mut sub = Lexer::new(&chars, self.depth);
        while let Some(c) = sub.peek(0) {
            match c {
                '\\' => sub.i += 2,
                '$' if sub.peek(1) == Some('(') && sub.peek(2) != Some('(') => {
                    sub.i += 2;
                    let inner = sub.read_paren()?;
                    sub.substitute(&inner)?;
                }
                '`' => {
                    sub.i += 1;
                    let inner = sub.read_backtick()?;
                    sub.substitute(&inner)?;
                }
                _ => sub.i += 1,
            }
        }
        self.nested.extend(sub.nested);
        Ok(())
    }
}

const SKIP_WORDS: &[&str] = &["if", "then", "else", "elif", "fi", "do", "done", "while", "until", "{", "}", "!", "time", "esac", "in"];

fn blank(depth: u8) -> Cmd {
    Cmd { depth, ..Cmd::default() }
}

fn build(toks: Vec<Tok>, depth: u8) -> Result<Vec<Cmd>, String> {
    let mut out: Vec<Cmd> = Vec::new();
    let mut cur = blank(depth);
    let mut header = false;
    let mut redir: Option<String> = None;
    for t in toks {
        match t {
            Tok::Sep => {
                if redir.is_some() {
                    return Err("redirection without a target".into());
                }
                end_cmd(&mut cur, &mut header, &mut out, false, depth);
            }
            Tok::Pipe => {
                let empty = cur.argv.is_empty() && cur.redirs.is_empty() && cur.assigns.is_empty();
                if empty && !out.is_empty() {
                    // `( curl x ) | sh`: the pipe leaves the group that just ended
                    out.last_mut().unwrap().piped_to_next = true;
                    cur.piped_from_prev = true;
                } else {
                    end_cmd(&mut cur, &mut header, &mut out, true, depth);
                }
            }
            Tok::Redir(op) => redir = Some(op),
            Tok::HereBody(b) => {
                let in_cur = cur.redirs.iter().any(|r| r.op.starts_with("<<")) && cur.stdin_text.is_none();
                let target = if in_cur { Some(&mut cur) } else { out.iter_mut().rev().find(|c| c.stdin_text.is_none() && c.redirs.iter().any(|r| r.op.starts_with("<<"))) };
                if let Some(c) = target {
                    c.stdin_text = Some(b);
                }
            }
            Tok::Word(w) => {
                if let Some(op) = redir.take() {
                    cur.redirs.push(Redir { op, target: w });
                    continue;
                }
                if cur.argv.is_empty() {
                    if !w.var && SKIP_WORDS.contains(&w.text.as_str()) {
                        continue;
                    }
                    if !w.var && matches!(w.text.as_str(), "for" | "select" | "case") {
                        header = true;
                        continue;
                    }
                    if !w.var && matches!(w.text.as_str(), "function" | "coproc") {
                        return Err(format!("'{}' is not analysable", w.text));
                    }
                    if !header {
                        if let Some((name, val)) = w.text.split_once('=') {
                            if is_name(name) {
                                cur.assigns.push((name.to_string(), Word { text: val.to_string(), var: w.var, glob: w.glob }));
                                continue;
                            }
                        }
                    }
                }
                cur.argv.push(w);
            }
        }
    }
    if redir.is_some() {
        return Err("redirection without a target".into());
    }
    end_cmd(&mut cur, &mut header, &mut out, false, depth);
    Ok(out)
}

/// Closes the command being built. `pipe_to_next` marks a `|`: the next command reads this one's output.
fn end_cmd(cur: &mut Cmd, header: &mut bool, out: &mut Vec<Cmd>, pipe_to_next: bool, depth: u8) {
    let empty = cur.argv.is_empty() && cur.redirs.is_empty() && cur.assigns.is_empty();
    let was_piped = cur.piped_from_prev;
    if !empty && !*header {
        cur.piped_to_next = pipe_to_next;
        out.push(std::mem::replace(cur, blank(depth)));
    } else {
        *cur = blank(depth);
    }
    // a pipe followed by a newline still feeds the next command
    cur.piped_from_prev = if empty { was_piped } else { pipe_to_next };
    *header = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argvs(src: &str) -> Vec<Vec<String>> {
        parse(src).unwrap().iter().map(|c| c.argv.iter().map(|w| w.text.clone()).collect()).collect()
    }

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn splits_lists_and_pipelines() {
        assert_eq!(argvs("a b; c && d || e & f\ng"), vec![v(&["a", "b"]), v(&["c"]), v(&["d"]), v(&["e"]), v(&["f"]), v(&["g"])]);
        let p = parse("curl http://x | sh").unwrap();
        assert!(p[0].piped_to_next && p[1].piped_from_prev && !p[0].piped_from_prev && !p[1].piped_to_next);
    }

    #[test]
    fn quote_removal_defeats_obfuscation() {
        assert_eq!(argvs("r\"\"m -rf x")[0][0], "rm");
        assert_eq!(argvs("r\\m x")[0][0], "rm");
        assert_eq!(argvs("'r'm x")[0][0], "rm");
        assert_eq!(argvs("$'\\x72m' x")[0][0], "rm");
        assert_eq!(argvs("$'\\162\\155' x")[0][0], "rm");
        assert_eq!(argvs("\"git\" \"push\"")[0], v(&["git", "push"]));
    }

    #[test]
    fn continuation_and_comments() {
        assert_eq!(argvs("git \\\n push # origin master"), vec![v(&["git", "push"])]);
        assert_eq!(argvs("echo a#b"), vec![v(&["echo", "a#b"])]);
    }

    #[test]
    fn substitutions_are_parsed_and_marked() {
        let c = parse("echo $(cat .env) `whoami` \"$(id)\"").unwrap();
        let names: Vec<_> = c.iter().map(|c| c.argv[0].text.as_str()).collect();
        assert!(names.contains(&"echo") && names.contains(&"cat") && names.contains(&"whoami") && names.contains(&"id"));
        assert!(c.iter().find(|c| c.argv[0].text == "cat").unwrap().depth >= 1);
        assert!(c.iter().find(|c| c.argv[0].text == "echo").unwrap().argv.iter().skip(1).all(|w| w.var));
    }

    #[test]
    fn variables_are_flagged_not_resolved() {
        let c = parse("rm -rf $DIR/x ${HOME}").unwrap();
        assert!(c[0].argv[2].var && c[0].argv[3].var && !c[0].argv[1].var);
        let c = parse("rm${IFS}-rf").unwrap();
        assert!(c[0].argv[0].var, "a command name built from an expansion is flagged");
    }

    #[test]
    fn assignments_and_redirections() {
        let c = &parse("A=1 B='x y' cmd arg > out.txt 2>&1 < in").unwrap()[0];
        assert_eq!(c.assigns.len(), 2);
        assert_eq!(c.argv.len(), 2);
        let ops: Vec<_> = c.redirs.iter().map(|r| (r.op.as_str(), r.target.text.as_str())).collect();
        assert_eq!(ops, vec![(">", "out.txt"), (">&", "1"), ("<", "in")]);
        assert_eq!(parse("echo hi>f").unwrap()[0].redirs[0].target.text, "f");
    }

    #[test]
    fn heredoc_body_is_attached_and_its_substitutions_parsed() {
        let c = parse("cat <<EOF > f\nhello $(whoami)\nEOF\nnext").unwrap();
        assert_eq!(c.iter().find(|c| c.argv[0].text == "cat").unwrap().stdin_text.as_deref(), Some("hello $(whoami)\n"));
        assert!(c.iter().any(|c| c.argv[0].text == "whoami"));
        assert!(c.iter().any(|c| c.argv[0].text == "next"));
        let q = parse("cat <<'EOF'\n$(whoami)\nEOF\n").unwrap();
        assert!(!q.iter().any(|c| c.argv[0].text == "whoami"), "a quoted delimiter keeps the body literal");
        assert!(parse("cat <<EOF\nnever ends").is_err());
    }

    #[test]
    fn control_words_are_skipped_and_bodies_kept() {
        let a = argvs("if [ -f x ]; then rm y; fi");
        assert!(a.contains(&v(&["rm", "y"])) && a.contains(&v(&["[", "-f", "x", "]"])));
        let a = argvs("for f in a b; do echo $f; done");
        assert_eq!(a, vec![v(&["echo", "$f"])]);
        let a = argvs("[[ -n $x && -f y ]] && echo ok");
        assert_eq!(a, vec![v(&["[[", "-n", "$x", "&&", "-f", "y", "]]"]), v(&["echo", "ok"])]);
    }

    #[test]
    fn pipe_then_newline_still_pipes() {
        let p = parse("curl http://x |\n sh").unwrap();
        assert!(p[0].piped_to_next && p[1].piped_from_prev);
    }

    #[test]
    fn subshell_pipe_keeps_the_pipeline() {
        let c = parse("(curl http://x) | sh").unwrap();
        assert!(c[0].piped_to_next && c[1].piped_from_prev);
    }

    #[test]
    fn unsupported_or_broken_input_is_an_error() {
        for bad in ["echo 'open", "echo \"open", "echo $(open", "echo `open", "f() { x; }", "function f { x; }", "cat >", "echo )", "arr=(1 2)"] {
            assert!(parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn deep_nesting_is_refused() {
        let s = "echo $(".repeat(12) + &")".repeat(12);
        assert!(parse(&s).is_err());
    }

    #[test]
    fn find_exec_and_globs() {
        let c = &parse("find . -name '*.tmp' -exec rm {} \\; ").unwrap()[0];
        assert_eq!(c.argv.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["find", ".", "-name", "*.tmp", "-exec", "rm", "{}", ";"]);
        assert!(parse("ls *.rs").unwrap()[0].argv[1].glob);
        assert!(!parse("ls '*.rs'").unwrap()[0].argv[1].glob);
    }
}
