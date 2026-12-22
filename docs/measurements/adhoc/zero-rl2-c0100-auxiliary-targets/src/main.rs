use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;

use minase::datagen::hex;
use minase::nn::{Evaluator, ExecutionProvider, Network, OnnxEvaluator, Query};
use minase::search::SearchSnapshot;
use minase::search::mcts::gumbel::Gumbel;
use minase::search::mcts::tree::{NodeState, SelectionRule};
use minase::search::mcts::{DrawValue, Driver, Step};
use minase::training::records::{
    Exclusion, Origin, Outcome, Policy, Reader, TeacherKind, Value,
};
use minase_core::rng::{XorShift64, derive_seed};
use minase_core::{DrawReason, Game, GameResult, Move, Position, Rules, WinReason};
use serde::{Deserialize, Serialize};

const TREE_CAPACITY: usize = 16 * 1024 * 1024;
const NN_CACHE_BYTES: usize = 512 * 1024 * 1024;
const GUMBEL_VALUE_SCALE: f32 = 1.0;
const BATCH_SIZE: usize = 256;
const EPS_GRID: [f32; 7] = [0.005, 0.01, 0.02, 0.05, 0.10, 0.20, 0.50];

#[derive(Debug, Deserialize)]
struct SelfplayConfig {
    rules: String,
    generation_commit: String,
    network_sha256: String,
    seed: u64,
    start_position: String,
    games: u32,
    simulations: u32,
    resign_threshold: f64,
    max_ply: u32,
}

#[derive(Debug, Deserialize)]
struct CalibrationEntry {
    game: u32,
}

#[derive(Debug, Deserialize)]
struct SelfplaySummary {
    games: u64,
    no_resign_games: u64,
    resign_calibration_games: Vec<CalibrationEntry>,
    draw_reason_max_ply: u64,
    positions: u64,
    searches: u64,
    mate_in_three_games: u64,
    black_wins: u64,
    white_wins: u64,
    draws: u64,
    win_reason_royal_capture: u64,
    win_reason_repetition: u64,
    win_reason_piece_exhaustion: u64,
    win_reason_bare_king: u64,
    win_reason_stalemate: u64,
    win_reason_mate: u64,
    win_reason_resignation: u64,
    draw_reason_repetition: u64,
    draw_reason_piece_exhaustion: u64,
    draw_reason_bare_king: u64,
    draw_reason_agreement: u64,
    plies: u64,
    training_files: Vec<String>,
    training_positions: u64,
}

#[derive(Debug, Serialize)]
struct GameMeta {
    game_number: u32,
    is_validation: bool,
    no_resign: bool,
    moves_left_eligible: bool,
    result_code: u8, // 0: black, 1: white, 2: draw
    reason_name: String,
    entry_count: u32,
    ply_count: u32,
    training_positions: u32,
    full_visit_positions: u32,
}

#[derive(Debug, Serialize)]
struct BandAccumulator {
    eps: f32,
    ambiguous_positions: u64,
    pair_lo_sum: f64,
    pair_hi_sum: f64,
    band_lo_sum: f64,
    band_hi_sum: f64,
}

#[derive(Debug, Serialize)]
struct VerificationReport {
    checked_games: usize,
    total_training_positions: u64,
    mnsd_full_visit_positions: u64,
    mnsd_early_stop_positions: u64,
    rerun_also_full_visit_positions: u64,
    exact_visited_set_matches: u64,
    visited_set_mismatches: u64,
    cpu_checked_positions: u64,
    cpu_vs_trt_max_centered_diff: f64,
    cpu_vs_trt_max_pairwise_diff: f64,
    cpu_vs_trt_p99_pairwise_diff: f64,
    mnsd_unvisited_checked_positions: u64,
    mnsd_vs_trt_max_raw_pairwise_diff: f64,
    mnsd_vs_trt_p99_raw_pairwise_diff: f64,
    mnsd_vs_trt_max_excess_over_quant_bound: f64,
}

#[derive(Debug, Serialize)]
struct MetaOutput {
    cycle_dir: String,
    net_path: String,
    net_sha256: String,
    generation_commit: String,
    seed: u64,
    simulations: u32,
    resign_threshold: f64,
    max_ply: u32,
    total_games: u64,
    total_entries: u64,
    total_plies: u64,
    total_training_positions: u64,
    full_visit_positions: u64,
    early_stop_positions: u64,
    single_candidate_full_visit_positions: u64,
    reason_counts: BTreeMap<String, u64>,
    verification: VerificationReport,
    observed_eps_bounds: Vec<BandAccumulator>,
    grid_eps_bounds: Vec<BandAccumulator>,
    games: Vec<GameMeta>,
}

/// 53ビットの一様乱数を区間中点からGumbel乱数へ写す（`zero_selfplay/game.rs`と同一）。
fn gumbel_noise(random: u64) -> f32 {
    let unit = 1.0 / (1_u64 << 53) as f64;
    let u = ((random >> 11) as f64 + 0.5) * unit;
    let log_u = if u == 1.0 {
        (-0.5 * unit).ln_1p()
    } else {
        u.ln()
    };
    -(-log_u).ln() as f32
}

