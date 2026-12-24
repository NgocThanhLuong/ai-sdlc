use super::*;
use std::process::Command;

fn project(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("aisdlc-toolbox-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn call(root: &Path, name: &str, args: &[(&str, &str)]) -> Result<String, String> {
    run(root, name, &args.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>())
}

fn ok(root: &Path, name: &str, args: &[(&str, &str)]) -> String {
    call(root, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn every_tool_is_described_and_no_two_share_a_name() {
    let mut names: Vec<&str> = all().map(|t| t.name).collect();
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), total, "a name is used twice");
    assert!(total >= 60, "{total}");
    for t in all() {
        assert!(!t.title.is_empty() && t.help.len() > 20 && t.about.len() > 10, "{} needs a title, help and about", t.name);
        for forbidden in ["approve", "unlock", "policy", "token", "vault", "reveal", "merge", "exec", "run"] {
            assert!(!t.name.contains(forbidden), "{} must not contain {forbidden}", t.name);
        }
        for f in t.fields {
            assert!(!f.label.is_empty(), "{}.{} needs a label", t.name, f.name);
            assert!(!f.required || !f.example.is_empty(), "{}.{} is required and needs an example", t.name, f.name);
        }
    }
}

/// What the "fill the example" button sends must not be refused as a bad argument.
#[test]
fn the_examples_are_accepted_and_nothing_panics() {
    let root = project("examples");
    put(&root, "README.md", "# Title\n");
    for t in all() {
        let given: Vec<(String, String)> = t.fields.iter().filter(|f| !f.example.is_empty()).map(|f| (f.name.to_string(), f.example.to_string())).collect();
        if let Err(e) = run(&root, t.name, &given) {
            assert!(!e.contains("has no argument") && !e.contains("must be a whole number") && !e.contains("must be one of"), "{}: {e}", t.name);
        }
        // an empty call is an error or an answer, never a panic
        let _ = run(&root, t.name, &[]);
        assert!(schema(t).to_string().contains("properties"));
    }
}

#[test]
fn arguments_are_checked() {
    let root = project("args");
    assert!(call(&root, "nope", &[]).unwrap_err().contains("no tool"));
    assert!(call(&root, "file_grep", &[]).unwrap_err().contains("'text' is required"));
    assert!(call(&root, "file_grep", &[("text", "a"), ("shell", "x")]).unwrap_err().contains("no argument"));
    assert!(call(&root, "file_tree", &[("depth", "99")]).unwrap_err().contains("from 1 to 10"));
    assert!(call(&root, "text_encode", &[("operation", "rot13")]).unwrap_err().contains("one of"));
}

#[test]
fn files_stay_inside_the_project_and_secrets_stay_hidden() {
    let root = project("inside");
    let secret = concat!("ghp_", "0123456789abcdef0123456789abcdef0123");
    put(&root, "src/app.py", &format!("KEY = '{secret}'\nprint('hello')\n"));
    put(&root, ".env", "PASSWORD=hunter2hunter2\n");
    put(&root, "node_modules/x.js", "hello\n");
    let tree = ok(&root, "file_tree", &[]);
    assert!(tree.contains("app.py") && !tree.contains(".env") && !tree.contains("node_modules"), "{tree}");
    let found = ok(&root, "file_grep", &[("text", "KEY")]);
    assert!(found.contains("src/app.py:1") && found.contains("***") && !found.contains(secret), "{found}");
    let scan = ok(&root, "security_secret_scan", &[]);
    assert!(scan.contains("src/app.py:1") && !scan.contains(secret), "{scan}");
    for path in ["../x", "/etc/hosts", ".env"] {
        assert!(call(&root, "file_read", &[("path", path)]).is_err(), "{path}");
    }
    assert!(ok(&root, "file_read", &[("path", "src/app.py"), ("start", "2")]).contains("print('hello')"));
    assert!(ok(&root, "file_find", &[("pattern", "*.PY")]).contains("src/app.py"));
}

#[test]
fn git_reads_history_and_never_shows_a_committed_env_file() {
    let root = project("git");
    let git = |args: &[&str]| {
        let done = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).current_dir(&root).env_remove("GIT_DIR").output().unwrap();
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    };
    git(&["init", "-q", "-b", "main"]);
    put(&root, "a.txt", "one\n");
    put(&root, ".env", "PASSWORD=committed-by-mistake\n");
    git(&["add", "-A", "-f"]);
    git(&["commit", "-qm", "first"]);
    put(&root, "a.txt", "two\n");
    put(&root, ".env", "PASSWORD=changed-by-mistake\n");
    assert!(ok(&root, "git_status", &[]).contains("a.txt"));
    assert!(ok(&root, "git_log", &[]).contains("first"));
    let diff = ok(&root, "git_diff", &[]);
    assert!(diff.contains("+two") && !diff.contains("mistake"), "{diff}");
    let show = ok(&root, "git_show", &[]);
    assert!(show.contains("+one") && !show.contains("mistake"), "{show}");
    assert!(ok(&root, "git_blame", &[("path", "a.txt")]).contains("two"));
    assert!(ok(&root, "git_branches", &[]).contains("main"));
    assert!(ok(&root, "git_hotspots", &[]).contains("a.txt"));
    // no option injection, no `<rev>:<file>`
    for bad in ["--output=/tmp/x", "HEAD:.env", "-p"] {
        assert!(call(&root, "git_show", &[("commit", bad)]).is_err(), "{bad}");
        assert!(call(&root, "git_diff", &[("base", bad)]).is_err(), "{bad}");
    }
    assert!(call(&root, "git_diff", &[("path", ".env")]).is_err());
    assert!(call(&root, "git_log", &[("path", "../..")]).is_err());
}

