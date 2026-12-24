//! `aisdlc research deps`: read the lock and build files of a project, ask the public OSV database
//! (osv.dev, over TLS) which of the exact versions have known vulnerabilities, and print what to upgrade.
//! Only data is used, no outside tool. A version that a file does not fix (a range, a parent POM) is listed
//! as not checked, never as safe. Licenses are not covered.
use crate::httpc;
use crate::json::Json;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dep {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub file: String,
}

#[derive(Debug, Default)]
pub struct Found {
    pub deps: Vec<Dep>,
    pub unchecked: Vec<String>,
}

fn toml_packages(text: &str, ecosystem: &'static str, file: &str, need_source: bool, out: &mut Found) {
    let (mut name, mut version, mut source, mut open) = (String::new(), String::new(), false, false);
    let flush = |name: &mut String, version: &mut String, source: &mut bool, out: &mut Found| {
        if !name.is_empty() && !version.is_empty() && (*source || !need_source) {
            out.deps.push(Dep { ecosystem, name: name.clone(), version: version.clone(), file: file.to_string() });
        }
        name.clear();
        version.clear();
        *source = false;
    };
    for line in text.lines() {
        let l = line.trim();
        if l == "[[package]]" {
            flush(&mut name, &mut version, &mut source, out);
            open = true;
        } else if l.starts_with('[') {
            flush(&mut name, &mut version, &mut source, out);
            open = false;
        } else if open {
            let val = |k: &str| l.strip_prefix(k).and_then(|r| r.trim_start().strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_string());
            if let Some(v) = val("name") {
                name = v;
            } else if let Some(v) = val("version") {
                version = v;
            } else if val("source").is_some() {
                source = true;
            }
        }
    }
    flush(&mut name, &mut version, &mut source, out);
}

fn npm_lock(j: &Json, file: &str, out: &mut Found) {
    if let Some(Json::Obj(pkgs)) = j.get("packages") {
        for (path, v) in pkgs {
            let name = path.rsplit("node_modules/").next().unwrap_or("");
            if path.is_empty() || name.is_empty() || v.get("link").and_then(Json::as_bool) == Some(true) {
                continue;
            }
            if let Some(ver) = v.get("version").and_then(Json::as_str) {
                out.deps.push(Dep { ecosystem: "npm", name: name.to_string(), version: ver.to_string(), file: file.to_string() });
            }
        }
    } else if let Some(Json::Obj(deps)) = j.get("dependencies") {
        fn walk(deps: &[(String, Json)], file: &str, out: &mut Found) {
            for (name, v) in deps {
                if let Some(ver) = v.get("version").and_then(Json::as_str) {
                    out.deps.push(Dep { ecosystem: "npm", name: name.clone(), version: ver.to_string(), file: file.to_string() });
                }
                if let Some(Json::Obj(inner)) = v.get("dependencies") {
                    walk(inner, file, out);
                }
            }
        }
        walk(deps, file, out);
    }
}

fn tag<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&format!("</{name}>"))? + start;
    Some(block[start..end].trim())
}

/// `<a.b>1</a.b><c>2</c>` as pairs.
fn properties(block: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = block;
    while let Some(i) = rest.find('<') {
        let Some(j) = rest[i..].find('>') else { break };
        let key = &rest[i + 1..i + j];
        let after = &rest[i + j + 1..];
        let close = format!("</{key}>");
        match after.find(&close).filter(|_| !key.is_empty() && !key.starts_with('/')) {
            Some(k) => {
                out.push((key.to_string(), after[..k].trim().to_string()));
                rest = &after[k + close.len()..];
            }
            None => rest = after,
        }
    }
    out
}

fn pom(text: &str, file: &str, out: &mut Found) {
    // comments hold dependencies that are not used
    let mut clean = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<!--") {
        clean.push_str(&rest[..i]);
        rest = rest[i..].find("-->").map_or("", |j| &rest[i + j + 3..]);
    }
    clean.push_str(rest);
    let props = properties(tag(&clean, "properties").unwrap_or(""));
    let version_of = |v: &str| -> Option<String> {
        let v = v.trim();
        match v.strip_prefix("${").and_then(|x| x.strip_suffix('}')) {
            Some(key) => props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).filter(|v| !v.contains("${")),
            None => Some(v.to_string()),
        }
    };
    // only <dependencies> blocks that are not inside <dependencyManagement> are the project's own
    let main = clean.split("<dependencyManagement>").enumerate().map(|(i, part)| if i == 0 { part } else { part.split_once("</dependencyManagement>").map_or("", |(_, after)| after) }).collect::<String>();
    for block in main.split("<dependency>").skip(1) {
        let block = block.split("</dependency>").next().unwrap_or("");
        let (Some(g), Some(a)) = (tag(block, "groupId"), tag(block, "artifactId")) else { continue };
        match tag(block, "version").and_then(version_of) {
            Some(v) if !v.is_empty() && !v.starts_with('[') && !v.starts_with('(') => out.deps.push(Dep { ecosystem: "Maven", name: format!("{g}:{a}"), version: v, file: file.to_string() }),
            _ => out.unchecked.push(format!("{file}: {g}:{a} has no fixed version here (parent POM, BOM or range)")),
        }
    }
}

