use super::*;
use crate::web::{parse, serve};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn req(method: &str, target: &str, headers: &[(&str, &str)], body: &str) -> Request {
    let mut raw = format!("{method} {target} HTTP/1.1\r\nHost: x\r\n");
    for (k, v) in headers {
        raw.push_str(&format!("{k}: {v}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        raw.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    raw.push_str("\r\n");
    raw.push_str(body);
    parse(&mut raw.as_bytes()).unwrap()
}

fn server(config: &str, admin: bool) -> Server {
    Server::new(parse_config(&Json::parse(config).unwrap()).unwrap(), admin)
}

fn text(r: &Response) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

#[test]
fn path_templates() {
    assert_eq!(match_path("/users/{id}", "/users/42"), Some(vec![("id".into(), "42".into())]));
    assert_eq!(match_path("/a/{x}/b/{y}", "/a/1/b/2/").unwrap().len(), 2);
    assert_eq!(match_path("/files/*", "/files/a/b/c").unwrap().len(), 0);
    assert!(match_path("/files/*", "/files").is_none(), "the star needs at least the folder");
    assert!(match_path("/users/{id}", "/users/42/orders").is_none());
    assert!(match_path("/users/{id}", "/users").is_none());
    assert!(match_path("/a", "/b").is_none());
    assert!(match_path("/", "/").is_some());
}

#[test]
fn matching_on_method_query_headers_and_body() {
    let s = server(
        r#"{"mocks":[
        {"id":"post-only","method":"POST","path":"/x","response":{"status":201,"body":"created"}},
        {"id":"q","path":"/x","query":{"v":"2"},"response":{"body":"query two"}},
        {"id":"h","path":"/x","headers":{"X-Tenant":"a"},"response":{"body":"tenant a"}},
        {"id":"b","path":"/x","body_contains":"needle","method":"PUT","response":{"body":"found"}},
        {"id":"any","path":"/x","response":{"status":200,"body":"default"}}]}"#,
        true,
    );
    assert_eq!((s.handle(&req("POST", "/x", &[], "")).status, text(&s.handle(&req("GET", "/x?v=2", &[], "")))), (201, "query two".into()));
    assert_eq!(text(&s.handle(&req("GET", "/x?v=3", &[("x-tenant", "a")], ""))), "tenant a");
    assert_eq!(text(&s.handle(&req("PUT", "/x", &[], "hay needle hay"))), "found");
    assert_eq!(text(&s.handle(&req("PUT", "/x", &[], "hay"))), "default");
    assert_eq!(text(&s.handle(&req("DELETE", "/x", &[], ""))), "default");
}

#[test]
fn templated_bodies_and_json_bodies() {
    let s = server(r#"{"mocks":[{"path":"/users/{id}","response":{"body":{"id":"{{path.id}}","q":"{{query.q}}"},"headers":{"X-Id":"{{path.id}}"}}}]}"#, true);
    let r = s.handle(&req("GET", "/users/42?q=hi", &[], ""));
    assert_eq!(text(&r), r#"{"id":"42","q":"hi"}"#);
    assert!(r.headers.iter().any(|(k, v)| k == "X-Id" && v == "42"));
    assert!(r.headers.iter().any(|(k, v)| k == "Content-Type" && v == "application/json"));
}

#[test]
fn a_scenario_answers_step_by_step() {
    let s = server(r#"{"mocks":[{"id":"flaky","path":"/pay","responses":[{"status":503},{"status":503},{"status":200,"body":"ok"}]},{"id":"cycle","path":"/c","loop":true,"responses":[{"body":"a"},{"body":"b"}]}]}"#, true);
    let codes: Vec<u16> = (0..5).map(|_| s.handle(&req("GET", "/pay", &[], "")).status).collect();
    assert_eq!(codes, [503, 503, 200, 200, 200], "the last step repeats");
    let seq: Vec<String> = (0..5).map(|_| text(&s.handle(&req("GET", "/c", &[], "")))).collect();
    assert_eq!(seq, ["a", "b", "a", "b", "a"]);
    s.handle(&req("POST", "/__mock/reset", &[], ""));
    assert_eq!(s.handle(&req("GET", "/pay", &[], "")).status, 503, "reset starts the scenario again");
}

#[test]
fn a_delay_is_applied() {
    let s = server(r#"{"mocks":[{"path":"/slow","response":{"delay_ms":120}}]}"#, true);
    let t = std::time::Instant::now();
    s.handle(&req("GET", "/slow", &[], ""));
    assert!(t.elapsed() >= Duration::from_millis(120));
}

#[test]
fn unmatched_requests_get_404_or_go_to_the_real_system() {
    let s = server(r#"{"mocks":[{"path":"/mocked","response":{"body":"mine"}}]}"#, true);
    let r = s.handle(&req("GET", "/other", &[], ""));
    assert_eq!(r.status, 404);
    assert!(text(&r).contains("no mock matches"));
    // a real upstream
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let up = std::thread::spawn(move || serve(listener, Arc::new(|r: &Request| Response::new(418, "text/plain", format!("upstream {} {} {:?}", r.method, r.path, r.query)).header("X-Up", "1")), s2));
    let f = server(&format!(r#"{{"forward":"http://127.0.0.1:{port}","mocks":[{{"path":"/mocked","response":{{"body":"mine"}}}}]}}"#), true);
    assert_eq!(text(&f.handle(&req("GET", "/mocked", &[], ""))), "mine", "a mock beats the forward");
    let r = f.handle(&req("GET", "/real/thing?a=1", &[], ""));
    assert_eq!(r.status, 418);
    assert_eq!(text(&r), "upstream GET /real/thing [(\"a\", \"1\")]");
    assert!(r.headers.iter().any(|(k, _)| k == "X-Up"));
    stop.store(true, Ordering::Relaxed);
    up.join().unwrap();
    let dead = server(r#"{"forward":"http://127.0.0.1:1"}"#, true);
    assert_eq!(dead.handle(&req("GET", "/x", &[], "")).status, 502);
    let outcomes: Vec<String> = f.requests().iter().map(|l| l.outcome.clone()).collect();
    assert_eq!(outcomes, ["mock mock-1 step 1", "forwarded"]);
}

#[test]
fn the_request_log_hides_secrets_and_is_bounded() {
    let s = server(r#"{"mocks":[{"path":"/p","response":{}}]}"#, true);
    let token = format!("ghp_{}", "a1B2".repeat(9));
    s.handle(&req("POST", "/p", &[], &format!(r#"{{"auth":"{token}"}}"#)));
    let log = s.requests();
    assert!(!log[0].body.contains(&token[..12]) && log[0].body.contains("***"), "{}", log[0].body);
    for _ in 0..LOG_LIMIT + 20 {
        s.handle(&req("GET", "/p", &[], ""));
    }
    assert_eq!(s.requests().len(), LOG_LIMIT);
}

#[test]
fn the_admin_api_adds_lists_removes_and_reports() {
    let s = server(r#"{"mocks":[{"id":"base","path":"/a","response":{"body":"file"}}]}"#, true);
    let add = s.handle(&req("POST", "/__mock/mocks", &[], r#"{"id":"late","path":"/a","response":{"body":"runtime"}}"#));
    assert_eq!(add.status, 200, "{}", text(&add));
    assert_eq!(text(&s.handle(&req("GET", "/a", &[], ""))), "runtime", "a mock added at run time wins");
    assert!(text(&s.handle(&req("GET", "/__mock/mocks", &[], ""))).contains("\"late\""));
    assert_eq!(s.handle(&req("DELETE", "/__mock/mocks/late", &[], "")).status, 200);
    assert_eq!(s.handle(&req("DELETE", "/__mock/mocks/late", &[], "")).status, 404);
    assert_eq!(text(&s.handle(&req("GET", "/a", &[], ""))), "file");
    for bad in [r#"{"path":"a"}"#, r#"{"path":"/__mock/x","response":{}}"#, r#"{"path":"/a"}"#, "not json", r#"{"path":"/a","response":{"status":99}}"#] {
        assert_eq!(s.handle(&req("POST", "/__mock/mocks", &[], bad)).status, 400, "{bad}");
    }
    let log = text(&s.handle(&req("GET", "/__mock/requests", &[], "")));
    assert!(log.contains("mock late step 1") && log.contains("mock base step 1"), "{log}");
}

#[test]
fn the_admin_api_is_off_beyond_loopback() {
    let s = server(r#"{"mocks":[]}"#, false);
    for (m, p) in [("GET", "/__mock/requests"), ("POST", "/__mock/mocks"), ("POST", "/__mock/reset")] {
        assert_eq!(s.handle(&req(m, p, &[], "{}")).status, 404, "{p}");
    }
}

#[test]
fn config_errors() {
    for bad in [
        r#"{"mocks":[{"id":"a","path":"/x","response":{}},{"id":"a","path":"/y","response":{}}]}"#,
        r#"{"mocks":[{"path":"/x","response":{},"responses":[{}]}]}"#,
        r#"{"mocks":[{"path":"/x","responses":[]}]}"#,
        r#"{"port":70000}"#,
        r#"{"forward":"ftp://example.test"}"#,
        r#"{"mocks":[{"path":"/x","response":{"delay_ms":999999}}]}"#,
        r#"{"mocks":[{"path":"/x","query":{"a":1},"response":{}}]}"#,
    ] {
        assert!(parse_config(&Json::parse(bad).unwrap()).is_err(), "{bad}");
    }
}

#[test]
fn an_openapi_document_becomes_mocks() {
    let doc = Json::parse(
        r##"{"openapi":"3.0.0","paths":{
        "/users/{id}":{"get":{"responses":{"200":{"content":{"application/json":{"example":{"id":1,"name":"Ann"}}}}}},"delete":{"responses":{"204":{}}}},
        "/orders":{"post":{"responses":{"201":{"content":{"application/json":{"schema":{"type":"object","properties":{"id":{"type":"integer"},"tags":{"type":"array","items":{"type":"string"}},"when":{"type":"string","format":"date-time"},"kind":{"enum":["a","b"]}}}}}}}},
                   "get":{"responses":{"200":{"content":{"application/json":{"schema":{"$ref":"#/components/schemas/Order"}}}}}}},
        "/x":{"parameters":[],"get":{"responses":{"default":{}}}}}}"##,
    )
    .unwrap();
    let (cfg, notes) = from_openapi(&doc).unwrap();
    assert!(notes.iter().any(|n| n.contains("$ref")), "{notes:?}");
    let s = Server::new(parse_config(&cfg).unwrap(), true);
    assert_eq!(text(&s.handle(&req("GET", "/users/9", &[], ""))), r#"{"id":1,"name":"Ann"}"#);
    assert_eq!(s.handle(&req("DELETE", "/users/9", &[], "")).status, 204);
    let r = s.handle(&req("POST", "/orders", &[], ""));
    assert_eq!((r.status, text(&r)), (201, r#"{"id":0,"tags":["string"],"when":"2026-01-01T00:00:00Z","kind":"a"}"#.to_string()));
    assert_eq!(s.handle(&req("GET", "/x", &[], "")).status, 200);
    assert!(from_openapi(&Json::parse("{}").unwrap()).unwrap_err().contains("YAML"));
    assert!(from_openapi(&Json::parse(r#"{"paths":{}}"#).unwrap()).is_err());
}

#[test]
fn it_serves_real_connections() {
    let s = Arc::new(server(r#"{"mocks":[{"path":"/hello","response":{"body":"hi"}}]}"#, true));
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let (a, st) = (s.clone(), stop.clone());
    let t = std::thread::spawn(move || serve(listener, Arc::new(move |r: &Request| a.handle(r)), st));
    let r = httpc::send("GET", &format!("http://127.0.0.1:{port}/hello"), &[], b"", Duration::from_secs(5)).unwrap();
    assert_eq!((r.status, r.text().as_str()), (200, "hi"));
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}
