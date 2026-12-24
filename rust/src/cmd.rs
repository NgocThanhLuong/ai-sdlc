//! Command line for the vault, the prompt guard, `run --secret` and `secrets check`.
use crate::sqlite::{Db, Error, Result};
use crate::util::today_days;
use crate::vault::{self, fail, Unlock, Vault};
use crate::{audit, clock, engine, guard, hooks, rules, runner, sandbox, scrub, secrets, tty};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct Opts {
    pos: Vec<String>,
    kind: Option<String>,
    env: Option<String>,
    allow: Option<Vec<String>>,
    rotate_by: Option<String>,
    apply: bool,
    format: String,
    secrets: Vec<String>,
    rest: Vec<String>,
    diff: bool,
    role: Option<String>,
    task: Option<String>,
    paths: Vec<String>,
    sub: Option<String>,
    perm: Option<String>,
    ttl: Option<i64>,
    sandbox: bool,
    dry_run: bool,
    image: Option<String>,
    deps: Option<String>,
    cpus: Option<String>,
    memory: Option<String>,
    timeout: Option<u64>,
    cache: Option<String>,
}

/// Flags that would carry a secret value on the command line are refused (SEC-02): shell history and
/// the process list would keep it.
const VALUE_FLAGS: &[&str] = &["--value", "--password", "--token", "--secret-value", "--passphrase"];

fn parse(args: &[&str]) -> Result<Opts> {
    let mut o = Opts { format: "claude".into(), ..Opts::default() };
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        let mut take = |what: &str| it.next().map(str::to_string).ok_or_else(|| Error(format!("{a} needs {what}")));
        match a {
            "--" => {
                o.rest = it.map(str::to_string).collect();
                break;
            }
            f if VALUE_FLAGS.contains(&f) => return fail("a secret value is never accepted on the command line: run 'aisdlc vault set <name>' and type or pipe the value (SEC-02)"),
            "--kind" => o.kind = Some(take("a value")?),
            "--env" => o.env = Some(take("a variable name")?),
            "--allow" => o.allow.get_or_insert_with(Vec::new).push(take("a command line")?),
            "--rotate-by" => o.rotate_by = Some(take("a date YYYY-MM-DD")?),
            "--format" => o.format = take("claude or grok")?,
            "--secret" => o.secrets.push(take("a secret name")?),
            "--apply" => o.apply = true,
            "--diff" => o.diff = true,
            "--sandbox" => o.sandbox = true,
            "--dry-run" => o.dry_run = true,
            "--image" => o.image = Some(take("an image name")?),
            "--deps" => o.deps = Some(take("a dependency command")?),
            "--cpus" => o.cpus = Some(take("a number")?),
            "--memory" => o.memory = Some(take("a size such as 2g")?),
            "--timeout" => o.timeout = Some(take("seconds")?.parse().map_err(|_| Error("--timeout needs seconds".into()))?),
            "--cache" => o.cache = Some(take("a path inside the container")?),
            "--role" => o.role = Some(take("a role")?),
            "--task" => o.task = Some(take("a task id")?),
            "--path" => o.paths.push(take("a path")?),
            "--sub" => o.sub = Some(take("a subject name")?),
            "--perm" => o.perm = Some(take("a permission")?),
            "--ttl" => o.ttl = Some(take("seconds")?.parse().map_err(|_| Error("--ttl needs a number of seconds".into()))?),
            f if f.starts_with("--") => return fail(format!("unknown option {f}")),
            p => o.pos.push(p.to_string()),
        }
    }
    Ok(o)
}

fn actor() -> String {
    std::env::var("AISDLC_ACTOR").unwrap_or_else(|_| "cli".into())
}

fn log(home: &Path, action: &str, target: &str, decision: &str, detail: &str) -> Result<()> {
    let db = Db::open(&home.join("audit.db"))?;
    db.exec_batch(audit::SCHEMA)?;
    audit::append(&db, &actor(), action, target, decision, detail)?;
    Ok(())
}

