use super::*;
use crate::web::{serve, Request, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn deny() -> Vec<String> {
    DEFAULT_DENY.iter().map(|s| s.to_string()).collect()
}

#[test]
fn spdx_expressions_are_read_conservatively() {
    let d = deny();
    for (expr, want) in [
        ("MIT", Verdict::Ok),
        ("MIT OR Apache-2.0", Verdict::Ok),
        ("GPL-3.0", Verdict::Denied),
        ("GPL-3.0-only", Verdict::Denied),
        ("GPL-3.0-or-later", Verdict::Denied),
        ("GPL-3.0+", Verdict::Denied),
        ("agpl-3.0", Verdict::Denied),
        ("MIT OR GPL-3.0", Verdict::Ok),
        ("GPL-3.0 OR AGPL-3.0", Verdict::Denied),
        ("MIT AND GPL-2.0", Verdict::Denied),
        ("GPL-2.0 WITH Classpath-exception-2.0", Verdict::Denied),
        ("LGPL-3.0", Verdict::Ok),
        ("(MIT OR Apache-2.0) AND GPL-3.0", Verdict::Review),
        ("(MIT OR Apache-2.0) AND BSD-3-Clause", Verdict::Ok),
        ("", Verdict::Ok),
    ] {
        assert_eq!(verdict(expr, &d), want, "{expr}");
    }
}

#[test]
fn names_are_escaped_in_the_url() {
    assert_eq!(enc("@scope/pkg"), "%40scope%2Fpkg");
    assert_eq!(enc("org.apache:log4j-core"), "org.apache%3Alog4j-core");
}

type Seen = Arc<std::sync::Mutex<Vec<String>>>;

// the test server sees the decoded path (see `names_are_escaped_in_the_url` for the encoded one)
fn depsdev() -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>, Seen) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let seen: Seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (s2, seen2) = (stop.clone(), seen.clone());
    let t = std::thread::spawn(move || {
        serve(
            listener,
            Arc::new(move |r: &Request| {
                seen2.lock().unwrap().push(r.path.clone());
                match r.path.as_str() {
                    "/v3/systems/cargo/packages/serde/versions/1.0.0" => Response::new(200, "application/json", r#"{"licenses":["MIT OR Apache-2.0"]}"#),
                    "/v3/systems/pypi/packages/gplthing/versions/2.0" => Response::new(200, "application/json", r#"{"licenses":["GPL-3.0-only"]}"#),
                    "/v3/systems/npm/packages/@s/nolicense/versions/1.0.0" => Response::new(200, "application/json", r#"{"licenses":[]}"#),
                    "/v3/systems/maven/packages/g:a/versions/1" => Response::new(500, "text/plain", "boom"),
                    _ => Response::new(404, "text/plain", "no"),
                }
            }),
            s2,
        )
    });
    (format!("http://127.0.0.1:{port}"), stop, t, seen)
}

fn dep(eco: &'static str, name: &str, ver: &str) -> Dep {
    Dep { ecosystem: eco, name: name.into(), version: ver.into(), file: "f".into() }
}

#[test]
fn licenses_come_from_deps_dev_and_unknown_stays_unknown() {
    let (base, stop, t, seen) = depsdev();
    let deps = vec![dep("crates.io", "serde", "1.0.0"), dep("PyPI", "gplthing", "2.0"), dep("npm", "@s/nolicense", "1.0.0"), dep("PyPI", "missing", "9"), dep("Go", "x", "1")];
    let (got, skipped) = lookup(&base, &deps, None).unwrap();
    let lic: Vec<_> = got.iter().map(|l| (l.dep.name.as_str(), l.license.as_deref())).collect();
    assert_eq!(lic, [("serde", Some("MIT OR Apache-2.0")), ("gplthing", Some("GPL-3.0-only")), ("@s/nolicense", None), ("missing", None)]);
    assert!(skipped.len() == 1 && skipped[0].contains("not covered"), "{skipped:?}");
    assert_eq!(seen.lock().unwrap().len(), 4, "the Go dependency is not sent anywhere");
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn a_server_error_is_an_error_never_a_pass() {
    let (base, stop, t, _) = depsdev();
    assert!(lookup(&base, &[dep("Maven", "g:a", "1")], None).unwrap_err().contains("500"));
    assert!(lookup("http://127.0.0.1:1", &[dep("PyPI", "x", "1")], None).is_err());
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}
