//! Finds credentials in text without a regex crate (RS1). Used by `guard prompt` and `guard scan`.
//! A finding covers only the secret value, so callers can store or mask exactly that span.
//! Design: docs/design/ai-sdlc-secrets.md sections 4 and 8. False positives block a prompt, so the
//! rules prefer precision: known token prefixes, private keys, passwords inside URLs, and
//! `password = <value>` assignments whose value is long enough and not a placeholder.

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
}

/// (prefix, minimum total length, kind)
const PREFIXES: &[(&str, usize, &str)] = &[
    ("glpat-", 26, "gitlab-token"),
    ("github_pat_", 40, "github-token"),
    ("ghp_", 30, "github-token"),
    ("gho_", 30, "github-token"),
    ("ghu_", 30, "github-token"),
    ("ghs_", 30, "github-token"),
    ("ghr_", 30, "github-token"),
    ("AKIA", 20, "aws-access-key"),
    ("ASIA", 20, "aws-access-key"),
    ("xoxb-", 20, "slack-token"),
    ("xoxp-", 20, "slack-token"),
    ("xoxa-", 20, "slack-token"),
    ("xoxs-", 20, "slack-token"),
    ("sk-ant-", 30, "api-key"),
    ("sk-", 32, "api-key"),
    ("AIza", 39, "google-api-key"),
    ("npm_", 36, "npm-token"),
    ("pypi-", 50, "pypi-token"),
];

/// Words that mark the value after them as a secret (matched case-insensitively at the end of an
/// identifier, so `DB_PASSWORD` and `client_secret` match too).
const KEYWORDS: &[&str] = &["password", "passwd", "pwd", "secret", "token", "api_key", "api-key", "apikey", "access_key", "private_key"];

const PLACEHOLDERS: &[&str] = &["changeme", "password", "example", "xxxxxxxx", "undefined", "redacted"];

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

pub fn scan(text: &str) -> Vec<Finding> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    prefixes(text, b, &mut out);
    jwt(text, b, &mut out);
    private_keys(text, &mut out);
    url_passwords(b, &mut out);
    assignments(text, b, &mut out);
    merge(out)
}

fn boundary_before(b: &[u8], i: usize) -> bool {
    i == 0 || !is_token_char(b[i - 1])
}

fn prefixes(text: &str, b: &[u8], out: &mut Vec<Finding>) {
    for (prefix, min, kind) in PREFIXES {
        for (i, _) in text.match_indices(prefix) {
            if !boundary_before(b, i) {
                continue;
            }
            let mut end = i + prefix.len();
            while end < b.len() && is_token_char(b[end]) {
                end += 1;
            }
            if end - i >= *min {
                out.push(Finding { kind, start: i, end });
            }
        }
    }
}

fn jwt(text: &str, b: &[u8], out: &mut Vec<Finding>) {
    for (i, _) in text.match_indices("eyJ") {
        if !boundary_before(b, i) {
            continue;
        }
        let mut end = i;
        let mut dots = 0;
        while end < b.len() && (is_token_char(b[end]) || b[end] == b'.') {
            if b[end] == b'.' {
                dots += 1;
                if dots > 2 {
                    break; // not a token; reading on would make `eyJ.eyJ.eyJ...` take quadratic time
                }
            }
            end += 1;
        }
        let parts_ok = text[i..end].split('.').all(|p| !p.is_empty());
        if dots == 2 && parts_ok && end - i >= 30 {
            out.push(Finding { kind: "jwt", start: i, end });
        }
    }
}

/// The longest `-----BEGIN ... PRIVATE KEY-----` in use has 37 bytes.
const MAX_HEADER: usize = 100;

fn private_keys(text: &str, out: &mut Vec<Finding>) {
    let mut from = 0;
    while let Some(rel) = text[from..].find("-----BEGIN ") {
        let start = from + rel;
        let head = String::from_utf8_lossy(&text.as_bytes()[start + 11..text.len().min(start + MAX_HEADER)]);
        if !head.split("-----").next().is_some_and(|name| name.len() < head.len() && name.contains("PRIVATE KEY")) {
            from = start + 11;
            continue;
        }
        let end = match text[start..].find("-----END ") {
            Some(e) => {
                let tail = start + e + 9;
                text[tail..].find("-----").map_or(text.len(), |n| tail + n + 5)
            }
            None => text.len(),
        };
        out.push(Finding { kind: "private-key", start, end });
        from = end.max(start + 11);
    }
}

/// `scheme://user:password@host`: the finding is the password.
fn url_passwords(b: &[u8], out: &mut Vec<Finding>) {
    let mut i = 0;
    while i + 3 <= b.len() {
        if &b[i..i + 3] != b"://" {
            i += 1;
            continue;
        }
        let user_start = i + 3;
        let mut j = user_start;
        while j < b.len() && !matches!(b[j], b'/' | b'@' | b' ' | b'\n' | b'\r' | b'\t' | b'"' | b'\'') {
            j += 1;
        }
        if j < b.len() && b[j] == b'@' {
            if let Some(colon) = b[user_start..j].iter().position(|&c| c == b':') {
                let (start, end) = (user_start + colon + 1, j);
                if end > start && !is_placeholder(&b[start..end]) {
                    out.push(Finding { kind: "connection-string", start, end });
                }
            }
        }
        i = j.max(i + 3);
    }
}

fn is_placeholder(v: &[u8]) -> bool {
    let s = String::from_utf8_lossy(v).to_lowercase();
    s.starts_with(['$', '{', '<', '*', '%', '[']) || s.contains("secret:") || PLACEHOLDERS.contains(&s.as_str()) || v.windows(2).all(|w| w[0] == w[1])
}