fn owner() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

fn one_name(o: &Opts) -> Result<&str> {
    match o.pos.as_slice() {
        [n] => Ok(n),
        _ => fail("exactly one secret name is expected (a value is never given on the command line)"),
    }
}

pub fn vault_cmd(args: &[&str]) -> Result<ExitCode> {
    let (sub, rest) = args.split_first().ok_or_else(|| Error("vault needs set|list|edit|delete|reveal|scrub".into()))?;
    let o = parse(rest)?;
    let home = vault::home()?;
    match *sub {
        "list" => {
            for m in vault::list_meta(&home)? {
                println!("{}\t{}\t{}\trotate-by {}\tlast used {}", m.name, m.kind, if m.env.is_empty() { "-" } else { &m.env }, if m.rotate_by.is_empty() { "-" } else { &m.rotate_by }, if m.last_used.is_empty() { "never" } else { &m.last_used });
            }
        }
        "set" => {
            let name = one_name(&o)?;
            let kind = o.kind.as_deref().unwrap_or("dev");
            // refuse before asking for the value, so a prod secret is never typed in
            if !matches!(kind, "test" | "dev") {
                return fail(format!("kind '{kind}' is refused: only 'test' or 'dev' secrets are stored (S4)"));
            }
            let value = tty::read_secret_line(&format!("Value for '{name}' (hidden):"))?;
            let rotate = o.rotate_by.clone().unwrap_or_else(|| clock::date_of_days(today_days() + 90));
            Vault::open(&home, &Unlock::from_env()?)?.set(name, &value, kind, o.env.as_deref().unwrap_or(""), o.allow.as_deref().unwrap_or(&[]), &rotate, &owner())?;
            log(&home, "vault.set", name, "allow", kind)?;
            println!("saved '{name}'; use it as secret:{name}");
        }
        "edit" => {
            let name = one_name(&o)?;
            Vault::open(&home, &Unlock::from_env()?)?.edit(name, o.env.as_deref(), o.allow.as_deref(), o.rotate_by.as_deref())?;
            log(&home, "vault.edit", name, "allow", "")?;
            println!("updated '{name}'");
        }
        "delete" => {
            let name = one_name(&o)?;
            let gone = Vault::open(&home, &Unlock::from_env()?)?.delete(name)?;
            log(&home, "vault.delete", name, if gone { "allow" } else { "noop" }, "")?;
            println!("{}", if gone { "deleted" } else { "no such secret" });
        }
        "reveal" => {
            let name = one_name(&o)?;
            if !tty::confirm(&format!("Type '{name}' to show its value on this screen:"), name) {
                log(&home, "vault.reveal", name, "deny", "no person at a console, or wrong confirmation")?;
                return fail("reveal needs a person at a console to confirm (SEC-11); it cannot be done from a script or an agent");
            }
            let v = Vault::open(&home, &Unlock::from_env()?)?.get(name)?;
            log(&home, "vault.reveal", name, "allow", "")?;
            println!("{v}");
        }
        "scrub" => {
            let dir = PathBuf::from(one_name(&o)?);
            let values = Vault::open(&home, &Unlock::from_env()?)?.all_values()?;
            let hits = scrub::scrub_dir(&dir, &values, false)?;
            for (f, n) in &hits {
                println!("{}\t{n} value(s)", f.display());
            }
            if hits.is_empty() {
                println!("no stored secret found under {}", dir.display());
            } else if !o.apply {
                println!("dry run: nothing was written. Add --apply to rewrite (originals are kept as .aisdlc-bak).");
            } else if tty::confirm(&format!("Rewrite {} file(s)? Type 'yes':", hits.len()), "yes") {
                scrub::scrub_dir(&dir, &values, true)?;
                log(&home, "vault.scrub", &dir.display().to_string(), "allow", &format!("{} files", hits.len()))?;
                println!("rewritten; backups saved next to each file");
            } else {
                return fail("--apply needs a person at a console to type 'yes'");
            }
        }
        other => return fail(format!("unknown vault command '{other}'")),
    }
    Ok(ExitCode::SUCCESS)
}

