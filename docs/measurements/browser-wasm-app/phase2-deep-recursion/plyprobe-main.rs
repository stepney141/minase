//! Runs a USI script through LocalUsiSession with poll interval 0 and reports poll plies.
use minase::protocol::usi::local::*;
use std::{collections::VecDeque, sync::Mutex, time::{Duration, Instant}};

struct Host { lines: Mutex<VecDeque<String>>, plies: Mutex<Vec<u32>>, out: Mutex<Vec<String>>, start: Instant }
impl LocalHost for Host {
    fn take_line(&self) -> Option<ReceivedLine> {
        let line = self.lines.lock().unwrap().pop_front()?;
        Some(ReceivedLine { line, received_ms: self.now_ms() })
    }
    fn emit_line(&self, line: &str) { self.out.lock().unwrap().push(line.to_owned()); }
    fn now_ms(&self) -> f64 { self.start.elapsed().as_secs_f64() * 1000.0 }
    fn yield_to_host(&self, ply: u32) { self.plies.lock().unwrap().push(ply); }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let script = std::fs::read_to_string(&args[1]).unwrap();
    let net = std::fs::read(&args[2]).unwrap();
    let hash: usize = args[3].parse().unwrap();
    let sha = minase::eval::nnue::decode_network_file(&net).unwrap().sha256().to_owned();
    let mut session = LocalUsiSession::new(LocalSessionConfig {
        evaluation: LocalEvaluation::Nnue { bytes: &net, expected_sha256: sha },
        hash_default_mib: hash, hash_max_mib: hash, poll_interval: Duration::ZERO, byoyomi_margin_ms: 100,
    }).unwrap();
    let host = Host { lines: Mutex::new(script.lines().map(str::to_owned).collect()), plies: Mutex::new(vec![]), out: Mutex::new(vec![]), start: Instant::now() };
    session.drive(&host).unwrap();
    let plies = host.plies.lock().unwrap();
    let out = host.out.lock().unwrap();
    let deep = plies.iter().filter(|&&p| p >= 200).count();
    let last_info = out.iter().filter(|l| l.starts_with("info depth")).last().map(|l| l.split(" pv ").next().unwrap().to_owned()).unwrap_or_default();
    let best = out.iter().find(|l| l.starts_with("bestmove")).cloned().unwrap_or_default();
    let errors: Vec<_> = out.iter().filter(|l| l.contains("error")).collect();
    println!("polls={} deep200={} maxply={} last=[{}] {} errors={:?} ms={:.0}", plies.len(), deep, plies.iter().max().unwrap_or(&0), last_info, best, errors, host.now_ms());
}