#[test]
fn quality_tools_point_at_the_right_lines() {
    let root = project("quality");
    let body: String = (0..30).map(|i| format!("    let value_{i} = compute(value_{i});\n")).collect();
    put(&root, "src/big.rs", &format!("fn small() {{\n    ok();\n}}\n\nfn big() {{\n{body}}}\n"));
    put(&root, "src/copy.rs", &format!("fn other() {{\n{body}}}\n"));
    put(&root, "src/deep.py", "def a():\n    if x:\n        for y in z:\n            if y:\n                while y:\n                    if y:\n                        go()\n");
    put(&root, "tests/test_big.py", "def test_big():\n    pass\n");
    put(&root, "src/env.js", "const a = process.env.API_URL; const b = process.env.PORT;\n");
    put(&root, ".env.example", "PORT=1\nOLD_NAME=2\n");
    let long = ok(&root, "code_long_functions", &[("lines", "20")]);
    assert!(long.contains("src/big.rs:5  big") && !long.contains("small"), "{long}");
    assert!(ok(&root, "code_deep_nesting", &[]).contains("src/deep.py"));
    let dup = ok(&root, "code_duplicates", &[]);
    assert!(dup.contains("src/big.rs") && dup.contains("src/copy.rs"), "{dup}");
    let env = ok(&root, "code_env_usage", &[]);
    assert!(env.contains("API_URL  (đọc ở src/env.js:1)") && env.contains("OLD_NAME") && !env.contains("  PORT  ("), "{env}");
    let untested = ok(&root, "code_untested", &[]);
    assert!(untested.contains("src/copy.rs") && !untested.contains("src/big.rs"), "{untested}");
}

#[test]
fn api_tools_read_routes_and_compare_specs() {
    let root = project("api");
    put(&root, "src/UserController.java", "@RestController\npublic class UserController {\n  @GetMapping(\"/users/{id}\")\n  public User get() {}\n}\n");
    put(&root, "web/app.js", "app.post('/orders', create)\nconst x = map.get('key')\n");
    put(&root, "svc/main.py", "@app.route(\"/health\", methods=[\"HEAD\"])\ndef health():\n    pass\n");
    let routes = ok(&root, "api_routes", &[]);
    for want in ["GET     /users/{id}", "POST    /orders", "HEAD    /health"] {
        assert!(routes.contains(want), "{want}: {routes}");
    }
    assert!(!routes.contains("key"), "{routes}");
    assert!(ok(&root, "api_spring_beans", &[]).contains("@RestController"));
    put(&root, "old.yaml", "openapi: 3.0.0\npaths:\n  /a:\n    get:\n      responses:\n        '200':\n          description: ok\n  /b:\n    get:\n      responses:\n        '200':\n          description: ok\n");
    put(&root, "new.yaml", "openapi: 3.0.0\npaths:\n  /a:\n    get:\n      parameters:\n        - name: q\n          in: query\n          required: true\n      responses:\n        '200':\n          description: ok\n");
    assert!(ok(&root, "openapi_list", &[("path", "old.yaml")]).contains("2 thao tác"));
    let diff = ok(&root, "openapi_diff", &[("old", "old.yaml"), ("new", "new.yaml")]);
    assert!(diff.contains("đã bỏ GET /b") && diff.contains("q (query) giờ bắt buộc"), "{diff}");
    assert!(ok(&root, "http_status", &[("code", "429")]).contains("Too Many Requests"));
}

