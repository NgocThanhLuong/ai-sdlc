//! Command line of the dev tools: `env`, `http`, `bench` (and later `mock`, `db`, `logs`, `research`).
use crate::json::Json;
use crate::secretref::Resolver;
use crate::sqlite::{Error, Result};
use crate::vault::fail;
use crate::{bench, code, dbtool, deps, devenv, fault, httptool, licenses, logs, mail, mock, profile, research, trace};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Remove `--flag VALUE` from `args` and return the value.
pub fn take(args: &mut Vec<String>, flag: &str) -> Result<Option<String>> {
    match args.iter().position(|a| a == flag) {
        None => Ok(None),
        Some(i) if i + 1 < args.len() => {
            let v = args.remove(i + 1);
            args.remove(i);
            Ok(Some(v))
        }
        Some(_) => fail(format!("{flag} needs a value")),
    }
}

/// Remove every `--flag VALUE` pair and return the values in order.
pub fn take_all(args: &mut Vec<String>, flag: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    while let Some(v) = take(args, flag)? {
        out.push(v);
    }
    Ok(out)
}

pub fn has(args: &mut Vec<String>, flag: &str) -> bool {
    match args.iter().position(|a| a == flag) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

pub fn root_of(args: &mut Vec<String>) -> Result<PathBuf> {
    Ok(take(args, "--root")?.map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default()))
}

fn no_extra(args: &[String], usage: &str) -> Result<()> {
    if args.is_empty() {
        Ok(())
    } else {
        fail(format!("unexpected '{}': {usage}", args[0]))
    }
}

pub fn env_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc env list | show <profile> | render <profile> [--out FILE] [--force] | check | install <tool>";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    match sub.as_str() {
        "list" => {
            no_extra(&a, usage)?;
            for p in devenv::list(&root) {
                println!("{p}");
            }
        }
        "show" => {
            let p = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            for (k, v) in devenv::expand(&devenv::load(&root, &p)?)? {
                println!("{k}={v}"); // secrets stay as secret:<name>
            }
        }
        "render" => {
            let out = take(&mut a, "--out")?.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".env"));
            let force = has(&mut a, "--force");
            let p = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let pairs = devenv::load(&root, &p)?;
            if devenv::git_ignores(&out) == Some(false) && !force {
                return fail(format!("{} is not ignored by git, so a secret could be committed: add it to .gitignore (or pass --force)", out.display()));
            }
            let mut resolver = Resolver::new("env", &p);
            let text = devenv::render(&pairs, &mut resolver)?;
            write_private(&out, &text)?;
            if let Ok(home) = crate::vault::home() {
                crate::hooks::log(&home, "cli", "env.render", &p, true, &format!("secrets: {}", resolver.names().join(",")));
            }
            println!("wrote {} ({} variables, {} from the vault)", out.display(), pairs.len(), resolver.names().len());
        }
        "install" => {
            let tool = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let d = devenv::download_of(&root, &tool)?;
            println!("{} {} for {}\n  from   {}\n  sha256 {}", d.tool, d.version, devenv::platform(), d.url, d.sha256);
            // A person types this: an agent has no console, so it can never bring a program onto the machine.
            if !crate::tty::confirm(&format!("Type {tool} to download it:"), &tool) {
                return fail("not confirmed: run this yourself in a terminal");
            }
            let home = crate::vault::home()?;
            let done = devenv::install(&d, &home)?;
            crate::hooks::log(&home, "cli", "env.install", &d.url, true, &d.sha256);
            println!("unpacked into {}\nnothing was run; add its bin folder to PATH yourself", done.display());
        }
        "check" => {
            let checks = devenv::check(&root)?;
            let mut bad = false;
            for c in &checks {
                bad |= !c.ok;
                println!("{:5} {:8} {:8} found {}", if c.ok { "OK" } else { "FAIL" }, c.tool, c.rule, c.found.as_deref().unwrap_or("not installed"));
            }
            return Ok(ExitCode::from(u8::from(bad)));
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn write_private(path: &Path, text: &str) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path).map_err(|e| Error(format!("cannot write {}: {e}", path.display())))?;
        f.write_all(text.as_bytes()).map_err(|e| Error(e.to_string()))
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, text).map_err(|e| Error(format!("cannot write {}: {e}", path.display())))
    }
}

pub fn bench_cmd(args: &[&str]) -> Result<ExitCode> {
    let usage = "usage: aisdlc bench [-n N] [--warmup W] [--allow-fail] [--json] -- COMMAND ARGS";
    let split = args.iter().position(|a| *a == "--").ok_or_else(|| Error(usage.into()))?;
    let command: Vec<String> = args[split + 1..].iter().map(|s| s.to_string()).collect();
    let mut a: Vec<String> = args[..split].iter().map(|s| s.to_string()).collect();
    let runs = take(&mut a, "-n")?.map(|v| v.parse().map_err(|_| Error("-n needs a number".into()))).transpose()?.unwrap_or(10);
    let warmup = take(&mut a, "--warmup")?.map(|v| v.parse().map_err(|_| Error("--warmup needs a number".into()))).transpose()?.unwrap_or(1);
    let allow_fail = has(&mut a, "--allow-fail");
    let json = has(&mut a, "--json");
    no_extra(&a, usage)?;
    let s = bench::run(&command, &bench::Options { runs, warmup, allow_fail })?;
    println!("{}", if json { s.to_json().to_string() } else { s.table() });
    Ok(ExitCode::SUCCESS)
}

pub fn profile_cmd(args: &[&str]) -> Result<ExitCode> {
    let usage = "usage: aisdlc profile run --kind cprofile|tracemalloc|jfr [--name N] -- COMMAND ARGS | list | show ID [--top N]";
    let split = args.iter().position(|a| *a == "--").unwrap_or(args.len());
    let mut a: Vec<String> = args[..split].iter().map(|s| s.to_string()).collect();
    let command: Vec<String> = args.iter().skip(split + 1).map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let kind = take(&mut a, "--kind")?;
    let name = take(&mut a, "--name")?.unwrap_or_default();
    let top = take(&mut a, "--top")?.map(|v| v.parse().map_err(|_| Error("--top needs a number".into()))).transpose()?.unwrap_or(25);
    match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["run"] => {
            let kind = profile::Kind::parse(kind.as_deref().ok_or_else(|| Error(usage.into()))?)?;
            let (id, code) = profile::run(&root, kind, &name, &command)?;
            eprintln!("profile {id} (aisdlc profile show {id})");
            return Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)));
        }
        ["list"] => profile::list(&root).iter().for_each(|l| println!("{l}")),
        ["show", id] => print!("{}", profile::show(&root, id, top)?),
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