fn policy_here() -> Result<rules::Policy> {
    let cwd = std::env::current_dir().unwrap_or_default();
    rules::Policy::load(&cwd.join(".ai-sdlc").join("policy").join("policy.json")).map_err(Error)
}

fn stdin_text() -> String {
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    s
}

pub fn guard_cmd(args: &[&str]) -> Result<ExitCode> {
    let Some((sub, rest)) = args.split_first() else { return fail("guard needs: prompt | tool | git | scan | install-git-hooks") };
    match *sub {
        "prompt" => {
            let o = parse(rest)?;
            let input = stdin_text();
            let home = vault::home()?;
            let r = guard::prompt_hook(&input, &o.format, &home, Unlock::from_env());
            print!("{}", r.stdout);
            eprint!("{}", r.stderr);
            Ok(ExitCode::from(r.code as u8))
        }
        "tool" => {
            let _ = parse(rest)?;
            let home = vault::home()?;
            let v = hooks::tool_hook(&stdin_text(), &policy_here()?, &home, std::env::current_dir().unwrap_or_default());
            if v.allow {
                return Ok(ExitCode::SUCCESS);
            }
            eprintln!("ai-sdlc guard blocked this call: {}", v.reason);
            Ok(ExitCode::from(2))
        }
        "git" => {
            let home = vault::home()?;
            let repo = std::env::current_dir().unwrap_or_default();
            let policy = policy_here()?;
            let v = match rest.first().copied() {
                Some("pre-commit") => hooks::pre_commit(&repo, &policy, &home),
                Some("pre-push") => hooks::pre_push(&stdin_text(), &policy, &home),
                _ => return fail("usage: aisdlc guard git pre-commit|pre-push"),
            };
            if !v.allow {
                eprintln!("ai-sdlc guard: {}", v.reason);
            }
            Ok(ExitCode::from(u8::from(!v.allow)))
        }
        "install-git-hooks" => {
            let o = parse(rest)?;
            let repo = o.pos.first().map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            let exe = std::env::current_exe().map_err(|e| Error(format!("cannot find this program: {e}")))?;
            for h in hooks::install_git_hooks(&repo, &exe)? {
                println!("installed {h}");
            }
            Ok(ExitCode::SUCCESS)
        }
        "scan" => {
            let o = parse(rest)?;
            let findings = if o.diff {
                hooks::scan_diff(&stdin_text())
            } else if o.pos.is_empty() {
                return fail("usage: aisdlc guard scan --diff < patch   or   aisdlc guard scan <files...>");
            } else {
                let mut all = Vec::new();
                for f in &o.pos {
                    let text = std::fs::read_to_string(f).map_err(|e| Error(format!("cannot read {f}: {e}")))?;
                    all.extend(hooks::scan_text(f, &text));
                }
                all
            };
            findings.iter().for_each(|f| println!("{f}"));
            Ok(ExitCode::from(u8::from(!findings.is_empty())))
        }
        other => fail(format!("unknown guard command '{other}'")),
    }
}