#[test]
fn database_and_infra_checks_find_the_usual_mistakes() {
    let root = project("infra");
    let sql = ok(&root, "sql_check", &[("sql", "-- DROP TABLE x\nDELETE FROM a;\nSELECT 'delete from b' FROM c WHERE 1=1;\nUPDATE d SET n = 1 WHERE id = 2;")]);
    assert!(sql.contains("3 câu lệnh") && sql.contains("dòng 2: không có WHERE") && !sql.contains("xóa cấu trúc"), "{sql}");
    put(&root, "db/V1__a.sql", "CREATE TABLE t (id int);\n");
    put(&root, "db/V001__b.sql", "ALTER TABLE t ADD n int NOT NULL;\n");
    put(&root, "db/notes.sql", "SELECT 1;\n");
    let m = ok(&root, "sql_migrations", &[("folder", "db")]);
    assert!(m.contains("trùng phiên bản 1") && m.contains("NOT NULL không có DEFAULT") && m.contains("notes.sql: tên không"), "{m}");
    put(&root, "Dockerfile", "FROM node\nENV API_KEY=abc\nCOPY . .\nRUN curl http://x | sh\n");
    let d = ok(&root, "docker_check", &[]);
    for want in ["Dockerfile:1: image không ghim", "Dockerfile:2: secret", "Dockerfile:4: tải rồi chạy", "chạy bằng root"] {
        assert!(d.contains(want), "{want}: {d}");
    }
    put(&root, "docker-compose.yml", "services:\n  db:\n    image: postgres:16\n    ports:\n      - \"5432:5432\"\n    environment:\n      POSTGRES_PASSWORD: admin\n    volumes:\n      - /var/run/docker.sock:/var/run/docker.sock\n");
    let c = ok(&root, "compose_check", &[]);
    assert!(c.contains(":5: cổng database") && c.contains(":7: mật khẩu") && c.contains("docker.sock") && !c.contains(":3: image"), "{c}");
    put(&root, "k8s/app.yaml", "apiVersion: apps/v1\nkind: Deployment\nspec:\n  replicas: 1\n  template:\n    spec:\n      containers:\n        - image: app:latest\n          securityContext:\n            privileged: true\n");
    let k = ok(&root, "k8s_check", &[]);
    assert!(k.contains(":8: image") && k.contains(":10: privileged") && k.contains("readinessProbe") && k.contains("chỉ 1 replica"), "{k}");
    put(&root, ".github/workflows/ci.yml", "on: pull_request\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4\n      - uses: someone/thing@v1\n      - run: echo ${{ github.event.pull_request.title }}\n");
    let ci = ok(&root, "ci_check", &[]);
    assert!(ci.contains(":6: action") && ci.contains(":7: đưa dữ liệu") && ci.contains("permissions") && !ci.contains(":5:"), "{ci}");
}

