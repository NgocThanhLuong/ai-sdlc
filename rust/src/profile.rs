//! `aisdlc profile`: run a command under the profiler its runtime already has (cProfile, tracemalloc, JFR)
//! and keep the result with the commit it was measured on, in `.ai-sdlc/profiles/<id>/`.
use crate::json::Json;
use crate::sqlite::{Error, Result};
use crate::vault::fail;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs the script or `-m module` under tracemalloc and writes the peak and the 100 largest allocation sites.
const TRACEMALLOC: &str = r#"
import os, runpy, sys, tracemalloc
out = sys.argv.pop(1)
args = sys.argv[1:]
tracemalloc.start(10)
try:
    if args[0] == '-m':
        sys.argv = args[1:]
        runpy.run_module(args[1], run_name='__main__', alter_sys=True)
    else:
        sys.argv = args
        sys.path[0] = os.path.dirname(os.path.abspath(args[0]))
        runpy.run_path(args[0], run_name='__main__')
finally:
    size, peak = tracemalloc.get_traced_memory()
    stats = tracemalloc.take_snapshot().statistics('lineno')
    with open(out, 'w', encoding='utf-8') as f:
        f.write('peak_bytes %d\nstill_allocated_bytes %d\n' % (peak, size))
        for s in stats[:100]:
            f.write('%s\n' % s)
"#;

const PSTATS: &str = "import pstats,sys\npstats.Stats(sys.argv[1]).sort_stats('cumulative').print_stats(int(sys.argv[2]))";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    CProfile,
    Tracemalloc,
    Jfr,
}

impl Kind {
    pub fn parse(s: &str) -> Result<Kind> {
        match s {
            "cprofile" => Ok(Kind::CProfile),
            "tracemalloc" => Ok(Kind::Tracemalloc),
            "jfr" => Ok(Kind::Jfr),
            _ => fail("--kind is cprofile, tracemalloc or jfr"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::CProfile => "cprofile",
            Kind::Tracemalloc => "tracemalloc",
            Kind::Jfr => "jfr",
        }
    }
}

type ExtraEnv = Option<(String, String)>;

/// The command to run and the extra environment, writing into `dir`.
pub fn wrap(kind: Kind, command: &[String], dir: &Path, java_options: &str) -> Result<(Vec<String>, ExtraEnv)> {
    let Some(program) = command.first() else { return fail("no command: aisdlc profile run --kind K -- COMMAND ARGS") };
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    if kind == Kind::Jfr {
        // One file per JVM: a build tool starts several, and JFR names them when given a directory.
        let option = format!("-XX:StartFlightRecording=settings=profile,filename={}", path(""));
        let value = if java_options.is_empty() { option } else { format!("{java_options} {option}") };
        return Ok((command.to_vec(), Some(("JAVA_TOOL_OPTIONS".into(), value))));
    }
    let file = Path::new(program).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if !(file.starts_with("python") || file == "py") {
        return fail(format!("{} needs a python command: -- python script.py ARGS or -- python -m module ARGS", kind.name()));
    }
    let rest = &command[1..];
    match rest.first().map(String::as_str) {
        Some("-m") if rest.len() > 1 => {}
        Some(first) if !first.starts_with('-') => {}
        _ => return fail("after python give a script or -m module (other python options are not supported)"),
    }
    let mut out = vec![program.clone()];
    match kind {
        Kind::CProfile => out.extend(["-m".into(), "cProfile".into(), "-o".into(), path("cprofile.pstats")]),
        _ => out.extend(["-c".into(), TRACEMALLOC.into(), path("tracemalloc.txt")]),
    }
    out.extend_from_slice(rest);
    Ok((out, None))
}

fn masked(text: &str) -> String {
    let mut out = text.to_string();
    for f in crate::detect::scan(text).into_iter().rev() {
        out.replace_range(f.start..f.end.min(out.len()), "***");
    }
    out
}

fn base(root: &Path) -> PathBuf {
    root.join(".ai-sdlc").join("profiles")
}

fn files(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir).map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n != "meta.json").collect()).unwrap_or_default();
    out.sort();
    out
}

