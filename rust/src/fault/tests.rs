use super::*;
use std::time::Instant;

/// An upstream that reads one request and answers with 1000 bytes of `x`.
fn upstream() -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    l.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let t = std::thread::spawn(move || {
        while !s2.load(Ordering::Relaxed) {
            match l.accept() {
                Ok((mut c, _)) => {
                    let _ = c.set_nonblocking(false);
                    let mut b = [0u8; 16];
                    let _ = c.read(&mut b);
                    let _ = c.write_all(&[b'x'; 1000]);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    });
    (addr, stop, t)
}

struct Proxy {
    port: u16,
    stop: Arc<AtomicBool>,
    t: std::thread::JoinHandle<()>,
}

fn proxy(up: &str, f: Faults) -> Proxy {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let (u, s2) = (up.to_string(), stop.clone());
    Proxy { port, stop, t: std::thread::spawn(move || serve(l, u, f, 7, s2)) }
}

impl Proxy {
    fn finish(self) {
        self.stop.store(true, Ordering::Relaxed);
        self.t.join().unwrap();
    }
}

/// Send a request and read until the end; the error is what a client would see.
fn ask(port: u16, wait: Duration) -> (Result<usize, std::io::ErrorKind>, Duration) {
    let started = Instant::now();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(wait)).unwrap();
    let _ = s.write_all(b"ping");
    let mut got = 0;
    let mut buf = [0u8; 4096];
    let r = loop {
        match s.read(&mut buf) {
            Ok(0) => break Ok(got),
            Ok(n) => got += n,
            Err(e) if got == 0 || e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => break Err(e.kind()),
            Err(_) => break Ok(got), // a reset after some data is a cut answer
        }
    };
    (r, started.elapsed())
}

#[test]
fn fate_follows_the_percents_in_order() {
    let f = Faults { refuse: 10, blackhole: 20, ..Faults::default() };
    assert_eq!((fate(&f, 0), fate(&f, 9), fate(&f, 10), fate(&f, 29), fate(&f, 30), fate(&f, 99)), (Fate::Refuse, Fate::Refuse, Fate::Blackhole, Fate::Blackhole, Fate::Pass, Fate::Pass));
    assert_eq!(fate(&Faults::default(), 0), Fate::Pass, "no fault set, nothing breaks");
    assert_eq!(fate(&Faults { refuse: 100, ..Faults::default() }, 99), Fate::Refuse);
    let (a, b) = (Rng::new(42), Rng::new(42));
    let rolls: Vec<u32> = (0..50).map(|_| a.roll()).collect();
    assert_eq!(rolls, (0..50).map(|_| b.roll()).collect::<Vec<_>>(), "the same seed repeats the run");
    let r = Rng::new(1);
    let low = (0..2000).filter(|_| fate(&Faults { refuse: 30, ..Faults::default() }, r.roll()) == Fate::Refuse).count();
    assert!((450..750).contains(&low), "about 30% of 2000, got {low}");
}

#[test]
fn a_proxy_with_no_fault_passes_everything_through() {
    let (up, ustop, ut) = upstream();
    let p = proxy(&up, Faults::default());
    assert_eq!(ask(p.port, Duration::from_secs(5)).0, Ok(1000));
    p.finish();
    ustop.store(true, Ordering::Relaxed);
    ut.join().unwrap();
}

#[test]
fn the_answer_can_be_cut_after_some_bytes() {
    let (up, ustop, ut) = upstream();
    let p = proxy(&up, Faults { cut_after: Some(100), ..Faults::default() });
    assert_eq!(ask(p.port, Duration::from_secs(5)).0, Ok(100));
    p.finish();
    ustop.store(true, Ordering::Relaxed);
    ut.join().unwrap();
}

#[test]
fn a_refused_connection_gets_nothing_and_a_black_hole_never_answers() {
    let (up, ustop, ut) = upstream();
    let refuse = proxy(&up, Faults { refuse: 100, ..Faults::default() });
    let (r, took) = ask(refuse.port, Duration::from_secs(5));
    assert!(matches!(r, Ok(0) | Err(_)) && took < Duration::from_secs(3), "{r:?} {took:?}");
    refuse.finish();
    let hole = proxy(&up, Faults { blackhole: 100, ..Faults::default() });
    let (r, took) = ask(hole.port, Duration::from_millis(500));
    assert!(matches!(r, Err(std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)), "the client must time out: {r:?}");
    assert!(took >= Duration::from_millis(450));
    hole.finish();
    ustop.store(true, Ordering::Relaxed);
    ut.join().unwrap();
}

#[test]
fn delays_make_the_call_slower_by_at_least_what_was_asked() {
    let (up, ustop, ut) = upstream();
    let p = proxy(&up, Faults { connect_delay_ms: 200, delay_ms: 100, ..Faults::default() });
    let (r, took) = ask(p.port, Duration::from_secs(5));
    assert_eq!(r, Ok(1000));
    assert!(took >= Duration::from_millis(400), "200 ms to connect + 100 ms for the request + 100 ms for the answer: {took:?}");
    p.finish();
    ustop.store(true, Ordering::Relaxed);
    ut.join().unwrap();
}
