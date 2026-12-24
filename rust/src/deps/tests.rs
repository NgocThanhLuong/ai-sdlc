use super::*;
use crate::web::{serve, Request, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn tree(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-deps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(d: &Path, name: &str, text: &str) {
    let p = d.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn names(f: &Found) -> Vec<String> {
    f.deps.iter().map(|d| format!("{}:{}@{}", d.ecosystem, d.name, d.version)).collect()
}

#[test]
fn cargo_and_poetry_lock_files() {
    let d = tree("lock");
    put(&d, "Cargo.lock", "version = 4\n\n[[package]]\nname = \"aisdlc\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.200\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"x\"\n\n[[package]]\nname = \"ring\"\nversion = \"0.17.14\"\nsource = \"registry+https://x\"\n");
    put(&d, "svc/poetry.lock", "[[package]]\nname = \"requests\"\nversion = \"2.31.0\"\ndescription = \"x\"\n\n[package.dependencies]\nurllib3 = \">=1.21\"\n\n[[package]]\nname = \"urllib3\"\nversion = \"1.26.5\"\n\n[metadata]\nlock-version = \"2.0\"\n");
    let f = scan(&d);
    assert_eq!(names(&f), ["PyPI:requests@2.31.0", "PyPI:urllib3@1.26.5", "crates.io:ring@0.17.14", "crates.io:serde@1.0.200"], "the project's own crate (no source) is not a dependency");
}

#[test]
fn npm_lock_files_of_both_formats() {
    let d = tree("npm");
    put(&d, "package-lock.json", r#"{"lockfileVersion":3,"packages":{"":{"name":"app"},"node_modules/lodash":{"version":"4.17.20"},"node_modules/a/node_modules/@scope/b":{"version":"1.2.3"},"packages/local":{"link":true},"node_modules/local":{"link":true,"resolved":"packages/local"}}}"#);
    put(&d, "old/package-lock.json", r#"{"lockfileVersion":1,"dependencies":{"minimist":{"version":"1.2.0","dependencies":{"deep":{"version":"0.1.0"}}}}}"#);
    assert_eq!(names(&scan(&d)), ["npm:@scope/b@1.2.3", "npm:deep@0.1.0", "npm:lodash@4.17.20", "npm:minimist@1.2.0"]);
}

#[test]
fn pom_files_resolve_properties_and_say_what_they_could_not() {
    let d = tree("pom");
    put(
        &d,
        "pom.xml",
        r#"<project><properties><jackson.version>2.13.0</jackson.version><other>${missing}</other></properties>
        <dependencyManagement><dependencies><dependency><groupId>org.managed</groupId><artifactId>x</artifactId><version>9.9.9</version></dependency></dependencies></dependencyManagement>
        <dependencies>
          <dependency><groupId>com.fasterxml.jackson.core</groupId><artifactId>jackson-databind</artifactId><version>${jackson.version}</version></dependency>
          <dependency><groupId>org.apache.logging.log4j</groupId><artifactId>log4j-core</artifactId><version>2.14.1</version><scope>test</scope></dependency>
          <dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter</artifactId></dependency>
          <dependency><groupId>g</groupId><artifactId>range</artifactId><version>[1.0,2.0)</version></dependency>
          <dependency><groupId>g</groupId><artifactId>unset</artifactId><version>${missing}</version></dependency>
          <!-- <dependency><groupId>g</groupId><artifactId>commented</artifactId><version>1.0</version></dependency> -->
        </dependencies></project>"#,
    );
    let f = scan(&d);
    assert_eq!(names(&f), ["Maven:com.fasterxml.jackson.core:jackson-databind@2.13.0", "Maven:org.apache.logging.log4j:log4j-core@2.14.1"]);
    assert_eq!(f.unchecked.len(), 3, "{:?}", f.unchecked);
    assert!(f.unchecked.iter().any(|u| u.contains("spring-boot-starter")) && f.unchecked.iter().any(|u| u.contains("g:range")));
    assert!(!f.deps.iter().any(|d| d.name.contains("managed") || d.name.contains("commented")));
}

#[test]
fn requirements_files_pin_or_are_reported() {
    let d = tree("req");
    put(&d, "requirements.txt", "# comment\nDjango==3.2.0  # pinned\nrequests[security]==2.0.0 ; python_version > '3'\nflask>=2\n-r other.txt\n\nnumpy\n");
    let f = scan(&d);
    assert_eq!(names(&f), ["PyPI:django@3.2.0", "PyPI:requests@2.0.0"]);
    assert_eq!(f.unchecked.len(), 2, "{:?}", f.unchecked);
}

#[test]
fn tool_folders_are_not_scanned_and_duplicates_are_merged() {
    let d = tree("skip");
    put(&d, "node_modules/x/package-lock.json", r#"{"packages":{"node_modules/evil":{"version":"1.0.0"}}}"#);
    put(&d, "target/Cargo.lock", "[[package]]\nname = \"t\"\nversion = \"1\"\nsource = \"r\"\n");
    put(&d, "a/requirements.txt", "six==1.0.0\n");
    put(&d, "b/requirements.txt", "six==1.0.0\n");
    assert_eq!(names(&scan(&d)), ["PyPI:six@1.0.0"]);
    assert!(scan(&tree("empty")).deps.is_empty());
}

type Seen = Arc<std::sync::Mutex<Vec<String>>>;
type Server = (String, Arc<AtomicBool>, std::thread::JoinHandle<()>, Seen);

fn osv() -> Server {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (s2, seen2) = (stop.clone(), seen.clone());
    let t = std::thread::spawn(move || {
        serve(
            listener,
            Arc::new(move |r: &Request| {
                seen2.lock().unwrap().push(format!("{} {} {}", r.method, r.path, String::from_utf8_lossy(&r.body)));
                match (r.method.as_str(), r.path.as_str()) {
                    ("POST", "/v1/querybatch") => {
                        let q = Json::parse(&String::from_utf8_lossy(&r.body)).unwrap();
                        let results: Vec<Json> = q
                            .get("queries")
                            .and_then(Json::as_array)
                            .unwrap()
                            .iter()
                            .map(|x| match x.get("package").and_then(|p| p.get("name")).and_then(Json::as_str) {
                                Some("log4j-core") | Some("org.apache.logging.log4j:log4j-core") => Json::parse(r#"{"vulns":[{"id":"GHSA-jfh8-c2jp-5v3q"},{"id":"GHSA-low"}]}"#).unwrap(),
                                _ => Json::obj([]),
                            })
                            .collect();
                        Response::new(200, "application/json", Json::obj([("results", Json::Arr(results))]).to_string())
                    }
                    ("GET", "/v1/vulns/GHSA-jfh8-c2jp-5v3q") => Response::new(200, "application/json", r#"{"id":"GHSA-jfh8-c2jp-5v3q","aliases":["CVE-2021-44228"],"summary":"Remote code injection in Log4j","database_specific":{"severity":"CRITICAL"},"affected":[{"package":{"name":"org.apache.logging.log4j:log4j-core","ecosystem":"Maven"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"2.0"},{"fixed":"2.15.0"}]},{"type":"ECOSYSTEM","events":[{"introduced":"2.16.0"},{"fixed":"2.17.0"}]}]}]}"#),
                    ("GET", "/v1/vulns/GHSA-low") => Response::new(200, "application/json", r#"{"id":"GHSA-low","summary":"minor","database_specific":{"severity":"low"}}"#),
                    _ => Response::new(404, "text/plain", "no"),
                }
            }),
            s2,
        )
    });
    (format!("http://127.0.0.1:{port}"), stop, t, seen)
}

#[test]
fn osv_answers_become_findings_with_fixed_versions() {
    let (base, stop, t, seen) = osv();
    let deps = vec![
        Dep { ecosystem: "Maven", name: "com.google:guava".into(), version: "31.0".into(), file: "pom.xml".into() },
        Dep { ecosystem: "Maven", name: "org.apache.logging.log4j:log4j-core".into(), version: "2.14.1".into(), file: "pom.xml".into() },
    ];
    let found = check(&base, &deps, None).unwrap();
    assert_eq!(found.len(), 1, "only the vulnerable one");
    let f = &found[0];
    assert_eq!(f.dep.name, "org.apache.logging.log4j:log4j-core");
    assert_eq!(f.vulns.len(), 2);
    let critical = &f.vulns[0];
    assert_eq!((critical.id.as_str(), critical.severity.as_str(), critical.aliases.clone(), critical.fixed.clone()), ("GHSA-jfh8-c2jp-5v3q", "CRITICAL", vec!["CVE-2021-44228".to_string()], vec!["2.15.0".to_string(), "2.17.0".to_string()]));
    assert_eq!(f.vulns[1].severity, "LOW");
    let log = seen.lock().unwrap().join("\n");
    assert!(log.contains(r#""ecosystem":"Maven""#) && log.contains(r#""version":"2.14.1""#), "{log}");
    assert_eq!(log.matches("GET /v1/vulns/GHSA-low").count(), 1);
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn a_broken_osv_is_an_error_and_never_a_clean_bill() {
    let deps = vec![Dep { ecosystem: "PyPI", name: "x".into(), version: "1".into(), file: "r".into() }];
    assert!(check("http://127.0.0.1:1", &deps, None).is_err(), "no connection");
    let (base, stop, t, _) = osv();
    // this server answers 404 to every other path
    assert!(check(&format!("{base}/nowhere"), &deps, None).unwrap_err().contains("404"));
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
    assert!(check("http://127.0.0.1:1", &[], None).unwrap().is_empty(), "nothing to ask, nothing found");
}

#[test]
fn severity_order() {
    let mut v = vec!["LOW", "UNKNOWN", "CRITICAL", "MODERATE", "HIGH"];
    v.sort_by_key(|s| rank(s));
    assert_eq!(v, ["CRITICAL", "HIGH", "MODERATE", "LOW", "UNKNOWN"]);
}

#[test]
fn one_flaw_under_two_names_is_listed_once_with_its_severity() {
    let v = |id: &str, aliases: &[&str], severity: &str| Vuln { id: id.into(), aliases: aliases.iter().map(|a| a.to_string()).collect(), summary: "s".into(), severity: severity.into(), fixed: vec![] };
    let out = merge_aliases(vec![v("PYSEC-1", &["CVE-1", "GHSA-a"], "UNKNOWN"), v("GHSA-a", &["CVE-1"], "MODERATE"), v("GHSA-b", &["CVE-2"], "LOW")]);
    assert_eq!(out.iter().map(|v| (v.id.as_str(), v.severity.as_str())).collect::<Vec<_>>(), [("GHSA-a", "MODERATE"), ("GHSA-b", "LOW")]);
    assert_eq!(out[0].aliases, ["CVE-1", "PYSEC-1"]);
}

#[test]
fn a_project_with_no_fixed_version_is_not_a_clean_bill() {
    let found = |deps: usize, unchecked: usize| Found { deps: (0..deps).map(|i| Dep { ecosystem: "Maven", name: format!("a:{i}"), version: "1".into(), file: "pom.xml".into() }).collect(), unchecked: vec!["x".into(); unchecked] };
    assert!(nothing_checked(&found(0, 2)));
    assert!(!nothing_checked(&found(1, 2)), "some were checked, the rest is listed");
    assert!(!nothing_checked(&found(0, 0)), "a project without dependencies has nothing to miss");
}

#[test]
fn the_versions_maven_resolved_replace_what_the_pom_leaves_open() {
    let d = tree("mvnlist");
    put(&d, "pom.xml", "<project><dependencies><dependency><groupId>g</groupId><artifactId>a</artifactId></dependency></dependencies></project>");
    assert!(nothing_checked(&scan(&d)));
    put(&d, "target/aisdlc-deps.txt", "\nThe following files have been resolved:\n   g:a:jar:1.2.0:compile -- module g.a\n   g:b:jar:linux:2.0:test\n   none\n");
    let found = scan(&d);
    assert_eq!(names(&found), ["Maven:g:a@1.2.0", "Maven:g:b@2.0"]);
    assert!(found.unchecked.is_empty());
}
