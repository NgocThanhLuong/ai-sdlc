use super::*;

// a tiny protobuf writer, enough to build what an exporter sends
fn varint(mut v: u64) -> Vec<u8> {
    let mut o = Vec::new();
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            o.push(b);
            return o;
        }
        o.push(b | 0x80);
    }
}
fn len(field: u32, body: &[u8]) -> Vec<u8> {
    let mut o = varint(u64::from(field) << 3 | 2);
    o.extend(varint(body.len() as u64));
    o.extend(body);
    o
}
fn var(field: u32, v: u64) -> Vec<u8> {
    let mut o = varint(u64::from(field) << 3);
    o.extend(varint(v));
    o
}
fn fixed(field: u32, v: u64) -> Vec<u8> {
    let mut o = varint(u64::from(field) << 3 | 1);
    o.extend(v.to_le_bytes());
    o
}
fn kv(k: &str, v: &[u8]) -> Vec<u8> {
    [len(1, k.as_bytes()), len(2, v)].concat()
}
fn pb_span(trace: u8, id: u8, parent: Option<u8>, name: &str, start: u64, end: u64, error: bool) -> Vec<u8> {
    let mut s = [len(1, &[trace; 16]), len(2, &[id; 8])].concat();
    if let Some(p) = parent {
        s.extend(len(4, &[p; 8]));
    }
    s.extend([len(5, name.as_bytes()), var(6, 2), fixed(7, start), fixed(8, end), len(9, &kv("http.method", &len(1, b"POST")))].concat());
    s.extend(len(9, &kv("retries", &var(3, 2))));
    if error {
        s.extend(len(15, &[len(2, b"boom"), var(3, 2)].concat()));
    }
    s
}
fn request(spans: &[Vec<u8>]) -> Vec<u8> {
    let resource = len(1, &len(1, &kv("service.name", &len(1, b"orders")))); // ResourceSpans.resource > Resource.attributes > KeyValue
    let scope: Vec<u8> = spans.iter().flat_map(|s| len(2, s)).collect();
    len(1, &[resource, len(2, &scope)].concat())
}

const T0: u64 = 1_800_000_000_000_000_000;

fn sample() -> Vec<u8> {
    request(&[
        pb_span(0xab, 1, None, "POST /orders", T0, T0 + 40_000_000, false),
        pb_span(0xab, 2, Some(1), "SELECT orders", T0 + 5_000_000, T0 + 15_000_000, false),
        pb_span(0xab, 3, Some(1), "charge card", T0 + 20_000_000, T0 + 38_000_000, true),
    ])
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-trace-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn protobuf_spans_are_read_with_service_ids_times_status_and_attributes() {
    let spans = parse_protobuf(&sample()).unwrap();
    assert_eq!(spans.len(), 3);
    let root = &spans[0];
    assert_eq!((root.service.as_str(), root.name.as_str(), root.trace_id.as_str(), root.span_id.as_str()), ("orders", "POST /orders", "abababababababababababababababab", "0101010101010101"));
    assert_eq!((root.parent_id.as_str(), root.kind, root.start_ns, root.end_ns, root.status), ("", 2, T0 as i64, (T0 + 40_000_000) as i64, 0));
    assert_eq!(root.attrs, "http.method=POST; retries=2");
    assert_eq!(spans[1].parent_id, "0101010101010101");
    assert_eq!((spans[2].status, spans[2].message.as_str()), (2, "boom"));
}

#[test]
fn json_spans_give_the_same_fields() {
    let j = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"orders"}}]},"scopeSpans":[{"spans":[
      {"traceId":"ABCDEF","spanId":"01","parentSpanId":"","name":"GET /","kind":2,"startTimeUnixNano":"1800000000000000000","endTimeUnixNano":"1800000000040000000","attributes":[{"key":"n","value":{"intValue":"7"}}],"status":{"code":2,"message":"bad"}}]}]}]}"#;
    let s = parse_json(j).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].trace_id.as_str(), s[0].service.as_str(), s[0].start_ns, s[0].end_ns, s[0].status, s[0].message.as_str(), s[0].attrs.as_str()), ("abcdef", "orders", 1_800_000_000_000_000_000, 1_800_000_000_040_000_000, 2, "bad", "n=7"));
    assert!(parse_json("not json").is_err());
    assert!(parse_json("{}").unwrap().is_empty());
}

#[test]
fn broken_protobuf_is_an_error_and_never_a_panic() {
    let full = sample();
    for cut in 0..full.len() {
        let _ = parse_protobuf(&full[..cut]); // any answer is fine, a panic is not
    }
    assert!(parse_protobuf(&full[..full.len() - 3]).is_err(), "cut inside a field");
    assert!(parse_protobuf(&[0x0a, 0xff, 0xff, 0xff, 0xff, 0x0f]).is_err(), "a length far past the end");
    assert!(parse_protobuf(&[0xff; 12]).is_err(), "a number that never ends");
    assert!(parse_protobuf(&[0x0b]).is_err(), "wire type 3 (group) is not supported");
    let mut noise = 12345u64;
    for _ in 0..300 {
        let bytes: Vec<u8> = (0..40).map(|_| { noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (noise >> 33) as u8 }).collect();
        let _ = parse_protobuf(&bytes);
    }
}

