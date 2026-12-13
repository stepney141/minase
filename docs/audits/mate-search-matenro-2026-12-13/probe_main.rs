//! 監査報告の試作を測る使い捨ての実行ファイル。`crates/minase/src/bin/` に置いて `--bin` でビルドする。
use std::num::NonZeroU32;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use minase::search::SearchClock;
use minase::search::mate::{MateGoal, MateSolver};
use minase_core::{Game, Rules, notation::sfen::parse_extended_sfen};

struct Wall(Instant);
impl SearchClock for Wall {
    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sfen = &args[1];
    let max_ply: u32 = args[2].parse().unwrap();
    let budget: u64 = args[3].parse().unwrap();
    let mib: usize = args.get(4).map_or(256, |s| s.parse().unwrap());
    let rules = Rules::JCSA;
    let position = parse_extended_sfen(sfen, rules.moves).unwrap().restore_position().unwrap();
    let game = Game::from_position(rules, position);
    let mut solver = MateSolver::new(mib).unwrap();
    let stop = AtomicBool::new(false);
    let clock = Wall(Instant::now());
    let result = solver
        .solve(&game, MateGoal::Any, budget, NonZeroU32::new(max_ply).unwrap(), &stop, &clock)
        .unwrap();
    let s = result.stats();
    println!(
        "core={:?} verified={:?} verification={:?} reason={:?} len={} visits={} nodes={} verifier_positions={} researches={} store_failures={} core={:?} verify={:?} research={:?} total={:?}",
        std::mem::discriminant(&result.core_status()), result.verified_status(), result.verification_status(), result.reason(),
        result.moves().len(), s.visits(), s.expanded_nodes(), s.verifier_positions(), s.researches(), s.store_failures(),
        s.core_duration(), s.verify_duration(), s.research_duration(), s.total_duration()
    );
}