/// Run the command with its own output on the terminal. Returns the id and the command's exit code.
pub fn run(root: &Path, kind: Kind, name: &str, command: &[String]) -> Result<(String, i32)> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || name.len() > 40 {
        return fail("--name takes letters, digits, - and _ (at most 40)");
    }
    let stamp: String = crate::clock::now_utc().chars().filter(char::is_ascii_digit).take(14).collect();
    let id = format!("{stamp}-{}-{}", if name.is_empty() { kind.name() } else { name }, crate::util::random_hex(2));
    let dir = base(root).join(&id);
    let io = |e: std::io::Error| Error(format!("cannot write {}: {e}", dir.display()));
    std::fs::create_dir_all(&dir).map_err(io)?;
    let ignore = root.join(".ai-sdlc").join(".gitignore");
    let current = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !current.lines().any(|l| l == "profiles/") {
        let newline = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
        std::fs::write(&ignore, format!("{current}{newline}profiles/\n")).map_err(io)?;
    }
    let dir = std::fs::canonicalize(&dir).map_err(io)?;
    let (argv, env) = wrap(kind, command, &dir, &std::env::var("JAVA_TOOL_OPTIONS").unwrap_or_default())?;
    let mut process = Command::new(&argv[0]);
    process.args(&argv[1..]);
    if let Some((key, value)) = env {
        process.env(key, value);
    }
    let start = std::time::Instant::now();
    let status = match process.status() {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return fail(format!("cannot run {}: {e}", argv[0]));
        }
    };
    let code = status.code().unwrap_or(-1);
    let commit = Command::new("git").arg("-C").arg(root).args(["rev-parse", "HEAD"]).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let meta = Json::obj([
        ("kind", kind.name().into()),
        ("command", masked(&command.join(" ")).into()),
        ("commit", commit.into()),
        ("at", crate::clock::now_utc().into()),
        ("wall_ms", (start.elapsed().as_millis() as i64).into()),
        ("exit_code", i64::from(code).into()),
    ]);
    std::fs::write(dir.join("meta.json"), meta.pretty()).map_err(io)?;
    if files(&dir).is_empty() {
        return fail(format!("the profiler wrote nothing (exit code {code}); see the output above. Id {id}"));
    }
    Ok((id, code))
}

fn meta(dir: &Path) -> Option<Json> {
    Json::parse(&std::fs::read_to_string(dir.join("meta.json")).ok()?).ok()
}

pub fn list(root: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(base(root)).map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).collect()).unwrap_or_default();
    ids.sort();
    ids.into_iter()
        .filter_map(|id| {
            let m = meta(&base(root).join(&id))?;
            let text = |k: &str| m.get(k).and_then(Json::as_str).unwrap_or("").to_string();
            let commit: String = text("commit").chars().take(10).collect();
            Some(format!("{id}  {}  {} ms  exit {}  {commit}  {}", text("kind"), m.get("wall_ms").and_then(Json::as_i64).unwrap_or(0), m.get("exit_code").and_then(Json::as_i64).unwrap_or(0), text("command")))
        })
        .collect()
}

/// The readable form of one profile. The interpreter and tools are chosen here, never taken from the stored file.
pub fn show(root: &Path, id: &str, top: usize) -> Result<String> {
    if id.is_empty() || id.starts_with('.') || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
        return fail("not a profile id (see aisdlc profile list)");
    }
    let dir = base(root).join(id);
    let Some(m) = meta(&dir) else { return fail(format!("no profile '{id}'")) };
    let output = |program: &str, args: &[&str]| -> Result<String> {
        let out = Command::new(program).args(args).output().map_err(|e| Error(format!("cannot run {program}: {e}")))?;
        if !out.status.success() {
            return fail(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    match m.get("kind").and_then(Json::as_str) {
        Some("cprofile") => {
            let python = if cfg!(windows) { "python" } else { "python3" };
            let file = dir.join("cprofile.pstats");
            // -I: nothing from the current folder or the environment is imported while reading the result.
            output(python, &["-I", "-c", PSTATS, &file.to_string_lossy(), &top.to_string()])
        }
        Some("tracemalloc") => {
            let text = std::fs::read_to_string(dir.join("tracemalloc.txt")).map_err(|e| Error(e.to_string()))?;
            Ok(text.lines().take(top + 2).collect::<Vec<_>>().join("\n") + "\n")
        }
        Some("jfr") => {
            let mut out = String::new();
            for name in files(&dir).iter().filter(|n| n.ends_with(".jfr")) {
                out.push_str(&format!("== {name} ==\n{}", output("jfr", &["summary", &dir.join(name).to_string_lossy()])?));
            }
            Ok(out)
        }
        _ => fail("unknown profile kind in meta.json"),
    }
}

#[cfg(test)]
mod tests;