fn assignments(text: &str, b: &[u8], out: &mut Vec<Finding>) {
    let lower = text.to_ascii_lowercase();
    for kw in KEYWORDS {
        for (i, _) in lower.match_indices(kw) {
            let mut j = i + kw.len();
            // the keyword must end an identifier: `passwords` or `tokenizer` are not assignments
            if j < b.len() && (b[j].is_ascii_alphanumeric()) {
                continue;
            }
            if j < b.len() && matches!(b[j], b'"' | b'\'') {
                j += 1;
            }
            while j < b.len() && matches!(b[j], b' ' | b'\t') {
                j += 1;
            }
            if j >= b.len() || !matches!(b[j], b'=' | b':') {
                continue;
            }
            j += 1;
            if j < b.len() && b[j] == b'=' {
                j += 1; // ==
            }
            while j < b.len() && matches!(b[j], b' ' | b'\t') {
                j += 1;
            }
            if j < b.len() && matches!(b[j], b'"' | b'\'') {
                j += 1;
            }
            let start = j;
            while j < b.len() && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\'' | b',' | b';' | b'`') && j - start <= 200 {
                j += 1;
            }
            let v = &b[start..j];
            let mixed = v.iter().any(|c| c.is_ascii_digit() || !c.is_ascii_alphanumeric());
            if v.len() >= 8 && v.len() <= 200 && mixed && !is_placeholder(v) {
                out.push(Finding { kind: "credential", start, end: j });
            }
        }
    }
}

/// Sorts and joins overlapping spans; the first kind in sorted order wins.
fn merge(mut v: Vec<Finding>) -> Vec<Finding> {
    v.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<Finding> = Vec::new();
    for f in v {
        match out.last_mut() {
            Some(last) if f.start < last.end => last.end = last.end.max(f.end),
            _ => out.push(f),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<&'static str> {
        scan(text).iter().map(|f| f.kind).collect()
    }

    #[test]
    fn long_repetitive_input_takes_linear_time() {
        let began = std::time::Instant::now();
        for piece in ["eyJ.", "-----BEGIN ", "password:", "sk-", "://", "-----BEGIN A PRIVATE KEY"] {
            scan(&piece.repeat(2_000_000 / piece.len()));
        }
        assert!(began.elapsed().as_secs() < 30, "{:?}", began.elapsed()); // minutes when a scan starts over at every match
    }

    fn only(text: &str) -> String {
        let f = scan(text);
        assert_eq!(f.len(), 1, "{text:?} -> {f:?}");
        text[f[0].start..f[0].end].to_string()
    }

    #[test]
    fn gitlab_and_github_tokens() {
        let t = format!("use glpat-{} please", "a1B2c3D4e5F6g7H8i9J0");
        assert_eq!(only(&t), format!("glpat-{}", "a1B2c3D4e5F6g7H8i9J0"));
        assert_eq!(kinds(&format!("ghp_{}", "A".repeat(36))), ["github-token"]);
    }

    #[test]
    fn aws_slack_google_openai() {
        assert_eq!(kinds("key AKIAIOSFODNN7EXAMPLE end"), ["aws-access-key"]);
        assert_eq!(kinds(&format!("xoxb-{}", "1234567890-abcdefghij")), ["slack-token"]);
        assert_eq!(kinds(&format!("AIza{}", "Sy".repeat(20)).replace("SySySy", "SyA1B2")), ["google-api-key"]);
        assert_eq!(kinds(&format!("sk-proj-{}", "abcdEFGH1234".repeat(3))), ["api-key"]);
    }

    #[test]
    fn jwt_needs_three_parts() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1r";
        assert_eq!(only(jwt), jwt);
        assert!(scan("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0").is_empty());
    }

    #[test]
    fn private_key_block() {
        let t = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIEow\nabc\n-----END RSA PRIVATE KEY-----\nafter";
        let v = only(t);
        assert!(v.starts_with("-----BEGIN") && v.ends_with("PRIVATE KEY-----"));
        assert!(scan("-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----").is_empty());
    }

    #[test]
    fn password_inside_a_connection_string() {
        assert_eq!(only("jdbc url postgres://app:S3cr3t!pw@db.local:5432/x"), "S3cr3t!pw");
        assert!(scan("postgres://app@db.local/x").is_empty());
        assert!(scan("postgres://app:${DB_PASS}@db.local/x").is_empty());
    }

    #[test]
    fn assignments() {
        assert_eq!(only("DB_PASSWORD=hunter2hunter2"), "hunter2hunter2");
        assert_eq!(only("\"client_secret\": \"ab12cd34ef56\""), "ab12cd34ef56");
        assert_eq!(only("mật khẩu db: password: Tr0ub4dor&3"), "Tr0ub4dor&3");
    }

    #[test]
    fn ordinary_text_is_not_flagged() {
        for t in [
            "the password is stored in the vault",
            "token: refresh",
            "password=${DB_PASSWORD}",
            "password = ********",
            "api_key: <your key here>",
            "tokenizer = whitespace",
            "see secret:db-test for the password",
            "password: changeme",
            "no secrets here at all",
        ] {
            assert!(scan(t).is_empty(), "false positive on {t:?}: {:?}", scan(t));
        }
    }

    #[test]
    fn overlapping_findings_merge() {
        // the URL password is also the value of an assignment-looking span
        let f = scan("password=postgres://u:Abc12345xx@h/d");
        assert!(!f.is_empty());
        assert!(f.windows(2).all(|w| w[0].end <= w[1].start));
    }

    #[test]
    fn non_ascii_text_does_not_panic() {
        let t = "mật khẩu: Đây là mật khẩu password=Mật_khẩu_123 ✓";
        let _ = scan(t);
    }
}
