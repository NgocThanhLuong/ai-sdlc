//! Replaces stored secret values found in text files (tool transcripts, prompt history) with
//! `***secret:<name>***`. Dry run by default; `apply` keeps the original as `<file>.aisdlc-bak`.
use crate::json::Json;
use crate::sqlite::{Error, Result};
use std::path::{Path, PathBuf};

const MIN_LEN: usize = 6;

/// Returns the cleaned text and how many replacements were made.
pub fn scrub_text(text: &str, values: &[(String, String)]) -> (String, usize) {
    let mut out = text.to_string();
    let mut n = 0;
    let mut sorted: Vec<&(String, String)> = values.iter().filter(|(_, v)| v.len() >= MIN_LEN).collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (name, value) in sorted {
        let mask = format!("***secret:{name}***");
        let escaped = Json::Str(value.clone()).to_string();
        let escaped = &escaped[1..escaped.len() - 1];
        for form in [value.as_str(), escaped] {
            let c = out.matches(form).count();
            if c > 0 {
                out = out.replace(form, &mask);
                n += c;
            }
            if escaped == value {
                break;
            }
        }
    }
    (out, n)
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let rd = std::fs::read_dir(dir).map_err(|e| Error(format!("cannot read {}: {e}", dir.display())))?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out)?;
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("jsonl" | "json")) {
            out.push(p);
        }
    }
    Ok(())
}

/// Finds files under `dir` that hold a value; with `apply`, rewrites them after saving a backup.
pub fn scrub_dir(dir: &Path, values: &[(String, String)], apply: bool) -> Result<Vec<(PathBuf, usize)>> {
    let mut all = Vec::new();
    files(dir, &mut all)?;
    let mut hits = Vec::new();
    for f in all {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let (clean, n) = scrub_text(&text, values);
        if n == 0 {
            continue;
        }
        if apply {
            let mut bak = f.clone().into_os_string();
            bak.push(".aisdlc-bak");
            std::fs::copy(&f, &bak).map_err(|e| Error(format!("cannot back up {}: {e}", f.display())))?;
            std::fs::write(&f, clean).map_err(|e| Error(format!("cannot write {}: {e}", f.display())))?;
        }
        hits.push((f, n));
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals() -> Vec<(String, String)> {
        vec![("tok".into(), "glpat-abc123XYZ".into()), ("pw".into(), "pa\"ss\\word1".into()), ("short".into(), "abc".into())]
    }

    #[test]
    fn replaces_plain_and_json_escaped_forms() {
        let (t, n) = scrub_text(r#"{"p":"use glpat-abc123XYZ and pa\"ss\\word1 abc"}"#, &vals());
        assert_eq!(n, 2);
        assert!(t.contains("***secret:tok***") && t.contains("***secret:pw***"));
        assert!(!t.contains("glpat") && t.contains(" abc"), "short values are left alone: {t}");
    }

    #[test]
    fn dry_run_writes_nothing_and_apply_keeps_a_backup() {
        let d = std::env::temp_dir().join(format!("aisdlc-scrub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let f = d.join("sub").join("chat.jsonl");
        std::fs::write(&f, "line glpat-abc123XYZ\nsecond\n").unwrap();
        std::fs::write(d.join("other.txt"), "glpat-abc123XYZ").unwrap();

        let hits = scrub_dir(&d, &vals(), false).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(std::fs::read_to_string(&f).unwrap().contains("glpat-abc123XYZ"), "dry run must not write");

        scrub_dir(&d, &vals(), true).unwrap();
        assert!(!std::fs::read_to_string(&f).unwrap().contains("glpat"));
        assert!(std::fs::read_to_string(d.join("sub").join("chat.jsonl.aisdlc-bak")).unwrap().contains("glpat-abc123XYZ"));
    }
}
