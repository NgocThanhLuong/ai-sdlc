use super::*;
use crate::web::serve;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

fn ex(method: &str, path: &str, query: &[(&str, &str)], status: u16, body: &str) -> Exchange {
    Exchange { method: method.into(), path: path.into(), query: query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), status, headers: vec![("Content-Type".into(), "application/json".into())], body: body.into() }
}

#[test]
fn the_same_request_answered_differently_becomes_a_scenario_and_the_file_loads_as_a_mock() {
    let all = vec![
        ex("GET", "/users/1", &[], 200, r#"{"id":1}"#),
        ex("GET", "/jobs/7", &[], 202, r#"{"state":"running"}"#),
        ex("GET", "/jobs/7", &[], 202, r#"{"state":"running"}"#),
        ex("GET", "/jobs/7", &[], 200, r#"{"state":"done"}"#),
        ex("GET", "/users", &[("page", "2")], 200, "[]"),
        ex("POST", "/users", &[], 201, r#"{"id":2}"#),
    ];
    let cfg = to_config(&all);
    let cfg = mock::parse_config(&Json::parse(&cfg.to_string()).unwrap()).unwrap();
    assert_eq!(cfg.mocks.len(), 4, "one per method, path and query");
    let jobs = cfg.mocks.iter().find(|m| m.path == "/jobs/7").unwrap();
    assert_eq!(jobs.responses.iter().map(|r| (r.status, r.body.as_str())).collect::<Vec<_>>(), [(202, r#"{"state":"running"}"#), (200, r#"{"state":"done"}"#)], "the repeated answer is one step");
    assert_eq!(cfg.mocks.iter().find(|m| m.path == "/users" && m.method.as_deref() == Some("GET")).unwrap().query, [("page".to_string(), "2".to_string())]);
    assert_eq!(cfg.mocks.iter().find(|m| m.method.as_deref() == Some("POST")).unwrap().responses[0].status, 201);
}

#[test]
fn secrets_and_session_headers_never_reach_the_file() {
    let key = format!("{}{}", "ghp_", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
    let body = clean_body(format!(r#"{{"token":"{key}","name":"ann"}}"#).as_bytes());
    assert!(!body.contains(&key) && body.contains("***") && body.contains("ann"), "{body}");
    let kept = clean_headers(&[("Set-Cookie".into(), "sid=abc".into()), ("Content-Type".into(), "text/plain".into()), ("Date".into(), "x".into()), ("Authorization".into(), "Bearer z".into()), ("X-Shop".into(), "42".into())]);
    assert_eq!(kept, [("Content-Type".to_string(), "text/plain".to_string()), ("X-Shop".to_string(), "42".to_string())]);
}

#[test]
fn the_proxy_returns_the_real_answer_and_writes_a_cleaned_mock_after_every_request() {
    let key = format!("{}{}", "ghp_", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let hits = Arc::new(AtomicUsize::new(0));
    let (s2, h2, k2) = (stop.clone(), hits.clone(), key.clone());
    let t = std::thread::spawn(move || serve(listener, Arc::new(move |r: &Request| {
        h2.fetch_add(1, Ordering::Relaxed);
        match r.path.as_str() {
            "/me" => Response::new(200, "application/json", format!(r#"{{"name":"ann","token":"{k2}"}}"#)).header("Set-Cookie", "sid=1").header("X-Shop", "42"),
            _ => Response::new(404, "text/plain", "none"),
        }
    }), s2));
    let dir = std::env::temp_dir().join(format!("aisdlc-mockrec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rec.json");
    let rec = Recorder::new(format!("http://127.0.0.1:{port}"), file.clone());
    let req = |path: &str| Request { method: "GET".into(), path: path.into(), query: vec![], headers: vec![("authorization".into(), "Bearer mine".into())], body: vec![] };
    let r = rec.handle(&req("/me"));
    assert!(String::from_utf8_lossy(&r.body).contains(&key), "the caller gets the real answer, untouched");
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains(&key) && !saved.contains("sid=1") && !saved.contains("Bearer mine") && saved.contains("X-Shop") && saved.contains("ann"), "{saved}");
    assert_eq!(rec.handle(&req("/nope")).status, 404);
    assert_eq!(mock::parse_config(&Json::parse(&std::fs::read_to_string(&file).unwrap()).unwrap()).unwrap().mocks.len(), 2, "written after each request");
    assert_eq!(rec.count(), 2);
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
    let dead = rec.handle(&req("/me"));
    assert_eq!(dead.status, 502);
    assert_eq!(rec.count(), 2, "a failed forward records nothing");
    assert_eq!(hits.load(Ordering::Relaxed), 2);
}
