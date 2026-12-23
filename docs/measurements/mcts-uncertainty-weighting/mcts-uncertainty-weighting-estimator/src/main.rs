use std::collections::HashMap;
use std::env;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Instant;

use minase::search::mcts::tree::{
    DiagLeafWeightStats, DiagWeightMode, Edge, FineHist, Node, NodeState, logistic_leaf_weight,
    reset_diag_leaf_stats, set_diag_weight_mode, take_diag_leaf_stats,
};
use minase::search::mcts::Engine;
use minase::search::{MAX_PLY, SearchOptionValue, SearchSnapshot};
use minase_core::notation::usi;
use minase_core::rules::parse_rule_set;
use minase_core::{Game, GameStatus, Move, MoveRules, Position, Rules};
use serde::{Deserialize, Serialize};

const CP_PER_LOGIT: f32 = 1072.6529541015625;
const LEAF_SAMPLE_SEED: u64 = 2026122303;

struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        assert_ne!(seed, 0, "XorShift64 seed must be non-zero");
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }
}

#[derive(Debug, Deserialize)]
struct MatchManifest {
    canonical_rules: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct OpeningRecord {
    moves: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ResponseRecord {
    kind: String,
    #[serde(default)]
    usi: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TerminationRecord {
    kind: String,
}

#[derive(Debug, Deserialize)]
struct TurnRecord {
    response: ResponseRecord,
}

#[derive(Debug, Deserialize)]
struct StoredGame {
    turns: Vec<TurnRecord>,
    termination: TerminationRecord,
}

#[derive(Debug, Deserialize)]
struct PairRecord {
    pair_number: u64,
    opening: OpeningRecord,
    games: Vec<StoredGame>,
}

struct SamplePly {
    game_uid: usize,
    pair_number: u64,
    game_index: usize,
    turn_index: usize,
    game: Game,
    snapshot: SearchSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistSummary {
    count: u64,
    mean: f64,
    min: f64,
    p10: f64,
    p25: f64,
    p50: f64,
    p75: f64,
    p90: f64,
    max: f64,
}

fn summarize_fine_hist(h: &FineHist) -> HistSummary {
    if h.count == 0 {
        return HistSummary {
            count: 0,
            mean: 0.0,
            min: 0.0,
            p10: 0.0,
            p25: 0.0,
            p50: 0.0,
            p75: 0.0,
            p90: 0.0,
            max: 0.0,
        };
    }
    let n_bins = (h.bins.len() - 1) as f64;
    let width = h.max_val / n_bins;
    let pct = |p: f64| -> f64 {
        let target = ((h.count as f64 * p).ceil() as u64).clamp(1, h.count);
        let mut cum = 0u64;
        for (i, &c) in h.bins.iter().enumerate() {
            if c == 0 {
                continue;
            }
            let next = cum + c;
            if next >= target {
                if i == h.bins.len() - 1 {
                    return h.max_val.max(h.min_seen).min(h.max_seen);
                }
                let frac = (target - cum) as f64 / c as f64;
                let est = (i as f64 + frac) * width;
                return est.clamp(h.min_seen, h.max_seen);
            }
            cum = next;
        }
        h.max_seen
    };
    HistSummary {
        count: h.count,
        mean: h.sum / h.count as f64,
        min: h.min_seen,
        p10: pct(0.10),
        p25: pct(0.25),
        p50: pct(0.50),
        p75: pct(0.75),
        p90: pct(0.90),
        max: h.max_seen,
    }
}

fn summarize_f64_slice(vals: &mut [f64]) -> HistSummary {
    if vals.is_empty() {
        return HistSummary {
            count: 0,
            mean: 0.0,
            min: 0.0,
            p10: 0.0,
            p25: 0.0,
            p50: 0.0,
            p75: 0.0,
            p90: 0.0,
            max: 0.0,
        };
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let mean = vals.iter().sum::<f64>() / n as f64;
    let pct = |p: f64| -> f64 {
        let pos = p * (n - 1) as f64;
        let lo = pos.floor() as usize;
        let hi = pos.ceil() as usize;
        let frac = pos - lo as f64;
        vals[lo] * (1.0 - frac) + vals[hi] * frac
    };
    HistSummary {
        count: n as u64,
        mean,
        min: vals[0],
        p10: pct(0.10),
        p25: pct(0.25),
        p50: pct(0.50),
        p75: pct(0.75),
        p90: pct(0.90),
        max: vals[n - 1],
    }
}

fn parse_rules(codes: &[String]) -> Result<Rules, String> {
    let joined = codes.join(",");
    let parsed = parse_rule_set(&joined).map_err(|e| format!("parse_rule_set({joined}): {e}"))?;
    Rules::from_codes(&parsed).map_err(|e| format!("Rules::from_codes({joined}): {e}"))
}

fn load_samples(
    run_dir: &Path,
    limit_plies: Option<usize>,
) -> Result<(Rules, String, usize, Vec<SamplePly>), String> {
    let manifest: MatchManifest = serde_json::from_reader(BufReader::new(
        File::open(run_dir.join("manifest.json")).map_err(|e| format!("open manifest: {e}"))?,
    ))
    .map_err(|e| format!("parse manifest: {e}"))?;
    let rules = parse_rules(&manifest.canonical_rules)?;
    let rules_str = manifest.canonical_rules.join(",");

    let mut files = Vec::new();
    for entry in fs::read_dir(run_dir.join("pairs")).map_err(|e| format!("read pairs: {e}"))? {
        let p = entry.map_err(|e| format!("dir entry: {e}"))?.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            files.push(p);
        }
    }
    files.sort();

    let mut samples = Vec::new();
    let mut normal_games = 0usize;
    'outer: for file in files {
        let pair: PairRecord = serde_json::from_reader(BufReader::new(
            File::open(&file).map_err(|e| format!("open {}: {e}", file.display()))?,
        ))
        .map_err(|e| format!("parse {}: {e}", file.display()))?;
        for (g_idx, g_rec) in pair.games.iter().enumerate() {
            if g_rec.termination.kind == "forfeit" {
                continue;
            }
            let game_uid = normal_games;
            normal_games += 1;

            let mut game = Game::new(rules);
            for mv_str in &pair.opening.moves {
                let mv = usi::parse(game.position(), mv_str)
                    .map_err(|e| format!("opening parse {mv_str}: {e}"))?;
                game.play(mv)
                    .map_err(|e| format!("opening play {mv_str}: {e}"))?;
            }

            for (t_idx, turn) in g_rec.turns.iter().enumerate() {
                let snapshot = SearchSnapshot::from_game(&game)
                    .map_err(|e| format!("SearchSnapshot failed: {e}"))?;
                samples.push(SamplePly {
                    game_uid,
                    pair_number: pair.pair_number,
                    game_index: g_idx,
                    turn_index: t_idx,
                    game: game.clone(),
                    snapshot,
                });
                if let Some(lim) = limit_plies
                    && samples.len() >= lim
                {
                    break 'outer;
                }
                if turn.response.kind == "move" {
                    let u = turn.response.usi.as_deref().ok_or("missing usi")?;
                    let mv =
                        usi::parse(game.position(), u).map_err(|e| format!("parse {u}: {e}"))?;
                    game.play(mv).map_err(|e| format!("play {u}: {e}"))?;
                }
            }
        }
    }
    Ok((rules, rules_str, normal_games, samples))
}

fn init_engine(net_path: &Path, estimator_path: &Path, cache_dir: &Path) -> Result<Engine, String> {
    let mut engine = Engine::new();
    engine
        .set_diag_option(
            "NnModel",
            SearchOptionValue::String(net_path.display().to_string()),
        )
        .map_err(|e| format!("set NnModel: {e}"))?;
    engine
        .set_diag_option(
            "NnCpPerLogit",
            SearchOptionValue::String(CP_PER_LOGIT.to_string()),
        )
        .map_err(|e| format!("set NnCpPerLogit: {e}"))?;
    engine
        .set_diag_option("NnBatchSize", SearchOptionValue::Spin(16))
        .map_err(|e| format!("set NnBatchSize: {e}"))?;
    engine
        .set_diag_option(
            "NnCacheDir",
            SearchOptionValue::String(cache_dir.display().to_string()),
        )
        .map_err(|e| format!("set NnCacheDir: {e}"))?;
    engine
        .prepare_for_diag()
        .map_err(|e| format!("prepare engine: {e}"))?;
    engine
        .load_diag_estimator(estimator_path)
        .map_err(|e| format!("load estimator: {e}"))?;
    Ok(engine)
}

fn sum_all_edge_visits(node: &Node) -> u64 {
    let mut total = 0u64;
    for e in &node.edges {
        total += u64::from(e.visits);
        if let Some(child) = e.child.as_deref() {
            total += sum_all_edge_visits(child);
        }
    }
    total
}

fn weight_tolerance(visits: f64) -> f64 {
    let k = visits.max(1.0) * 2.0;
    k * (k + f64::from(MAX_PLY)) * f64::EPSILON
}

fn verify_weighted_tree(
    node: &Node,
    incoming: Option<&Edge>,
    mode: DiagWeightMode,
    path: &mut Vec<usize>,
    max_w_err: &mut f64,
    max_s_err: &mut f64,
) -> Result<(), String> {
    let terminal_w = match mode {
        DiagWeightMode::Baseline | DiagWeightMode::WeightedAllOne => 1.0,
        DiagWeightMode::WeightedConstant { .. } | DiagWeightMode::WeightedUncertainty { .. } => {
            1.216
        }
    };
    if let Some(edge) = incoming {
        let w_in = edge.weight_sum;
        let s_in = edge.value_sum;
        let a_visits: u64 = node.edges.iter().map(|e| u64::from(e.visits)).sum();
        let a_w: f64 = node.edges.iter().map(|e| e.weight_sum).sum();
        let b_s: f64 = node.edges.iter().map(|e| e.value_sum).sum();
        let tol = weight_tolerance(f64::from(edge.visits) + a_visits as f64);

        if a_visits > u64::from(edge.visits) || a_w > w_in + tol {
            return Err(format!(
                "conservation visit/weight overflow at {path:?}: visits={} a_visits={a_visits} w_in={w_in} a_w={a_w}",
                edge.visits
            ));
        }
        let residual = s_in + b_s - a_w;
        if !residual.is_finite() || residual < -tol || residual > (w_in - a_w) + tol {
            return Err(format!(
                "conservation residual out of bounds at {path:?}: residual={residual} w_in={w_in} a_w={a_w} tol={tol}"
            ));
        }
        if node.state == NodeState::Expanded {
            let w0 = node
                .initial_weight
                .ok_or_else(|| format!("missing initial_weight on Expanded node at {path:?}"))?;
            let v0 = f64::from(
                node.value
                    .ok_or_else(|| format!("missing value on Expanded node at {path:?}"))?,
            );
            let w_err = (w_in - (w0 + a_w)).abs();
            let s_err = (s_in + b_s - (a_w + w0 * (1.0 - v0))).abs();
            *max_w_err = max_w_err.max(w_err);
            *max_s_err = max_s_err.max(s_err);
            if u64::from(edge.visits) != 1 + a_visits || w_err > tol || s_err > tol {
                return Err(format!(
                    "Expanded conservation mismatch at {path:?}: visits={} expected_visits={} w_err={w_err} s_err={s_err} tol={tol}",
                    edge.visits,
                    1 + a_visits
                ));
            }
        }
        if node.edges.is_empty()
            && let Some(vf) = node.fixed_value()
        {
            let v = f64::from(vf);
            let expected_leaf_w = match node.state {
                NodeState::Proven(_) | NodeState::Draw { approximate: false, .. } => terminal_w,
                NodeState::ApproximateRepetition(_)
                | NodeState::Draw { approximate: true, .. } => 1.0,
                NodeState::Unexpanded => node
                    .initial_weight
                    .ok_or_else(|| format!("missing initial_weight on Unexpanded at {path:?}"))?,
                _ => return Err(format!("unexpected fixed leaf state {:?} at {path:?}", node.state)),
            };
            let w_err = (w_in - f64::from(edge.visits) * expected_leaf_w).abs();
            let s_err = (s_in - w_in * (1.0 - v)).abs();
            *max_w_err = max_w_err.max(w_err);
            *max_s_err = max_s_err.max(s_err);
            if w_err > tol || s_err > tol {
                return Err(format!(
                    "Fixed leaf conservation mismatch at {path:?}: state={:?} w_err={w_err} s_err={s_err} tol={tol}",
                    node.state
                ));
            }
        }
    }
    for (idx, edge) in node.edges.iter().enumerate() {
        path.push(idx);
        let tol = weight_tolerance(f64::from(edge.visits));
        if edge.virtual_loss != 0 {
            return Err(format!(
                "non-zero virtual_loss={} after finished search at {path:?}",
                edge.virtual_loss
            ));
        }
        if edge.visits == 0 {
            if edge.weight_sum != 0.0 || edge.value_sum != 0.0 {
                return Err(format!(
                    "unvisited edge has weight_sum={} value_sum={} at {path:?}",
                    edge.weight_sum, edge.value_sum
                ));
            }
        } else if !edge.weight_sum.is_finite()
            || edge.weight_sum <= 0.0
            || !edge.value_sum.is_finite()
            || edge.value_sum < -tol
            || edge.value_sum > edge.weight_sum + tol
        {
            return Err(format!(
                "invalid visited edge stats visits={} weight_sum={} value_sum={} at {path:?}",
                edge.visits, edge.weight_sum, edge.value_sum
            ));
        }
        if let Some(child) = edge.child.as_deref() {
            verify_weighted_tree(child, Some(edge), mode, path, max_w_err, max_s_err)?;
        }
        path.pop();
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SelfCheckReport {
    estimator_batch1_vs_16_positions: usize,
    estimator_batch1_vs_16_max_abs_diff: f64,
    all_one_checked_plies: usize,
    all_one_best_move_mismatches: u64,
    all_one_ranking_mismatches: u64,
    all_one_visits_mismatches: u64,
    all_one_score_mismatches: u64,
    conservation_checked_trees: usize,
    max_weight_conservation_err: f64,
    max_value_conservation_err: f64,
}

fn run_self_checks(engine: &mut Engine, samples: &[SamplePly]) -> Result<SelfCheckReport, String> {
    let batch_check_n = samples.len().min(16);
    let positions: Vec<Position> = samples[..batch_check_n]
        .iter()
        .map(|s| s.snapshot.position().clone())
        .collect();
    let mut batch_errors = Vec::new();
    engine
        .evaluate_estimator_positions(&positions, &mut batch_errors)
        .map_err(|e| format!("batch estimator check: {e}"))?;
    let mut single_err = Vec::new();
    let mut max_est_diff = 0.0_f64;
    for (pos, &b_e) in positions.iter().zip(&batch_errors) {
        engine
            .evaluate_estimator_positions(std::slice::from_ref(pos), &mut single_err)
            .map_err(|e| format!("single estimator check: {e}"))?;
        let d = (f64::from(single_err[0]) - f64::from(b_e)).abs();
        max_est_diff = max_est_diff.max(d);
    }
    if max_est_diff > 1e-3 {
        return Err(format!(
            "estimator batch1 vs batch16 diff too large: {max_est_diff}"
        ));
    }

    let check_plies = samples.len().min(50);
    let mut bm_mismatch = 0u64;
    let mut rank_mismatch = 0u64;
    let mut vis_mismatch = 0u64;
    let mut score_mismatch = 0u64;
    let mut max_w_err = 0.0_f64;
    let mut max_s_err = 0.0_f64;
    let mut checked_trees = 0usize;

    for (idx, sp) in samples[..check_plies].iter().enumerate() {
        set_diag_weight_mode(DiagWeightMode::Baseline);
        let (drv_base, _, _) = engine
            .diag_search(sp.snapshot.clone(), 800, true)
            .map_err(|e| format!("self_check baseline ply {idx}: {e}"))?;
        let base_bm = drv_base.tree().best_move().ok_or("missing base bm")?;
        let base_rank = drv_base.tree().root().ranked_edges();
        let base_vis = sum_all_edge_visits(drv_base.tree().root());
        let base_score = drv_base
            .score(CP_PER_LOGIT)
            .map_err(|e| format!("base score: {e}"))?;

        set_diag_weight_mode(DiagWeightMode::WeightedAllOne);
        let (drv_one, _, _) = engine
            .diag_search(sp.snapshot.clone(), 800, true)
            .map_err(|e| format!("self_check all_one ply {idx}: {e}"))?;
        let one_bm = drv_one.tree().best_move().ok_or("missing one bm")?;
        let one_rank = drv_one.tree().root().ranked_edges();
        let one_vis = sum_all_edge_visits(drv_one.tree().root());
        let one_score = drv_one
            .score(CP_PER_LOGIT)
            .map_err(|e| format!("one score: {e}"))?;
        if base_bm != one_bm {
            bm_mismatch += 1;
        }
        if base_rank != one_rank {
            rank_mismatch += 1;
        }
        if base_vis != one_vis {
            vis_mismatch += 1;
        }
        if base_score != one_score {
            score_mismatch += 1;
        }
        verify_weighted_tree(
            drv_one.tree().root(),
            None,
            DiagWeightMode::WeightedAllOne,
            &mut Vec::new(),
            &mut max_w_err,
            &mut max_s_err,
        )?;
        checked_trees += 1;

        if idx < 15 {
            for mode in [
                DiagWeightMode::WeightedUncertainty { m: 0.12 },
                DiagWeightMode::WeightedConstant { nn_weight: 0.865 },
            ] {
                set_diag_weight_mode(mode);
                let (drv_w, _, _) = engine
                    .diag_search(sp.snapshot.clone(), 800, true)
                    .map_err(|e| format!("self_check {mode:?} ply {idx}: {e}"))?;
                verify_weighted_tree(
                    drv_w.tree().root(),
                    None,
                    mode,
                    &mut Vec::new(),
                    &mut max_w_err,
                    &mut max_s_err,
                )?;
                checked_trees += 1;
            }
        }
    }
    set_diag_weight_mode(DiagWeightMode::Baseline);
    reset_diag_leaf_stats();

    if bm_mismatch != 0 || rank_mismatch != 0 || vis_mismatch != 0 || score_mismatch != 0 {
        return Err(format!(
            "WeightedAllOne diverged from Baseline: bm={bm_mismatch} rank={rank_mismatch} vis={vis_mismatch} score={score_mismatch}"
        ));
    }

    Ok(SelfCheckReport {
        estimator_batch1_vs_16_positions: batch_check_n,
        estimator_batch1_vs_16_max_abs_diff: max_est_diff,
        all_one_checked_plies: check_plies,
        all_one_best_move_mismatches: bm_mismatch,
        all_one_ranking_mismatches: rank_mismatch,
        all_one_visits_mismatches: vis_mismatch,
        all_one_score_mismatches: score_mismatch,
        conservation_checked_trees: checked_trees,
        max_weight_conservation_err: max_w_err,
        max_value_conservation_err: max_s_err,
    })
}

struct NonRootNnLeaf {
    moves: Vec<Move>,
    position: Position,
    v_net: f32,
}

fn collect_non_root_nn_leaves(
    node: &Node,
    pos: &Position,
    rules: MoveRules,
    path_moves: &mut Vec<Move>,
    out: &mut Vec<NonRootNnLeaf>,
) {
    for edge in &node.edges {
        let Some(child) = edge.child.as_deref() else {
            continue;
        };
        let mut next_pos = pos.clone();
        next_pos.make_move_unchecked(edge.mv, rules);
        path_moves.push(edge.mv);
        if let Some(v_net) = child.value {
            out.push(NonRootNnLeaf {
                moves: path_moves.clone(),
                position: next_pos.clone(),
                v_net,
            });
        }
        if !child.edges.is_empty() {
            collect_non_root_nn_leaves(child, &next_pos, rules, path_moves, out);
        }
        path_moves.pop();
    }
}

struct SampledLeafCandidate {
    ply_index: usize,
    game_uid: usize,
    pair_number: u64,
    game_index: usize,
    turn_index: usize,
    moves_from_ply: Vec<Move>,
    error: f32,
    v_net_parent_tree: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Criterion3LeafResult {
    sample_index: usize,
    game_uid: usize,
    pair_number: u64,
    game_index: usize,
    turn_index: usize,
    error: f64,
    bottom_quintile_weight: f64,
    top_quintile_weight: f64,
    is_proven_root: bool,
    simulations: u64,
    v_net: f64,
    q_800: Option<f64>,
    abs_diff: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModeRunSummary {
    mode: String,
    target_nodes: u64,
    plies: usize,
    total_simulations: u64,
    total_non_root_simulations: u64,
    total_edge_visits: u64,
    mean_leaf_depth_over_non_root: f64,
    total_collisions: u64,
    collision_per_descent_attempt: f64,
    collision_per_simulation: f64,
    elapsed_sec: f64,
    simulations_per_sec: f64,
    nn_eval_leaves: u64,
    proven_or_exact_draw_leaves: u64,
    approx_rep_leaves: u64,
    unexpanded_revisit_leaves: u64,
    nn_leaf_weight_hist: HistSummary,
    all_leaf_weight_hist: HistSummary,
    conservation_checked_plies: usize,
    max_weight_conservation_err: f64,
    max_value_conservation_err: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stage1Stats {
    plies_searched: usize,
    plies_with_non_root_nn_leaves: usize,
    total_non_root_nn_leaves: u64,
    estimator_post_eval_sec: f64,
    error_e: HistSummary,
    sqrt_e: HistSummary,
    m_median_sqrt_e: f64,
    weight_w: HistSummary,
    w_bar_mean_weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stage1AndCriterion3Output {
    commit_base: String,
    net_path: String,
    estimator_path: String,
    rules: String,
    total_games: usize,
    total_plies: usize,
    leaf_sample_seed: u64,
    self_check: SelfCheckReport,
    stage1: Stage1Stats,
    baseline_800: ModeRunSummary,
    baseline_800_best_moves_usi: Vec<String>,
    criterion3_total_sampled_leaves: usize,
    criterion3_distinct_error_values: usize,
    criterion3_researched_leaves: usize,
    criterion3_re_search_elapsed_sec: f64,
    criterion3_leaves: Vec<Criterion3LeafResult>,
}

fn compute_bottom_and_top_quintile_weights(errors: &[f32]) -> Result<(usize, Vec<(f64, f64)>), String> {
    let n = errors.len();
    if n < 5 {
        return Err(format!("need at least 5 sampled leaves, got {n}"));
    }
    let mut unique_bits: Vec<u32> = errors
        .iter()
        .map(|&e| if e == 0.0 { 0.0_f32.to_bits() } else { e.to_bits() })
        .collect();
    unique_bits.sort_by(|&a, &b| f32::from_bits(a).total_cmp(&f32::from_bits(b)));
    unique_bits.dedup();
    if unique_bits.len() < 5 {
        return Err(format!(
            "quintiles require at least 5 distinct error values, got {}",
            unique_bits.len()
        ));
    }
    let inv: Vec<usize> = errors
        .iter()
        .map(|&e| {
            let bits = if e == 0.0 { 0.0_f32.to_bits() } else { e.to_bits() };
            unique_bits
                .binary_search_by(|&probe| f32::from_bits(probe).total_cmp(&f32::from_bits(bits)))
                .expect("value in unique_bits")
        })
        .collect();
    let mut tie_counts = vec![0i64; unique_bits.len()];
    for &u in &inv {
        tie_counts[u] += 1;
    }
    let n_i64 = n as i64;
    let mut starts5 = Vec::with_capacity(unique_bits.len());
    let mut ends5 = Vec::with_capacity(unique_bits.len());
    let mut cum5 = 0i64;
    for &tc in &tie_counts {
        starts5.push(cum5);
        cum5 += tc * 5;
        ends5.push(cum5);
    }
    let bot_lo5 = 0i64;
    let bot_hi5 = n_i64;
    let top_lo5 = 4 * n_i64;
    let top_hi5 = 5 * n_i64;

    let mut unique_bot_w = vec![0.0_f64; unique_bits.len()];
    let mut unique_top_w = vec![0.0_f64; unique_bits.len()];
    for u in 0..unique_bits.len() {
        let tc5 = (tie_counts[u] * 5) as f64;
        let ov_bot = (ends5[u].min(bot_hi5) - starts5[u].max(bot_lo5)).max(0) as f64;
        let ov_top = (ends5[u].min(top_hi5) - starts5[u].max(top_lo5)).max(0) as f64;
        unique_bot_w[u] = ov_bot / tc5;
        unique_top_w[u] = ov_top / tc5;
    }

    let weights = inv
        .into_iter()
        .map(|u| (unique_bot_w[u], unique_top_w[u]))
        .collect();
    Ok((unique_bits.len(), weights))
}

fn build_mode_summary(
    mode_name: &str,
    target_nodes: u64,
    plies: usize,
    total_sims: u64,
    total_non_root: u64,
    total_edge_vis: u64,
    total_collisions: u64,
    elapsed_sec: f64,
    leaf_stats: &DiagLeafWeightStats,
    conservation_checked_plies: usize,
    max_w_err: f64,
    max_s_err: f64,
) -> ModeRunSummary {
    ModeRunSummary {
        mode: mode_name.to_owned(),
        target_nodes,
        plies,
        total_simulations: total_sims,
        total_non_root_simulations: total_non_root,
        total_edge_visits: total_edge_vis,
        mean_leaf_depth_over_non_root: if total_non_root > 0 {
            total_edge_vis as f64 / total_non_root as f64
        } else {
            0.0
        },
        total_collisions,
        collision_per_descent_attempt: if total_non_root + total_collisions > 0 {
            total_collisions as f64 / (total_non_root + total_collisions) as f64
        } else {
            0.0
        },
        collision_per_simulation: if total_sims > 0 {
            total_collisions as f64 / total_sims as f64
        } else {
            0.0
        },
        elapsed_sec,
        simulations_per_sec: if elapsed_sec > 0.0 {
            total_sims as f64 / elapsed_sec
        } else {
            0.0
        },
        nn_eval_leaves: leaf_stats.nn_eval_leaves,
        proven_or_exact_draw_leaves: leaf_stats.proven_or_exact_draw_leaves,
        approx_rep_leaves: leaf_stats.approx_rep_leaves,
        unexpanded_revisit_leaves: leaf_stats.unexpanded_revisit_leaves,
        nn_leaf_weight_hist: summarize_fine_hist(&leaf_stats.nn_leaf_weights),
        all_leaf_weight_hist: summarize_fine_hist(&leaf_stats.all_leaf_weights),
        conservation_checked_plies,
        max_weight_conservation_err: max_w_err,
        max_value_conservation_err: max_s_err,
    }
}

fn run_criterion3_and_stage1(
    engine: &mut Engine,
    rules_str: String,
    total_games: usize,
    samples: &[SamplePly],
    commit_base: String,
    net_path: &Path,
    estimator_path: &Path,
) -> Result<Stage1AndCriterion3Output, String> {
    eprintln!("[self-check] Running estimator batch check and WeightedAllOne == Baseline check...");
    let self_check = run_self_checks(engine, samples)?;
    eprintln!(
        "[self-check] OK: batch1_vs_16_max_diff={:.3e}, all_one_plies={}, max_w_err={:.3e}, max_s_err={:.3e}",
        self_check.estimator_batch1_vs_16_max_abs_diff,
        self_check.all_one_checked_plies,
        self_check.max_weight_conservation_err,
        self_check.max_value_conservation_err
    );

    let n_plies = samples.len();
    eprintln!("[stage1 + baseline_800] Searching {n_plies} plies at 800 sims and evaluating estimator on leaves...");
    set_diag_weight_mode(DiagWeightMode::Baseline);
    reset_diag_leaf_stats();

    let mut rng = XorShift64::new(LEAF_SAMPLE_SEED);
    let mut best_moves_usi = Vec::with_capacity(n_plies);
    let mut total_sims = 0u64;
    let mut total_non_root = 0u64;
    let mut total_edge_vis = 0u64;
    let mut total_collisions = 0u64;
    let mut total_search_sec = 0.0_f64;
    let mut total_est_sec = 0.0_f64;

    let mut all_errors: Vec<f32> = Vec::with_capacity(n_plies * 700);
    let mut sampled_candidates: Vec<SampledLeafCandidate> = Vec::with_capacity(n_plies);
    let mut plies_with_leaves = 0usize;
    let mut ply_leaves = Vec::new();
    let mut path_buf = Vec::new();
    let mut uncached_positions = Vec::new();
    let mut uncached_indices = Vec::new();
    let mut uncached_errors = Vec::new();
    let mut ply_errors = Vec::new();
    let mut verify_uncached_positions = Vec::new();
    let mut verify_uncached_errors = Vec::new();
    let mut current_game_uid: Option<usize> = None;
    let mut game_est_cache: HashMap<u64, Vec<(Position, f32)>> = HashMap::new();

    for (idx, sp) in samples.iter().enumerate() {
        if current_game_uid != Some(sp.game_uid) {
            current_game_uid = Some(sp.game_uid);
            game_est_cache.clear();
        }
        let (drv, collisions, elapsed) = engine
            .diag_search(sp.snapshot.clone(), 800, true)
            .map_err(|e| format!("baseline_800 ply {idx}: {e}"))?;
        let sims = drv.simulations();
        let non_root = sims.saturating_sub(1);
        let evis = sum_all_edge_visits(drv.tree().root());
        let bm = drv.tree().best_move().ok_or("missing best_move")?;
        best_moves_usi.push(format!("{bm:?}"));
        total_sims += sims;
        total_non_root += non_root;
        total_edge_vis += evis;
        total_collisions += collisions;
        total_search_sec += elapsed.as_secs_f64();

        ply_leaves.clear();
        path_buf.clear();
        collect_non_root_nn_leaves(
            drv.tree().root(),
            sp.snapshot.position(),
            sp.snapshot.rules(),
            &mut path_buf,
            &mut ply_leaves,
        );

        if !ply_leaves.is_empty() {
            plies_with_leaves += 1;
            ply_errors.clear();
            ply_errors.resize(ply_leaves.len(), f32::NAN);
            uncached_positions.clear();
            uncached_indices.clear();

            for (leaf_i, leaf) in ply_leaves.iter().enumerate() {
                let mut hasher = DefaultHasher::new();
                leaf.position.zobrist().hash(&mut hasher);
                let h = hasher.finish();
                if let Some(bucket) = game_est_cache.get(&h)
                    && let Some(&(_, cached_e)) = bucket.iter().find(|(p, _)| p == &leaf.position)
                {
                    ply_errors[leaf_i] = cached_e;
                } else {
                    uncached_positions.push(leaf.position.clone());
                    uncached_indices.push((leaf_i, h));
                }
            }

            if !uncached_positions.is_empty() {
                let est_started = Instant::now();
                engine
                    .evaluate_estimator_positions(&uncached_positions, &mut uncached_errors)
                    .map_err(|e| format!("estimator post-eval ply {idx}: {e}"))?;
                total_est_sec += est_started.elapsed().as_secs_f64();
                for ((pos, &(leaf_i, h)), &e) in uncached_positions
                    .iter()
                    .zip(&uncached_indices)
                    .zip(&uncached_errors)
                {
                    ply_errors[leaf_i] = e;
                    let bucket = game_est_cache.entry(h).or_default();
                    if !bucket.iter().any(|(p, _)| p == pos) {
                        bucket.push((pos.clone(), e));
                    }
                }
            }

            if idx < 10 {
                verify_uncached_positions.clear();
                verify_uncached_positions.extend(ply_leaves.iter().map(|l| l.position.clone()));
                engine
                    .evaluate_estimator_positions(
                        &verify_uncached_positions,
                        &mut verify_uncached_errors,
                    )
                    .map_err(|e| format!("estimator cache verify ply {idx}: {e}"))?;
                for (&a, &b) in ply_errors.iter().zip(&verify_uncached_errors) {
                    if (f64::from(a) - f64::from(b)).abs() > 1e-6 {
                        return Err(format!(
                            "per-game estimator cache mismatch at ply {idx}: cached={a} vs direct={b}"
                        ));
                    }
                }
            }

            all_errors.extend_from_slice(&ply_errors);

            let pick = (rng.next_u64() % (ply_leaves.len() as u64)) as usize;
            let chosen = &ply_leaves[pick];
            sampled_candidates.push(SampledLeafCandidate {
                ply_index: idx,
                game_uid: sp.game_uid,
                pair_number: sp.pair_number,
                game_index: sp.game_index,
                turn_index: sp.turn_index,
                moves_from_ply: chosen.moves.clone(),
                error: ply_errors[pick],
                v_net_parent_tree: chosen.v_net,
            });
        }

        if (idx + 1) % 5000 == 0 || idx + 1 == n_plies {
            let sps = if total_search_sec > 0.0 {
                total_sims as f64 / total_search_sec
            } else {
                0.0
            };
            eprintln!(
                "  [stage1] {}/{n_plies} plies, search={total_search_sec:.1}s ({sps:.1} sps), est={total_est_sec:.1}s, leaves={}",
                idx + 1,
                all_errors.len()
            );
        }
    }

    let baseline_leaf_stats = take_diag_leaf_stats();
    let baseline_800 = build_mode_summary(
        "baseline",
        800,
        n_plies,
        total_sims,
        total_non_root,
        total_edge_vis,
        total_collisions,
        total_search_sec,
        &baseline_leaf_stats,
        0,
        0.0,
        0.0,
    );

    if all_errors.is_empty() {
        return Err("no non-root NN-evaluated leaves collected in Stage 1".to_owned());
    }

    let mut e_f64: Vec<f64> = all_errors.iter().map(|&e| f64::from(e)).collect();
    let error_hist = summarize_f64_slice(&mut e_f64);
    let mut sqrt_e_f64: Vec<f64> = all_errors.iter().map(|&e| f64::from(e).sqrt()).collect();
    let sqrt_e_hist = summarize_f64_slice(&mut sqrt_e_f64);
    let m = sqrt_e_hist.p50;
    let mut weights_f64: Vec<f64> = all_errors
        .iter()
        .map(|&e| logistic_leaf_weight(e, m))
        .collect();
    let weight_hist = summarize_f64_slice(&mut weights_f64);
    let w_bar = weight_hist.mean;
    drop(e_f64);
    drop(sqrt_e_f64);
    drop(weights_f64);

    let total_non_root_nn_leaves = all_errors.len() as u64;
    drop(all_errors);

    eprintln!(
        "[stage1] Done: leaves={total_non_root_nn_leaves}, m={m:.8}, w_bar={w_bar:.8} (p10={:.6}, p50={:.6}, p90={:.6})",
        weight_hist.p10, weight_hist.p50, weight_hist.p90
    );

    let candidate_errors: Vec<f32> = sampled_candidates.iter().map(|c| c.error).collect();
    let (distinct_e, quintile_weights) = compute_bottom_and_top_quintile_weights(&candidate_errors)?;

    let to_research_count = quintile_weights
        .iter()
        .filter(|&&(bw, tw)| bw > 0.0 || tw > 0.0)
        .count();
    eprintln!(
        "[criterion3] Sampled {} leaves ({distinct_e} distinct e values); re-searching {to_research_count} top/bottom quintile leaves at 800 sims...",
        sampled_candidates.len()
    );

    set_diag_weight_mode(DiagWeightMode::Baseline);
    let crit3_started = Instant::now();
    let mut crit3_results = Vec::with_capacity(to_research_count);
    let mut done_research = 0usize;

    for (s_idx, (cand, &(bot_w, top_w))) in sampled_candidates
        .iter()
        .zip(&quintile_weights)
        .enumerate()
    {
        if bot_w == 0.0 && top_w == 0.0 {
            continue;
        }
        let mut leaf_game = samples[cand.ply_index].game.clone();
        for &mv in &cand.moves_from_ply {
            let status = leaf_game
                .play(mv)
                .map_err(|e| format!("replay leaf move failed at sample {s_idx}: {e}"))?;
            if !matches!(status, GameStatus::Ongoing) {
                return Err(format!(
                    "expected Ongoing leaf position at sample {s_idx}, got {status:?}"
                ));
            }
        }
        let leaf_snap = SearchSnapshot::from_game(&leaf_game)
            .map_err(|e| format!("leaf SearchSnapshot failed at sample {s_idx}: {e}"))?;
        let (drv, _, _) = engine
            .diag_search(leaf_snap, 800, true)
            .map_err(|e| format!("criterion3 search sample {s_idx}: {e}"))?;
        let root = drv.tree().root();
        let v_net = f64::from(root.value.ok_or("missing root.value in criterion3")?);
        if (v_net - f64::from(cand.v_net_parent_tree)).abs() > 1e-3 {
            return Err(format!(
                "leaf v_net mismatch at sample {s_idx}: root={v_net} vs parent_tree={}",
                cand.v_net_parent_tree
            ));
        }
        let is_proven = matches!(root.state, NodeState::Proven(_));
        let (q_800, abs_diff) = if is_proven {
            (None, None)
        } else {
            let best_idx = root.best_edge().ok_or("missing best_edge")?;
            let q = f64::from(
                root.edges[best_idx]
                    .q()
                    .ok_or("unproven best_edge has 0 visits after 800 sims")?,
            );
            (Some(q), Some((q - v_net).abs()))
        };
        crit3_results.push(Criterion3LeafResult {
            sample_index: s_idx,
            game_uid: cand.game_uid,
            pair_number: cand.pair_number,
            game_index: cand.game_index,
            turn_index: cand.turn_index,
            error: f64::from(cand.error),
            bottom_quintile_weight: bot_w,
            top_quintile_weight: top_w,
            is_proven_root: is_proven,
            simulations: drv.simulations(),
            v_net,
            q_800,
            abs_diff,
        });
        done_research += 1;
        if done_research % 3000 == 0 || done_research == to_research_count {
            eprintln!(
                "  [criterion3] {done_research}/{to_research_count} leaves searched, elapsed={:.1}s",
                crit3_started.elapsed().as_secs_f64()
            );
        }
    }
    let crit3_elapsed = crit3_started.elapsed().as_secs_f64();
    reset_diag_leaf_stats();

    Ok(Stage1AndCriterion3Output {
        commit_base,
        net_path: net_path.display().to_string(),
        estimator_path: estimator_path.display().to_string(),
        rules: rules_str,
        total_games,
        total_plies: n_plies,
        leaf_sample_seed: LEAF_SAMPLE_SEED,
        self_check,
        stage1: Stage1Stats {
            plies_searched: n_plies,
            plies_with_non_root_nn_leaves: plies_with_leaves,
            total_non_root_nn_leaves,
            estimator_post_eval_sec: total_est_sec,
            error_e: error_hist,
            sqrt_e: sqrt_e_hist,
            m_median_sqrt_e: m,
            weight_w: weight_hist,
            w_bar_mean_weight: w_bar,
        },
        baseline_800,
        baseline_800_best_moves_usi: best_moves_usi,
        criterion3_total_sampled_leaves: sampled_candidates.len(),
        criterion3_distinct_error_values: distinct_e,
        criterion3_researched_leaves: crit3_results.len(),
        criterion3_re_search_elapsed_sec: crit3_elapsed,
        criterion3_leaves: crit3_results,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PairwiseMoveDiff {
    plies: usize,
    weighted_vs_control_plies: u64,
    weighted_vs_control_fraction: f64,
    weighted_vs_control_games: usize,
    weighted_vs_baseline_plies: u64,
    weighted_vs_baseline_fraction: f64,
    weighted_vs_baseline_games: usize,
    control_vs_baseline_plies: u64,
    control_vs_baseline_fraction: f64,
    control_vs_baseline_games: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stage2BudgetReport {
    target_nodes: u64,
    baseline: ModeRunSummary,
    weighted: ModeRunSummary,
    control: ModeRunSummary,
    pairwise_diff: PairwiseMoveDiff,
    ltc_baseline_stage1_check: Option<Stage1Stats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stage2RawOutput {
    commit_base: String,
    net_path: String,
    estimator_path: String,
    rules: String,
    total_games: usize,
    total_plies: usize,
    m_median_sqrt_e: f64,
    w_bar_mean_weight: f64,
    budgets: Vec<Stage2BudgetReport>,
    reverse_order_88_speed_check_800: Vec<ModeRunSummary>,
}

fn run_mode_over_indices(
    engine: &mut Engine,
    samples: &[SamplePly],
    indices: &[usize],
    target_nodes: u64,
    mode: DiagWeightMode,
    mode_name: &str,
    check_conservation_limit: usize,
) -> Result<(ModeRunSummary, Vec<String>), String> {
    set_diag_weight_mode(mode);
    reset_diag_leaf_stats();

    let n = indices.len();
    let mut best_moves = Vec::with_capacity(n);
    let mut total_sims = 0u64;
    let mut total_non_root = 0u64;
    let mut total_edge_vis = 0u64;
    let mut total_collisions = 0u64;
    let mut total_elapsed_sec = 0.0_f64;
    let mut max_w_err = 0.0_f64;
    let mut max_s_err = 0.0_f64;
    let mut checked = 0usize;

    for (pos_i, &idx) in indices.iter().enumerate() {
        let sp = &samples[idx];
        let (drv, collisions, elapsed) = engine
            .diag_search(sp.snapshot.clone(), target_nodes, true)
            .map_err(|e| format!("diag_search({mode_name}, {target_nodes}) ply {idx}: {e}"))?;
        let sims = drv.simulations();
        let non_root = sims.saturating_sub(1);
        let evis = sum_all_edge_visits(drv.tree().root());
        let bm = drv.tree().best_move().ok_or("missing best_move")?;
        best_moves.push(format!("{bm:?}"));
        total_sims += sims;
        total_non_root += non_root;
        total_edge_vis += evis;
        total_collisions += collisions;
        total_elapsed_sec += elapsed.as_secs_f64();

        if pos_i < check_conservation_limit {
            verify_weighted_tree(
                drv.tree().root(),
                None,
                mode,
                &mut Vec::new(),
                &mut max_w_err,
                &mut max_s_err,
            )?;
            checked += 1;
        }

        if (pos_i + 1) % 5000 == 0 || pos_i + 1 == n {
            let sps = if total_elapsed_sec > 0.0 {
                total_sims as f64 / total_elapsed_sec
            } else {
                0.0
            };
            eprintln!(
                "  [{mode_name} nodes={target_nodes}] {}/{n} plies, elapsed={total_elapsed_sec:.1}s ({sps:.1} sps)",
                pos_i + 1
            );
        }
    }

    let leaf_stats = take_diag_leaf_stats();
    set_diag_weight_mode(DiagWeightMode::Baseline);
    let summary = build_mode_summary(
        mode_name,
        target_nodes,
        n,
        total_sims,
        total_non_root,
        total_edge_vis,
        total_collisions,
        total_elapsed_sec,
        &leaf_stats,
        checked,
        max_w_err,
        max_s_err,
    );
    Ok((summary, best_moves))
}

fn compare_three_move_lists(
    samples: &[SamplePly],
    total_games: usize,
    base: &[String],
    weighted: &[String],
    control: &[String],
) -> PairwiseMoveDiff {
    let n = samples.len();
    assert_eq!(base.len(), n);
    assert_eq!(weighted.len(), n);
    assert_eq!(control.len(), n);

    let mut wc_plies = 0u64;
    let mut wb_plies = 0u64;
    let mut cb_plies = 0u64;
    let mut wc_games = vec![false; total_games];
    let mut wb_games = vec![false; total_games];
    let mut cb_games = vec![false; total_games];

    for i in 0..n {
        let g = samples[i].game_uid;
        if weighted[i] != control[i] {
            wc_plies += 1;
            wc_games[g] = true;
        }
        if weighted[i] != base[i] {
            wb_plies += 1;
            wb_games[g] = true;
        }
        if control[i] != base[i] {
            cb_plies += 1;
            cb_games[g] = true;
        }
    }
    let denom = n.max(1) as f64;
    PairwiseMoveDiff {
        plies: n,
        weighted_vs_control_plies: wc_plies,
        weighted_vs_control_fraction: wc_plies as f64 / denom,
        weighted_vs_control_games: wc_games.into_iter().filter(|&x| x).count(),
        weighted_vs_baseline_plies: wb_plies,
        weighted_vs_baseline_fraction: wb_plies as f64 / denom,
        weighted_vs_baseline_games: wb_games.into_iter().filter(|&x| x).count(),
        control_vs_baseline_plies: cb_plies,
        control_vs_baseline_fraction: cb_plies as f64 / denom,
        control_vs_baseline_games: cb_games.into_iter().filter(|&x| x).count(),
    }
}

fn representative_88_indices(samples: &[SamplePly]) -> Vec<usize> {
    let target_turns = [39usize, 79, 119, 159, 199];
    let mut out = Vec::new();
    for (idx, sp) in samples.iter().enumerate() {
        if sp.game_index == 0 && target_turns.contains(&sp.turn_index) {
            out.push(idx);
        }
    }
    if out.is_empty() {
        (0..samples.len().min(20)).collect()
    } else {
        out
    }
}

fn run_stage2(
    engine: &mut Engine,
    rules_str: String,
    total_games: usize,
    samples: &[SamplePly],
    commit_base: String,
    net_path: &Path,
    estimator_path: &Path,
    stage1_path: &Path,
    n_stc: u64,
    n_ltc: u64,
) -> Result<Stage2RawOutput, String> {
    let stage1_out: Stage1AndCriterion3Output = serde_json::from_reader(BufReader::new(
        File::open(stage1_path).map_err(|e| format!("open stage1 json: {e}"))?,
    ))
    .map_err(|e| format!("parse stage1 json: {e}"))?;

    let m = stage1_out.stage1.m_median_sqrt_e;
    let w_bar = stage1_out.stage1.w_bar_mean_weight;
    let n_plies = samples.len();
    let all_indices: Vec<usize> = (0..n_plies).collect();

    eprintln!("[stage2] Loaded m={m:.8}, w_bar={w_bar:.8} from {}", stage1_path.display());

    let (base_800_sum, base_800_moves) = if n_stc == 800
        && stage1_out.baseline_800_best_moves_usi.len() == n_plies
    {
        eprintln!("[stage2] Reusing uninstrumented baseline_800 ({n_plies} plies) from Stage 1...");
        (stage1_out.baseline_800, stage1_out.baseline_800_best_moves_usi)
    } else {
        run_mode_over_indices(
            engine,
            samples,
            &all_indices,
            n_stc,
            DiagWeightMode::Baseline,
            "baseline",
            0,
        )?
    };

    let (weighted_800_sum, weighted_800_moves) = run_mode_over_indices(
        engine,
        samples,
        &all_indices,
        n_stc,
        DiagWeightMode::WeightedUncertainty { m },
        "uncertainty_weighted",
        100,
    )?;
    let (control_800_sum, control_800_moves) = run_mode_over_indices(
        engine,
        samples,
        &all_indices,
        n_stc,
        DiagWeightMode::WeightedConstant { nn_weight: w_bar },
        "constant_mean_weight",
        100,
    )?;
    let diff_800 = compare_three_move_lists(
        samples,
        total_games,
        &base_800_moves,
        &weighted_800_moves,
        &control_800_moves,
    );
    eprintln!(
        "[stage2 nodes={n_stc}] weighted_vs_control={:.2}% ({}/{}), weighted_vs_base={:.2}%, control_vs_base={:.2}%",
        100.0 * diff_800.weighted_vs_control_fraction,
        diff_800.weighted_vs_control_plies,
        n_plies,
        100.0 * diff_800.weighted_vs_baseline_fraction,
        100.0 * diff_800.control_vs_baseline_fraction,
    );

    let rep_indices = representative_88_indices(samples);
    eprintln!(
        "[stage2] Running reverse-order speed check on {} representative plies at {n_stc} sims...",
        rep_indices.len()
    );
    let mut rev_checks = Vec::with_capacity(3);
    for (m_enum, m_name) in [
        (
            DiagWeightMode::WeightedConstant { nn_weight: w_bar },
            "constant_mean_weight",
        ),
        (
            DiagWeightMode::WeightedUncertainty { m },
            "uncertainty_weighted",
        ),
        (DiagWeightMode::Baseline, "baseline"),
    ] {
        let (sum, _) =
            run_mode_over_indices(engine, samples, &rep_indices, n_stc, m_enum, m_name, 0)?;
        rev_checks.push(sum);
    }

    let (base_2000_sum, base_2000_moves) = run_mode_over_indices(
        engine,
        samples,
        &all_indices,
        n_ltc,
        DiagWeightMode::Baseline,
        "baseline",
        0,
    )?;
    let (weighted_2000_sum, weighted_2000_moves) = run_mode_over_indices(
        engine,
        samples,
        &all_indices,
        n_ltc,
        DiagWeightMode::WeightedUncertainty { m },
        "uncertainty_weighted",
        100,
    )?;
    let (control_2000_sum, control_2000_moves) = run_mode_over_indices(
        engine,
        samples,
        &all_indices,
        n_ltc,
        DiagWeightMode::WeightedConstant { nn_weight: w_bar },
        "constant_mean_weight",
        100,
    )?;
    let diff_2000 = compare_three_move_lists(
        samples,
        total_games,
        &base_2000_moves,
        &weighted_2000_moves,
        &control_2000_moves,
    );
    eprintln!(
        "[stage2 nodes={n_ltc}] weighted_vs_control={:.2}% ({}/{}), weighted_vs_base={:.2}%, control_vs_base={:.2}%",
        100.0 * diff_2000.weighted_vs_control_fraction,
        diff_2000.weighted_vs_control_plies,
        n_plies,
        100.0 * diff_2000.weighted_vs_baseline_fraction,
        100.0 * diff_2000.control_vs_baseline_fraction,
    );

    Ok(Stage2RawOutput {
        commit_base,
        net_path: net_path.display().to_string(),
        estimator_path: estimator_path.display().to_string(),
        rules: rules_str,
        total_games,
        total_plies: n_plies,
        m_median_sqrt_e: m,
        w_bar_mean_weight: w_bar,
        budgets: vec![
            Stage2BudgetReport {
                target_nodes: n_stc,
                baseline: base_800_sum,
                weighted: weighted_800_sum,
                control: control_800_sum,
                pairwise_diff: diff_800,
                ltc_baseline_stage1_check: None,
            },
            Stage2BudgetReport {
                target_nodes: n_ltc,
                baseline: base_2000_sum,
                weighted: weighted_2000_sum,
                control: control_2000_sum,
                pairwise_diff: diff_2000,
                ltc_baseline_stage1_check: None,
            },
        ],
        reverse_order_88_speed_check_800: rev_checks,
    })
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let mut mode: Option<String> = None;
    let mut run_dir: Option<PathBuf> = None;
    let mut net_path: Option<PathBuf> = None;
    let mut estimator_path: Option<PathBuf> = None;
    let mut cache_dir: Option<PathBuf> = None;
    let mut commit_base = String::from("unknown");
    let mut stage1_json: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut limit_plies: Option<usize> = None;
    let mut n_stc: u64 = 800;
    let mut n_ltc: u64 = 2000;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                i += 1;
                mode = Some(args.get(i).ok_or("missing --mode value")?.clone());
            }
            "--run-dir" => {
                i += 1;
                run_dir = Some(PathBuf::from(args.get(i).ok_or("missing --run-dir")?));
            }
            "--net" => {
                i += 1;
                net_path = Some(PathBuf::from(args.get(i).ok_or("missing --net")?));
            }
            "--estimator" => {
                i += 1;
                estimator_path = Some(PathBuf::from(args.get(i).ok_or("missing --estimator")?));
            }
            "--cache-dir" => {
                i += 1;
                cache_dir = Some(PathBuf::from(args.get(i).ok_or("missing --cache-dir")?));
            }
            "--commit-base" => {
                i += 1;
                commit_base = args.get(i).ok_or("missing --commit-base")?.clone();
            }
            "--stage1-json" => {
                i += 1;
                stage1_json = Some(PathBuf::from(args.get(i).ok_or("missing --stage1-json")?));
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(args.get(i).ok_or("missing --out")?));
            }
            "--limit-plies" => {
                i += 1;
                limit_plies = Some(
                    args.get(i)
                        .ok_or("missing --limit-plies")?
                        .parse()
                        .map_err(|e| format!("bad --limit-plies: {e}"))?,
                );
            }
            "--n-stc" => {
                i += 1;
                n_stc = args
                    .get(i)
                    .ok_or("missing --n-stc")?
                    .parse()
                    .map_err(|e| format!("bad --n-stc: {e}"))?;
            }
            "--n-ltc" => {
                i += 1;
                n_ltc = args
                    .get(i)
                    .ok_or("missing --n-ltc")?
                    .parse()
                    .map_err(|e| format!("bad --n-ltc: {e}"))?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }

    let mode = mode.ok_or("--mode (criterion3|stage2) is required")?;
    let run_dir = run_dir.ok_or("--run-dir is required")?;
    let net_path = net_path.ok_or("--net is required")?;
    let estimator_path = estimator_path.ok_or("--estimator is required")?;
    let cache_dir = cache_dir.ok_or("--cache-dir is required")?;
    let out_path = out_path.ok_or("--out is required")?;

    let (_rules, rules_str, total_games, samples) = load_samples(&run_dir, limit_plies)?;
    eprintln!(
        "Loaded {} plies across {total_games} normal games (rules: {rules_str})",
        samples.len()
    );
    let mut engine = init_engine(&net_path, &estimator_path, &cache_dir)?;

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all: {e}"))?;
    }

    match mode.as_str() {
        "criterion3" => {
            let out = run_criterion3_and_stage1(
                &mut engine,
                rules_str,
                total_games,
                &samples,
                commit_base,
                &net_path,
                &estimator_path,
            )?;
            let f = File::create(&out_path).map_err(|e| format!("create out: {e}"))?;
            serde_json::to_writer_pretty(f, &out).map_err(|e| format!("write json: {e}"))?;
        }
        "stage2" => {
            let stage1_path = stage1_json.ok_or("--stage1-json is required for --mode stage2")?;
            let out = run_stage2(
                &mut engine,
                rules_str,
                total_games,
                &samples,
                commit_base,
                &net_path,
                &estimator_path,
                &stage1_path,
                n_stc,
                n_ltc,
            )?;
            let f = File::create(&out_path).map_err(|e| format!("create out: {e}"))?;
            serde_json::to_writer_pretty(f, &out).map_err(|e| format!("write json: {e}"))?;
        }
        other => return Err(format!("unsupported --mode: {other}")),
    }
    Ok(())
}
