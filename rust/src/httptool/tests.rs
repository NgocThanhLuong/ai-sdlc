use super::*;
use crate::web::{serve, Request, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn server() -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let handler = Arc::new(|r: &Request| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/login") => Response::new(200, "application/json", r#"{"token":"abc","user":{"id":7},"list":[{"n":1},{"n":2}]}"#),
        ("GET", "/me") if r.header("authorization") == Some("Bearer abc") => Response::new(200, "application/json", r#"{"id":7,"name":"x"}"#),
        ("GET", "/me") => Response::new(401, "application/json", r#"{"error":"no"}"#),
        ("GET", "/vault-echo") => Response::new(200, "text/plain", format!("you sent {}", r.header("x-key").unwrap_or(""))),
        ("POST", "/echo") => Response::new(200, "text/plain", String::from_utf8_lossy(&r.body).into_owned()).header("X-Ct", r.header("content-type").unwrap_or("")),
        _ => Response::new(404, "text/plain", "none"),
    });
    let t = std::thread::spawn(move || serve(listener, handler, s));
    (port, stop, t)
}

fn collection(port: u16, requests: &str) -> Collection {
    let text = format!(r#"{{"name":"t","variables":{{"base":"http://127.0.0.1:{port}"}},"requests":{requests}}}"#);
    parse_collection(&Json::parse(&text).unwrap()).unwrap()
}

fn no_secrets() -> Resolver {
    Resolver::new("http", "t")
}

#[test]
fn json_paths() {
    let j = Json::parse(r#"{"a":{"b":[{"c":5},{"c":6}]},"s":"x"}"#).unwrap();
    assert_eq!(json_path(&j, "$.a.b[1].c"), Some(&Json::Num(6.0)));
    assert_eq!(json_path(&j, "$.s"), Some(&Json::Str("x".into())));
    assert_eq!(json_path(&j, "$"), Some(&j));
    for bad in ["$.a.z", "$.a.b[9]", "$..a", "a.b", "$.a[x]", "$.s.t", "$.a.b[0"] {
        assert_eq!(json_path(&j, bad), None, "{bad}");
    }
}

#[test]
fn a_flow_saves_a_token_and_uses_it_in_the_next_request() {
    let (port, stop, t) = server();
    let c = collection(
        port,
        r#"[
        {"name":"login","method":"POST","url":"{{base}}/login","body":{"u":"a"},"assert":[{"status":200},{"json":"$.user.id","equals":7},{"json":"$.token","exists":true},{"json":"$.list[1].n","equals":2}],"save":{"token":"$.token"}},
        {"name":"me","url":"{{base}}/me","headers":{"Authorization":"Bearer {{token}}"},"assert":[{"status":"2xx"},{"json":"$.name","equals":"x"},{"header":"content-type","contains":"json"},{"body_contains":"\"id\":7"},{"max_ms":5000}]}
    ]"#,
    );
    let out = run(&c, &[], None, &mut no_secrets()).unwrap();
    assert_eq!(out.len(), 2);
    for o in &out {
        assert!(o.passed(), "{}: {:?}", o.name, o.failures);
    }
    assert_eq!(out[1].status, Some(200));
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn failing_assertions_are_reported_with_the_reason() {
    let (port, stop, t) = server();
    let c = collection(
        port,
        r#"[{"name":"me","url":"{{base}}/me","assert":[{"status":200},{"status":"2xx"},{"json":"$.name","equals":"x"},{"header":"x-none","contains":"a"},{"body_contains":"zzz"}],"save":{"v":"$.missing"}}]"#,
    );
    let o = &run(&c, &[], None, &mut no_secrets()).unwrap()[0];
    assert!(!o.passed());
    let all = o.failures.join(" | ");
    for want in ["status is 401, expected 200", "expected 2xx", "$.name is not in the response", "header x-none is missing", "does not contain 'zzz'", "cannot save v"] {
        assert!(all.contains(want), "{want} in {all}");
    }
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn the_profile_overrides_the_collection_and_unknown_variables_fail() {
    let (port, stop, t) = server();
    let c = collection(1, r#"[{"name":"a","url":"{{base}}/me"},{"name":"b","url":"{{base}}/{{nope}}"}]"#); // the default base is a dead port
    let env = vec![("base".to_string(), format!("http://127.0.0.1:{port}"))];
    let out = run(&c, &env, None, &mut no_secrets()).unwrap();
    assert_eq!(out[0].status, Some(401), "the request was sent to the profile's base");
    assert!(out[1].failures[0].contains("{{nope}} is not defined"), "{:?}", out[1].failures);
    assert!(out[1].status.is_none(), "nothing is sent when a variable is missing");
    assert!(run(&c, &[], Some("zzz"), &mut no_secrets()).is_err());
    assert_eq!(run(&c, &[], Some("a"), &mut no_secrets()).unwrap().len(), 1);
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn a_secret_is_read_when_sent_and_never_printed() {
    let (port, stop, t) = server();
    let home = crate::secretref::tests::vault_with("api-key", "k3y-VALUE-123456", &["http:t"]);
    std::env::set_var("AISDLC_VAULT_PASSPHRASE", "pw");
    let c = collection(port, r#"[{"name":"k","url":"{{base}}/vault-echo?key={{key}}","headers":{"X-Key":"{{key}}"},"assert":[{"body_contains":"you sent nothing"}]}]"#);
    let env = vec![("key".to_string(), "secret:api-key".to_string())];
    let mut r = Resolver::new("http", "t").with_home(home.clone());
    let o = &run(&c, &env, None, &mut r).unwrap()[0];
    assert_eq!(o.status, Some(200));
    let shown = format!("{} {}", o.url, o.failures.join(" "));
    assert!(!shown.contains("k3y-VALUE-123456"), "{shown}");
    assert!(shown.contains("***secret:api-key***"), "{shown}");
    // another collection may not read it
    let mut other = Resolver::new("http", "other").with_home(home);
    let o = &run(&c, &env, None, &mut other).unwrap()[0];
    assert!(o.failures[0].contains("not allowed"), "{:?}", o.failures);
    assert!(o.status.is_none());
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn a_json_body_gets_its_content_type_and_a_string_body_is_sent_as_is() {
    let (port, stop, t) = server();
    let c = collection(
        port,
        r#"[{"name":"j","method":"POST","url":"{{base}}/echo","body":{"a":1},"assert":[{"body_contains":"{\"a\":1}"},{"header":"x-ct","contains":"application/json"}]},
            {"name":"s","method":"POST","url":"{{base}}/echo","headers":{"Content-Type":"text/plain"},"body":"raw {{base}}","assert":[{"body_contains":"raw http://127.0.0.1"},{"header":"x-ct","contains":"text/plain"}]}]"#,
    );
    for o in run(&c, &[], None, &mut no_secrets()).unwrap() {
        assert!(o.passed(), "{}: {:?}", o.name, o.failures);
    }
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn https_and_dead_servers_are_failures_not_panics() {
    let c = parse_collection(&Json::parse(r#"{"requests":[{"name":"a","url":"https://127.0.0.1:1/"},{"name":"b","url":"http://127.0.0.1:1/"}]}"#).unwrap()).unwrap();
    let out = run(&c, &[], None, &mut no_secrets()).unwrap();
    assert!(out[0].failures[0].contains("cannot connect"), "{:?}", out[0].failures);
    assert!(out[1].failures[0].contains("cannot connect"));
}

#[test]
fn collection_files_are_validated() {
    let bad = [
        r#"{"requests":[{"name":"a"}]}"#,
        r#"{"requests":[{"url":"http://x"}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x"},{"name":"a","url":"http://x"}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x","assert":[{"status":99}]}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x","assert":[{"json":"x","equals":1}]}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x","assert":[{"nothing":1}]}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x","save":{"t":"token"}}]}"#,
        r#"{"requests":[{"name":"a","url":"http://x","headers":{"A":1}}]}"#,
        r#"{"name":"x"}"#,
    ];
    for b in bad {
        assert!(parse_collection(&Json::parse(b).unwrap()).is_err(), "{b}");
    }
}

#[test]
fn a_postman_collection_is_imported_without_literal_secrets() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let src = format!(
        r#"{{"info":{{"name":"Shop"}},"variable":[{{"key":"host","value":"http://localhost:8080"}},{{"key":"apiKey","value":"{token}"}}],
        "auth":{{"type":"bearer","bearer":[{{"key":"token","value":"{{{{apiKey}}}}"}}]}},
        "item":[{{"name":"Users","item":[
            {{"name":"list","request":{{"method":"GET","header":[{{"key":"Accept","value":"application/json"}},{{"key":"X-Off","value":"1","disabled":true}}],"url":{{"raw":"{{{{host}}}}/users"}}}},"event":[{{"listen":"test","script":{{"exec":["pm.test()"]}}}}]}},
            {{"name":"create","request":{{"method":"POST","header":[],"body":{{"mode":"raw","raw":"{{\"n\":1}}","options":{{"raw":{{"language":"json"}}}}}},"url":"{{{{host}}}}/users","auth":{{"type":"noauth"}}}}}},
            {{"name":"upload","request":{{"method":"POST","body":{{"mode":"formdata"}},"url":"{{{{host}}}}/up","auth":{{"type":"basic"}}}}}}
        ]}}]}}"#
    );
    let imp = import_postman(&Json::parse(&src).unwrap()).unwrap();
    let text = imp.collection.to_string();
    assert!(!text.contains(&token), "the literal token must not be copied: {text}");
    assert!(text.contains("secret:imported-1"));
    assert!(imp.warnings.iter().any(|w| w.contains("secret:imported-1")), "{:?}", imp.warnings);
    assert!(imp.warnings.iter().any(|w| w.contains("scripts")) && imp.warnings.iter().any(|w| w.contains("formdata")) && imp.warnings.iter().any(|w| w.contains("basic")));
    let c = parse_collection(&imp.collection).unwrap();
    assert_eq!(c.requests.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Users / list", "Users / create", "Users / upload"]);
    assert_eq!(c.requests[0].headers.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["Accept", "Authorization"], "the disabled header is dropped, the collection auth is applied");
    assert!(c.requests[1].headers.iter().any(|(k, v)| k == "Content-Type" && v == "application/json"));
    assert!(!c.requests[1].headers.iter().any(|(k, _)| k == "Authorization"), "noauth wins over the collection auth");
    assert_eq!(c.requests[0].asserts, [Assert::StatusClass(2)]);
    assert!(import_postman(&Json::parse("{}").unwrap()).is_err());
}

fn prepared(url: String) -> Prepared {
    (url, vec![], vec![])
}

#[test]
fn load_counts_statuses_latencies_and_errors() {
    let (port, stop, t) = server();
    let ok = load("GET", &prepared(format!("http://127.0.0.1:{port}/vault-echo")), 40, 4);
    assert_eq!((ok.requests, ok.statuses.clone(), ok.failed, ok.latencies.len()), (40, vec![(200, 40)], 0, 40));
    assert_eq!(ok.error_percent(), 0.0);
    assert!(ok.per_second() > 0.0 && ok.wall_ms > 0.0);
    let denied = load("GET", &prepared(format!("http://127.0.0.1:{port}/me")), 20, 8);
    assert_eq!((denied.statuses.clone(), denied.error_percent()), (vec![(401, 20)], 100.0), "4xx and 5xx are errors");
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
    // nothing listens any more: every request is "no answer", and none is counted as a latency
    let gone = load("GET", &prepared(format!("http://127.0.0.1:{port}/x")), 6, 3);
    assert_eq!((gone.failed, gone.latencies.len(), gone.error_percent()), (6, 0, 100.0));
}

#[test]
fn more_workers_than_requests_still_sends_exactly_n() {
    let (port, stop, t) = server();
    let l = load("GET", &prepared(format!("http://127.0.0.1:{port}/vault-echo")), 3, 64);
    assert_eq!(l.statuses, vec![(200, 3)]);
    let one = load("GET", &prepared(format!("http://127.0.0.1:{port}/vault-echo")), 1, 0);
    assert_eq!(one.statuses, vec![(200, 1)], "0 workers is raised to 1");
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}