/// Dependencies found in the files of `dir` (not in sub-folders of tools: `node_modules`, `target`, `.git`...).
/// `mvn dependency:list -DoutputFile=target/aisdlc-deps.txt` knows the versions a parent POM or BOM gives.
/// A list older than its pom.xml is not used.
fn resolved_by_maven(pom: &Path) -> Option<String> {
    let list = pom.parent()?.join("target/aisdlc-deps.txt");
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if changed(&list)? < changed(pom)? {
        return None;
    }
    std::fs::read_to_string(list).ok().filter(|t| t.contains("have been resolved"))
}

/// Lines `group:artifact:type[:classifier]:version:scope`, with a note after a space on some of them.
fn maven_list(text: &str, file: &str, out: &mut Found) {
    for l in text.lines() {
        let part: Vec<&str> = l.split_whitespace().next().unwrap_or("").split(':').collect();
        if matches!(part.len(), 5 | 6) {
            out.deps.push(Dep { ecosystem: "Maven", name: format!("{}:{}", part[0], part[1]), version: part[part.len() - 2].into(), file: file.into() });
        }
    }
}

/// Versions were there to check and none of them could be: a gate must not read that as "all good".
pub fn nothing_checked(f: &Found) -> bool {
    f.deps.is_empty() && !f.unchecked.is_empty()
}

pub fn scan(dir: &Path) -> Found {
    let mut out = Found::default();
    let mut files = Vec::new();
    fn walk(d: &Path, depth: usize, files: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.is_dir() && depth < 6 && !["node_modules", "target", ".git", ".venv", "venv", "build", "dist", ".ai-sdlc"].contains(&name.as_str()) {
                walk(&p, depth + 1, files);
            } else if m.is_file() && ["Cargo.lock", "poetry.lock", "package-lock.json", "pom.xml", "requirements.txt"].contains(&name.as_str()) {
                files.push(p);
            }
        }
    }
    walk(dir, 0, &mut files);
    files.sort();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        match f.file_name().and_then(|n| n.to_str()).unwrap_or("") {
            "Cargo.lock" => toml_packages(&text, "crates.io", &rel, true, &mut out),
            "poetry.lock" => toml_packages(&text, "PyPI", &rel, false, &mut out),
            "package-lock.json" => match Json::parse(&text) {
                Ok(j) => npm_lock(&j, &rel, &mut out),
                Err(e) => out.unchecked.push(format!("{rel}: not read ({e})")),
            },
            "pom.xml" => match resolved_by_maven(&f) {
                Some(list) => maven_list(&list, &rel.replace("pom.xml", "target/aisdlc-deps.txt"), &mut out),
                None => pom(&text, &rel, &mut out),
            },
            _ => {
                for l in text.lines() {
                    let l = l.split('#').next().unwrap_or("").trim();
                    if let Some((n, v)) = l.split_once("==") {
                        let v = v.split(';').next().unwrap_or("").trim();
                        out.deps.push(Dep { ecosystem: "PyPI", name: n.split('[').next().unwrap_or("").trim().to_lowercase(), version: v.to_string(), file: rel.clone() });
                    } else if !l.is_empty() && !l.starts_with('-') {
                        out.unchecked.push(format!("{rel}: '{l}' is not pinned with =="));
                    }
                }
            }
        }
    }
    out.deps.sort();
    out.deps.dedup_by(|a, b| a.ecosystem == b.ecosystem && a.name == b.name && a.version == b.version);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vuln {
    pub id: String,
    pub aliases: Vec<String>,
    pub summary: String,
    pub severity: String,
    pub fixed: Vec<String>,
}

#[derive(Debug)]
pub struct Finding {
    pub dep: Dep,
    pub vulns: Vec<Vuln>,
}

fn post(base: &str, path: &str, body: &str, tls: Option<&crate::tls::Tls>) -> Result<Json, String> {
    let r = httpc::send_with(tls, "POST", &format!("{}{path}", base.trim_end_matches('/')), &[("Content-Type".into(), "application/json".into())], body.as_bytes(), Duration::from_secs(60))?;
    if r.status != 200 {
        return Err(format!("OSV answered {} to {path}", r.status));
    }
    Json::parse(&r.text())
}

