//! `aisdlc bench -n N -- COMMAND ARGS`: run a command N times and report wall time statistics.
use crate::json::Json;
use crate::sqlite::Result;
use crate::vault::fail;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Debug)]
pub struct Stats {
    pub runs: usize,
    pub min: f64,
    pub mean: f64,
    pub median: f64,
    pub p95: f64,
    pub max: f64,
    pub stddev: f64,
}

/// Milliseconds in, statistics out. p95 is the nearest-rank value.
pub fn stats(samples: &[f64]) -> Option<Stats> {
    if samples.is_empty() {
        return None;
    }
    let mut v = samples.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let mean = v.iter().sum::<f64>() / n as f64;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
    let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    let rank = ((0.95 * n as f64).ceil() as usize).clamp(1, n);
    Some(Stats { runs: n, min: v[0], mean, median, p95: v[rank - 1], max: v[n - 1], stddev: var.sqrt() })
}

impl Stats {
    pub fn to_json(&self) -> Json {
        let r = |x: f64| Json::Num((x * 1000.0).round() / 1000.0);
        Json::obj([("runs", (self.runs as i64).into()), ("min_ms", r(self.min)), ("mean_ms", r(self.mean)), ("median_ms", r(self.median)), ("p95_ms", r(self.p95)), ("max_ms", r(self.max)), ("stddev_ms", r(self.stddev))])
    }

    pub fn table(&self) -> String {
        format!("runs {}  min {:.1} ms  mean {:.1} ms  median {:.1} ms  p95 {:.1} ms  max {:.1} ms  stddev {:.1} ms", self.runs, self.min, self.mean, self.median, self.p95, self.max, self.stddev)
    }
}

pub struct Options {
    pub runs: usize,
    pub warmup: usize,
    pub allow_fail: bool,
}

/// Run `command` (no shell). Output of the command is discarded. A failing run stops the benchmark unless `allow_fail`.
pub fn run(command: &[String], o: &Options) -> Result<Stats> {
    if command.is_empty() {
        return fail("no command: aisdlc bench -n 10 -- COMMAND ARGS");
    }
    if o.runs == 0 || o.runs > 10_000 {
        return fail("-n must be from 1 to 10000");
    }
    let once = || -> Result<(f64, bool)> {
        let start = Instant::now();
        let status = Command::new(&command[0]).args(&command[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| crate::sqlite::Error(format!("cannot run {}: {e}", command[0])))?;
        Ok((start.elapsed().as_secs_f64() * 1000.0, status.success()))
    };
    for _ in 0..o.warmup {
        once()?;
    }
    let mut samples = Vec::with_capacity(o.runs);
    for i in 0..o.runs {
        let (ms, ok) = once()?;
        if !ok && !o.allow_fail {
            return fail(format!("run {} of {} failed (exit code not 0); use --allow-fail to measure anyway", i + 1, o.runs));
        }
        samples.push(ms);
    }
    stats(&samples).ok_or_else(|| crate::sqlite::Error("no samples".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics() {
        let s = stats(&[10.0, 20.0, 30.0, 40.0]).unwrap();
        assert_eq!((s.min, s.max, s.mean, s.median), (10.0, 40.0, 25.0, 25.0));
        assert_eq!(s.p95, 40.0);
        assert!((s.stddev - 11.180339887).abs() < 1e-6);
        let one = stats(&[7.0]).unwrap();
        assert_eq!((one.median, one.p95, one.stddev), (7.0, 7.0, 0.0));
        assert!(stats(&[]).is_none());
        let twenty: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(stats(&twenty).unwrap().p95, 19.0, "nearest rank: ceil(0.95 * 20) = 19");
        assert_eq!(stats(&[3.0, 1.0, 2.0]).unwrap().median, 2.0, "unsorted input");
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_command_and_refuses_failures() {
        let ok = run(&["true".into()], &Options { runs: 5, warmup: 1, allow_fail: false }).unwrap();
        assert_eq!(ok.runs, 5);
        assert!(run(&["false".into()], &Options { runs: 3, warmup: 0, allow_fail: false }).unwrap_err().to_string().contains("failed"));
        assert_eq!(run(&["false".into()], &Options { runs: 3, warmup: 0, allow_fail: true }).unwrap().runs, 3);
        assert!(run(&["definitely-not-a-command-xyz".into()], &Options { runs: 1, warmup: 0, allow_fail: false }).is_err());
        assert!(run(&[], &Options { runs: 1, warmup: 0, allow_fail: false }).is_err());
        assert!(run(&["true".into()], &Options { runs: 0, warmup: 0, allow_fail: false }).is_err());
    }
}
