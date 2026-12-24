use super::*;
use crate::web::{serve, Request, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PAGE: &str = r#"<!doctype html><html><head><title>Serde &amp; friends</title><script>var secret = "ghp_zzzz";</script><style>p{}</style></head>
<body><nav><a href="/home">Home</a><ul><li>menu item</li></ul></nav>
<main><h1>Getting started</h1><p>Use <code>serde::Serialize</code> to derive.  See the <a href="guide/derive.html">derive guide</a> and <a href="https://example.test/x?a=1&amp;b=2">more</a>.</p>
<h2>Install</h2><ul><li>add the crate</li><li>enable <b>derive</b></li></ul>
<pre><code>#[derive(Serialize)]
struct A { x: u8 }</code></pre>
<a href="javascript:alert(1)">bad link</a> <p>&lt;tag&gt; &#65;&#x42; &unknown; AT&T</p>
<!-- a comment that must not appear -->
</main><footer>copyright footer</footer></body></html>"#;

#[test]
fn html_becomes_markdown_without_the_page_furniture() {
    let (title, md) = html_to_markdown(PAGE, "https://docs.test/serde/index.html");
    assert_eq!(title, "Serde & friends");
    assert!(md.starts_with("# Getting started"), "starts at <main>: {md}");
    for want in ["Use `serde::Serialize` to derive.", "[derive guide](https://docs.test/serde/guide/derive.html)", "[more](https://example.test/x?a=1&b=2)", "## Install", "- add the crate", "- enable derive", "```\n#[derive(Serialize)]\nstruct A { x: u8 }\n```", "<tag> AB &unknown; AT&T"] {
        assert!(md.contains(want), "{want}\n----\n{md}");
    }
    for never in ["menu item", "copyright footer", "var secret", "ghp_zzzz", "comment that must not", "javascript:", "p{}"] {
        assert!(!md.contains(never), "{never}\n----\n{md}");
    }
    assert!(md.contains("bad link") && !md.contains("[bad link]"), "an unsafe link keeps its text, not the link");
}

#[test]
fn odd_html_never_panics() {
    for h in ["", "<", "<a", "<a href=", "<a href='x", "</p></div>", "<pre><pre>", "<script>never closed", "<title>x", "&", "&#99999999999;", "<h7>x</h7>", "<ul><li>a<li>b</ul>", "<a><a>nested</a></a>", "\u{1F600}<b>é</b>"] {
        let _ = html_to_markdown(h, "https://a.test/");
    }
    let big = format!("<p>{}</p>", "x".repeat(MAX_TEXT + 1000));
    assert!(html_to_markdown(&big, "https://a.test/").1.ends_with("[cut: the page is longer than 400 KB]"));
}

/// path, status, extra headers, body
type Route = (&'static str, u16, Vec<(&'static str, String)>, String);

fn site(routes: Vec<Route>) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let t = std::thread::spawn(move || {
        serve(
            listener,
            Arc::new(move |r: &Request| match routes.iter().find(|(p, _, _, _)| *p == r.path) {
                Some((_, status, headers, body)) => {
                    let mut resp = Response::new(*status, "text/html; charset=utf-8", body.clone());
                    for (k, v) in headers {
                        resp = resp.header(k, v);
                    }
                    resp
                }
                None => Response::new(404, "text/plain", "none"),
            }),
            s2,
        )
    });
    (format!("http://127.0.0.1:{port}"), stop, t)
}