fn severity_of(v: &Json) -> String {
    v.get("database_specific").and_then(|d| d.get("severity")).and_then(Json::as_str).map(str::to_uppercase).unwrap_or_else(|| "UNKNOWN".into())
}

fn fixed_for(v: &Json, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for a in v.get("affected").and_then(Json::as_array).unwrap_or(&[]) {
        if a.get("package").and_then(|p| p.get("name")).and_then(Json::as_str).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            for r in a.get("ranges").and_then(Json::as_array).unwrap_or(&[]) {
                for e in r.get("events").and_then(Json::as_array).unwrap_or(&[]) {
                    if let Some(f) = e.get("fixed").and_then(Json::as_str) {
                        if !out.contains(&f.to_string()) {
                            out.push(f.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

/// Ask OSV about every dependency (batches of 500), then read the details of each distinct vulnerability.
pub fn check(base: &str, deps: &[Dep], tls: Option<&crate::tls::Tls>) -> Result<Vec<Finding>, String> {
    let mut hits: Vec<(usize, Vec<String>)> = Vec::new();
    for (n, chunk) in deps.chunks(500).enumerate() {
        let queries = Json::Arr(chunk.iter().map(|d| Json::obj([("package", Json::obj([("name", d.name.as_str().into()), ("ecosystem", d.ecosystem.into())])), ("version", d.version.as_str().into())])).collect());
        let reply = post(base, "/v1/querybatch", &Json::obj([("queries", queries)]).to_string(), tls)?;
        let results = reply.get("results").and_then(Json::as_array).ok_or("OSV's answer has no 'results'")?;
        if results.len() != chunk.len() {
            return Err(format!("OSV answered {} results for {} queries", results.len(), chunk.len()));
        }
        for (i, r) in results.iter().enumerate() {
            let ids: Vec<String> = r.get("vulns").and_then(Json::as_array).unwrap_or(&[]).iter().filter_map(|v| v.get("id").and_then(Json::as_str).map(str::to_string)).collect();
            if !ids.is_empty() {
                hits.push((n * 500 + i, ids));
            }
        }
    }
    let mut details: Vec<(String, Json)> = Vec::new();
    for id in hits.iter().flat_map(|(_, ids)| ids.iter()) {
        if details.iter().any(|(d, _)| d == id) {
            continue;
        }
        let url = format!("{}/v1/vulns/{id}", base.trim_end_matches('/'));
        let r = httpc::send_with(tls, "GET", &url, &[], b"", Duration::from_secs(30))?;
        details.push((id.clone(), if r.status == 200 { Json::parse(&r.text())? } else { Json::Null }));
    }
    Ok(hits
        .into_iter()
        .map(|(i, ids)| {
            let dep = deps[i].clone();
            let vulns = ids
                .iter()
                .map(|id| {
                    let d = details.iter().find(|(x, _)| x == id).map(|(_, j)| j).unwrap_or(&Json::Null);
                    Vuln {
                        id: id.clone(),
                        aliases: d.get("aliases").and_then(Json::as_array).unwrap_or(&[]).iter().filter_map(|a| a.as_str().map(str::to_string)).collect(),
                        summary: d.get("summary").and_then(Json::as_str).unwrap_or("(no summary)").to_string(),
                        severity: severity_of(d),
                        fixed: fixed_for(d, &dep.name),
                    }
                })
                .collect();
            Finding { dep, vulns: merge_aliases(vulns) }
        })
        .collect())
}

/// OSV lists one flaw once per database (GHSA, PYSEC, CVE...). Entries that share a name are one finding;
/// the one with a severity is kept.
fn merge_aliases(mut vulns: Vec<Vuln>) -> Vec<Vuln> {
    vulns.sort_by_key(|v| rank(&v.severity));
    let mut out: Vec<Vuln> = Vec::new();
    for v in vulns {
        let same = |k: &Vuln| std::iter::once(&v.id).chain(&v.aliases).any(|n| *n == k.id || k.aliases.contains(n));
        match out.iter().position(same) {
            Some(i) => {
                for name in std::iter::once(v.id).chain(v.aliases) {
                    if name != out[i].id && !out[i].aliases.contains(&name) {
                        out[i].aliases.push(name);
                    }
                }
            }
            None => out.push(v),
        }
    }
    out
}

pub fn rank(s: &str) -> u8 {
    match s {
        "CRITICAL" => 0,
        "HIGH" => 1,
        "MODERATE" | "MEDIUM" => 2,
        "LOW" => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests;
