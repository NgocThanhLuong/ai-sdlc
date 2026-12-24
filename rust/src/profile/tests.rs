use super::*;

fn args(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

fn temp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("aisdlc-profile-{}", crate::util::random_hex(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn wraps_the_command_of_each_runtime() {
    let d = Path::new("/out");
    let (c, env) = wrap(Kind::CProfile, &args("python3 -m app --x"), d, "").unwrap();
    assert_eq!(c[..4], args("python3 -m cProfile -o")[..]);
    assert_eq!(c[5..], args("-m app --x")[..]);
    assert!(c[4].ends_with("cprofile.pstats") && env.is_none());
    let (c, _) = wrap(Kind::Tracemalloc, &args("/usr/bin/python job.py"), d, "").unwrap();
    assert_eq!((c[1].as_str(), c.last().unwrap().as_str()), ("-c", "job.py"));
    let (c, env) = wrap(Kind::Jfr, &args("mvn test"), d, "-Xmx1g").unwrap();
    let (key, value) = env.unwrap();
    assert_eq!((c, key.as_str()), (args("mvn test"), "JAVA_TOOL_OPTIONS"));
    assert!(value.starts_with("-Xmx1g -XX:StartFlightRecording=settings=profile,filename=/out"), "{value}");
    for bad in ["node app.js", "python -c pass", "python", "python -m"] {
        assert!(wrap(Kind::CProfile, &args(bad), d, "").is_err(), "{bad}");
    }
    assert!(wrap(Kind::Jfr, &[], d, "").is_err());
}

#[test]
fn refuses_bad_names_and_ids() {
    let d = temp();
    assert!(run(&d, Kind::CProfile, "../x", &args("python3 a.py")).is_err());
    for id in ["..", "../etc", "a/b", "", "nothing-here"] {
        assert!(show(&d, id, 5).is_err(), "{id}");
    }
    assert!(list(&d).is_empty());
    std::fs::remove_dir_all(d).unwrap();
}

/// Uses the real python3 of the test image.
#[cfg(unix)]
#[test]
fn profiles_a_python_script_and_shows_the_hot_function() {
    let d = temp();
    let script = d.join("work.py");
    std::fs::write(&script, "import sys\nkeep = [bytearray(100000) for _ in range(50)]\ndef slow_square(n):\n    return sum(i * i for i in range(n))\nslow_square(20000)\nsys.exit(int(sys.argv[1]))\n").unwrap();
    let command = vec!["python3".to_string(), script.to_string_lossy().into_owned(), "0".to_string()];
    let (id, code) = run(&d, Kind::CProfile, "cpu", &command).unwrap();
    assert_eq!(code, 0);
    assert!(show(&d, &id, 20).unwrap().contains("slow_square"));
    let mut failing = command.clone();
    failing[2] = "3".into();
    let (mem, code) = run(&d, Kind::Tracemalloc, "", &failing).unwrap();
    assert_eq!(code, 3, "the exit code of the program is kept and the profile still written");
    let text = show(&d, &mem, 5).unwrap();
    assert!(text.starts_with("peak_bytes ") && text.contains("work.py:2"), "{text}");
    assert_eq!(list(&d).len(), 2);
    assert!(std::fs::read_to_string(d.join(".ai-sdlc/.gitignore")).unwrap().contains("profiles/"));
    assert!(run(&d, Kind::CProfile, "", &args("python3 /no/such/file.py")).is_err());
    std::fs::remove_dir_all(d).unwrap();
}