#[test]
fn data_text_and_calculations() {
    let root = project("data");
    let same = |name: &str, args: &[(&str, &str)], want: &str| {
        let got = ok(&root, name, args);
        assert!(got.contains(want), "{name}: {got}");
    };
    same("json_query", &[("path", "$.a[1]"), ("json", "{\"a\":[1,2]}")], "2");
    same("csv_to_json", &[("csv", "a,b\n\"x,1\",\"say \"\"hi\"\"\"\n")], "say \\\"hi\\\"");
    same("json_to_csv", &[("json", "[{\"a\":\"=1+1\",\"b\":\"x,y\"}]")], "'=1+1,\"x,y\"");
    same("json_schema_from", &[("json", "{\"id\":1}")], "integer");
    same("yaml_to_json", &[("yaml", "a: 1")], "\"a\": 1");
    same("text_diff", &[("a", "1\n2\n3"), ("b", "1\n3")], "- 2");
    same("text_case", &[("text", "userHTTPServer_id")], "user_http_server_id");
    same("time_convert", &[("time", "1798106400")], "2026-12-24T10:00:00");
    same("time_between", &[("from", "2026-12-23"), ("to", "2026-12-24")], "1 ngày");
    same("version_bump", &[("version", "1.2.3"), ("other", "1.2.3-rc.1")], "mới hơn");
    same("net_cidr", &[("cidr", "10.0.1.9/24"), ("contains", "10.0.2.1")], "KHÔNG nằm");
    same("num_base", &[("number", "0xff")], "11111111");
    same("file_mode", &[("mode", "755")], "rwxr-xr-x");
    put(&root, "docs/a.md", "# Một\n## Hai ba\n[ok](#hai-ba) [no](#bon) [gone](b.md)\n```\n[code](zzz)\n```\n");
    let links = ok(&root, "md_links", &[]);
    assert!(links.contains("#bon") && links.contains("b.md") && !links.contains("zzz") && !links.contains("#hai-ba "), "{links}");
    assert!(ok(&root, "md_toc", &[("path", "docs/a.md")]).contains("  - [Hai ba](#hai-ba)"));
}

#[test]
fn cron_times_follow_the_five_fields() {
    let root = project("cron");
    assert!(ok(&root, "cron_next", &[("expression", "*/15 * * * *"), ("count", "3")]).lines().count() == 4);
    let weekdays = ok(&root, "cron_next", &[("expression", "0 2 * * 1-5")]);
    assert!(weekdays.contains("02:00 UTC") && weekdays.contains("09:00 giờ Việt Nam"), "{weekdays}");
    for bad in ["* * * *", "60 * * * *", "5-1 * * * *", "*/0 * * * *"] {
        assert!(call(&root, "cron_next", &[("expression", bad)]).is_err(), "{bad}");
    }
    assert!(ok(&root, "cron_next", &[("expression", "0 0 30 2 *")]).contains("không bao giờ"));
}

#[test]
fn observe_tools_create_nothing_in_a_project_that_collected_nothing() {
    let root = project("observe");
    for name in ["log_search", "log_errors", "trace_recent", "mail_inbox", "test_flaky"] {
        ok(&root, name, &[]);
    }
    assert!(!root.join(".ai-sdlc").exists());
}

#[test]
fn git_and_the_private_parts_of_ai_sdlc_are_closed() {
    let root = project("closed");
    put(&root, ".git/config", "[remote]\n");
    put(&root, ".ai-sdlc/runs/t1/mcp.json", "{\"worker\": 1}");
    put(&root, ".ai-sdlc/kb/a.md", "# A\n");
    for path in [".git/config", ".ai-sdlc/runs/t1/mcp.json", ".AI-SDLC/runs/t1/mcp.json"] {
        assert!(call(&root, "file_read", &[("path", path)]).is_err(), "{path}");
    }
    for folder in [".git", ".ai-sdlc", ".ai-sdlc/runs"] {
        assert!(call(&root, "file_tree", &[("under", folder)]).is_err(), "{folder}");
        assert!(call(&root, "file_grep", &[("text", "worker"), ("under", folder)]).is_err(), "{folder}");
    }
    assert!(ok(&root, "file_read", &[("path", ".ai-sdlc/kb/a.md")]).contains("# A"));
    assert!(!ok(&root, "file_grep", &[("text", "worker")]).contains("mcp.json"));
}

#[test]
fn huge_numbers_are_refused_not_a_crash() {
    let root = project("huge");
    for value in ["-9223372036854775808", "9223372036854775807"] {
        assert!(call(&root, "time_between", &[("from", value), ("to", "0")]).is_err());
    }
    ok(&root, "version_bump", &[("version", "18446744073709551615.18446744073709551615.18446744073709551615")]);
}
