use super::*;

fn y(s: &str) -> Json {
    parse(s).unwrap_or_else(|e| panic!("{e}\n{s}"))
}

fn j(s: &str) -> Json {
    Json::parse(s).unwrap()
}

#[test]
fn scalars_have_their_yaml_types() {
    let v = y("a: 1\nb: 2.5\nc: true\nd: null\ne: ~\nf: hello world\ng: '007'\nh: \"line\\nbreak \\u0041\"\ni: 1.2.3\nj: 0123\nk: 'it''s'\nl: inf\nm:\n");
    assert_eq!(v, j(r#"{"a":1,"b":2.5,"c":true,"d":null,"e":null,"f":"hello world","g":"007","h":"line\nbreak A","i":"1.2.3","j":"0123","k":"it's","l":"inf","m":null}"#));
}

#[test]
fn maps_lists_and_a_list_at_the_indent_of_its_key() {
    let v = y("tags:\n- a\n- b\nnested:\n  list:\n    - x: 1\n      y: 2\n    - z: 3\n  deep:\n    k: v\nmatrix:\n  - - 1\n    - 2\n  - - 3\nempty_item:\n  -\n  - ok\n");
    assert_eq!(v, j(r#"{"tags":["a","b"],"nested":{"list":[{"x":1,"y":2},{"z":3}],"deep":{"k":"v"}},"matrix":[[1,2],[3]],"empty_item":[null,"ok"]}"#));
}

#[test]
fn comments_quotes_and_flow_values() {
    let v = y("---\n# a comment\nurl: http://example.test/a#b # trailing\nref: '#/components/schemas/Pet'\nq: \"has # inside\"\nflow: [a, 'b c', 3, [1, 2], {k: v}]\nmap: {a: 1, \"b\": [x, y], c: {}}\nempty: []\n'200': ok\n/users/{id}: path\n\"a:b\": colon\n");
    assert_eq!(v, j(r##"{"url":"http://example.test/a#b","ref":"#/components/schemas/Pet","q":"has # inside","flow":["a","b c",3,[1,2],{"k":"v"}],"map":{"a":1,"b":["x","y"],"c":{}},"empty":[],"200":"ok","/users/{id}":"path","a:b":"colon"}"##));
}

#[test]
fn block_scalars_keep_or_fold_lines() {
    let v = y("keep: |\n  line one\n    indented\n\n  # not a comment\n  last\nfold: >\n  a\n  b\nstrip: |-\n  x\nafter: 1\nlist:\n  - description: |\n      in a list\n      two\n    next: 2\n");
    assert_eq!(v.get("keep").and_then(Json::as_str), Some("line one\n  indented\n\n# not a comment\nlast\n"));
    assert_eq!(v.get("fold").and_then(Json::as_str), Some("a b\n"));
    assert_eq!(v.get("strip").and_then(Json::as_str), Some("x"));
    assert_eq!(v.get("after"), Some(&Json::Num(1.0)));
    let item = &v.get("list").and_then(Json::as_array).unwrap()[0];
    assert_eq!(item.get("description").and_then(Json::as_str), Some("in a list\ntwo\n"));
    assert_eq!(item.get("next"), Some(&Json::Num(2.0)));
}

#[test]
fn what_is_not_supported_is_refused_in_words_not_misread() {
    for (src, why) in [
        ("a: &x 1\nb: *x\n", "anchors"),
        ("a: !!str 1\n", "tags"),
        ("a: 1\n---\nb: 2\n", "several"),
        ("a:\n\tb: 1\n", "tab"),
        ("a: 1\na: 2\n", "twice"),
        ("a: 'open\n", "quoted"),
        ("a: [1, 2\n", "not closed"),
        ("a: 1\n  b: 2\n", "indent"),
        ("a: \"bad \\q\"\n", "escape"),
        ("- a\nb: 1\n", "unexpected"),
    ] {
        let e = parse(src).unwrap_err();
        assert!(e.contains(why), "{src:?} gave {e:?}, expected to mention {why}");
    }
    assert_eq!(parse("").unwrap(), Json::Null);
    assert_eq!(parse("# only a comment\n").unwrap(), Json::Null);
    assert_eq!(parse("just text").unwrap(), Json::Str("just text".into()));
    let deep = format!("{}x", "[".repeat(300));
    assert!(parse(&format!("a: {deep}")).is_err(), "deep nesting stops, no stack overflow");
}

const OPENAPI: &str = "openapi: 3.0.3\ninfo:\n  title: Shop\n  version: '1.0'\npaths:\n  /users/{id}:\n    get:\n      summary: One user\n      parameters:\n        - name: id\n          in: path\n          required: true\n          schema: {type: integer}\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              example: {id: 7, name: ann}\n        '404':\n          description: |\n            not found\n  /orders:\n    post:\n      responses:\n        '201':\n          description: created\n          content:\n            application/json:\n              schema:\n                type: object\n                properties:\n                  id: {type: integer}\n";

#[test]
fn an_openapi_file_in_yaml_gives_the_same_mocks_as_the_same_file_in_json() {
    let from_yaml = y(OPENAPI);
    assert_eq!(from_yaml.get("openapi").and_then(Json::as_str), Some("3.0.3"));
    assert_eq!(from_yaml.get("info").and_then(|i| i.get("version")).and_then(Json::as_str), Some("1.0"));
    let (cfg, notes) = crate::mock::from_openapi(&from_yaml).unwrap();
    let text = cfg.to_string();
    assert!(text.contains("/users/{id}") && text.contains("/orders") && text.contains("ann"), "{text} {notes:?}");
    let back = crate::mock::from_openapi(&Json::parse(&from_yaml.to_string()).unwrap()).unwrap().0;
    assert_eq!(cfg, back, "going through JSON text changes nothing");
}
