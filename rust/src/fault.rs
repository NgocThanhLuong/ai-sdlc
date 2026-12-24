//! `aisdlc fault`: a TCP proxy that breaks the connection on purpose, to test the retry, timeout and error
//! handling of a client: delay (before connecting, and on every chunk), refuse, black hole (accept and never
//! answer), and cut the answer after N bytes. It forwards bytes and understands no protocol, so it works for
//! HTTP, PostgreSQL, Redis, anything over TCP. Random choices use `--seed`, so a failing run can be repeated.
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Faults {
    /// wait this long before connecting to the upstream (slow connect)
    pub connect_delay_ms: u64,
    /// wait this long before forwarding each chunk, in both directions (slow network)
    pub delay_ms: u64,
    /// percent of connections closed at once
    pub refuse: u32,
    /// percent of connections accepted and then left without an answer
    pub blackhole: u32,
    /// close the connection after this many bytes went from the upstream to the client
    pub cut_after: Option<usize>,
}

#[derive(Debug, PartialEq)]
pub enum Fate {
    Refuse,
    Blackhole,
    Pass,
}

/// `roll` is a number 0..100. Refuse is checked first, then black hole, so the two percents add up (not multiply).
pub fn fate(f: &Faults, roll: u32) -> Fate {
    if roll < f.refuse {
        Fate::Refuse
    } else if roll < f.refuse.saturating_add(f.blackhole) {
        Fate::Blackhole
    } else {
        Fate::Pass
    }
}

/// A small deterministic generator (splitmix64): not for security, only to repeat a run with the same seed.
pub struct Rng(AtomicU64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(AtomicU64::new(seed))
    }
    pub fn roll(&self) -> u32 {
        let z = self.0.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % 100) as u32
    }
}

/// Copy bytes `from` to `to`, waiting `delay` before each chunk and stopping after `limit` bytes.
fn pump(mut from: TcpStream, mut to: TcpStream, delay: u64, limit: Option<usize>) {
    let mut buf = [0u8; 8192];
    let mut sent = 0usize;
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if delay > 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        let n = limit.map_or(n, |l| n.min(l - sent));
        if to.write_all(&buf[..n]).is_err() {
            break;
        }
        sent += n;
        if limit.is_some_and(|l| sent >= l) {
            break;
        }
    }
    let _ = to.shutdown(Shutdown::Both);
    let _ = from.shutdown(Shutdown::Both);
}

fn handle(client: TcpStream, upstream: &str, f: &Faults, rng: &Rng) {
    match fate(f, rng.roll()) {
        Fate::Refuse => {
            let _ = client.shutdown(Shutdown::Both);
        }
        Fate::Blackhole => {
            // keep the line open and read nothing useful, up to a minute or until the client gives up
            let _ = client.set_read_timeout(Some(Duration::from_secs(60)));
            let mut c = client;
            let mut sink = [0u8; 1024];
            while matches!(c.read(&mut sink), Ok(n) if n > 0) {}
        }
        Fate::Pass => {
            if f.connect_delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(f.connect_delay_ms));
            }
            let Some(server) = upstream.to_socket_addrs().ok().and_then(|mut a| a.find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(10)).ok())) else {
                let _ = client.shutdown(Shutdown::Both);
                return;
            };
            let (Ok(c2), Ok(s2)) = (client.try_clone(), server.try_clone()) else { return };
            let (delay, cut) = (f.delay_ms, f.cut_after);
            let up = std::thread::spawn(move || pump(client, server, delay, None));
            pump(s2, c2, delay, cut);
            let _ = up.join();
        }
    }
}

/// Serves until `stop` is set; one thread per connection.
pub fn serve(listener: TcpListener, upstream: String, f: Faults, seed: u64, stop: Arc<AtomicBool>) {
    let rng = Arc::new(Rng::new(seed));
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((c, _)) => {
                let _ = c.set_nonblocking(false);
                let (up, f, rng) = (upstream.clone(), f.clone(), rng.clone());
                std::thread::spawn(move || handle(c, &up, &f, &rng));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[cfg(test)]
mod tests;
