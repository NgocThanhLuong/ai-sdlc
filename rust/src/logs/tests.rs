use super::*;

const NOW: &str = "2026-12-23T10:00:00.000Z";

fn store(name: &str) -> Store {
    let p = std::env::temp_dir().join(format!("aisdlc-logs-{name}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&p);
    Store::open_at(&p).unwrap()
}

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_docker_line_with_json_is_split_into_fields() {
    let e = parse_line("oss-incident", r#"2026-12-23T09:15:30.123456789Z {"level":"ERROR","message":"payment failed","trace_id":"abc123def456","service":"x"}"#, NOW);
    assert_eq!((e.ts.as_str(), e.level.as_str(), e.message.as_str(), e.trace_id.as_str()), ("2026-12-23T09:15:30.123Z", "error", "payment failed", "abc123def456"));
    let e = parse_line("c", r#"2026-12-23T09:15:30Z {"severity":"WARNING","msg":"slow","mdc":{"traceId":"t-9988776"}}"#, NOW);
    assert_eq!((e.level.as_str(), e.message.as_str(), e.trace_id.as_str()), ("warn", "slow", "t-9988776"));
    let e = parse_line("c", r#"{"lvl":"debug","log":"x","x_request_id":12345678}"#, NOW);
    assert_eq!((e.ts.as_str(), e.level.as_str(), e.trace_id.as_str()), (NOW, "debug", "12345678"), "no docker time: the arrival time");
}

#[test]
fn plain_text_lines_get_a_guessed_level_and_a_trace_id() {
    let e = parse_line("c", "2026-12-23T09:00:00.000Z 2026-12-23 ERROR [trace_id=4bf92f3577b34da6] Connection refused", NOW);
    assert_eq!((e.level.as_str(), e.trace_id.as_str()), ("error", "4bf92f3577b34da6"));
    assert_eq!(parse_line("c", "level=warn msg=\"disk almost full\"", NOW).level, "warn");
    assert_eq!(parse_line("c", "just a line", NOW).level, "info");
    assert_eq!(parse_line("c", "Traceback (most recent call last):", NOW).level, "error");
    assert_eq!(parse_line("c", r#"{"not json at all"#, NOW).message, r#"{"not json at all"#);
    assert_eq!(parse_line("c", "request_id: ab12", NOW).trace_id, "", "too short to be an id");
}

#[test]
fn secrets_are_masked_before_storage() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let e = parse_line("c", &format!(r#"{{"level":"info","message":"login with {token} ok"}}"#), NOW);
    assert!(!e.message.contains(&token[..10]) && !e.raw.contains(&token[..10]), "{e:?}");
    assert!(e.message.contains("login with *** ok"));
}

#[test]
fn stack_trace_lines_fold_into_the_entry_before() {
    let batch = parse_batch(
        "c",
        &lines(&["2026-12-23T09:00:00.000Z java.lang.IllegalStateException: boom", "2026-12-23T09:00:00.001Z \tat com.x.A.run(A.java:1)", "\tat com.x.B.run(B.java:2)", "Caused by: java.io.IOException: disk", "2026-12-23T09:00:01.000Z next event", ""]),
        NOW,
    );
    assert_eq!(batch.len(), 2);
    assert!(batch[0].message.contains("boom\n\tat com.x.A.run") && batch[0].message.contains("Caused by: java.io.IOException"), "{:?}", batch[0].message);
    assert_eq!(batch[0].level, "error", "the level follows the trace");
    assert_eq!(batch[1].message, "next event");
}

#[test]
fn fingerprints_ignore_ids_numbers_and_case() {
    let a = fingerprint("Timeout after 3021 ms calling order 8f14e45f-ceea-467a-9a3e-0e3a0c5a1b2c for user 42");
    let b = fingerprint("TIMEOUT after 15 ms calling order 11111111-2222-3333-4444-555555555555 for user 7");
    assert_eq!(a, b, "{a}");
    assert_ne!(fingerprint("disk full"), fingerprint("disk empty"));
    assert_eq!(fingerprint("added deadbeef cafe"), "added deadbeef cafe", "words that are only letters stay");
    assert_eq!(fingerprint("host 10.0.0.5 down"), "host #.#.#.# down");
    assert_eq!(fingerprint("user42 failed"), "user42 failed");
    assert!(fingerprint(&"x".repeat(500)).len() <= 120);
    assert_eq!(fingerprint(""), "");
}

fn sample(s: &Store) {
    let rows = [
        ("2026-12-23T09:00:00.000Z", "gateway", "info", "GET /orders 200", "tr-0001aaaa"),
        ("2026-12-23T09:00:00.100Z", "orders", "info", "loading order 77", "tr-0001aaaa"),
        ("2026-12-23T09:00:00.200Z", "payments", "error", "Timeout after 3000 ms calling bank", "tr-0001aaaa"),
        ("2026-12-23T09:05:00.000Z", "payments", "error", "Timeout after 5000 ms calling bank", "tr-0002bbbb"),
        ("2026-12-23T09:06:00.000Z", "orders", "warn", "slow query 900 ms", ""),
        ("2026-12-23T09:07:00.000Z", "gateway", "error", "upstream connect error", "tr-0002bbbb"),
    ];
    let entries: Vec<Entry> = rows.iter().map(|(ts, c, l, m, t)| Entry { ts: ts.to_string(), container: c.to_string(), level: l.to_string(), message: m.to_string(), trace_id: t.to_string(), raw: m.to_string() }).collect();
    s.insert_all(&entries).unwrap();
}

#[test]
fn search_filters_combine() {
    let s = store("search");
    sample(&s);
    let q = |f: &dyn Fn(&mut Query)| {
        let mut q = Query::default();
        f(&mut q);
        s.search(&q).unwrap().iter().map(|r| r.entry.message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(q(&|q| q.text = vec!["TIMEOUT".into(), "bank".into()]).len(), 2, "all words, any case");
    assert_eq!(q(&|q| q.container = Some("orders".into())).len(), 2);
    assert_eq!(q(&|q| q.level = Some("ERR".into())).len(), 3, "the level name is normalised");
    assert_eq!(q(&|q| q.trace = Some("tr-0002bbbb".into())).len(), 2);
    assert_eq!(q(&|q| q.since = Some("2026-12-23T09:05:30.000Z".into())).len(), 2);
    assert_eq!(q(&|q| q.limit = 2).len(), 2);
    assert_eq!(q(&|q| q.text = vec!["100%".into()]).len(), 0, "a % in the search is not a wildcard");
    assert_eq!(q(&|q| q.text = vec!["' OR 1=1 --".into()]).len(), 0, "text is bound, never spliced");
    let newest = s.search(&Query::default()).unwrap();
    assert_eq!(newest[0].entry.message, "upstream connect error", "newest first");
    let after = s.search(&Query { after_id: Some(newest[0].id - 2), ..Query::default() }).unwrap();
    assert_eq!(after.iter().map(|r| r.entry.message.as_str()).collect::<Vec<_>>(), ["slow query 900 ms", "upstream connect error"], "following: oldest first");
}

#[test]
fn a_trace_reads_across_services_in_time_order() {
    let s = store("trace");
    sample(&s);
    let t = s.trace("tr-0001aaaa").unwrap();
    assert_eq!(t.iter().map(|r| r.entry.container.as_str()).collect::<Vec<_>>(), ["gateway", "orders", "payments"]);
    assert!(s.trace("nope").unwrap().is_empty());
}

#[test]
fn errors_group_by_fingerprint() {
    let s = store("errors");
    sample(&s);
    let g = s.errors("2026-12-23T00:00:00.000Z").unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].count, g[0].containers.as_str()), (2, "payments"), "the two timeouts are one problem: {g:?}");
    assert!(g[0].example.starts_with("Timeout after 5000"), "the example is the latest: {}", g[0].example);
    assert!(s.errors("2030-01-01T00:00:00.000Z").unwrap().is_empty());
}

#[test]
fn retention_by_age_and_by_count() {
    let s = store("purge");
    sample(&s);
    assert_eq!(s.purge("2026-12-23T09:05:30.000Z", 1000).unwrap(), 4);
    assert_eq!(s.count().unwrap(), 2);
    sample(&s);
    assert_eq!(s.count().unwrap(), 8);
    s.purge("1970-01-01T00:00:00.000Z", 3).unwrap();
    assert_eq!(s.count().unwrap(), 3, "only the newest rows stay");
    assert_eq!(s.containers().unwrap().iter().map(|(_, n)| n).sum::<i64>(), 3);
}

#[test]
fn durations() {
    assert_eq!(parse_duration("90s").unwrap(), 90);
    assert_eq!(parse_duration("10m").unwrap(), 600);
    assert_eq!(parse_duration("2h").unwrap(), 7200);
    assert_eq!(parse_duration("1d").unwrap(), 86_400);
    for bad in ["", "m", "10", "10x", "-", "1.5h"] {
        assert!(parse_duration(bad).is_err(), "{bad}");
    }
}

#[cfg(unix)]
mod collector {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A `docker` that answers `ps` and `logs` from files, so no container is needed.
    fn fake_docker(name: &str, containers: &[(&str, &str)]) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("aisdlc-fakedocker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut script = String::from("#!/bin/sh\ncase \"$1\" in\nps) ");
        script.push_str(&format!("printf '{}'; ;;\n", containers.iter().map(|(n, _)| format!("{n}\\n")).collect::<String>()));
        script.push_str("logs) for last; do :; done\n  cat \"$(dirname \"$0\")/$last.log\" ;;\nesac\n");
        for (n, text) in containers {
            std::fs::write(dir.join(format!("{n}.log")), text).unwrap();
        }
        let path = dir.join("docker");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let program = path.to_string_lossy().into_owned();
        (dir, program)
    }

    fn root(name: &str) -> std::path::PathBuf {
        let r = std::env::temp_dir().join(format!("aisdlc-logroot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join(".ai-sdlc")).unwrap();
        r
    }

    fn run(root: &Path, docker: &str, prefixes: &[&str]) -> usize {
        let prefixes: Vec<String> = prefixes.iter().map(|s| s.to_string()).collect();
        collect(root, &Collect { docker, ssh: None, prefixes: &prefixes, since: "1h", follow: false, max_age_secs: 10 * 365 * 86_400, max_rows: 100_000 }, &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn five_containers_are_gathered_and_found_by_trace_id() {
        let logs: Vec<(String, String)> = (1..=5)
            .map(|n| {
                let name = format!("oss-svc{n}");
                let text = format!(
                    "2026-12-23T09:00:0{n}.000000000Z {{\"level\":\"info\",\"message\":\"step {n}\",\"trace_id\":\"trace-abcdef01\"}}\n2026-12-23T09:00:0{n}.500000000Z plain line {n}\n"
                );
                (name, text)
            })
            .collect();
        let refs: Vec<(&str, &str)> = logs.iter().map(|(a, b)| (a.as_str(), b.as_str())).chain([("kong-gw", "2026-12-23T09:00:09.000Z not mine\n")]).collect();
        let (_dir, docker) = fake_docker("five", &refs);
        let root = root("five");
        assert_eq!(run(&root, &docker, &["oss"]), 10, "kong-gw is outside the prefix");
        let store = Store::open(&root).unwrap();
        let t = store.trace("trace-abcdef01").unwrap();
        assert_eq!(t.iter().map(|r| r.entry.container.as_str()).collect::<Vec<_>>(), ["oss-svc1", "oss-svc2", "oss-svc3", "oss-svc4", "oss-svc5"]);
        assert_eq!(store.containers().unwrap().len(), 5);
        assert!(std::fs::read_to_string(root.join(".ai-sdlc/.gitignore")).unwrap().contains("logs.db"));
    }

    #[test]
    fn a_second_run_does_not_store_the_same_lines_again() {
        let (_dir, docker) = fake_docker("again", &[("app", "2026-12-23T09:00:01.000Z one\n2026-12-23T09:00:02.000Z two\n")]);
        let root = root("again");
        assert_eq!(run(&root, &docker, &[]), 2);
        assert_eq!(run(&root, &docker, &[]), 0, "nothing new");
        std::fs::write(_dir.join("app.log"), "2026-12-23T09:00:01.000Z one\n2026-12-23T09:00:02.000Z two\n2026-12-23T09:00:03.000Z three\n").unwrap();
        assert_eq!(run(&root, &docker, &[]), 1);
        assert_eq!(Store::open(&root).unwrap().count().unwrap(), 3);
    }

    #[test]
    fn a_missing_docker_is_an_error_and_old_lines_are_purged() {
        let root = root("nodocker");
        let err = collect(&root, &Collect { docker: "/nonexistent/docker", ssh: None, prefixes: &[], since: "1h", follow: false, max_age_secs: 60, max_rows: 10 }, &AtomicBool::new(false)).unwrap_err();
        assert!(err.to_string().contains("cannot run"), "{err}");
        let (_dir, docker) = fake_docker("old", &[("app", "2020-01-01T00:00:00.000Z ancient\n")]);
        let prefixes: Vec<String> = vec![];
        let n = collect(&root, &Collect { docker: &docker, ssh: None, prefixes: &prefixes, since: "1h", follow: false, max_age_secs: 3600, max_rows: 100 }, &AtomicBool::new(false)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(Store::open(&root).unwrap().count().unwrap(), 0, "past the retention, so purged at the end of the run");
    }
}

#[test]
fn ssh_passes_only_words_the_remote_shell_cannot_read_as_syntax() {
    let c = docker_command("docker", Some("dev@10.0.0.5")).unwrap();
    let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["-o", "BatchMode=yes", "--", "dev@10.0.0.5", "docker"]);
    for bad in ["-oProxyCommand=x", "host;id", "host x", "$(id)", "", "a:b"] {
        assert!(docker_command("docker", Some(bad)).is_err(), "{bad}");
    }
    assert!(remote_safe("2026-12-23T09:00:01.000Z") && remote_safe("app_1") && !remote_safe("app`id`") && !remote_safe("-f"));
}