fn game_hash(seed: u64, game: u32) -> u64 {
    let mut value = seed ^ u64::from(game).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn is_validation(seed: u64, game: u32) -> bool {
    game_hash(seed, game).is_multiple_of(20)
}

fn classify_outcome(outcome: Outcome) -> Result<(u8, &'static str, bool), String> {
    match outcome {
        Outcome::Game(GameResult::Win { winner, reason }) => {
            let code = winner as u8;
            let (name, ml_ok) = match reason {
                WinReason::RoyalCapture => ("win_royal_capture", true),
                WinReason::Repetition => ("win_repetition", true),
                WinReason::PieceExhaustion => ("win_piece_exhaustion", true),
                WinReason::BareKing => ("win_bare_king", true),
                WinReason::Stalemate => ("win_stalemate", true),
                WinReason::Mate => ("win_mate", true),
                WinReason::Resignation => ("win_resignation", false),
            };
            Ok((code, name, ml_ok))
        }
        Outcome::Game(GameResult::Draw { reason }) => {
            let (name, ml_ok) = match reason {
                DrawReason::Repetition => ("draw_repetition", true),
                DrawReason::PieceExhaustion => ("draw_piece_exhaustion", true),
                DrawReason::BareKing => ("draw_bare_king", true),
                DrawReason::Agreement => {
                    return Err("unexpected DrawReason::Agreement in selfplay MNSD".to_owned());
                }
            };
            Ok((2, name, ml_ok))
        }
        Outcome::MateInThree { winner } => Ok((winner as u8, "win_mate_in_three", true)),
        Outcome::MaxPlyDraw => Ok((2, "draw_max_ply", false)),
        Outcome::EvaluationAdjudication { .. } => {
            Err("unexpected Outcome::EvaluationAdjudication in selfplay MNSD".to_owned())
        }
        Outcome::NotFromGame => Err("unexpected Outcome::NotFromGame in selfplay MNSD".to_owned()),
    }
}

fn count_pieces(pos: &Position) -> u8 {
    pos.occupied().into_iter().count() as u8
}

/// (score, move_index) を Gumbel の `argmax` と同じ規則（厳密に大きい場合のみ更新＝同点は小さい index 優先）で降順整列する。
fn sort_scores_desc(logits: &[f32], noise: &[f32]) -> Vec<(f32, usize)> {
    let max_logit = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut pairs: Vec<(f32, usize)> = logits
        .iter()
        .enumerate()
        .map(|(i, &l)| ((noise[i] + (l - max_logit)).max(-1e9), i))
        .collect();
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    pairs
}

struct PendingEval {
    record_idx: usize,
    position: Position,
    root_moves: Vec<Move>,
    noise: Vec<f32>,
    candidates: Vec<(usize, u16)>, // (index in root_moves, quantized prob)
}

#[repr(C)]
struct RawRow {
    game: u32,
    ply: u16,
    rem_to_end: u16,
    rem_to_last_val: u16,
    piece_count: u8,
    flags: u8, // bit0: is_val, bit1: no_resign, bit2: ml_eligible, bit3: full_visits
    v: f32,
    y: f32,
    z: f32,
    u_soft: f32,
    u_main: f32,
    tv: f32,
    inc_unvis: f32,
    gap: f32,
}

impl RawRow {
    fn write_le(&self, w: &mut impl Write) -> std::io::Result<()> {
        w.write_all(&self.game.to_le_bytes())?;
        w.write_all(&self.ply.to_le_bytes())?;
        w.write_all(&self.rem_to_end.to_le_bytes())?;
        w.write_all(&self.rem_to_last_val.to_le_bytes())?;
        w.write_all(&[self.piece_count, self.flags])?;
        w.write_all(&self.v.to_le_bytes())?;
        w.write_all(&self.y.to_le_bytes())?;
        w.write_all(&self.z.to_le_bytes())?;
        w.write_all(&self.u_soft.to_le_bytes())?;
        w.write_all(&self.u_main.to_le_bytes())?;
        w.write_all(&self.tv.to_le_bytes())?;
        w.write_all(&self.inc_unvis.to_le_bytes())?;
        w.write_all(&self.gap.to_le_bytes())?;
        Ok(())
    }
}

fn run_single_gumbel_search(
    snapshot: SearchSnapshot,
    noise: Vec<f32>,
    simulations: u32,
    evaluator: &mut dyn Evaluator,
) -> Result<(u32, Vec<bool>), String> {
    let mut driver = Driver::new(snapshot, TREE_CAPACITY, DrawValue::SelfPlay)
        .map_err(|e| format!("Driver::new failed: {e}"))?;
    let gumbel = Gumbel::new(noise, simulations, GUMBEL_VALUE_SCALE)
        .map_err(|e| format!("Gumbel::new failed: {e}"))?;
    let mut logits = Vec::new();
    let mut values = Vec::new();
    loop {
        let root = driver.tree().root();
        let sum_visits: u64 = root.edges.iter().map(|e| u64::from(e.visits)).sum();
        if matches!(root.state, NodeState::Proven(_)) || sum_visits >= u64::from(simulations) {
            let total = sum_visits as u32;
            let visited = root.edges.iter().map(|e| e.visits > 0).collect();
            return Ok((total, visited));
        }
        match driver
            .select_leaf(SelectionRule::Gumbel(&gumbel))
            .map_err(|e| format!("select_leaf failed: {e}"))?
        {
            Step::Evaluate(req) => {
                evaluator
                    .evaluate(&[req.query()], &mut logits, &mut values)
                    .map_err(|e| format!("evaluate failed: {e}"))?;
                driver
                    .evaluate(&req, &logits, values[0])
                    .map_err(|e| format!("driver.evaluate failed: {e}"))?;
            }
            Step::BackedUp => {}
            Step::Collision => return Err("unexpected collision in single-leaf Gumbel".to_owned()),
            Step::Capacity => return Err("unexpected capacity exhaustion in Gumbel".to_owned()),
        }
    }
}

fn flush_batch(
    batch: &mut Vec<PendingEval>,
    rows: &mut [RawRow],
    evaluator: &mut dyn Evaluator,
    grid_acc: &mut [BandAccumulator],
    obs_acc: &mut [BandAccumulator],
    obs_eps_values: &[f32],
    single_cand_count: &mut u64,
) -> Result<(), String> {
    if batch.is_empty() {
        return Ok(());
    }
    let queries: Vec<Query<'_>> = batch
        .iter()
        .map(|item| Query {
            position: &item.position,
            moves: &item.root_moves,
        })
        .collect();
    let mut all_logits = Vec::new();
    let mut all_values = Vec::new();
    evaluator
        .evaluate(&queries, &mut all_logits, &mut all_values)
        .map_err(|e| format!("batch evaluate failed: {e}"))?;

    let mut offset = 0usize;
    for item in batch.drain(..) {
        let m = item.root_moves.len();
        let logits = &all_logits[offset..offset + m];
        offset += m;

        if item.candidates.len() == 1 {
            *single_cand_count += 1;
        }

        let k = 16usize.min(32).min(m);
        let sorted = sort_scores_desc(logits, &item.noise);
        let mut rank_of_move = vec![0usize; m];
        for (rank, &(_, mv_idx)) in sorted.iter().enumerate() {
            rank_of_move[mv_idx] = rank;
        }

        let gap = if k < m {
            sorted[k - 1].0 - sorted[k].0
        } else {
            f32::INFINITY
        };

        let mut p_vec = Vec::with_capacity(item.candidates.len());
        let mut s_raw = Vec::with_capacity(item.candidates.len());
        let mut s_sum = 0.0_f64;
        for &(_, q) in &item.candidates {
            let p = f64::from(q) / 65535.0;
            let sr = p.powf(0.25);
            p_vec.push(p);
            s_raw.push(sr);
            s_sum += sr;
        }

        let mut u_soft = 0.0_f64;
        let mut u_main = 0.0_f64;
        let mut tv = 0.0_f64;
        let mut inc_unvis = 0.0_f64;
        let mut s_by_rank = vec![0.0_f64; m];

        for (idx, &(mv_idx, _)) in item.candidates.iter().enumerate() {
            let p = p_vec[idx];
            let s = s_raw[idx] / s_sum;
            let r = rank_of_move[mv_idx];
            s_by_rank[r] = s;
            let diff = s - p;
            tv += 0.5 * diff.abs();
            if r >= k {
                u_soft += s;
                u_main += p;
                if diff > 0.0 {
                    inc_unvis += diff;
                }
            }
        }

        let row = &mut rows[item.record_idx];
        row.u_soft = u_soft as f32;
        row.u_main = u_main as f32;
        row.tv = tv as f32;
        row.inc_unvis = inc_unvis as f32;
        row.gap = gap;

        for (acc_slice, eps_slice) in [
            (&mut *grid_acc, &EPS_GRID[..]),
            (&mut *obs_acc, obs_eps_values),
        ] {
            for (acc, &eps) in acc_slice.iter_mut().zip(eps_slice.iter()) {
                if k < m && gap < eps {
                    acc.ambiguous_positions += 1;
                    acc.pair_lo_sum += u_soft - s_by_rank[k];
                    acc.pair_hi_sum += u_soft + s_by_rank[k - 1];

                    let s_k = sorted[k].0;
                    let s_km1 = sorted[k - 1].0;
                    let mut extra_unvis = 0.0_f64;
                    for r in 0..k {
                        if sorted[r].0 - s_k < eps {
                            extra_unvis += s_by_rank[r];
                        }
                    }
                    let mut extra_vis = 0.0_f64;
                    for r in k..m {
                        if s_km1 - sorted[r].0 < eps {
                            extra_vis += s_by_rank[r];
                        }
                    }
                    acc.band_lo_sum += u_soft - extra_vis;
                    acc.band_hi_sum += u_soft + extra_unvis;
                } else {
                    acc.pair_lo_sum += u_soft;
                    acc.pair_hi_sum += u_soft;
                    acc.band_lo_sum += u_soft;
                    acc.band_hi_sum += u_soft;
                }
            }
        }
    }
    Ok(())
}

fn parse_args() -> Result<(PathBuf, PathBuf, PathBuf, PathBuf), String> {
    let mut cycle_dir = None;
    let mut net_path = None;
    let mut cache_root = None;
    let mut out_dir = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cycle-dir" => cycle_dir = args.next().map(PathBuf::from),
            "--net" => net_path = args.next().map(PathBuf::from),
            "--cache-root" => cache_root = args.next().map(PathBuf::from),
            "--out-dir" => out_dir = args.next().map(PathBuf::from),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok((
        cycle_dir.ok_or("missing --cycle-dir")?,
        net_path.ok_or("missing --net")?,
        cache_root.ok_or("missing --cache-root")?,
        out_dir.ok_or("missing --out-dir")?,
    ))
}

fn run() -> Result<(), String> {
    let (cycle_dir, net_path, cache_root, out_dir) = parse_args()?;
    fs::create_dir_all(&cache_root).map_err(|e| format!("create cache_root: {e}"))?;
    fs::create_dir_all(&out_dir).map_err(|e| format!("create out_dir: {e}"))?;

    let config: SelfplayConfig = serde_json::from_reader(BufReader::new(
        File::open(cycle_dir.join("config.json")).map_err(|e| format!("open config.json: {e}"))?,
    ))
    .map_err(|e| format!("parse config.json: {e}"))?;

    let summary: SelfplaySummary = serde_json::from_reader(BufReader::new(
        File::open(cycle_dir.join("summary.json"))
            .map_err(|e| format!("open summary.json: {e}"))?,
    ))
    .map_err(|e| format!("parse summary.json: {e}"))?;

    if config.rules != "L1,L2,P0,P3,R1,E1,E3"
        || config.start_position != "initial"
        || config.simulations != 32
        || u64::from(config.games) != summary.games
        || summary.searches != summary.training_positions
        || summary.draw_reason_agreement != 0
    {
        return Err(format!(
            "unexpected config/summary: rules={}, start_position={}, simulations={}, games={}",
            config.rules, config.start_position, config.simulations, config.games
        ));
    }

    let network = Network::read(&net_path).map_err(|e| format!("read network: {e}"))?;
    let net_sha = hex(network.sha256());
    if net_sha != config.network_sha256 {
        return Err(format!(
            "network sha256 mismatch: got {net_sha}, expected {}",
            config.network_sha256
        ));
    }

    eprintln!("Initializing TensorRT and CPU evaluators...");
    let cache_nz = NonZeroUsize::new(NN_CACHE_BYTES).unwrap();
    let mut eval_trt_verify = OnnxEvaluator::new(
        &network,
        &ExecutionProvider::TensorRt {
            cache_root: cache_root.clone(),
            device_id: 0,
        },
        NonZeroUsize::new(1).unwrap(),
    )
    .map_err(|e| format!("init TensorRT single evaluator: {e}"))?
    .with_output_cache(cache_nz);

    let mut eval_cpu = OnnxEvaluator::new(
        &network,
        &ExecutionProvider::Cpu,
        NonZeroUsize::new(1).unwrap(),
    )
    .map_err(|e| format!("init CPU evaluator: {e}"))?;

    // 第1パス: 先頭20局の照合を行い、実測の再評価誤差上限を確定する
    eprintln!("Verifying reconstruction on first 20 games (chunk-00000.mnsd)...");
    let first_chunk_path = cycle_dir.join(&summary.training_files[0]);
    let mut first_reader = Reader::new(BufReader::new(
        File::open(&first_chunk_path).map_err(|e| format!("open first chunk: {e}"))?,
    ))
    .map_err(|e| format!("Reader::new first chunk: {e}"))?;

    let mut ver_total_pos = 0u64;
    let mut ver_full_pos = 0u64;
    let mut ver_early_pos = 0u64;
    let mut ver_rerun_full = 0u64;
    let mut ver_exact_match = 0u64;
    let mut ver_mismatch = 0u64;
    let mut cpu_checked = 0u64;
    let mut cpu_max_centered = 0.0_f64;
    let mut cpu_pairwise_diffs = Vec::new();
    let mut mnsd_unvis_checked = 0u64;
    let mut mnsd_raw_diffs = Vec::new();
    let mut mnsd_max_excess = 0.0_f64;
    let mut checked_games = 0usize;

    while checked_games < 20 {
        let Some(decoded) = first_reader
            .read_game()
            .map_err(|e| format!("read_game verify: {e}"))?
        else {
            return Err("fewer than 20 games in first chunk".to_owned());
        };
        let rec = decoded.record();
        checked_games += 1;
        let expected_num = checked_games as u32;
        if rec.game_number() != expected_num {
            return Err(format!(
                "expected game number {expected_num}, got {}",
                rec.game_number()
            ));
        }

        let g_seed = derive_seed(config.seed, u64::from(rec.game_number()));
        let mut rng = XorShift64::new(derive_seed(g_seed.get(), 1));
        let mut game = Game::from_position(Rules::LISHOGI, rec.start_position().clone());

        let mut logits_trt = Vec::new();
        let mut vals_trt = Vec::new();
        let mut logits_cpu = Vec::new();
        let mut vals_cpu = Vec::new();

        for (idx, entry) in rec.entries().iter().enumerate() {
            let is_last = idx + 1 == rec.entries().len();
            if entry.value() == Value::None {
                if !is_last {
                    return Err(format!("absent value before last entry in game {expected_num}"));
                }
                continue;
            }
            ver_total_pos += 1;
            let snap = SearchSnapshot::from_game(&game)
                .map_err(|e| format!("SearchSnapshot failed: {e}"))?;
            let root_moves = snap.root_moves().to_vec();
            let noise: Vec<f32> = (0..root_moves.len())
                .map(|_| gumbel_noise(rng.next()))
                .collect();

            eval_trt_verify
                .evaluate(
                    &[Query {
                        position: game.position(),
                        moves: &root_moves,
                    }],
                    &mut logits_trt,
                    &mut vals_trt,
                )
                .map_err(|e| format!("eval_trt_verify root failed: {e}"))?;

            // 先頭20局のうち40手おき（約340局面）でCPU FP32との直接logit差も測る
            if ver_total_pos % 40 == 1 {
                eval_cpu
                    .evaluate(
                        &[Query {
                            position: game.position(),
                            moves: &root_moves,
                        }],
                        &mut logits_cpu,
                        &mut vals_cpu,
                    )
                    .map_err(|e| format!("eval_cpu failed: {e}"))?;
                cpu_checked += 1;
                let n = logits_trt.len();
                let mean_t = logits_trt.iter().map(|&x| f64::from(x)).sum::<f64>() / n as f64;
                let mean_c = logits_cpu.iter().map(|&x| f64::from(x)).sum::<f64>() / n as f64;
                let mut min_d = f64::INFINITY;
                let mut max_d = f64::NEG_INFINITY;
                for (&lt, &lc) in logits_trt.iter().zip(logits_cpu.iter()) {
                    let ct = f64::from(lt) - mean_t;
                    let cc = f64::from(lc) - mean_c;
                    let diff = ct - cc;
                    cpu_max_centered = cpu_max_centered.max(diff.abs());
                    min_d = min_d.min(diff);
                    max_d = max_d.max(diff);
                }
                cpu_pairwise_diffs.push(max_d - min_d);
            }

            let sorted = sort_scores_desc(&logits_trt, &noise);
            let k = 16usize.min(32).min(root_moves.len());
            let mut recon_visited = vec![false; root_moves.len()];
            for &(_, mv_idx) in &sorted[..k] {
                recon_visited[mv_idx] = true;
            }

            let visits = entry.visits().ok_or("missing visits")?;
            if visits == 32 {
                ver_full_pos += 1;
                let (rerun_visits, actual_visited) =
                    run_single_gumbel_search(snap, noise, 32, &mut eval_trt_verify)?;
                if rerun_visits == 32 {
                    ver_rerun_full += 1;
                    if actual_visited == recon_visited {
                        ver_exact_match += 1;
                    } else {
                        ver_mismatch += 1;
                    }
                }

                // MNSD記録の未訪問手（q >= 128）から生成機RTX 4090と作業機RTX 3060 Tiのlogit差を計測
                if let Policy::Candidates(cands) = entry.policy() {
                    let mut diffs = Vec::new();
                    for &(mv, q) in cands {
                        if q >= 128 {
                            if let Some(pos_idx) = root_moves.iter().position(|&m| m == mv) {
                                if !recon_visited[pos_idx] {
                                    let log_q = f64::from(q).ln();
                                    let d = log_q - f64::from(logits_trt[pos_idx]);
                                    let q_err = 0.5 / (f64::from(q) - 0.5);
                                    diffs.push((d, q_err));
                                }
                            }
                        }
                    }
                    if diffs.len() >= 2 {
                        mnsd_unvis_checked += 1;
                        let mut max_raw = 0.0_f64;
                        for i in 0..diffs.len() {
                            for j in (i + 1)..diffs.len() {
                                let raw = (diffs[i].0 - diffs[j].0).abs();
                                max_raw = max_raw.max(raw);
                                let excess = (raw - (diffs[i].1 + diffs[j].1)).max(0.0);
                                mnsd_max_excess = mnsd_max_excess.max(excess);
                            }
                        }
                        mnsd_raw_diffs.push(max_raw);
                    }
                }
            } else {
                ver_early_pos += 1;
            }

            if let Some(mv) = entry.played_move() {
                game.play(mv)
                    .map_err(|e| format!("game.play verify failed: {e}"))?;
            }
        }
    }

    cpu_pairwise_diffs.sort_by(|a, b| a.total_cmp(b));
    mnsd_raw_diffs.sort_by(|a, b| a.total_cmp(b));
    let pct99 = |v: &[f64]| -> f64 {
        if v.is_empty() {
            0.0
        } else {
            let idx = ((v.len() as f64 * 0.99).ceil() as usize)
                .saturating_sub(1)
                .min(v.len() - 1);
            v[idx]
        }
    };
    let cpu_max_pair = cpu_pairwise_diffs.last().copied().unwrap_or(0.0);
    let cpu_p99_pair = pct99(&cpu_pairwise_diffs);
    let mnsd_max_raw = mnsd_raw_diffs.last().copied().unwrap_or(0.0);
    let mnsd_p99_raw = pct99(&mnsd_raw_diffs);

    let verification = VerificationReport {
        checked_games,
        total_training_positions: ver_total_pos,
        mnsd_full_visit_positions: ver_full_pos,
        mnsd_early_stop_positions: ver_early_pos,
        rerun_also_full_visit_positions: ver_rerun_full,
        exact_visited_set_matches: ver_exact_match,
        visited_set_mismatches: ver_mismatch,
        cpu_checked_positions: cpu_checked,
        cpu_vs_trt_max_centered_diff: cpu_max_centered,
        cpu_vs_trt_max_pairwise_diff: cpu_max_pair,
        cpu_vs_trt_p99_pairwise_diff: cpu_p99_pair,
        mnsd_unvisited_checked_positions: mnsd_unvis_checked,
        mnsd_vs_trt_max_raw_pairwise_diff: mnsd_max_raw,
        mnsd_vs_trt_p99_raw_pairwise_diff: mnsd_p99_raw,
        mnsd_vs_trt_max_excess_over_quant_bound: mnsd_max_excess,
    };
    eprintln!(
        "Verification done: exact_matches={}/{}, mismatches={}, cpu_max_pair={:.5}, mnsd_max_raw={:.5}, mnsd_max_excess={:.5}",
        ver_exact_match,
        ver_rerun_full,
        ver_mismatch,
        cpu_max_pair,
        mnsd_max_raw,
        mnsd_max_excess
    );
    drop(eval_trt_verify);
    drop(eval_cpu);

    let obs_eps_values = vec![
        cpu_max_pair as f32,
        mnsd_max_excess as f32,
        mnsd_max_raw as f32,
    ];
    let mut grid_acc: Vec<BandAccumulator> = EPS_GRID
        .iter()
        .map(|&eps| BandAccumulator {
            eps,
            ambiguous_positions: 0,
            pair_lo_sum: 0.0,
            pair_hi_sum: 0.0,
            band_lo_sum: 0.0,
            band_hi_sum: 0.0,
        })
        .collect();
    let mut obs_acc: Vec<BandAccumulator> = obs_eps_values
        .iter()
        .map(|&eps| BandAccumulator {
            eps,
            ambiguous_positions: 0,
            pair_lo_sum: 0.0,
            pair_hi_sum: 0.0,
            band_lo_sum: 0.0,
            band_hi_sum: 0.0,
        })
        .collect();

    let mut eval_trt_batch = OnnxEvaluator::new(
        &network,
        &ExecutionProvider::TensorRt {
            cache_root,
            device_id: 0,
        },
        NonZeroUsize::new(BATCH_SIZE).unwrap(),
    )
    .map_err(|e| format!("init TensorRT batch evaluator: {e}"))?
    .with_output_cache(cache_nz);

    // 第2パス: 全20チャンク・全1,986局の完全走査とバッチ推論
    let mut total_games = 0u64;
    let mut total_entries = 0u64;
    let mut total_plies = 0u64;
    let mut total_training_positions = 0u64;
    let mut full_visit_positions = 0u64;
    let mut early_stop_positions = 0u64;
    let mut single_cand_count = 0u64;
    let mut reason_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut no_resign_seen = BTreeSet::new();
    let mut game_metas = Vec::with_capacity(summary.games as usize);
    let mut rows: Vec<RawRow> = Vec::with_capacity(summary.training_positions as usize);
    let mut batch: Vec<PendingEval> = Vec::with_capacity(BATCH_SIZE);

    for (chunk_idx, filename) in summary.training_files.iter().enumerate() {
        eprintln!(
            "Processing chunk {}/{}: {} ...",
            chunk_idx + 1,
            summary.training_files.len(),
            filename
        );
        let path = cycle_dir.join(filename);
        let mut reader = Reader::new(BufReader::new(
            File::open(&path).map_err(|e| format!("open {filename}: {e}"))?,
        ))
        .map_err(|e| format!("Reader::new {filename}: {e}"))?;

        let h = reader.header();
        if h.rules() != Rules::LISHOGI
            || h.seed() != config.seed
            || h.teacher_kind() != TeacherKind::Mcts
            || h.teacher_search_budget() != u64::from(config.simulations)
            || h.network_checksum() != network.sha256()
        {
            return Err(format!("header mismatch in {filename}"));
        }

        while let Some(decoded) = reader
            .read_game()
            .map_err(|e| format!("read_game {filename}: {e}"))?
        {
            let rec = decoded.record();
            let gnum = rec.game_number();
            if rec.origin() != Origin::RandomSelfplay || rec.start_ply() != 0 {
                return Err(format!("unexpected origin or start_ply in game {gnum}"));
            }
            if rec.start_position() != &Position::initial() {
                return Err(format!("start_position is not initial in game {gnum}"));
            }

            total_games += 1;
            let entries = rec.entries();
            let n_entries = entries.len();
            total_entries += n_entries as u64;

            let (result_code, reason_name, reason_ml_ok) = classify_outcome(rec.outcome())?;
            *reason_counts.entry(reason_name.to_owned()).or_insert(0) += 1;

            let no_resign = (gnum - 1) % 10 == 0;
            if no_resign {
                no_resign_seen.insert(gnum);
            }
            let ml_eligible = no_resign && reason_ml_ok;
            let is_val = is_validation(config.seed, gnum);

            // 価値を持つ範囲の検査と短期価値 y(t) の逆向き計算
            let resigned = reason_name == "win_resignation";
            let expected_valued_len = if resigned { n_entries } else { n_entries - 1 };
            if !resigned {
                let last = &entries[n_entries - 1];
                if last.value() != Value::None
                    || last.policy() != &Policy::None
                    || last.played_move().is_some()
                {
                    return Err(format!(
                        "non-resigned game {gnum} last entry unexpectedly has teacher data"
                    ));
                }
            }
            let ply_count = entries.iter().filter(|e| e.played_move().is_some()).count() as u32;
            total_plies += u64::from(ply_count);

            let mut v_vec = Vec::with_capacity(expected_valued_len);
            for (idx, entry) in entries[..expected_valued_len].iter().enumerate() {
                if entry.exclusion() != Exclusion::None || entry.policy() == &Policy::None {
                    return Err(format!(
                        "unexpected exclusion or missing policy at game {gnum} entry {idx}"
                    ));
                }
                let Value::Mcts(vq) = entry.value() else {
                    return Err(format!(
                        "missing MCTS value before end at game {gnum} entry {idx}"
                    ));
                };
                v_vec.push(f64::from(vq) / 65535.0);
            }

            let mut y_vec = vec![0.0_f64; expected_valued_len];
            if expected_valued_len > 0 {
                let last_j = expected_valued_len - 1;
                y_vec[last_j] = v_vec[last_j];
                for t in (0..last_j).rev() {
                    y_vec[t] = (1.0 / 6.0) * v_vec[t] + (5.0 / 6.0) * (1.0 - y_vec[t + 1]);
                }
            }

            let g_seed = derive_seed(config.seed, u64::from(gnum));
            let mut rng = XorShift64::new(derive_seed(g_seed.get(), 1));
            let mut game = Game::from_position(Rules::LISHOGI, rec.start_position().clone());
            let mut game_full_visits = 0u32;

            for t in 0..expected_valued_len {
                let entry = &entries[t];
                let pos = &decoded.positions()[t];
                if pos != game.position() {
                    return Err(format!("position mismatch at game {gnum} ply {t}"));
                }
                let snap = SearchSnapshot::from_game(&game)
                    .map_err(|e| format!("SearchSnapshot at game {gnum} ply {t}: {e}"))?;
                let root_moves = snap.root_moves().to_vec();
                let noise: Vec<f32> = (0..root_moves.len())
                    .map(|_| gumbel_noise(rng.next()))
                    .collect();

                let visits = entry.visits().ok_or("missing visits")?;
                let full_vis = visits == config.simulations;
                if full_vis {
                    full_visit_positions += 1;
                    game_full_visits += 1;
                } else if visits < config.simulations {
                    early_stop_positions += 1;
                } else {
                    return Err(format!(
                        "visits {visits} exceeded simulations {} at game {gnum} ply {t}",
                        config.simulations
                    ));
                }

                let side = pos.side_to_move() as u8;
                let z = if result_code == 2 {
                    0.5_f32
                } else if result_code == side {
                    1.0_f32
                } else {
                    0.0_f32
                };

                let rem_to_end = ((n_entries - 1) - t) as u16;
                let rem_to_last_val = ((expected_valued_len - 1) - t) as u16;
                let flags = (u8::from(is_val))
                    | (u8::from(no_resign) << 1)
                    | (u8::from(ml_eligible) << 2)
                    | (u8::from(full_vis) << 3);

                let record_idx = rows.len();
                rows.push(RawRow {
                    game: gnum,
                    ply: t as u16,
                    rem_to_end,
                    rem_to_last_val,
                    piece_count: count_pieces(pos),
                    flags,
                    v: v_vec[t] as f32,
                    y: y_vec[t] as f32,
                    z,
                    u_soft: f32::NAN,
                    u_main: f32::NAN,
                    tv: f32::NAN,
                    inc_unvis: f32::NAN,
                    gap: f32::NAN,
                });
                total_training_positions += 1;

                if full_vis {
                    let cands: Vec<(usize, u16)> = match entry.policy() {
                        Policy::Candidates(list) => {
                            let mut mapped = Vec::with_capacity(list.len());
                            for &(mv, q) in list {
                                let idx = root_moves.iter().position(|&m| m == mv).ok_or_else(
                                    || format!("policy candidate not in root_moves at game {gnum} ply {t}"),
                                )?;
                                mapped.push((idx, q));
                            }
                            mapped
                        }
                        Policy::PlayedMove => {
                            let mv = entry.played_move().ok_or("PlayedMove without move")?;
                            let idx = root_moves
                                .iter()
                                .position(|&m| m == mv)
                                .ok_or("PlayedMove not in root_moves")?;
                            vec![(idx, 65535)]
                        }
                        Policy::None => return Err("unexpected Policy::None".to_owned()),
                    };
                    batch.push(PendingEval {
                        record_idx,
                        position: pos.clone(),
                        root_moves,
                        noise,
                        candidates: cands,
                    });
                    if batch.len() == BATCH_SIZE {
                        flush_batch(
                            &mut batch,
                            &mut rows,
                            &mut eval_trt_batch,
                            &mut grid_acc,
                            &mut obs_acc,
                            &obs_eps_values,
                            &mut single_cand_count,
                        )?;
                    }
                }

                if let Some(mv) = entry.played_move() {
                    game.play(mv)
                        .map_err(|e| format!("game.play failed at game {gnum} ply {t}: {e}"))?;
                }
            }

            game_metas.push(GameMeta {
                game_number: gnum,
                is_validation: is_val,
                no_resign,
                moves_left_eligible: ml_eligible,
                result_code,
                reason_name: reason_name.to_owned(),
                entry_count: n_entries as u32,
                ply_count,
                training_positions: expected_valued_len as u32,
                full_visit_positions: game_full_visits,
            });
        }
    }

    flush_batch(
        &mut batch,
        &mut rows,
        &mut eval_trt_batch,
        &mut grid_acc,
        &mut obs_acc,
        &obs_eps_values,
        &mut single_cand_count,
    )?;

    // summary.json との厳密な整合検査
    let calib_set: BTreeSet<u32> = summary
        .resign_calibration_games
        .iter()
        .map(|g| g.game)
        .collect();
    if total_games != summary.games
        || total_training_positions != summary.training_positions
        || total_training_positions != summary.positions
        || total_plies != summary.plies
        || no_resign_seen.len() as u64 != summary.no_resign_games
        || no_resign_seen != calib_set
    {
        return Err(format!(
            "summary count mismatch: games={total_games}/{}, pos={total_training_positions}/{}, plies={total_plies}/{}",
            summary.games, summary.training_positions, summary.plies
        ));
    }

    let get_rc = |k: &str| reason_counts.get(k).copied().unwrap_or(0);
    let checks = [
        (get_rc("win_royal_capture"), summary.win_reason_royal_capture, "win_royal_capture"),
        (get_rc("win_repetition"), summary.win_reason_repetition, "win_repetition"),
        (get_rc("win_piece_exhaustion"), summary.win_reason_piece_exhaustion, "win_piece_exhaustion"),
        (get_rc("win_bare_king"), summary.win_reason_bare_king, "win_bare_king"),
        (get_rc("win_stalemate"), summary.win_reason_stalemate, "win_stalemate"),
        (get_rc("win_mate"), summary.win_reason_mate, "win_mate"),
        (get_rc("win_resignation"), summary.win_reason_resignation, "win_resignation"),
        (get_rc("win_mate_in_three"), summary.mate_in_three_games, "mate_in_three_games"),
        (get_rc("draw_repetition"), summary.draw_reason_repetition, "draw_repetition"),
        (get_rc("draw_piece_exhaustion"), summary.draw_reason_piece_exhaustion, "draw_piece_exhaustion"),
        (get_rc("draw_bare_king"), summary.draw_reason_bare_king, "draw_bare_king"),
        (get_rc("draw_max_ply"), summary.draw_reason_max_ply, "draw_max_ply"),
    ];
    for (got, exp, name) in checks {
        if got != exp {
            return Err(format!("reason count mismatch for {name}: got {got}, expected {exp}"));
        }
    }
    let b_wins = game_metas.iter().filter(|g| g.result_code == 0).count() as u64;
    let w_wins = game_metas.iter().filter(|g| g.result_code == 1).count() as u64;
    let draws = game_metas.iter().filter(|g| g.result_code == 2).count() as u64;
    if b_wins != summary.black_wins || w_wins != summary.white_wins || draws != summary.draws {
        return Err("black_wins/white_wins/draws mismatch".to_owned());
    }

    // 書き出し
    let mut bin_writer = BufWriter::new(
        File::create(out_dir.join("positions.bin"))
            .map_err(|e| format!("create positions.bin: {e}"))?,
    );
    for row in &rows {
        row.write_le(&mut bin_writer)
            .map_err(|e| format!("write positions.bin: {e}"))?;
    }
    bin_writer
        .flush()
        .map_err(|e| format!("flush positions.bin: {e}"))?;

    let meta = MetaOutput {
        cycle_dir: cycle_dir.display().to_string(),
        net_path: net_path.display().to_string(),
        net_sha256: net_sha,
        generation_commit: config.generation_commit,
        seed: config.seed,
        simulations: config.simulations,
        resign_threshold: config.resign_threshold,
        max_ply: config.max_ply,
        total_games,
        total_entries,
        total_plies,
        total_training_positions,
        full_visit_positions,
        early_stop_positions,
        single_candidate_full_visit_positions: single_cand_count,
        reason_counts,
        verification,
        observed_eps_bounds: obs_acc,
        grid_eps_bounds: grid_acc,
        games: game_metas,
    };
    let meta_json =
        serde_json::to_string_pretty(&meta).map_err(|e| format!("serialize meta.json: {e}"))?;
    fs::write(out_dir.join("meta.json"), format!("{meta_json}\n"))
        .map_err(|e| format!("write meta.json: {e}"))?;
    eprintln!("All done! Wrote positions.bin and meta.json to {}", out_dir.display());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
