use super::*;
use crate::agents::schedule::Schedule;

const KEY: &[u8] = b"launcher-test-key-0123456789abcd";

fn run(dir: &Path, cmd: &str, args: &[&str]) -> String {
    let o = Command::new(cmd)
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@e.test")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@e.test")
        .output()
        .unwrap();
    assert!(o.status.success(), "{cmd} {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn repo(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("aisdlc-launch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src/a")).unwrap();
    run(&root, "git", &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("src/a/A.java"), "class A {}\n").unwrap();
    std::fs::write(root.join(".gitignore"), ".ai-sdlc/\n").unwrap();
    run(&root, "git", &["add", "-A"]);
    run(&root, "git", &["commit", "-q", "-m", "init"]);
    root
}

fn all_day() -> Config {
    Config { schedule: Schedule { workdays: [true; 7], start: 0, end: 86_399, offset: 0, ..Schedule::default() }, ..Config::default() }
}

fn sup(root: &Path, plan: &str) -> Supervisor {
    let mut fleet = Fleet::open(root, all_day()).unwrap();
    fleet.set_key(KEY.to_vec());
    for id in fleet.plan_import(&Json::parse(&format!(r#"{{"tasks":{plan}}}"#)).unwrap(), "leader").unwrap() {
        fleet.task_approve(&id, "Lương").unwrap();
    }
    let mut s = Supervisor::new(fleet, PathBuf::from("/usr/bin/aisdlc"));
    s.set_key(KEY.to_vec());
    s.leader_backoff = Duration::from_millis(0);
    s
}

#[cfg(unix)]
fn sh(s: &mut Supervisor, script: &str) {
    // the leader and the workers of these tests use the same fake "claude"
    for tool in ["claude", "codex"] {
        s.set_commands(tool, vec!["sh".into(), "-c".into(), script.into(), "sh".into(), "{prompt_file}".into()]);
    }
}

const ONE: &str = r#"[{"id":"A","req":"REQ-1","title":"Model","paths":["src/a"],"budget_minutes":1}]"#;

#[cfg(unix)]
fn wait_for(path: &Path) -> String {
    for _ in 0..100 {
        if let Ok(t) = std::fs::read_to_string(path) {
            if !t.is_empty() {
                return t;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{} never appeared", path.display());
}

#[test]
fn templates_and_commands() {
    let t = vec!["claude".to_string(), "-p".into(), "read {prompt_file} in {workdir}".into()];
    assert_eq!(render(&t, &[("prompt_file", "/p/h.md"), ("workdir", "/w")]), ["claude", "-p", "read /p/h.md in /w"]);
    let root = repo("cmds");
    std::fs::write(root.join(".ai-sdlc/project.json"), r#"{"agents":{"commands":{"codex":["mycodex","run","{prompt_file}"],"aider":["aider"]}}}"#).ok();
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    std::fs::write(root.join(".ai-sdlc/project.json"), r#"{"agents":{"commands":{"codex":["mycodex","run","{prompt_file}"],"aider":["aider"]}}}"#).unwrap();
    let c = commands(&root);
    assert_eq!(c.iter().find(|(t, _)| t == "codex").unwrap().1, ["mycodex", "run", "{prompt_file}"], "the project overrides the default");
    assert!(c.iter().any(|(t, _)| t == "aider") && c.iter().any(|(t, _)| t == "claude"));
}

#[test]
fn the_token_is_in_the_environment_never_on_a_command_line() {
    let cfg = mcp_config("/x/aisdlc", &["mcp".into(), "--root".into(), "/p".into()], "TOKEN123", "claude", "w1");
    let server = cfg;
    assert!(!server.get("args").unwrap().to_string().contains("TOKEN123"));
    assert_eq!(server.get("env").unwrap().get("AISDLC_TOKEN").and_then(Json::as_str), Some("TOKEN123"));
    for t in ["claude", "codex", "grok", "copilot"] {
        assert!(!default_command(t).iter().any(|a| a.contains("token")), "{t}");
    }
}

#[test]
fn the_handoff_states_scope_and_what_is_forbidden() {
    let root = repo("handoff");
    let s = sup(&root, ONE);
    let t = s.fleet.task("A").unwrap();
    let again = handoff(&Task { role: "implementer".into(), retries: 1, summary: "fix\n- null check in A.java:3".into(), ..t.clone() });
    assert!(again.contains("Review findings to fix (round 1)") && again.contains("A.java:3") && again.contains("lesson_propose"), "{again}");
    let text = handoff(&Task { role: "implementer".into(), branch: "feature/req-1-a".into(), ..t });
    assert!(!text.contains("Review findings"));
    for want in ["src/a", "feature/req-1-a", "Never push, merge, approve", "not permission", "`task_test`", "1 minutes"] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    let lead = leader_prompt(&Config::default());
    assert!(lead.contains("never edit code") && lead.contains("08:00-18:00") && lead.contains("cannot approve a plan"), "{lead}");
}

#[test]
fn every_default_command_is_filled_in_and_only_writers_may_write() {
    let root = repo("argv");
    let s = sup(&root, ONE);
    let runs = root.join(".ai-sdlc/runs/A");
    for tool in ["claude", "codex", "copilot"] {
        for (role, writes) in [("implementer", true), ("spec-writer", true), ("planner", false), ("reviewer", false), ("leader", false)] {
            let mut vars = s.prepare(tool, role, &runs, &root, "h", "TOKEN123", "w1").unwrap();
            vars.extend([("model", "m".to_string()), ("task", "A".to_string())]);
            let argv = render(&default_command(tool), &vars);
            assert!(!argv.iter().any(|a| a.contains("TOKEN123") || ["{mode}", "{allow}", "{sandbox}", "{settings}", "{run_dir}", "{exe}", "{root}", "{copilot_config}", "{copilot_allow}"].iter().any(|k| a.contains(k))), "{argv:?}");
            let line = argv.join(" ");
            assert_eq!(line.contains("acceptEdits") || line.contains("workspace-write") || line.contains("shell,write"), writes, "{tool} {role}: {line}");
        }
    }
    let copilot = Json::parse(&std::fs::read_to_string(runs.join("copilot.json")).unwrap()).unwrap();
    let server = copilot.get("mcpServers").unwrap().get("ai-sdlc").unwrap();
    assert_eq!(server.get("type").and_then(Json::as_str), Some("local"));
    let at = Launch { workdir: &root, token: "T", agent: "w1", task: "A", log: &runs.join("worker.log"), role: "implementer" };
    assert!(s.spawn("copilot", &[], &at).unwrap_err().contains("container only"), "never on the host");
    let settings = std::fs::read_to_string(runs.join("settings.json")).unwrap();
    let j = Json::parse(&settings).unwrap();
    assert!(settings.contains("guard tool") && settings.contains("\"onFailure\"") && j.get("hooks").is_some(), "{settings}");
}

#[test]
fn grok_gets_the_guard_as_files_and_a_foreign_file_stops_the_start() {
    let root = repo("grok");
    let dir = root.join(".ai-sdlc/work/A");
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    run(&root, "git", &["worktree", "add", "-q", "-b", "feature/a", &dir.to_string_lossy(), "HEAD"]);
    let (exe, args) = ("/usr/bin/aisdlc", "'mcp','--root','/p'");
    grok_files(&root, &dir, exe, args).unwrap();
    grok_files(&root, &dir, exe, args).unwrap();
    assert!(std::fs::read_to_string(dir.join(".cursor/hooks.json")).unwrap().contains("failClosed"));
    assert_eq!(run(&dir, "git", &["status", "--porcelain"]), "", "our files never count as the worker's change");
    std::fs::write(dir.join(".cursor/hooks.json"), "{}").unwrap();
    assert!(grok_files(&root, &dir, exe, args).unwrap_err().contains("guard enable"));
}

#[test]
fn a_credential_anywhere_in_the_git_folder_keeps_it_out_of_containers() {
    let root = repo("gitsecrets");
    assert!(shareable_git_dir(&root).is_ok());
    let token = "url = https://ci:not-a-real-value@git.example/x.git\n";
    let refused = |file: &str, body: String| {
        let path = root.join(".git").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let r = shareable_git_dir(&root);
        std::fs::remove_file(&path).unwrap();
        r.is_err()
    };
    assert!(refused("modules/lib/config", format!("[remote \"origin\"]\n{token}")), "a submodule's remote");
    assert!(refused("worktrees/w/config.worktree", format!("[remote \"o\"]\n{token}")));
    assert!(refused("credentials", "https://ci:not-a-real-value@git.example\n".into()), "a credential store");
    std::fs::write(root.join(".git/extra"), format!("[remote \"o\"]\n{token}")).unwrap();
    run(&root, "git", &["config", "include.path", "extra"]);
    assert!(shareable_git_dir(&root).is_err(), "an included file");
}

#[test]
fn a_contained_worker_sees_its_worktree_and_not_the_hub() {
    let root = repo("container");
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    std::fs::write(root.join(".ai-sdlc/project.json"), r#"{"agents":{"container":{"image":"worker:1","hub":"https://hub:8443"}}}"#).unwrap();
    assert!(container(&root).unwrap_err().contains("certs"), "half a description never means: run on the host");
    std::fs::write(root.join(".ai-sdlc/project.json"), r#"{"agents":{"container":{"image":"worker:1","hub":"https://hub:8443","certs":"/etc/aisdlc","env":["ANTHROPIC_API_KEY"]}}}"#).unwrap();
    let c = container(&root).unwrap().unwrap();
    let s = sup(&root, ONE);
    let runs = root.join(".ai-sdlc/runs/A");
    let dir = root.join(".ai-sdlc/work/A");
    let mut vars = s.prepare("claude", "implementer", &runs, &dir, "h", "TOKEN123", "w1").unwrap();
    vars.extend([("model", String::new()), ("task", "A".to_string())]);
    let inner = render(&default_command("claude"), &vars).join(" ");
    assert!(inner.contains("/run/aisdlc/mcp.json") && !inner.contains(&root.to_string_lossy().into_owned()), "{inner}");
    let mcp = std::fs::read_to_string(runs.join("mcp.json")).unwrap();
    assert!(mcp.contains("--connect") && mcp.contains("https://hub:8443"), "{mcp}");
    let argv = docker_argv(&c, &dir, &runs, "/srv/repo/.git", "aisdlc-w1", false, Some("1000:1000".into()));
    let line = argv.join(" ");
    for want in ["--cap-drop ALL", "--user 1000:1000", "/work/A:/work ", ".git:/work/.git:ro", "/etc/aisdlc:/run/certs:ro", "/srv/repo/.git:/srv/repo/.git:ro", "-e AISDLC_TOKEN ", "-e ANTHROPIC_API_KEY "] {
        assert!(line.contains(want), "{want}: {line}");
    }
    assert!(!line.contains("TOKEN123") && !line.contains("docker.sock") && !line.contains("--privileged"), "{line}");
    assert!(argv.iter().filter(|a| a.contains(":/")).all(|a| !a.starts_with(&format!("{}:", root.display()))), "the repository itself is not mounted");
    assert!(docker_argv(&c, &dir, &runs, "/g", "n", true, None).join(" ").contains("/work/A:/work:ro "), "a reviewer changes nothing");
    run(&root, "git", &["remote", "add", "origin", "https://ci:not-a-real-value@git.example/x.git"]);
    assert!(shareable_git_dir(&root).unwrap_err().contains("credential"));
    run(&root, "git", &["remote", "remove", "origin"]);
    assert!(shareable_git_dir(&root).is_ok());
    // a submodule may be called `logs`, and a reflog keeps the URL of an old pull
    let module = root.join(".git/modules/logs");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("config"), "[remote \"o\"]\n\turl = https://ci:not-a-real-value@git.example/x.git\n").unwrap();
    assert!(shareable_git_dir(&root).is_err());
    std::fs::remove_dir_all(root.join(".git/modules")).unwrap();
    let log = root.join(".git/logs/HEAD");
    let kept = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&log, format!("{kept}0 1 t <t@example.invalid> 1 +0000\tpull https://ci:not-a-real-value@git.example/x.git\n")).unwrap();
    assert!(shareable_git_dir(&root).is_err());
    std::fs::write(&log, kept).unwrap();
    for bad in ["http.https://git.example/.extraheader=x", "url.https://ci:not-real@git.example/.insteadof=https://git.example/", "remote.o.url=ssh://ci:not-real@git.example/x", "http.proxy=ci:not-real@proxy:8080"] {
        assert!(carries_secret(bad), "{bad}");
    }
    for fine in ["remote.o.url=ssh://git@git.example/x", "remote.o.url=https://git.example/x@y.git", "remote.o.url=git@git.example:x.git", "user.email=t@example.invalid"] {
        assert!(!carries_secret(fine), "{fine}");
    }
}

#[test]
fn the_cost_of_a_run_is_read_from_the_envelope_only() {
    assert_eq!(cost_usd(r#"warn\n{"type":"result","result":"\"total_cost_usd\": 0","total_cost_usd":0.4125,"x":1}"#), Some(0.4125));
    assert_eq!(cost_usd("no cost here"), None);
    assert_eq!(cost_usd(r#"{"total_cost_usd": -1}"#), None);
}

#[cfg(unix)]
mod processes {
    use super::*;

    #[test]
    fn nothing_new_starts_once_the_daily_budget_is_spent() {
        let root = repo("budget");
        let mut s = sup(&root, r#"[{"id":"A","req":"REQ-1","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"REQ-1","title":"b","paths":["src/b"],"budget_minutes":30}]"#);
        s.fleet.cfg.daily_budget_cents = 100;
        sh(&mut s, r#"echo '{"type":"result","total_cost_usd":1.25}'"#);
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        assert_eq!(s.round().unwrap().started, ["A"]);
        for _ in 0..100 {
            if s.round().unwrap().finished.contains(&"A".to_string()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(s.fleet.spent_today().unwrap() >= 125);
        s.fleet.task_assign("leader", "B", "implementer", "claude", "m").unwrap();
        let r = s.round().unwrap();
        assert!(r.started.is_empty() && !r.leader_started, "{r:?}");
    }

    #[test]
    fn a_worker_starts_in_its_own_worktree_with_a_token_for_its_task_only() {
        let root = repo("start");
        let mut s = sup(&root, ONE);
        // the same round starts the leader with the same fake tool: each writes its own files
        sh(&mut s, "case $AISDLC_TASK in A) who=worker;; *) who=leader;; esac; d=\"$AISDLC_ROOT/.ai-sdlc\"; pwd > \"$d/pwd.$who\"; cat \"$1\" > \"$d/handoff.$who\"; env > \"$d/env.tmp.$who\" && mv \"$d/env.tmp.$who\" \"$d/env.$who\"; sleep 30");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        let r = s.round().unwrap();
        assert_eq!(r.started, ["A"], "{r:?}");
        let t = s.fleet.task("A").unwrap();
        assert_eq!(t.status, "Claimed");
        let env = wait_for(&root.join(".ai-sdlc/env.worker"));
        let var = |k: &str| env.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(str::to_string);
        let token = var("AISDLC_TOKEN").expect("a token in the environment");
        let c = engine::verify(KEY, &token, s.fleet.now()).unwrap();
        assert_eq!((c.role.as_str(), c.task.as_str(), c.paths.clone()), ("implementer", "A", vec!["src/a".to_string()]));
        assert!(c.exp > s.fleet.now() + 60, "the token lives as long as the run may");
        assert!(r.leader_started, "{r:?}");
        let boss = wait_for(&root.join(".ai-sdlc/env.leader"));
        let theirs = boss.lines().find_map(|l| l.strip_prefix("AISDLC_TOKEN=")).expect("the leader has a token");
        assert_eq!(engine::verify(KEY, theirs, s.fleet.now()).unwrap().role, "leader");
        assert!(!env.contains(theirs), "a worker never sees the leader's token");
        assert_eq!((var("AISDLC_TOOL").as_deref(), var("AISDLC_TASK").as_deref()), (Some("claude"), Some("A")));
        let pwd = wait_for(&root.join(".ai-sdlc/pwd.worker"));
        assert!(pwd.trim().ends_with(".ai-sdlc/work/A"), "{pwd}");
        assert!(wait_for(&root.join(".ai-sdlc/handoff.worker")).contains("src/a"));
        assert_eq!(run(&root, "git", &["branch", "--list", "feature/req-1-a"]).trim_start_matches(['*', '+', ' ']), "feature/req-1-a");
        assert_eq!(run(&root.join(".ai-sdlc/work/A"), "git", &["branch", "--show-current"]), "feature/req-1-a");
        assert!(root.join(".ai-sdlc/work/A/src/a/A.java").exists(), "a full checkout");
        assert!(!root.join(".ai-sdlc/work/A/.mcp.json").exists(), "no token file inside the worktree");
        assert!(std::fs::read_to_string(root.join(".ai-sdlc/runs/A/mcp.json")).unwrap().contains("AISDLC_TOKEN"));
        assert_eq!(run(&root, "git", &["status", "--porcelain"]), "", "the main worktree is untouched");
        s.stop_all();
    }

    #[test]
    fn a_worker_that_exits_without_a_report_gives_the_task_back_at_once() {
        let root = repo("crash");
        let mut s = sup(&root, ONE);
        sh(&mut s, "exit 3");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let r = s.round().unwrap();
        assert_eq!(r.finished, ["A"], "{r:?}");
        assert_eq!(s.fleet.task("A").unwrap().status, "Ready", "no wait for the lease to run out");
        let st = s.fleet.q("SELECT status FROM run WHERE task = 'A'", &[]).unwrap();
        assert_eq!(st[0][0].as_str(), Some("crash"));
        assert!(s.running_tasks().is_empty());
    }

    #[test]
    fn a_paused_worker_is_not_killed_and_its_pause_does_not_eat_its_time_limit() {
        let root = repo("wpause");
        let mut s = sup(&root, ONE);
        s.minute = 1; // the limit of the task is one second here
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        assert_eq!(s.round().unwrap().started, ["A"]);
        let id = s.fleet.agents().unwrap().iter().find(|a| a[1].as_str() == Some("implementer")).map(|a| a[0].as_str().unwrap().to_string()).unwrap();
        s.fleet.agent_control(&id, "pause", "Lương").unwrap();
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(650));
            let r = s.round().unwrap();
            assert!(r.killed.is_empty(), "paused for longer than the limit, still alive: {r:?}");
        }
        s.fleet.agent_control(&id, "run", "Lương").unwrap();
        assert!(s.round().unwrap().killed.is_empty(), "the time spent paused was given back");
        std::thread::sleep(Duration::from_millis(2600));
        assert_eq!(s.round().unwrap().killed.len(), 1, "and the limit still works afterwards");
        s.stop_all();
    }

    #[test]
    fn w06_an_overrunning_worker_is_killed_and_the_second_overrun_blocks_the_task() {
        let root = repo("timeout");
        let mut s = sup(&root, ONE);
        s.minute = 1; // one "minute" of the time limit lasts one second here
        sh(&mut s, "sleep 60");
        for round in 1..=2 {
            s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
            assert_eq!(s.round().unwrap().started, ["A"], "round {round}");
            std::thread::sleep(Duration::from_millis(1300));
            let r = s.round().unwrap();
            assert_eq!(r.killed.len(), 1, "{r:?}");
            assert!(s.running_tasks().is_empty());
        }
        let t = s.fleet.task("A").unwrap();
        assert_eq!(t.status, "Blocked", "two timeouts in the same step");
        assert_eq!(s.fleet.human_open_questions().unwrap().len(), 1);
    }

    #[test]
    fn a_pause_lets_running_workers_finish_and_starts_nothing_new_until_unpaused() {
        let root = repo("pause");
        let mut s = sup(&root, r#"[{"id":"A","req":"R","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"R","title":"b","paths":["src/b"],"budget_minutes":30}]"#);
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        assert_eq!(s.round().unwrap().started, ["A"]);
        s.fleet.set_paused(true, "Lương").unwrap();
        s.fleet.task_assign("leader", "B", "implementer", "claude", "m").unwrap();
        let r = s.round().unwrap();
        assert!(r.killed.is_empty() && r.started.is_empty(), "paused is not stopped: {r:?}");
        assert_eq!(s.running_tasks(), ["A"], "the running worker keeps going");
        assert!(s.fleet.task_claim("w9", "implementer", "claude", "B").unwrap_err().contains("paused"));
        s.fleet.set_paused(false, "Lương").unwrap();
        assert_eq!(s.round().unwrap().started, ["B"]);
        s.stop_all();
    }

    #[test]
    fn a_stop_order_ends_every_worker_within_ten_seconds_and_nothing_starts_until_resumed() {
        let root = repo("stop");
        let mut s = sup(&root, r#"[{"id":"A","req":"R","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"R","title":"b","paths":["src/b"],"budget_minutes":30}]"#);
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.fleet.task_assign("leader", "B", "implementer", "claude", "m").unwrap();
        assert_eq!(s.round().unwrap().started.len(), 2);
        assert!(s.leader_running(), "the leader is started too");
        let began = Instant::now();
        s.fleet.set_stopped(true, "Lương").unwrap();
        let r = s.round().unwrap();
        assert_eq!(r.killed.len(), 3, "two workers and the leader: {r:?}");
        assert!(began.elapsed() < Duration::from_secs(10));
        assert!(s.running_tasks().is_empty() && !s.leader_running());
        assert_eq!(s.fleet.task("A").unwrap().status, "Ready");
        assert!(s.round().unwrap().started.is_empty(), "stopped means stopped");
        s.fleet.set_stopped(false, "Lương").unwrap();
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        assert_eq!(s.round().unwrap().started, ["A"]);
        s.stop_all();
    }

    #[test]
    fn stopping_one_agent_leaves_the_others() {
        let root = repo("stopone");
        let mut s = sup(&root, r#"[{"id":"A","req":"R","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"R","title":"b","paths":["src/b"],"budget_minutes":30}]"#);
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.fleet.task_assign("leader", "B", "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        let victim = s.fleet.task("A").unwrap().assignee;
        s.fleet.agent_control(&victim, "stop", "Lương").unwrap();
        let r = s.round().unwrap();
        assert_eq!(r.killed, [victim]);
        assert_eq!(s.running_tasks(), ["B"]);
        s.stop_all();
    }

    #[test]
    fn w11_a_dead_leader_is_replaced_and_a_live_one_is_not_duplicated() {
        let root = repo("leader");
        let mut s = sup(&root, ONE);
        sh(&mut s, "exit 0");
        assert!(s.round().unwrap().leader_started);
        std::thread::sleep(Duration::from_millis(300));
        let r = s.round().unwrap(); // the old one is reaped; a new one starts at once (backoff 0)
        assert!(r.leader_started, "{r:?}");
        sh(&mut s, "sleep 60");
        std::thread::sleep(Duration::from_millis(300));
        s.round().unwrap();
        s.round().unwrap();
        assert!(s.leader_running());
        assert!(!s.round().unwrap().leader_started, "one leader at a time");
        let leaders = s.fleet.agents().unwrap().iter().filter(|a| a[1].as_str() == Some("leader")).count();
        assert!(leaders >= 2, "each leader session is a new agent: {leaders}");
        assert!(s.fleet.reports(5).unwrap().iter().any(|r| r.kind == "hourly"), "and the hub reported meanwhile");
        s.stop_all();
    }

    #[test]
    fn no_leader_and_no_worker_outside_working_hours() {
        let root = repo("hours");
        let cfg = Config { schedule: Schedule { workdays: [false; 7], ..Schedule::default() }, ..Config::default() };
        let mut fleet = Fleet::open(&root, cfg).unwrap();
        fleet.set_key(KEY.to_vec());
        let mut s = Supervisor::new(fleet, PathBuf::from("/x"));
        s.set_key(KEY.to_vec());
        sh(&mut s, "sleep 60");
        assert_eq!(s.round().unwrap(), Round::default());
    }

    #[test]
    fn a_tool_that_cannot_start_gives_the_task_back() {
        let root = repo("nostart");
        let mut s = sup(&root, ONE);
        for tool in ["claude", "codex"] {
            s.set_commands(tool, vec!["/definitely/not/installed".into()]);
        }
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        let r = s.round().unwrap();
        assert!(r.started.is_empty(), "{r:?}");
        assert_eq!(s.fleet.task("A").unwrap().status, "Ready", "not stuck as Claimed");
        let denied: i64 = s.fleet.q("SELECT count(*) FROM audit WHERE action = 'worker.start' AND decision = 'deny'", &[]).unwrap()[0][0].as_i64().unwrap();
        assert_eq!(denied, 1, "the worker's start failure is audited");
        let leader_denied: i64 = s.fleet.q("SELECT count(*) FROM audit WHERE action = 'leader.start' AND decision = 'deny'", &[]).unwrap()[0][0].as_i64().unwrap();
        assert_eq!(leader_denied, 1, "and so is the leader's");
    }

    #[test]
    fn making_a_worktree_runs_no_checkout_hook_over_the_workers_files() {
        use std::os::unix::fs::PermissionsExt;
        let root = repo("hookless");
        let hook = root.join(".git/hooks/post-checkout");
        std::fs::write(&hook, "#!/bin/sh\ntouch ran-by-hook\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let s = sup(&root, ONE);
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        let task = s.fleet.task("A").unwrap();
        let dir = worktree(&root, &task).unwrap();
        worktree(&root, &task).unwrap(); // and again, over the existing branch
        assert!(!dir.join("ran-by-hook").exists());
    }

    #[test]
    fn a_review_runs_on_the_reviewed_branch_without_locking_it() {
        let root = repo("review");
        let mut s = sup(&root, ONE);
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        let w = s.fleet.task("A").unwrap().assignee;
        let wt = root.join(".ai-sdlc/work/A");
        std::fs::write(wt.join("src/a/A.java"), "class A { int x; }\n").unwrap();
        run(&wt, "git", &["commit", "-qam", "work"]);
        let sha = run(&wt, "git", &["rev-parse", "HEAD"]);
        s.fleet.task_report(&w, "A", &Json::parse(&format!(r#"{{"status":"done","summary":"s","commit":"{sha}"}}"#)).unwrap()).unwrap();
        // moved after the report: the review is still about what was reported
        std::fs::write(wt.join("src/a/A.java"), "class A { int later; }\n").unwrap();
        run(&wt, "git", &["commit", "-qam", "later"]);
        s.round().unwrap(); // the worker is still "running" (sleep); stop it so the review can start
        s.stop_all();
        s.round().unwrap();
        let r = s.fleet.task("A-review").unwrap();
        assert_eq!((r.status.as_str(), r.tool.as_str()), ("Claimed", "codex"), "the review went to the other tool");
        let rwt = root.join(".ai-sdlc/work/A-review");
        assert_eq!(run(&rwt, "git", &["rev-parse", "HEAD"]), sha, "the reviewer sees the committed work");
        assert_eq!(run(&rwt, "git", &["branch", "--show-current"]), "", "detached: the branch is not locked");
        s.stop_all();
    }

    #[test]
    fn a_process_that_lingers_after_the_task_left_it_is_not_a_timeout() {
        let root = repo("linger");
        let mut s = sup(&root, ONE);
        s.minute = 1; // the limit of the task is one second here
        sh(&mut s, "sleep 60");
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        let worker = s.fleet.task("A").unwrap().assignee;
        let q = s.fleet.ask(&worker, "A", "human", "which format?", &[], None).unwrap();
        s.fleet.committed("A").unwrap();
        s.fleet.wait_for_answer(&worker, "A", q).unwrap();
        std::thread::sleep(Duration::from_millis(1300));
        assert_eq!(s.round().unwrap().killed, [worker]);
        assert_eq!(s.fleet.q("SELECT status FROM run WHERE task = 'A'", &[]).unwrap()[0][0].as_str(), Some("ok"));
        std::fs::write(root.join(".ai-sdlc/work/A/src/a/A.java"), "class A { int y; }\n").unwrap();
        assert!(s.fleet.committed("A").unwrap_err().contains("commit your work"));
        s.fleet.human_answer(q, "ISO 8601", "Lương").unwrap();
        s.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        assert!(std::fs::read_to_string(root.join(".ai-sdlc/runs/A/handoff.md")).unwrap().contains("ISO 8601"));
        s.stop_all();
    }

    /// A worker and its reviewer on one task: commit in the worktree, the sandbox's verdict, report, approval.
    fn deliver(s: &mut Supervisor, root: &Path, id: &str, file: &str) {
        s.fleet.task_assign("leader", id, "implementer", "claude", "m").unwrap();
        s.round().unwrap();
        let worker = s.fleet.task(id).unwrap().assignee;
        let wt = root.join(".ai-sdlc/work").join(id);
        std::fs::create_dir_all(wt.join(file).parent().unwrap()).unwrap();
        std::fs::write(wt.join(file), "class X {}\n").unwrap();
        run(&wt, "git", &["add", "-A"]);
        run(&wt, "git", &["commit", "-qm", id]);
        let sha = run(&wt, "git", &["rev-parse", "HEAD"]);
        s.fleet.evidence_add(id, "test", "pass", &sha, "ok").unwrap();
        s.fleet.task_report(&worker, id, &Json::parse(&format!(r#"{{"status":"done","summary":"s","commit":"{}"}}"#, &sha[..9])).unwrap()).unwrap();
        s.stop_all();
        s.round().unwrap();
        let review = format!("{id}-review");
        let reviewer = s.fleet.task(&review).unwrap().assignee;
        s.fleet.task_report(&reviewer, &review, &Json::parse(r#"{"verdict":"approve","summary":"fine"}"#).unwrap()).unwrap();
        s.stop_all();
        assert_eq!(s.fleet.task(id).unwrap().status, "Verified");
    }

    #[test]
    fn w07_three_tasks_are_merged_checked_and_pushed_as_one_feature_branch() {
        let root = repo("w07");
        let remote = std::env::temp_dir().join(format!("aisdlc-launch-w07-remote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&remote);
        std::fs::create_dir_all(&remote).unwrap();
        run(&remote, "git", &["init", "-q", "--bare", "-b", "main"]);
        run(&root, "git", &["remote", "add", "origin", &remote.to_string_lossy()]);
        let mut s = sup(
            &root,
            r#"[{"id":"A","req":"REQ-1","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"REQ-1","title":"b","paths":["src/b"],"budget_minutes":30},{"id":"C","req":"REQ-1","title":"c","paths":["src/c"],"budget_minutes":30},{"id":"INT","req":"REQ-1","title":"merge","kind":"integrate","paths":[],"depends":["A","B","C"],"budget_minutes":30}]"#,
        );
        sh(&mut s, "sleep 60");
        for (id, file) in [("A", "src/a/New.java"), ("B", "src/b/B.java"), ("C", "src/c/C.java")] {
            deliver(&mut s, &root, id, file);
        }
        s.fleet.task_assign("leader", "INT", "integrator", "claude", "m").unwrap();
        s.round().unwrap();
        let who = s.fleet.task("INT").unwrap().assignee;
        let wt = root.join(".ai-sdlc/work/INT");
        let report = |s: &mut Supervisor| {
            let sha = run(&wt, "git", &["rev-parse", "HEAD"]);
            s.fleet.task_report(&who, "INT", &Json::parse(&format!(r#"{{"status":"done","summary":"merged","commit":"{sha}"}}"#)).unwrap())
        };
        assert!(report(&mut s).unwrap_err().contains("does not contain"), "done without merging");
        run(&wt, "git", &["merge", "-q", "--no-edit", "feature/req-1-a", "feature/req-1-b"]);
        assert!(report(&mut s).unwrap_err().contains("'C'"), "one branch left out");
        run(&wt, "git", &["merge", "-q", "--no-edit", "feature/req-1-c"]);
        assert!(report(&mut s).unwrap_err().contains("no sandbox evidence"), "the merged result was never tested");
        let merged = run(&wt, "git", &["rev-parse", "HEAD"]);
        s.fleet.evidence_add("INT", "test", "pass", &merged, "ok").unwrap();
        report(&mut s).unwrap();
        s.stop_all();
        assert_eq!(s.fleet.task("A").unwrap().status, "Integrated");
        s.fleet.ready_to_push("REQ-1").unwrap();
        run(&wt, "git", &["commit", "-q", "--allow-empty", "-m", "sneaked in"]);
        assert!(s.fleet.ready_to_push("REQ-1").unwrap_err().contains("changed after"));
        run(&wt, "git", &["reset", "-q", "--hard", &merged]);
        s.fleet.ready_to_push("REQ-1").unwrap();
        push_feature(&root, "REQ-1", "origin").unwrap();
        assert_eq!(s.fleet.mark_pushed("REQ-1").unwrap(), 4);
        let files = run(&remote, "git", &["ls-tree", "-r", "--name-only", "feature/req-1"]);
        for f in ["src/a/New.java", "src/b/B.java", "src/c/C.java"] {
            assert!(files.contains(f), "{files}");
        }
        assert_eq!(run(&remote, "git", &["branch", "--list", "main"]), "", "only the feature branch reached the server");
    }

    #[test]
    fn push_goes_to_the_feature_branch_only_and_marks_the_tasks() {
        let root = repo("push");
        let remote = std::env::temp_dir().join(format!("aisdlc-launch-remote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&remote);
        std::fs::create_dir_all(&remote).unwrap();
        run(&remote, "git", &["init", "-q", "--bare", "-b", "main"]);
        run(&root, "git", &["remote", "add", "origin", &remote.to_string_lossy()]);
        run(&root, "git", &["push", "-q", "origin", "main"]);
        assert!(push_feature(&root, "REQ-1", "origin").unwrap_err().contains("does not exist"));
        run(&root, "git", &["branch", "feature/req-1"]);
        let msg = push_feature(&root, "REQ-1", "origin").unwrap();
        assert!(msg.contains("feature/req-1") && msg.contains("merge request"), "{msg}");
        assert!(run(&remote, "git", &["branch", "--list", "feature/req-1"]).contains("feature/req-1"));
        assert_eq!(run(&remote, "git", &["rev-parse", "main"]), run(&root, "git", &["rev-parse", "main"]), "main on the server is untouched");
        assert!(push_feature(&root, "REQ-1", "nowhere").is_err());
    }
}