#[test]
fn a_page_is_fetched_through_a_redirect_and_stamped() {
    let (base, stop, t) = site(vec![("/old", 301, vec![("Location", "/docs/".into())], String::new()), ("/docs/", 200, vec![], PAGE.into()), ("/bin", 200, vec![("Content-Type", "application/zip".into())], "PK".into()), ("/tiny", 200, vec![], "<p>hi</p>".into())]);
    let snap = fetch(&format!("{base}/old"), &Registries::default(), None, "2026-12-23").unwrap();
    assert_eq!(snap.url, format!("{base}/docs/"));
    for want in ["# Serde & friends", &format!("> Source: {base}/docs/"), "> Fetched: 2026-12-23", "> SHA-256 of the page as served: ", "Status: raw snapshot", "## Install"] {
        assert!(snap.markdown.contains(want), "{want}\n{}", snap.markdown);
    }
    assert!(fetch(&format!("{base}/missing"), &Registries::default(), None, "2026-12-23").unwrap_err().contains("404"));
    assert!(fetch(&format!("{base}/tiny"), &Registries::default(), None, "2026-12-23").unwrap_err().contains("almost no text"), "a page that is only JavaScript");
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn secrets_in_a_page_are_masked_in_the_snapshot() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let page = format!("<main><h1>Config</h1><p>Set the header to {token} for the example call, then check the answer carefully.</p></main>");
    let (base, stop, t) = site(vec![("/p", 200, vec![], page)]);
    let snap = fetch(&format!("{base}/p"), &Registries::default(), None, "2026-12-23").unwrap();
    assert!(!snap.markdown.contains(&token[..12]) && snap.markdown.contains("***"), "{}", snap.markdown);
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn registries_name_the_official_documentation() {
    let (base, stop, t) = site(vec![
        ("/api/v1/crates/serde", 200, vec![("Content-Type", "application/json".into())], r#"{"crate":{"documentation":"https://serde.rs/","homepage":"https://serde.rs/home"}}"#.into()),
        ("/api/v1/crates/nodoc", 200, vec![], r#"{"crate":{"documentation":null,"homepage":null}}"#.into()),
        ("/pypi/requests/json", 200, vec![], r#"{"info":{"project_urls":{"Source":"https://github.com/x/y","Documentation":"https://requests.readthedocs.io"},"home_page":"https://h.test"}}"#.into()),
        ("/pypi/bare/json", 200, vec![], r#"{"info":{"project_urls":null,"home_page":"https://bare.test"}}"#.into()),
        ("/express", 200, vec![], r#"{"homepage":"https://expressjs.com/"}"#.into()),
        ("/@scope/pkg", 200, vec![], r#"{"homepage":"https://scope.test/"}"#.into()),
        ("/gone", 200, vec![], r#"{}"#.into()),
    ]);
    let reg = Registries { crates: base.clone(), pypi: base.clone(), npm: base.clone() };
    assert_eq!(resolve("crate:serde", &reg, None).unwrap(), "https://serde.rs/");
    assert_eq!(resolve("crate:nodoc", &reg, None).unwrap(), "https://docs.rs/nodoc", "docs.rs is the fallback for a crate");
    assert_eq!(resolve("py:requests", &reg, None).unwrap(), "https://requests.readthedocs.io");
    assert_eq!(resolve("py:bare", &reg, None).unwrap(), "https://bare.test");
    assert_eq!(resolve("npm:express", &reg, None).unwrap(), "https://expressjs.com/");
    assert_eq!(resolve("npm:@scope/pkg", &reg, None).unwrap(), "https://scope.test/");
    assert!(resolve("npm:gone", &reg, None).is_err());
    assert!(resolve("crate:unknown-thing", &reg, None).is_err(), "the registry answered 404");
    assert_eq!(resolve("https://a.test/x", &reg, None).unwrap(), "https://a.test/x");
    for bad in ["serde", "gem:rails", "crate:", "crate:../etc", "py:a b", "ftp://x"] {
        assert!(resolve(bad, &reg, None).is_err(), "{bad}");
    }
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn snapshot_page_names() {
    assert_eq!(page_name("Serde & friends: Getting Started", "https://x", "2026-12-23"), "research/serde-friends-getting-started-20261223.md");
    assert_eq!(page_name("", "https://docs.rs/serde/latest/", "2026-12-23"), "research/https-docs-rs-serde-latest-20261223.md");
    assert!(page_name(&"é".repeat(200), "u", "2026-12-23").len() < 80);
    assert!(crate::mcp::page_path(&page_name("../../etc/passwd", "u", "2026-12-23")).is_ok(), "the name is a valid knowledge base path");
}