fn collection_path(root: &Path, name: &str) -> PathBuf {
    if name.ends_with(".json") || name.contains(['/', '\\']) {
        PathBuf::from(name)
    } else {
        root.join(".ai-sdlc").join("http").join(format!("{name}.json"))
    }
}

pub fn http_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc http run <collection> [--env P] [--only NAME] [--json] | send METHOD URL [-H 'K: V'] [--data TEXT] [--env P] | load METHOD URL [-n N] [-c C] [-H 'K: V'] [--data TEXT] [--env P] [--max-p95 MS] [--max-errors PERCENT] [--allow-remote] [--json] | import-postman FILE [--name N] | list";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let env_pairs = |profile: Option<String>| -> Result<Vec<(String, String)>> { profile.map_or(Ok(vec![]), |p| devenv::expand(&devenv::load(&root, &p)?)) };
    match sub.as_str() {
        "list" => {
            for e in std::fs::read_dir(root.join(".ai-sdlc/http")).into_iter().flatten().flatten() {
                if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".json")) {
                    println!("{n}");
                }
            }
        }
        "run" => {
            let env = take(&mut a, "--env")?;
            let only = take(&mut a, "--only")?;
            let json = has(&mut a, "--json");
            let name = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let path = collection_path(&root, &name);
            let text = std::fs::read_to_string(&path).map_err(|e| Error(format!("cannot read {}: {e}", path.display())))?;
            let coll = httptool::parse_collection(&Json::parse(&text).map_err(Error)?).map_err(Error)?;
            let purpose = path.file_stem().and_then(|s| s.to_str()).unwrap_or("collection").to_string();
            let mut resolver = Resolver::new("http", &purpose);
            let outcomes = httptool::run(&coll, &env_pairs(env)?, only.as_deref(), &mut resolver).map_err(Error)?;
            let failed = outcomes.iter().filter(|o| !o.passed()).count();
            if json {
                let items = outcomes.iter().map(|o| Json::obj([("name", o.name.as_str().into()), ("method", o.method.as_str().into()), ("url", o.url.as_str().into()), ("status", o.status.map(|s| s as i64).into()), ("ms", (o.ms as i64).into()), ("passed", o.passed().into()), ("failures", Json::Arr(o.failures.iter().map(|f| f.as_str().into()).collect()))])).collect();
                println!("{}", Json::obj([("collection", coll.name.as_str().into()), ("failed", (failed as i64).into()), ("results", Json::Arr(items))]));
            } else {
                for o in &outcomes {
                    println!("{} {} {} {} -> {} ({} ms)", if o.passed() { "PASS" } else { "FAIL" }, o.name, o.method, o.url, o.status.map_or("no response".to_string(), |s| s.to_string()), o.ms);
                    for f in &o.failures {
                        println!("     {f}");
                    }
                }
                println!("{} request(s), {} failed", outcomes.len(), failed);
            }
            return Ok(ExitCode::from(u8::from(failed > 0)));
        }
        "send" => {
            let env = take(&mut a, "--env")?;
            let headers = take_all(&mut a, "-H")?;
            let data = take(&mut a, "--data")?;
            let (Some(method), Some(url)) = (a.first().cloned(), a.get(1).cloned()) else { return fail(usage) };
            let mut hs = serde_pairs(&headers)?;
            hs.sort();
            let req = httptool::Req { name: "send".into(), method: method.to_ascii_uppercase(), url, headers: hs, body: data.map(Json::Str), asserts: vec![], save: vec![] };
            let mut resolver = Resolver::new("http", "send");
            let mut vars = httptool::Vars { values: env_pairs(env)? };
            let o = httptool::run_request(&req, &mut vars, &mut resolver);
            println!("{} {} -> {} ({} ms)", o.method, o.url, o.status.map_or("no response".to_string(), |s| s.to_string()), o.ms);
            for f in &o.failures {
                println!("{f}");
            }
            print!("{}", o.response);
            return Ok(ExitCode::from(u8::from(!o.passed())));
        }
        "load" => {
            let env = take(&mut a, "--env")?;
            let headers = take_all(&mut a, "-H")?;
            let data = take(&mut a, "--data")?;
            let n = take(&mut a, "-n")?.map_or(Ok(100), |v| v.parse::<usize>().map_err(|_| Error("-n needs a number".into())))?;
            let c = take(&mut a, "-c")?.map_or(Ok(4), |v| v.parse::<usize>().map_err(|_| Error("-c needs a number".into())))?;
            let max_p95 = take(&mut a, "--max-p95")?.map(|v| v.parse::<f64>().map_err(|_| Error("--max-p95 needs milliseconds".into()))).transpose()?;
            let max_errors = take(&mut a, "--max-errors")?.map(|v| v.parse::<f64>().map_err(|_| Error("--max-errors needs a percent".into()))).transpose()?;
            let allow_remote = has(&mut a, "--allow-remote");
            let json = has(&mut a, "--json");
            let (Some(method), Some(url)) = (a.first().cloned(), a.get(1).cloned()) else { return fail(usage) };
            if n == 0 || n > httptool::LOAD_MAX_REQUESTS || c == 0 || c > httptool::LOAD_MAX_CONCURRENCY {
                return fail(format!("-n is 1 to {} and -c is 1 to {}: this is a latency and error check, not a stress tool", httptool::LOAD_MAX_REQUESTS, httptool::LOAD_MAX_CONCURRENCY));
            }
            let mut hs = serde_pairs(&headers)?;
            hs.sort();
            let req = httptool::Req { name: "load".into(), method: method.to_ascii_uppercase(), url, headers: hs, body: data.map(Json::Str), asserts: vec![], save: vec![] };
            let mut resolver = Resolver::new("http", "load");
            let prepared = httptool::prepare(&req, &httptool::Vars { values: env_pairs(env)? }, &mut resolver).map_err(|e| Error(resolver.mask(&e)))?;
            let target = crate::httpc::parse_url(&prepared.0).map_err(Error)?;
            let local = matches!(target.host.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]") || target.host.ends_with(".localhost");
            if !local && !allow_remote {
                return fail(format!("{} is not this machine: a load test against someone else's server needs --allow-remote, and your owner's say-so", target.host));
            }
            let l = httptool::load(&req.method, &prepared, n, c);
            let st = bench::stats(&l.latencies);
            let errors = l.error_percent();
            let over_p95 = max_p95.zip(st.as_ref()).is_some_and(|(m, s)| s.p95 > m);
            let over_err = max_errors.is_some_and(|m| errors > m);
            if json {
                let codes = Json::Arr(l.statuses.iter().map(|(s, k)| Json::obj([("status", i64::from(*s).into()), ("count", (*k as i64).into())])).collect());
                println!("{}", Json::obj([("requests", (n as i64).into()), ("concurrency", (c as i64).into()), ("wall_ms", Json::Num(l.wall_ms.round())), ("per_second", Json::Num((l.per_second() * 10.0).round() / 10.0)), ("failed", (l.failed as i64).into()), ("error_percent", Json::Num((errors * 10.0).round() / 10.0)), ("statuses", codes), ("latency", st.as_ref().map_or(Json::Null, bench::Stats::to_json))]));
            } else {
                println!("{} {} x{n} with {c} at once: {:.0} ms, {:.1} requests/s, {errors:.1}% errors ({} without an answer)", req.method, resolver.mask(&prepared.0), l.wall_ms, l.per_second(), l.failed);
                println!("status: {}", l.statuses.iter().map(|(s, k)| format!("{s} x{k}")).collect::<Vec<_>>().join(", "));
                match &st {
                    Some(s) => println!("{}", s.table()),
                    None => println!("no request got an answer"),
                }
            }
            if over_p95 || over_err {
                eprintln!("{}", if over_p95 { "p95 is over --max-p95" } else { "errors are over --max-errors" });
            }
            return Ok(ExitCode::from(u8::from(over_p95 || over_err || st.is_none())));
        }
        "import-postman" => {
            let file = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let name = take(&mut a, "--name")?;
            let text = std::fs::read_to_string(&file).map_err(|e| Error(format!("cannot read {file}: {e}")))?;
            let imp = httptool::import_postman(&Json::parse(&text).map_err(Error)?).map_err(Error)?;
            let name = name.unwrap_or_else(|| Path::new(&file).file_stem().and_then(|s| s.to_str()).unwrap_or("imported").to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect());
            let dest = root.join(".ai-sdlc/http").join(format!("{name}.json"));
            if dest.exists() {
                return fail(format!("{} already exists", dest.display()));
            }
            std::fs::create_dir_all(dest.parent().unwrap_or(Path::new("."))).map_err(|e| Error(e.to_string()))?;
            std::fs::write(&dest, imp.collection.pretty() + "\n").map_err(|e| Error(e.to_string()))?;
            println!("wrote {}", dest.display());
            for w in &imp.warnings {
                println!("warning: {w}");
            }
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

fn serde_pairs(headers: &[String]) -> Result<Vec<(String, String)>> {
    headers.iter().map(|h| h.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).ok_or_else(|| Error(format!("header '{h}' must be 'Name: value'")))).collect()
}

