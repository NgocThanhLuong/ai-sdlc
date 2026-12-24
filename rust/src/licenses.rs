//! `aisdlc research deps --licenses`: ask deps.dev (Google's open dependency data, over TLS) for the license of each
//! pinned version and flag the ones a person has put on the deny list. A license that cannot be found is listed as
//! unknown, never as fine. SPDX expressions are read in a simple way (see `verdict`); anything with parentheses
//! that mentions a denied license is handed to a person. The deny list is a decision of the project owner.
use crate::deps::Dep;
use crate::httpc;
use crate::json::Json;
use std::time::Duration;

/// Provisional default (the owner decides): strong copyleft that a closed product usually cannot ship.
pub const DEFAULT_DENY: &[&str] = &["GPL-2.0", "GPL-3.0", "AGPL-3.0", "SSPL-1.0"];
/// At most this many lookups per run, so a huge lock file does not hammer a public service.
pub const MAX_LOOKUPS: usize = 1000;

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Denied,
    /// the expression has parentheses and mentions a denied license: a person reads it
    Review,
}

#[derive(Debug)]
pub struct Licensed {
    pub dep: Dep,
    /// `None`: deps.dev does not know this version or lists no license
    pub license: Option<String>,
}

fn system(ecosystem: &str) -> Option<&'static str> {
    Some(match ecosystem {
        "crates.io" => "cargo",
        "PyPI" => "pypi",
        "npm" => "npm",
        "Maven" => "maven",
        _ => return None,
    })
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The license expression of every dependency, as deps.dev reports it. Returns what it could not look up.
pub fn lookup(base: &str, deps: &[Dep], tls: Option<&crate::tls::Tls>) -> Result<(Vec<Licensed>, Vec<String>), String> {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for d in deps {
        let Some(sys) = system(d.ecosystem) else {
            skipped.push(format!("{}@{}: ecosystem {} is not covered by deps.dev", d.name, d.version, d.ecosystem));
            continue;
        };
        if out.len() >= MAX_LOOKUPS {
            skipped.push(format!("{}@{}: more than {MAX_LOOKUPS} dependencies, not looked up", d.name, d.version));
            continue;
        }
        let url = format!("{}/v3/systems/{sys}/packages/{}/versions/{}", base.trim_end_matches('/'), enc(&d.name), enc(&d.version));
        let r = httpc::send_with(tls, "GET", &url, &[], b"", Duration::from_secs(30))?;
        let license = match r.status {
            200 => {
                let j = Json::parse(&r.text())?;
                let list: Vec<&str> = j.get("licenses").and_then(Json::as_array).unwrap_or(&[]).iter().filter_map(Json::as_str).collect();
                (!list.is_empty()).then(|| list.join(" AND "))
            }
            404 => None,
            s => return Err(format!("deps.dev answered {s} for {}@{}", d.name, d.version)),
        };
        out.push(Licensed { dep: d.clone(), license });
    }
    Ok((out, skipped))
}

fn id_denied(id: &str, deny: &[String]) -> bool {
    let id = id.trim().trim_end_matches('+');
    let id = id.strip_suffix("-only").or_else(|| id.strip_suffix("-or-later")).unwrap_or(id);
    deny.iter().any(|d| d.eq_ignore_ascii_case(id))
}

fn denied_ids(expr: &str, deny: &[String]) -> bool {
    expr.replace(['(', ')'], " ").split_whitespace().any(|w| !["AND", "OR", "WITH"].contains(&w) && id_denied(w, deny))
}

/// Without parentheses: `A OR B` is fine when one side is, `A AND B` is denied when either side is, and
/// `WITH exception` is ignored. With parentheses the order of the operators is not worked out: such an
/// expression that names a denied license is handed to a person.
pub fn verdict(expr: &str, deny: &[String]) -> Verdict {
    if expr.contains('(') {
        return if denied_ids(expr, deny) { Verdict::Review } else { Verdict::Ok };
    }
    let denied = expr.split(" OR ").all(|alt| alt.split(" AND ").any(|p| p.split(" WITH ").next().is_some_and(|id| !id.trim().is_empty() && id_denied(id, deny))));
    if denied {
        Verdict::Denied
    } else {
        Verdict::Ok
    }
}

#[cfg(test)]
mod tests;