#[test]
fn the_waterfall_shows_the_tree_the_bars_and_the_error() {
    let w = waterfall(&parse_protobuf(&sample()).unwrap());
    let lines: Vec<&str> = w.lines().collect();
    assert_eq!(lines.len(), 3, "{w}");
    assert!(lines[0].contains("POST /orders [orders]") && lines[0].contains("40.0 ms") && lines[0].contains(&"#".repeat(40)), "{w}");
    assert!(lines[1].contains("  SELECT orders") && lines[1].contains("5.0 ms") && lines[1].contains("10.0 ms"), "{w}");
    assert!(lines[2].contains("charge card") && lines[2].contains("ERROR boom"), "{w}");
    assert_eq!(waterfall(&[]), "");
    // a span whose parent is missing is shown as a root, and a loop in the data does not hang
    let orphan = Span { trace_id: "t".into(), span_id: "b".into(), parent_id: "gone".into(), name: "late".into(), end_ns: 5, ..Span::default() };
    let a = Span { trace_id: "t".into(), span_id: "x".into(), parent_id: "y".into(), name: "a".into(), end_ns: 5, ..Span::default() };
    let b = Span { trace_id: "t".into(), span_id: "y".into(), parent_id: "x".into(), name: "b".into(), end_ns: 5, ..Span::default() };
    assert!(waterfall(&[orphan]).contains("late"));
    let _ = waterfall(&[a, b]);
}

#[test]
fn spans_are_stored_listed_by_trace_and_filtered() {
    let d = dir("store");
    let db = open(&d).unwrap();
    insert(&db, &parse_protobuf(&sample()).unwrap()).unwrap();
    insert(&db, &parse_protobuf(&request(&[pb_span(0xcd, 9, None, "GET /health", T0 + 90_000_000, T0 + 91_000_000, false)])).unwrap()).unwrap();
    let all = recent(&db, 10, "", false).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].root.as_str(), all[0].spans, all[0].errors), ("GET /health", 1, 0), "newest first");
    assert_eq!((all[1].root.as_str(), all[1].spans, all[1].errors, all[1].ms), ("POST /orders", 3, 1, 40.0));
    assert_eq!(recent(&db, 10, "", true).unwrap().len(), 1);
    assert_eq!(recent(&db, 10, "nobody", false).unwrap().len(), 0);
    assert_eq!(spans_of(&db, "ABABABABABABABABABABABABABABABAB").unwrap().len(), 3, "the id is matched in any case");
    // a span without ids is not stored
    insert(&db, &[Span::default()]).unwrap();
    assert_eq!(db.query("SELECT count(*) FROM span", &[]).unwrap()[0][0].as_i64(), Some(4));
    assert!(std::fs::read_to_string(d.join(".ai-sdlc/.gitignore")).unwrap().contains("trace.db"));
}

fn req(method: &str, path: &str, ctype: &str, extra: &[(&str, &str)], body: Vec<u8>) -> Request {
    let mut headers = vec![("content-type".to_string(), ctype.to_string())];
    headers.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    Request { method: method.into(), path: path.into(), query: vec![], headers, body }
}

#[test]
fn the_endpoint_takes_protobuf_and_json_and_refuses_the_rest() {
    let d = dir("http");
    let path = d.join("trace.db");
    let ok = handle(&path, &req("POST", "/v1/traces", "application/x-protobuf", &[], sample()));
    assert_eq!((ok.status, ok.body.len()), (200, 0));
    let j = handle(&path, &req("POST", "/v1/traces", "application/json", &[], br#"{"resourceSpans":[]}"#.to_vec()));
    assert_eq!((j.status, String::from_utf8_lossy(&j.body).as_ref()), (200, "{}"));
    assert_eq!(handle(&path, &req("POST", "/v1/traces", "application/x-protobuf", &[], vec![0xff; 12])).status, 400);
    assert_eq!(handle(&path, &req("POST", "/v1/traces", "application/x-protobuf", &[("content-encoding", "gzip")], sample())).status, 415);
    assert_eq!(handle(&path, &req("GET", "/v1/traces", "", &[], vec![])).status, 405);
    assert_eq!(handle(&path, &req("POST", "/v1/metrics", "application/json", &[], vec![])).status, 404);
    assert_eq!(spans_of(&open_at(&path).unwrap(), "abababababababababababababababab").unwrap().len(), 3);
}
