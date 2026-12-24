use super::*;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-mail-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn headers_are_unfolded_and_found_by_name() {
    let (h, b) = split("Subject: a very\r\n long subject\r\nFrom: A <a@x.test>\r\n\r\nbody line\r\n");
    assert_eq!(header(&h, "SUBJECT"), "a very long subject");
    assert_eq!(header(&h, "from"), "A <a@x.test>");
    assert_eq!(header(&h, "cc"), "");
    assert_eq!(b, "body line\r\n");
    let (h, b) = split("no blank line at all");
    assert_eq!((h.as_str(), b.as_str()), ("no blank line at all", ""));
}

#[test]
fn addresses_come_out_of_the_command_arguments() {
    assert_eq!(address("FROM:<a@x.test> SIZE=100"), "a@x.test");
    assert_eq!(address("TO: <b@y.test>"), "b@y.test");
    assert_eq!(address("FROM:<>"), "");
}

#[test]
fn only_the_last_thousand_mails_are_kept_and_find_filters() {
    let d = dir("keep");
    let db = open(&d).unwrap();
    db.exec_batch("BEGIN").unwrap(); // one commit, not 1005 (each would wait for the disk)
    for i in 0..1005 {
        store(&db, "t", "a@x.test", &[format!("u{i}@y.test")], &format!("Subject: n{i}\r\n\r\nbody")).unwrap();
    }
    db.exec_batch("COMMIT").unwrap();
    let all = list(&db, 5000).unwrap();
    assert_eq!(all.len(), 1000);
    assert_eq!(all[0].subject, "n1004");
    assert_eq!(last_id(&db).unwrap(), 1005);
    let m = find(&db, 1000, "U1003", "").unwrap().unwrap();
    assert_eq!(m.subject, "n1003");
    assert!(find(&db, 1004, "u1003", "").unwrap().is_none(), "an older mail than the mark is not a new one");
    assert!(find(&db, 0, "", "n1002").unwrap().is_some());
    assert!(find(&db, 0, "nobody@y.test", "").unwrap().is_none());
    assert_eq!(clear(&db).unwrap(), 1000);
    assert!(get(&db, 5).unwrap().is_none());
    assert!(std::fs::read_to_string(d.join(".ai-sdlc/.gitignore")).unwrap().contains("mail.db"), "the inbox is never committed");
}

fn talk(port: u16, lines: &[&str]) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    for l in lines {
        s.write_all(format!("{l}\r\n").as_bytes()).unwrap();
    }
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn a_mail_sent_over_smtp_is_stored_and_the_protocol_rules_hold() {
    let d = dir("smtp");
    let path = d.join("mail.db");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let (p2, s2) = (path.clone(), stop.clone());
    let t = std::thread::spawn(move || serve(listener, p2, s2));
    let said = talk(
        port,
        &["EHLO me", "MAIL FROM:<app@x.test>", "RCPT TO:<ann@y.test>", "RCPT TO:<bob@y.test>", "DATA", "Subject: Welcome", "To: ann@y.test", "", "Hello", "..a line that starts with a dot", ".", "QUIT"],
    );
    for want in ["220 ", "250-aisdlc-mail", "354 ", "250 queued", "221 bye"] {
        assert!(said.contains(want), "{want} in {said}");
    }
    let db = open_at(&path).unwrap();
    let m = &list(&db, 10).unwrap()[0];
    assert_eq!((m.from.as_str(), m.to.clone(), m.subject.as_str()), ("app@x.test", vec!["ann@y.test".to_string(), "bob@y.test".to_string()], "Welcome"));
    assert!(m.body.contains("Hello\r\n.a line that starts with a dot"), "dot-stuffing is removed: {:?}", m.body);
    // order and unsupported commands
    let said = talk(port, &["RCPT TO:<x@y.test>", "DATA", "MAIL FROM:<a@x.test>", "DATA", "AUTH PLAIN abc", "STARTTLS", "BOGUS", "QUIT"]);
    assert_eq!(said.matches("503 ").count(), 3, "{said}");
    assert_eq!(said.matches("502 ").count(), 2, "{said}");
    assert!(said.contains("500 unknown"), "{said}");
    assert_eq!(list(&db, 10).unwrap().len(), 1, "nothing was stored by the broken sessions");
    // a line that is too long ends the session
    let said = talk(port, &[&"X".repeat(3000)]);
    assert!(!said.contains("500 unknown"), "{said}");
    stop.store(true, Ordering::Relaxed);
    t.join().unwrap();
}