pub(crate) fn hub_key(home: &Path) -> Result<Vec<u8>> {
    let path = home.join("hub.key");
    if let Ok(t) = std::fs::read_to_string(&path) {
        return crate::util::unhex(t.trim()).filter(|k| k.len() == 32).ok_or_else(|| Error(format!("{} is damaged", path.display())));
    }
    use chacha20poly1305::aead::rand_core::RngCore;
    let mut key = [0u8; 32];
    chacha20poly1305::aead::OsRng.fill_bytes(&mut key);
    std::fs::write(&path, crate::util::hex(&key)).map_err(|e| Error(format!("cannot write {}: {e}", path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(key.to_vec())
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `token issue` and `token check`: the token format and the permission decision of the hub, on the command line.
pub fn token_cmd(args: &[&str]) -> Result<ExitCode> {
    let Some((sub, rest)) = args.split_first() else { return fail("token needs issue|check") };
    let o = parse(rest)?;
    let home = vault::home()?;
    let key = hub_key(&home)?;
    match *sub {
        "issue" => {
            let role = o.role.clone().ok_or_else(|| Error("--role is required".into()))?;
            if role == "human" {
                return fail("tokens for people come from the console after a sign-in, not from this command");
            }
            let claims = engine::Claims { sub: o.sub.clone().unwrap_or_else(|| role.clone()), role, task: o.task.clone().ok_or_else(|| Error("--task is required".into()))?, paths: o.paths.clone(), exp: unix_now() + o.ttl.unwrap_or(engine::DEFAULT_TTL_SECS) };
            println!("{}", engine::issue(&key, &claims));
            Ok(ExitCode::SUCCESS)
        }
        "check" => {
            let token = one_name(&o)?;
            let perm = o.perm.as_deref().ok_or_else(|| Error("--perm is required".into()))?;
            let d = engine::decide(&key, Some(token), unix_now(), &engine::Request { perm, task: o.task.as_deref().unwrap_or(""), path: o.paths.first().map(String::as_str) });
            let allow = d == rules::Decision::Allow;
            hooks::log(&home, "hub", "policy.decide", perm, allow, &format!("{d:?}"));
            if let rules::Decision::Deny(why) = d {
                eprintln!("denied: {why}");
            }
            Ok(ExitCode::from(u8::from(!allow)))
        }
        other => fail(format!("unknown token command '{other}'")),
    }
}

pub fn run_cmd(args: &[&str]) -> Result<ExitCode> {
    let o = parse(args)?;
    if o.sandbox {
        return sandbox_cmd(&o);
    }
    if o.secrets.is_empty() || !o.pos.is_empty() {
        return fail("usage: aisdlc run --secret NAME [--secret NAME2] -- COMMAND ARGS");
    }
    let home = vault::home()?;
    let line = o.rest.join(" ");
    let vault = Vault::open(&home, &Unlock::from_env()?)?;
    match runner::run(&vault, &o.secrets, &o.rest) {
        Ok(out) => {
            for w in &out.warnings {
                eprintln!("warning: {w}");
            }
            // the command line is logged masked, in case a value was typed into it
            log(&home, "run", &o.secrets.join(","), "allow", &line.replace('\n', " "))?;
            print!("{}", out.stdout);
            eprint!("{}", out.stderr);
            Ok(ExitCode::from(out.code.clamp(0, 255) as u8))
        }
        Err(e) => {
            log(&home, "run", &o.secrets.join(","), "deny", &e.0)?;
            Err(e)
        }
    }
}

pub fn secrets_cmd(args: &[&str]) -> Result<ExitCode> {
    match args {
        ["check", file] => {
            let text = std::fs::read_to_string(file).map_err(|e| Error(format!("cannot read {file}: {e}")))?;
            let home = vault::home()?;
            let names = if home.join("vault.db").exists() { Some(vault::list_meta(&home)?) } else { None };
            let problems = secrets::check(&text, names.as_deref());
            if problems.is_empty() {
                println!("secrets.json OK{}", if names.is_none() { " (no vault on this machine: names not checked)" } else { "" });
                return Ok(ExitCode::SUCCESS);
            }
            problems.iter().for_each(|p| eprintln!("{p}"));
            Ok(ExitCode::from(1))
        }
        _ => fail("usage: aisdlc secrets check <path to secrets.json>"),
    }
}

fn sandbox_cmd(o: &Opts) -> Result<ExitCode> {
    if !o.secrets.is_empty() {
        return fail("a secret is not passed into the sandbox yet: run the secret-using step with --secret, outside the sandbox");
    }
    let root = std::env::current_dir().unwrap_or_default();
    let home = vault::home()?;
    let hub = std::env::var_os("AISDLC_ROOT").map(PathBuf::from).unwrap_or_else(|| root.clone());
    let plan = if o.task.is_some() {
        if !o.rest.is_empty() || o.image.is_some() || o.deps.is_some() || o.cache.is_some() {
            return fail("--task records evidence, so the command and image come from .ai-sdlc/project.json: pass only --task");
        }
        sandbox::task_plan(&hub)?
    } else {
        sandbox::TaskPlan {
            image: o.image.clone().or_else(|| sandbox::image_from_project(&root)).ok_or_else(|| Error("no image: pass --image or set sandbox.image in .ai-sdlc/project.json".into()))?,
            cmd: o.rest.clone(),
            deps: o.deps.as_deref().map(|d| d.split_whitespace().map(str::to_string).collect()).unwrap_or_default(),
            cache: o.cache.clone(),
        }
    };
    let image = plan.image.clone();
    let cmd = plan.cmd.clone();
    let spec = sandbox::Spec {
        image: plan.image,
        copy_dir: PathBuf::new(),
        deps: plan.deps,
        cmd: plan.cmd,
        cpus: o.cpus.clone().unwrap_or_else(|| "2".into()),
        memory: o.memory.clone().unwrap_or_else(|| "2g".into()),
        timeout: std::time::Duration::from_secs(o.timeout.unwrap_or(1800)),
        cache_path: plan.cache,
        // evidence: nothing an earlier run left in a cache may decide this one
        cache_scope: o.task.as_ref().map(|_| format!("-run-{}", crate::util::random_hex(8))).unwrap_or_default(),
    };
    if o.dry_run {
        let shown = sandbox::Spec { copy_dir: PathBuf::from("<copy of the worktree>"), ..sandbox::Spec { image: spec.image.clone(), copy_dir: PathBuf::new(), deps: spec.deps.clone(), cmd: spec.cmd.clone(), cpus: spec.cpus.clone(), memory: spec.memory.clone(), timeout: spec.timeout, cache_path: spec.cache_path.clone(), cache_scope: spec.cache_scope.clone() } };
        if !shown.deps.is_empty() {
            println!("docker {}", sandbox::docker_args(&shown, "aisdlc-deps", true, &shown.deps).join(" "));
        }
        println!("docker {}", sandbox::docker_args(&shown, "aisdlc-test", false, &shown.cmd).join(" "));
        return Ok(ExitCode::SUCCESS);
    }
    let work_root = home.join("sandbox");
    std::fs::create_dir_all(&work_root).map_err(|e| Error(format!("cannot create {}: {e}", work_root.display())))?;
    let out = match &o.task {
        // the checkout of the branch head goes into the container as it is, not through the copy that leaves things out
        Some(task) => {
            let (checkout, commit) = crate::agentscmd::pin_task(&hub, task, &work_root)?;
            sandbox::execute(sandbox::Spec { copy_dir: checkout, ..spec }, commit)?
        }
        None => sandbox::run(&root, &work_root, spec)?,
    };
    let evidence = out.evidence(&image, &cmd);
    eprintln!("{evidence}");
    log(&home, "sandbox.run", &image, if out.exit() == 0 { "allow" } else { "deny" }, &evidence)?;
    if let Some(task) = &o.task {
        if let Err(e) = crate::agentscmd::record_sandbox_evidence(&hub, task, &out.commit, out.exit() == 0, &evidence) {
            eprintln!("could not record the evidence for task {task}: {e}");
        }
    }
    Ok(ExitCode::from(out.exit().clamp(0, 255) as u8))
}

/// `--root DIR` (default: the current folder) for `hub` and `mcp`; every other word is returned in order.
fn root_and_rest(args: &[&str]) -> Result<(PathBuf, Vec<String>)> {
    let mut root = std::env::current_dir().unwrap_or_default();
    let mut rest = Vec::new();
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        if a == "--root" {
            root = PathBuf::from(it.next().ok_or_else(|| Error("--root needs a folder".into()))?);
        } else {
            rest.push(a.to_string());
        }
    }
    Ok((root, rest))
}

/// `hub` and `mcp` work on an installed project; a wrong folder must not get a stray `.ai-sdlc/state.db`.
fn require_project(root: &Path) -> Result<()> {
    if root.join(".ai-sdlc").is_dir() {
        Ok(())
    } else {
        fail(format!("{} has no .ai-sdlc folder: run from the project (or its linked context folder), or pass --root", root.display()))
    }
}

pub fn hub_cmd(args: &[&str]) -> Result<ExitCode> {
    if args == ["stop"] {
        let home = vault::home()?;
        rotate_hub_key(&home)?;
        log(&home, "hub.stop", "tokens", "allow", "signing key replaced")?;
        println!("every issued token is void now");
        return Ok(ExitCode::SUCCESS);
    }
    let (root, rest) = root_and_rest(args)?;
    require_project(&root)?;
    let hub = crate::hub::Hub::open(&root)?;
    match rest.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["status"] | ["index"] => {
            let rebuilt = hub.refresh()?;
            println!(
                "{} lessons, {} kb pages, {} incidents; search: {}{}",
                hub.count("lesson")?,
                hub.count("kb")?,
                hub.incidents()?,
                if hub.uses_fts() { "fts5" } else { "like" },
                if rebuilt { " (index rebuilt)" } else { "" }
            );
        }
        ["search", kind @ ("lesson" | "kb"), words @ ..] if !words.is_empty() => {
            for h in hub.search(kind, &words.join(" "), 10, false)? {
                println!("{} [{}] {}", h.id, h.status, h.title);
            }
        }
        _ => return fail("usage: aisdlc hub status|index [--root DIR]   or   aisdlc hub search lesson|kb <words>"),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn mcp_cmd(args: &[&str]) -> Result<ExitCode> {
    let (root, rest) = root_and_rest(args)?;
    // inside a worker's container: no project, no hub key, only a pipe to the hub
    if rest.first().is_some_and(|f| f == "--connect") {
        let (url, sync) = match &rest[1..] {
            [url] => (url, None),
            [url, flag, dir, start] if flag == "--sync" => (url, Some(crate::agents::job::Sync { dir: dir.into(), start: start.clone() })),
            _ => return fail("usage: aisdlc mcp --connect https://HUB:PORT [--sync DIR START]"),
        };
        let tls = crate::agents::job::hub_tls().map_err(Error)?;
        let token = std::env::var("AISDLC_TOKEN").map_err(|_| Error("AISDLC_TOKEN is not set".into()))?;
        crate::mcp::bridge(url, &token, &tls, sync.as_ref(), std::io::stdin().lock(), std::io::stdout()).map_err(Error)?;
        return Ok(ExitCode::SUCCESS);
    }
    let port: Option<u16> = match rest.as_slice() {
        [] => None,
        [flag, port] if *flag == "--http" => Some(port.parse().map_err(|_| Error("--http needs a port".into()))?),
        _ => return fail("usage: aisdlc mcp [--root DIR] [--http PORT | --connect https://HUB:PORT]"),
    };
    require_project(&root)?;
    let home = vault::home()?;
    // a launcher-started worker or leader passes its token; without one this is the plain project server
    let session = match std::env::var("AISDLC_TOKEN") {
        Ok(token) if !token.is_empty() => Some(crate::agents::tools::Session { token, key: hub_key(&home)?, tool: std::env::var("AISDLC_TOOL").unwrap_or_default() }),
        _ => None,
    };
    let mut ctx = crate::mcp::Ctx { session, root, home, python: None, actor: "mcp:client".into(), remote: false };
    if let Some(port) = port {
        let io = |e: std::io::Error| Error(e.to_string());
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(io)?;
        let key = crate::util::random_hex(32);
        let dir = ctx.root.join(".ai-sdlc");
        let ignore = dir.join(".gitignore");
        let current = std::fs::read_to_string(&ignore).unwrap_or_default();
        if !current.lines().any(|l| l == "mcp-http.key") {
            let newline = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
            std::fs::write(&ignore, format!("{current}{newline}mcp-http.key\n")).map_err(io)?;
        }
        let file = dir.join("mcp-http.key");
        crate::devcmd::write_private(&file, &key)?;
        println!("MCP on http://127.0.0.1:{}/mcp, send 'Authorization: Bearer <key>' with the key in {}", listener.local_addr().map_err(io)?.port(), file.display());
        crate::web::serve(listener, crate::mcp::http_handler(ctx, key), Default::default());
        return Ok(ExitCode::SUCCESS);
    }
    let stdin = std::io::stdin();
    crate::mcp::serve(&mut ctx, stdin.lock(), std::io::stdout().lock()).map_err(|e| Error(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

/// `hub stop`: replace the signing key, so every token issued so far fails its signature check.
pub(crate) fn rotate_hub_key(home: &Path) -> Result<()> {
    use chacha20poly1305::aead::rand_core::RngCore;
    let mut key = [0u8; 32];
    chacha20poly1305::aead::OsRng.fill_bytes(&mut key);
    let tmp = home.join("hub.key.new");
    std::fs::write(&tmp, crate::util::hex(&key)).map_err(|e| Error(format!("cannot write {}: {e}", tmp.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, home.join("hub.key")).map_err(|e| Error(format!("cannot replace hub.key: {e}")))
}

pub fn identity_cmd(args: &[&str]) -> Result<ExitCode> {
    match args {
        ["init", rest @ ..] => {
            let name = match rest {
                ["--name", n] => n.to_string(),
                [] => std::env::var("AISDLC_ACTOR").or_else(|_| std::env::var("USERNAME")).or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "owner".into()),
                _ => return fail("usage: aisdlc identity init [--name NAME]"),
            };
            let home = vault::home()?;
            let pin = match std::env::var("AISDLC_IDENTITY_PIN") {
                Ok(p) => p,
                Err(_) => {
                    let first = tty::read_secret_line("New PIN or passphrase (8 characters or more): ")?;
                    if tty::read_secret_line("Again: ")? != first {
                        return fail("the two entries differ");
                    }
                    first
                }
            };
            crate::identity::init(&home, &name, &pin)?;
            log(&home, "identity.init", &name, "allow", "")?;
            println!("identity created for {name}");
            Ok(ExitCode::SUCCESS)
        }
        _ => fail("usage: aisdlc identity init [--name NAME]"),
    }
}

/// `console` and `kb serve`: `[--root DIR] [--port N]`.
pub fn serve_cmd(args: &[&str], mode: crate::console::Mode) -> Result<ExitCode> {
    let mut port = 7788u16;
    let mut plain = Vec::new();
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        if a == "--port" {
            port = it.next().and_then(|p| p.parse().ok()).ok_or_else(|| Error("--port needs a number".into()))?;
        } else {
            plain.push(a);
        }
    }
    let (root, rest) = root_and_rest(&plain)?;
    if !rest.is_empty() {
        return fail("usage: aisdlc console|kb serve [--root DIR] [--port N]");
    }
    require_project(&root)?;
    let home = vault::home()?;
    if !crate::identity::exists(&home) {
        return fail("no identity yet: run 'aisdlc identity init' first");
    }
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| Error(format!("cannot listen on 127.0.0.1:{port}: {e}")))?;
    let port = listener.local_addr().map_err(|e| Error(e.to_string()))?.port();
    let app = std::sync::Arc::new(crate::console::App::new(root, home, mode, port));
    println!("ai-sdlc {} at http://127.0.0.1:{port}/  (Ctrl+C to stop)", if mode == crate::console::Mode::Kb { "knowledge base" } else { "console" });
    crate::web::serve(listener, std::sync::Arc::new(move |r| app.handle(r)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    Ok(ExitCode::SUCCESS)
}