pub fn mock_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc mock run <name|file> [--port N] [--bind ADDR] | record --to URL [--name N] [--port N] [--bind ADDR] | from-openapi FILE [--name N] | list";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let dir = root.join(".ai-sdlc").join("mock");
    match sub.as_str() {
        "list" => {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".json")) {
                    println!("{n}");
                }
            }
        }
        "record" => {
            let to = take(&mut a, "--to")?.ok_or_else(|| Error(usage.into()))?;
            crate::httpc::parse_url(&to).map_err(|e| Error(format!("--to: {e}")))?;
            let name = take(&mut a, "--name")?.unwrap_or_else(|| "recorded".into());
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return fail("--name has letters, digits, '-' and '_' only");
            }
            let port = take(&mut a, "--port")?.map_or(Ok(0u16), |p| p.parse::<u16>().map_err(|_| Error("--port needs a number".into())))?;
            let bind = take(&mut a, "--bind")?.unwrap_or_else(|| "127.0.0.1".into());
            no_extra(&a, usage)?;
            let dest = dir.join(format!("{name}.json"));
            if dest.exists() {
                return fail(format!("{} already exists: pick another --name or delete it", dest.display()));
            }
            std::fs::create_dir_all(&dir).map_err(|e| Error(e.to_string()))?;
            let listener = std::net::TcpListener::bind((bind.as_str(), port)).map_err(|e| Error(format!("cannot listen on {bind}:{port}: {e}")))?;
            let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
            println!("recording http://{bind}:{port}/ -> {to}  into {}  (answers are kept, request headers and bodies are not; secrets are replaced by ***; Ctrl+C to stop)", dest.display());
            let rec = std::sync::Arc::new(crate::mockrec::Recorder::new(to, dest));
            crate::web::serve(listener, std::sync::Arc::new(move |r| rec.handle(r)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        }
        "from-openapi" => {
            let name = take(&mut a, "--name")?;
            let file = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let text = std::fs::read_to_string(&file).map_err(|e| Error(format!("cannot read {file}: {e}")))?;
            let doc = if file.ends_with(".yaml") || file.ends_with(".yml") { crate::yaml::parse(&text) } else { Json::parse(&text) };
            let (cfg, notes) = mock::from_openapi(&doc.map_err(Error)?).map_err(Error)?;
            let name = name.unwrap_or_else(|| Path::new(&file).file_stem().and_then(|s| s.to_str()).unwrap_or("api").to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect());
            let dest = dir.join(format!("{name}.json"));
            if dest.exists() {
                return fail(format!("{} already exists", dest.display()));
            }
            std::fs::create_dir_all(&dir).map_err(|e| Error(e.to_string()))?;
            std::fs::write(&dest, cfg.pretty() + "\n").map_err(|e| Error(e.to_string()))?;
            println!("wrote {}", dest.display());
            for n in notes {
                println!("note: {n}");
            }
        }
        "run" => {
            let port = take(&mut a, "--port")?.map(|p| p.parse::<u16>().map_err(|_| Error("--port needs a number".into()))).transpose()?;
            let bind = take(&mut a, "--bind")?.unwrap_or_else(|| "127.0.0.1".into());
            let name = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let path = if name.ends_with(".json") || name.contains(['/', '\\']) { PathBuf::from(&name) } else { dir.join(format!("{name}.json")) };
            let text = std::fs::read_to_string(&path).map_err(|e| Error(format!("cannot read {}: {e}", path.display())))?;
            let mut cfg = mock::parse_config(&Json::parse(&text).map_err(Error)?).map_err(Error)?;
            if let Some(p) = port {
                cfg.port = p;
            }
            let loopback = bind == "127.0.0.1" || bind == "::1" || bind == "localhost";
            let listener = std::net::TcpListener::bind((bind.as_str(), cfg.port)).map_err(|e| Error(format!("cannot listen on {bind}:{}: {e}", cfg.port)))?;
            let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
            let server = std::sync::Arc::new(mock::Server::new(cfg, loopback));
            println!("mock {name} at http://{bind}:{port}/  ({} mocks{}; Ctrl+C to stop)", server.mock_count(), if loopback { ", admin at /__mock/" } else { ", admin API off" });
            crate::web::serve(listener, std::sync::Arc::new(move |r| server.handle(r)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

/// `aisdlc trace`: an OTLP receiver and a waterfall view.
pub fn trace_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc trace run [--port N] [--bind ADDR] | list [--limit N] [--service S] [--errors] | show TRACE_ID";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let num = |v: Option<String>, default: u64, what: &str| -> Result<u64> { v.map_or(Ok(default), |x| x.parse().map_err(|_| Error(format!("{what} needs a number")))) };
    match sub.as_str() {
        "run" => {
            let port = u16::try_from(num(take(&mut a, "--port")?, 4318, "--port")?).map_err(|_| Error("--port is 0 to 65535".into()))?;
            let bind = take(&mut a, "--bind")?.unwrap_or_else(|| "127.0.0.1".into());
            no_extra(&a, usage)?;
            let listener = std::net::TcpListener::bind((bind.as_str(), port)).map_err(|e| Error(format!("cannot listen on {bind}:{port}: {e}")))?;
            let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
            drop(trace::open(&root)?);
            let path = root.join(".ai-sdlc/trace.db");
            println!("OTLP receiver at http://{bind}:{port}/v1/traces  (JSON or protobuf, no compression; Ctrl+C to stop; read with `aisdlc trace list`)");
            crate::web::serve(listener, std::sync::Arc::new(move |r| trace::handle(&path, r)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        }
        "list" => {
            let limit = num(take(&mut a, "--limit")?, 20, "--limit")? as usize;
            let service = take(&mut a, "--service")?.unwrap_or_default();
            let errors = has(&mut a, "--errors");
            for t in trace::recent(&trace::open(&root)?, limit, &service, errors)? {
                println!("{}  {:>8.1} ms  {:>3} spans  {}  {} [{}]", t.trace_id, t.ms, t.spans, if t.errors > 0 { format!("{} ERROR", t.errors) } else { "ok".to_string() }, t.root, t.service);
            }
        }
        "show" => {
            let id = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let spans = trace::spans_of(&trace::open(&root)?, &id)?;
            if spans.is_empty() {
                return fail(format!("no trace {id}"));
            }
            println!("trace {id}: {} spans\n", spans.len());
            print!("{}", trace::waterfall(&spans));
            println!("\nlog lines of this trace: aisdlc logs search --trace {id}");
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

/// `aisdlc fault`: a TCP proxy that breaks connections on purpose.
pub fn fault_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let usage = "usage: aisdlc fault run --to HOST:PORT [--listen PORT] [--bind ADDR] [--connect-delay MS] [--delay MS] [--refuse PERCENT] [--blackhole PERCENT] [--cut-after BYTES] [--seed N]";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    if sub != "run" {
        return fail(usage);
    }
    let num = |v: Option<String>, what: &str| -> Result<Option<u64>> { v.map(|x| x.parse::<u64>().map_err(|_| Error(format!("{what} needs a number")))).transpose() };
    let to = take(&mut a, "--to")?.ok_or_else(|| Error(usage.into()))?;
    if !to.contains(':') {
        return fail("--to is HOST:PORT");
    }
    let bind = take(&mut a, "--bind")?.unwrap_or_else(|| "127.0.0.1".into());
    let listen = num(take(&mut a, "--listen")?, "--listen")?.unwrap_or(0);
    let listen = u16::try_from(listen).map_err(|_| Error("--listen is 0 to 65535".into()))?;
    let faults = fault::Faults {
        connect_delay_ms: num(take(&mut a, "--connect-delay")?, "--connect-delay")?.unwrap_or(0),
        delay_ms: num(take(&mut a, "--delay")?, "--delay")?.unwrap_or(0),
        refuse: num(take(&mut a, "--refuse")?, "--refuse")?.unwrap_or(0).min(1000) as u32,
        blackhole: num(take(&mut a, "--blackhole")?, "--blackhole")?.unwrap_or(0).min(1000) as u32,
        cut_after: num(take(&mut a, "--cut-after")?, "--cut-after")?.map(|n| n as usize),
    };
    if faults.refuse > 100 || faults.blackhole > 100 || faults.refuse + faults.blackhole > 100 {
        return fail("--refuse and --blackhole are percents, and together at most 100");
    }
    let seed = num(take(&mut a, "--seed")?, "--seed")?.unwrap_or(1);
    no_extra(&a, usage)?;
    let listener = std::net::TcpListener::bind((bind.as_str(), listen)).map_err(|e| Error(format!("cannot listen on {bind}:{listen}: {e}")))?;
    let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
    println!("fault proxy at {bind}:{port} -> {to}  ({faults:?}, seed {seed}; Ctrl+C to stop)");
    fault::serve(listener, to, faults, seed, std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    Ok(ExitCode::SUCCESS)
}

/// `aisdlc mail`: a fake SMTP inbox for testing the mails a service sends.
pub fn mail_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc mail run [--port N] [--bind ADDR] | list [--limit N] | show ID | wait --to ADDR [--subject TEXT] [--timeout SECONDS] | clear";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let num = |v: Option<String>, default: u64, what: &str| -> Result<u64> { v.map_or(Ok(default), |x| x.parse().map_err(|_| Error(format!("{what} needs a number")))) };
    match sub.as_str() {
        "run" => {
            let port = num(take(&mut a, "--port")?, 2525, "--port")?;
            let port = u16::try_from(port).map_err(|_| Error("--port is 0 to 65535".into()))?;
            let bind = take(&mut a, "--bind")?.unwrap_or_else(|| "127.0.0.1".into());
            no_extra(&a, usage)?;
            let listener = std::net::TcpListener::bind((bind.as_str(), port)).map_err(|e| Error(format!("cannot listen on {bind}:{port}: {e}")))?;
            let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
            let db = mail::open(&root)?;
            drop(db);
            println!("mail inbox at smtp://{bind}:{port}  (no TLS, no login; Ctrl+C to stop; read it with `aisdlc mail list`)");
            if !(bind == "127.0.0.1" || bind == "::1" || bind == "localhost") {
                println!("note: {bind} is not a loopback address: whoever can reach this port can fill the inbox");
            }
            mail::serve(listener, root.join(".ai-sdlc/mail.db"), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        }
        "list" => {
            let limit = num(take(&mut a, "--limit")?, 20, "--limit")? as usize;
            for m in mail::list(&mail::open(&root)?, limit)? {
                println!("#{:<4} {}  {} -> {}  {}", m.id, m.ts, m.from, m.to.join(", "), m.subject);
            }
        }
        "show" => {
            let id: i64 = a.first().and_then(|x| x.parse().ok()).ok_or_else(|| Error(usage.into()))?;
            let m = mail::get(&mail::open(&root)?, id)?.ok_or_else(|| Error(format!("no mail #{id}")))?;
            println!("{}\n\nEnvelope: {} -> {}\n\n{}", m.headers, m.from, m.to.join(", "), m.body);
        }
        "wait" => {
            let to = take(&mut a, "--to")?.unwrap_or_default();
            let subject = take(&mut a, "--subject")?.unwrap_or_default();
            let timeout = num(take(&mut a, "--timeout")?, 30, "--timeout")?;
            if to.is_empty() && subject.is_empty() {
                return fail("wait needs --to or --subject");
            }
            let db = mail::open(&root)?;
            // only a mail that arrives after this command started counts
            let mark = if has(&mut a, "--any") { 0 } else { mail::last_id(&db)? };
            let end = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
            loop {
                if let Some(m) = mail::find(&db, mark, &to, &subject)? {
                    println!("#{} {} -> {}  {}", m.id, m.from, m.to.join(", "), m.subject);
                    return Ok(ExitCode::SUCCESS);
                }
                if std::time::Instant::now() >= end {
                    eprintln!("no matching mail within {timeout} s");
                    return Ok(ExitCode::from(1));
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
        "clear" => println!("{} mails deleted", mail::clear(&mail::open(&root)?)?),
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

fn show_row(r: &logs::Row, full: bool) -> String {
    let e = &r.entry;
    let msg = if full { e.message.clone() } else { e.message.lines().next().unwrap_or("").to_string() };
    format!("{} {:12} {:5} {}{}", e.ts, e.container, e.level.to_uppercase(), msg, if e.trace_id.is_empty() { String::new() } else { format!("  [trace {}]", e.trace_id) })
}

pub fn logs_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc logs collect [--prefix a,b] [--since 1h] [--once] | ingest --container NAME [FILE] | search [WORDS] [--container C] [--level L] [--trace ID] [--since 1h] [--limit N] [--full] [--json] | tail [filters] | errors [--since 1h] | trace ID | purge [--max-age 24h] [--max-rows N] | stats";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let duration = |v: Option<String>, default: i64| -> Result<i64> { v.map_or(Ok(default), |d| logs::parse_duration(&d)) };
    let rows_arg = |a: &mut Vec<String>| -> Result<(logs::Query, bool, bool)> {
        let q = logs::Query {
            container: take(a, "--container")?,
            level: take(a, "--level")?,
            trace: take(a, "--trace")?,
            since: take(a, "--since")?.map(|s| logs::parse_duration(&s).map(logs::ago)).transpose()?,
            limit: take(a, "--limit")?.map(|n| n.parse().map_err(|_| Error("--limit needs a number".into()))).transpose()?.unwrap_or(50),
            ..logs::Query::default()
        };
        let (full, json) = (has(a, "--full"), has(a, "--json"));
        Ok((logs::Query { text: std::mem::take(a), ..q }, full, json))
    };
    let print = |rows: &[logs::Row], full: bool, json: bool| {
        for r in rows {
            if json {
                let e = &r.entry;
                println!("{}", Json::obj([("ts", e.ts.as_str().into()), ("container", e.container.as_str().into()), ("level", e.level.as_str().into()), ("message", e.message.as_str().into()), ("trace_id", e.trace_id.as_str().into())]));
            } else {
                println!("{}", show_row(r, full));
            }
        }
    };
    match sub.as_str() {
        "collect" => {
            let prefixes: Vec<String> = take(&mut a, "--prefix")?.map(|p| p.split(',').map(str::to_string).collect()).unwrap_or_default();
            let since = take(&mut a, "--since")?.unwrap_or_else(|| "1h".into());
            let follow = !has(&mut a, "--once");
            let ssh = take(&mut a, "--ssh")?;
            let max_age = duration(take(&mut a, "--max-age")?, 86_400)?;
            let max_rows = take(&mut a, "--max-rows")?.map(|n| n.parse().map_err(|_| Error("--max-rows needs a number".into()))).transpose()?.unwrap_or(200_000);
            no_extra(&a, usage)?;
            let docker = logs::docker_program();
            println!("collecting from {} (prefix: {}), keeping {} s / {} lines{}", docker, if prefixes.is_empty() { "all".into() } else { prefixes.join(",") }, max_age, max_rows, if follow { "; Ctrl+C to stop" } else { "" });
            let n = logs::collect(&root, &logs::Collect { docker: &docker, ssh: ssh.as_deref(), prefixes: &prefixes, since: &since, follow, max_age_secs: max_age, max_rows }, &std::sync::atomic::AtomicBool::new(false))?;
            println!("{n} lines stored");
        }
        "ingest" => {
            let container = take(&mut a, "--container")?.ok_or_else(|| Error("--container NAME is required".into()))?;
            let text = match a.first() {
                Some(f) => std::fs::read_to_string(f).map_err(|e| Error(format!("cannot read {f}: {e}")))?,
                None => {
                    use std::io::Read;
                    let mut t = String::new();
                    std::io::stdin().read_to_string(&mut t).map_err(|e| Error(e.to_string()))?;
                    t
                }
            };
            let lines: Vec<String> = text.lines().map(str::to_string).collect();
            let entries = logs::parse_batch(&container, &lines, &crate::clock::now_utc());
            logs::Store::open(&root)?.insert_all(&entries)?;
            println!("{} entries stored", entries.len());
        }
        "search" => {
            let (q, full, json) = rows_arg(&mut a)?;
            print(&logs::Store::open(&root)?.search(&q)?, full, json);
        }
        "tail" => {
            let (mut q, full, json) = rows_arg(&mut a)?;
            let store = logs::Store::open(&root)?;
            let mut last = store.search(&logs::Query { limit: 1, ..logs::Query::default() })?.first().map_or(0, |r| r.id);
            let first = store.search(&logs::Query { text: q.text.clone(), container: q.container.clone(), level: q.level.clone(), trace: q.trace.clone(), since: q.since.clone(), after_id: None, limit: q.limit })?;
            print(&first.into_iter().rev().collect::<Vec<_>>(), full, json);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(700));
                q.after_id = Some(last);
                q.limit = 500;
                let rows = store.search(&q)?;
                if let Some(r) = rows.last() {
                    last = last.max(r.id);
                }
                // the filter did not match a row in between, so also move past rows that were skipped
                if let Some(newest) = store.search(&logs::Query { limit: 1, ..logs::Query::default() })?.first() {
                    last = last.max(newest.id);
                }
                print(&rows, full, json);
            }
        }
        "errors" => {
            let since = logs::ago(duration(take(&mut a, "--since")?, 3600)?);
            for g in logs::Store::open(&root)?.errors(&since)? {
                println!("{:5}x  last {}  [{}]  {}\n       fingerprint: {}", g.count, g.last, g.containers, g.example, g.fingerprint);
            }
        }
        "trace" => {
            let id = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let rows = logs::Store::open(&root)?.trace(&id)?;
            if rows.is_empty() {
                return fail(format!("no log line has trace id {id}"));
            }
            print(&rows, true, false);
        }
        "purge" => {
            let age = duration(take(&mut a, "--max-age")?, 86_400)?;
            let rows = take(&mut a, "--max-rows")?.map(|n| n.parse().map_err(|_| Error("--max-rows needs a number".into()))).transpose()?.unwrap_or(200_000);
            println!("{} lines deleted", logs::Store::open(&root)?.purge(&logs::ago(age), rows)?);
        }
        "stats" => {
            let s = logs::Store::open(&root)?;
            println!("{} lines", s.count()?);
            for (c, n) in s.containers()? {
                println!("  {c:20} {n}");
            }
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn db_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc db list | query CONN \"SQL\" [--limit N] [--json] [--write] | schema CONN [TABLE] | diff CONN_A CONN_B [--ignore-types] [--json] | explain CONN \"SQL\" [--analyze] | history [--limit N]";
    let Some(sub) = (!a.is_empty()).then(|| a.remove(0)) else { return fail(usage) };
    let limit = |a: &mut Vec<String>, default: usize| -> Result<usize> { take(a, "--limit")?.map_or(Ok(default), |n| n.parse().map_err(|_| Error("--limit needs a number".into()))) };
    let actor = std::env::var("AISDLC_ACTOR").unwrap_or_else(|_| "cli".into());
    match sub.as_str() {
        "list" => {
            for c in dbtool::load_connections(&root).map_err(Error)? {
                let what = match &c.kind {
                    dbtool::Kind::Sqlite { path } => format!("sqlite {}", path.display()),
                    dbtool::Kind::Postgres { host, port, database, user, .. } => format!("postgres {user}@{host}:{port}/{database}"),
                };
                println!("{:12} {:5} {}{}", c.name, c.env, what, if c.mcp { "  (readable by AI through MCP)" } else { "" });
            }
        }
        "history" => {
            let n = limit(&mut a, 20)?;
            for h in crate::hub::Hub::open(&root)?.history(n)? {
                println!("{} {:10} {} {} rows {} ms  {}", h.ts, h.conn, if h.ok { "ok  " } else { "FAIL" }, h.rows, h.ms, h.sql.replace('\n', " "));
            }
        }
        "diff" => {
            let json = has(&mut a, "--json");
            let ignore_types = has(&mut a, "--ignore-types");
            let (Some(na), Some(nb)) = (a.first().cloned(), a.get(1).cloned()) else { return fail(usage) };
            let (ca, cb) = (dbtool::find(&root, &na).map_err(Error)?, dbtool::find(&root, &nb).map_err(Error)?);
            // decided from the file alone: no secret is read and nothing is connected for a refused pair
            let mixed = std::mem::discriminant(&ca.kind) != std::mem::discriminant(&cb.kind);
            if mixed && !ignore_types {
                return fail("these are two different engines: their type names never match, add --ignore-types to compare tables, columns and not null only");
            }
            let (cols_a, cols_b) = (dbtool::columns(&ca, &mut Resolver::new("db", &na)).map_err(Error)?, dbtool::columns(&cb, &mut Resolver::new("db", &nb)).map_err(Error)?);
            let mut d = dbtool::diff(&cols_a, &cols_b, ignore_types);
            if !mixed {
                let (keys_a, keys_b) = (dbtool::keys(&ca, &mut Resolver::new("db", &na)).map_err(Error)?, dbtool::keys(&cb, &mut Resolver::new("db", &nb)).map_err(Error)?);
                dbtool::diff_keys(&mut d, &keys_a, &keys_b);
            }
            for (c, n) in [(&ca, &na), (&cb, &nb)] {
                let _ = crate::vault::home().map(|h| crate::hooks::log(&h, &actor, "db.diff", n, true, &c.env));
            }
            if json {
                let list = |v: &[String]| Json::Arr(v.iter().map(|x| x.as_str().into()).collect());
                let cols = Json::Arr(d.columns.iter().map(|(t, c, side)| Json::obj([("table", t.as_str().into()), ("column", c.as_str().into()), ("only_in", side.to_string().as_str().into())])).collect());
                let changed = Json::Arr(d.changed.iter().map(|(t, c, x, y)| Json::obj([("table", t.as_str().into()), ("column", c.as_str().into()), ("a", x.as_str().into()), ("b", y.as_str().into())])).collect());
                println!("{}", Json::obj([("same", d.is_empty().into()), ("tables_only_in_a", list(&d.only_in_a)), ("tables_only_in_b", list(&d.only_in_b)), ("columns", cols), ("changed", changed), ("keys", Json::Arr(d.keys.iter().map(|(t, k, side)| Json::obj([("table", t.as_str().into()), ("definition", k.as_str().into()), ("only_in", side.to_string().as_str().into())])).collect()))]));
            } else if d.is_empty() {
                println!("{na} and {nb} have the same tables and columns{}", if ignore_types { " (types not compared)" } else { "" });
            } else {
                for t in &d.only_in_a {
                    println!("table only in {na}: {t}");
                }
                for t in &d.only_in_b {
                    println!("table only in {nb}: {t}");
                }
                for (t, c, side) in &d.columns {
                    println!("column only in {}: {t}.{c}", if *side == 'a' { &na } else { &nb });
                }
                for (t, c, x, y) in &d.changed {
                    println!("column differs: {t}.{c}: {na} [{x}] vs {nb} [{y}]");
                }
                for (t, k, side) in &d.keys {
                    println!("only in {}: {t}: {k}", if *side == 'a' { &na } else { &nb });
                }
            }
            return Ok(ExitCode::from(u8::from(!d.is_empty())));
        }
        "query" | "explain" | "schema" => {
            let json = has(&mut a, "--json");
            let write = has(&mut a, "--write");
            let analyze = has(&mut a, "--analyze");
            let max_rows = limit(&mut a, 200)?;
            let conn_name = a.first().cloned().ok_or_else(|| Error(usage.into()))?;
            let rest = a.get(1).cloned();
            let conn = dbtool::find(&root, &conn_name).map_err(Error)?;
            let mut resolver = Resolver::new("db", &conn_name);
            if write && !crate::tty::confirm(&format!("WRITE to '{}' ({}). Type the connection name to confirm:", conn.name, conn.env), &conn.name) {
                return fail("a write needs a person at a terminal who types the connection name");
            }
            let started = std::time::Instant::now();
            let (shown, result) = match sub.as_str() {
                "schema" => ("schema".to_string(), dbtool::schema(&conn, rest.as_deref(), &mut resolver)),
                "explain" => {
                    let sql = rest.ok_or_else(|| Error(usage.into()))?;
                    (sql.clone(), dbtool::explain(&conn, &sql, analyze, &mut resolver))
                }
                _ => {
                    let sql = rest.ok_or_else(|| Error(usage.into()))?;
                    (sql.clone(), dbtool::execute(&conn, &dbtool::Run { sql: &sql, write, max_rows }, &mut resolver))
                }
            };
            let ms = started.elapsed().as_millis() as u64;
            let rows = result.as_ref().map_or(0, |t| t.rows.len());
            dbtool::record_history(&root, &conn_name, &shown, rows, ms, result.is_ok(), &actor);
            if let Ok(home) = crate::vault::home() {
                crate::hooks::log(&home, &actor, &format!("db.{sub}{}", if write { ".write" } else { "" }), &conn_name, result.is_ok(), &shown);
            }
            let table = result.map_err(Error)?;
            if json {
                println!("{}", table.to_json());
            } else {
                print!("{}", table.render());
            }
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn research_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc research docs URL|crate:NAME|py:NAME|npm:NAME [--print] [--out FILE] [--name N] | deps [DIR] [--json] [--fail-on any|high|none] | code index DIR... [--name NAME] | code search WORDS [--repo R] [--limit N] | code repos";
    if a.is_empty() {
        return fail(usage);
    }
    let kind = a.remove(0);
    match kind.as_str() {
        "docs" => research_docs(&root, a),
        "deps" => research_deps(&root, a),
        "code" => research_code(&root, a),
        _ => fail(usage),
    }
}

fn research_docs(root: &Path, mut a: Vec<String>) -> Result<ExitCode> {
    let (print, out, name) = (has(&mut a, "--print"), take(&mut a, "--out")?, take(&mut a, "--name")?);
    let spec = a.first().cloned().ok_or_else(|| Error("give a URL, or crate:NAME, py:NAME, npm:NAME".into()))?;
    let today = crate::clock::now_utc()[..10].to_string();
    let tls = crate::tls::default_connector().ok();
    let snap = research::fetch(&spec, &research::Registries::default(), tls.as_ref(), &today).map_err(Error)?;
    if print {
        print!("{}", snap.markdown);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(file) = out {
        std::fs::write(&file, &snap.markdown).map_err(|e| Error(format!("cannot write {file}: {e}")))?;
        println!("wrote {file} ({} bytes) from {}", snap.markdown.len(), snap.url);
        return Ok(ExitCode::SUCCESS);
    }
    let page = match name {
        Some(n) => research::page_name(&n, "", &today),
        None => research::page_name(&snap.title, &snap.url, &today),
    };
    crate::mcp::page_path(&page).map_err(Error)?;
    let kb = root.join(".ai-sdlc/kb").join(&page);
    let in_repo = crate::kbgit::repo_path(root, &kb).ok_or_else(|| Error("the knowledge base is not in a git repository: use --out FILE or --print".into()))?;
    let (who, mail) = crate::kbgit::identity(root);
    let message = format!("kb: research snapshot of {}\n\nSource: {}\nFetched: {today}", snap.title, snap.url);
    let done = crate::kbgit::commit_file(root, &in_repo, snap.markdown.as_bytes(), &page, &message, (&who, &mail)).map_err(Error)?;
    println!("saved {page} on branch {} ({}); source {}\nA person reviews the branch and merges it; nothing was written to the working tree or a main branch.", done.branch, &done.commit[..10], snap.url);
    Ok(ExitCode::SUCCESS)
}

fn research_deps(root: &Path, mut a: Vec<String>) -> Result<ExitCode> {
    let json = has(&mut a, "--json");
    let want_licenses = has(&mut a, "--licenses");
    let deny: Vec<String> = match take(&mut a, "--deny-license")? {
        Some(l) => l.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
        None => licenses::DEFAULT_DENY.iter().map(|x| x.to_string()).collect(),
    };
    let fail_on = take(&mut a, "--fail-on")?.unwrap_or_else(|| "any".into());
    if !["any", "high", "none"].contains(&fail_on.as_str()) {
        return fail("--fail-on is any, high or none");
    }
    let dir = a.first().map(PathBuf::from).unwrap_or_else(|| root.to_path_buf());
    let found = deps::scan(&dir);
    let base = std::env::var("AISDLC_OSV_URL").unwrap_or_else(|_| "https://api.osv.dev".into());
    let tls = crate::tls::default_connector().ok();
    let findings = deps::check(&base, &found.deps, tls.as_ref()).map_err(|e| Error(format!("could not ask OSV: {e} (no answer is not 'no vulnerabilities')")))?;
    let lic = if want_licenses {
        let base = std::env::var("AISDLC_DEPSDEV_URL").unwrap_or_else(|_| "https://api.deps.dev".into());
        Some(licenses::lookup(&base, &found.deps, tls.as_ref()).map_err(|e| Error(format!("could not ask deps.dev: {e} (no answer is not 'licenses are fine')")))?)
    } else {
        None
    };
    let verdicts: Vec<(&licenses::Licensed, licenses::Verdict)> = lic.iter().flat_map(|(l, _)| l.iter()).map(|l| (l, l.license.as_deref().map_or(licenses::Verdict::Ok, |e| licenses::verdict(e, &deny)))).collect();
    let denied = verdicts.iter().filter(|(_, v)| *v == licenses::Verdict::Denied).count();
    let mut flat: Vec<(&deps::Finding, &deps::Vuln)> = findings.iter().flat_map(|f| f.vulns.iter().map(move |v| (f, v))).collect();
    flat.sort_by_key(|(f, v)| (deps::rank(&v.severity), f.dep.name.clone()));
    if json {
        let list = |v: &[String]| Json::Arr(v.iter().map(|x| x.as_str().into()).collect());
        let items = flat.iter().map(|(f, v)| Json::obj([("ecosystem", f.dep.ecosystem.into()), ("package", f.dep.name.as_str().into()), ("version", f.dep.version.as_str().into()), ("file", f.dep.file.as_str().into()), ("id", v.id.as_str().into()), ("aliases", list(&v.aliases)), ("severity", v.severity.as_str().into()), ("summary", v.summary.as_str().into()), ("fixed", list(&v.fixed))])).collect();
        let mut out = Json::obj([("checked", (found.deps.len() as i64).into()), ("vulnerable", (findings.len() as i64).into()), ("findings", Json::Arr(items)), ("not_checked", list(&found.unchecked))]);
        if let Some((_, skipped)) = &lic {
            let pick = |want: licenses::Verdict| Json::Arr(verdicts.iter().filter(|(_, v)| *v == want).map(|(l, _)| Json::obj([("package", l.dep.name.as_str().into()), ("version", l.dep.version.as_str().into()), ("license", l.license.as_deref().unwrap_or("").into())])).collect());
            let unknown = Json::Arr(verdicts.iter().filter(|(l, _)| l.license.is_none()).map(|(l, _)| format!("{}@{}", l.dep.name, l.dep.version).as_str().into()).collect());
            out.set("licenses", Json::obj([("denied", pick(licenses::Verdict::Denied)), ("review", pick(licenses::Verdict::Review)), ("unknown", unknown), ("skipped", list(skipped))]));
        }
        println!("{out}");
    } else {
        println!("{} dependencies checked against osv.dev, {} with known vulnerabilities", found.deps.len(), findings.len());
        for (f, v) in &flat {
            let ids = std::iter::once(v.id.as_str()).chain(v.aliases.iter().map(String::as_str)).collect::<Vec<_>>().join(" / ");
            let fixed = if v.fixed.is_empty() { String::new() } else { format!("\n         fixed in: {}", v.fixed.join(", ")) };
            println!("{:8} {}@{} ({})  {ids}\n         {}{fixed}", v.severity, f.dep.name, f.dep.version, f.dep.file, v.summary);
        }
        for u in &found.unchecked {
            println!("not checked: {u}");
        }
        if let Some((_, skipped)) = &lic {
            println!("licenses (deny list: {}): {denied} denied", deny.join(", "));
            for (l, v) in &verdicts {
                match (v, &l.license) {
                    (licenses::Verdict::Denied, Some(e)) => println!("DENIED   {}@{}  {e}", l.dep.name, l.dep.version),
                    (licenses::Verdict::Review, Some(e)) => println!("REVIEW   {}@{}  {e}  (parentheses: a person reads it)", l.dep.name, l.dep.version),
                    (_, None) => println!("license unknown: {}@{}", l.dep.name, l.dep.version),
                    _ => {}
                }
            }
            for u in skipped {
                println!("license not looked up: {u}");
            }
        } else {
            println!("Licenses are not checked (add --licenses). A version that is not pinned in a file is listed as not checked, never as safe.");
        }
    }
    let bad = denied > 0
        || flat.iter().any(|(_, v)| match fail_on.as_str() {
            "none" => false,
            "high" => deps::rank(&v.severity) <= 1,
            _ => true,
        });
    if !bad && fail_on != "none" && deps::nothing_checked(&found) {
        eprintln!("no dependency had a fixed version, so nothing was checked: that is not a pass (--fail-on none only lists)");
        return Ok(ExitCode::from(2));
    }
    Ok(ExitCode::from(u8::from(bad)))
}

fn research_code(root: &Path, mut a: Vec<String>) -> Result<ExitCode> {
    let usage = "usage: aisdlc research code index DIR... [--name NAME] | search WORDS [--repo R] [--limit N] | repos";
    if a.is_empty() {
        return fail(usage);
    }
    let sub = a.remove(0);
    let idx = code::Index::open(root)?;
    match sub.as_str() {
        "index" => {
            let name = take(&mut a, "--name")?;
            if a.is_empty() || (name.is_some() && a.len() > 1) {
                return fail("give one or more folders; --name works with a single folder");
            }
            for d in &a {
                let dir = Path::new(d).canonicalize().map_err(|e| Error(format!("cannot read {d}: {e}")))?;
                let repo = name.clone().or_else(|| dir.file_name().and_then(|n| n.to_str()).map(str::to_string)).unwrap_or_else(|| "repo".into());
                let (files, chunks) = idx.index_repo(&repo, &dir)?;
                println!("{repo}: {files} files, {chunks} chunks");
            }
        }
        "search" => {
            let repo = take(&mut a, "--repo")?;
            let limit = take(&mut a, "--limit")?.map_or(Ok(10), |n| n.parse().map_err(|_| Error("--limit needs a number".into())))?;
            if a.is_empty() {
                return fail(usage);
            }
            for h in idx.search(&a.join(" "), repo.as_deref(), limit)? {
                println!("{}:{}:{}  {}", h.repo, h.path, h.line, h.snippet);
            }
        }
        "repos" => {
            for (r, n) in idx.repos()? {
                println!("{r:24} {n} chunks");
            }
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}
