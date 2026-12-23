use std::cmp::Ordering;
use std::collections::HashMap;
use std::env;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use minase::search::mcts::driver::probability_to_score;
use minase::search::mcts::puct::{
    FineHist, FpuSumMode, InteriorFpuDiag, reset_interior_fpu_diag, set_diag_fpu_mode,
    take_interior_fpu_diag,
};
use minase::search::mcts::tree::{
    Edge, Node, NodeState, Outcome, Tree, start_direct_backup_recording,
    stop_direct_backup_recording,
};
use minase::search::mcts::{Driver, Engine};
use minase::search::{SearchOptionValue, SearchSnapshot};
use minase_core::notation::usi;
use minase_core::rules::parse_rule_set;
use minase_core::{Game, GameStatus, Move, Rules};
use serde::{Deserialize, Serialize};

const CP_PER_LOGIT: f32 = 1072.6529541015625;
const LCB_RATIOS: [u32; 7] = [10, 16, 35, 50, 65, 84, 100];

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

#[derive(Debug, Serialize)]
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

fn summarize_int_hist(bins: &[u64], total_sum: u64) -> HistSummary {
    let count: u64 = bins.iter().sum();
    if count == 0 {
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
    let min_v = bins.iter().position(|&c| c > 0).unwrap_or(0) as f64;
    let max_v = bins.iter().rposition(|&c| c > 0).unwrap_or(0) as f64;
    let pct = |p: f64| -> f64 {
        let target = ((count as f64 * p).ceil() as u64).clamp(1, count);
        let mut cum = 0u64;
        for (i, &c) in bins.iter().enumerate() {
            cum += c;
            if cum >= target {
                return i as f64;
            }
        }
        max_v
    };
    HistSummary {
        count,
        mean: total_sum as f64 / count as f64,
        min: min_v,
        p10: pct(0.10),
        p25: pct(0.25),
        p50: pct(0.50),
        p75: pct(0.75),
        p90: pct(0.90),
        max: max_v,
    }
}

fn summarize_f64_vec(vals: &mut [f64]) -> HistSummary {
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

/// 探索終了後の木の統計から、ある辺の U = \sum x_i (1 - x_i) を再帰的に復元する。
fn reconstruct_edge_u(edge: &Edge) -> f64 {
    if edge.visits == 0 {
        return 0.0;
    }
    let Some(child) = edge.child.as_deref() else {
        return 0.0;
    };
    match child.state {
        NodeState::Expanded => {
            let v = f64::from(child.value.expect("expanded child has NN value"));
            let self_u = v * (1.0 - v);
            let sub_u: f64 = child.edges.iter().map(reconstruct_edge_u).sum();
            self_u + sub_u
        }
        NodeState::Proven(_) => {
            // 展開後に証明された節点はそれまでの統計を保ち、証明後の再訪は 0 か 1 を返すため 0 を足す。
            // 初めから Child::Proven として作られた葉は value が None で edges も空なので 0。
            if let Some(vf) = child.value {
                let v = f64::from(vf);
                let self_u = v * (1.0 - v);
                let sub_u: f64 = child.edges.iter().map(reconstruct_edge_u).sum();
                self_u + sub_u
            } else {
                0.0
            }
        }
        NodeState::Draw { value, .. } => {
            let d = f64::from(value);
            f64::from(edge.visits) * d * (1.0 - d)
        }
        NodeState::Unexpanded => {
            let v = f64::from(child.value.expect("unexpanded leaf has NN value"));
            f64::from(edge.visits) * v * (1.0 - v)
        }
        NodeState::ApproximateRepetition(_) => 0.0,
        NodeState::Pending { .. } => panic!("unexpected pending child after finished search"),
    }
}

fn verify_tree_u_against_direct(
    node: &Node,
    prefix: &mut Vec<usize>,
    direct_map: &HashMap<Vec<usize>, f64>,
    checked_edges: &mut u64,
    max_abs_err: &mut f64,
) -> Result<(), String> {
    for (idx, edge) in node.edges.iter().enumerate() {
        if edge.visits == 0 {
            continue;
        }
        prefix.push(idx);
        let recon = reconstruct_edge_u(edge);
        let direct = direct_map.get(prefix).copied().unwrap_or(0.0);
        let err = (recon - direct).abs();
        if err > *max_abs_err {
            *max_abs_err = err;
        }
        *checked_edges += 1;
        if err > 1e-10 {
            return Err(format!(
                "U reconstruction mismatch at path {prefix:?}: recon={recon}, direct={direct}, err={err}"
            ));
        }
        if let Some(child) = edge.child.as_deref()
            && !child.edges.is_empty()
        {
            verify_tree_u_against_direct(child, prefix, direct_map, checked_edges, max_abs_err)?;
        }
        prefix.pop();
    }
    Ok(())
}

fn is_fixed_value_leaf_child(edge: &Edge) -> bool {
    let Some(child) = edge.child.as_deref() else {
        return false;
    };
    matches!(
        child.state,
        NodeState::Draw { .. } | NodeState::ApproximateRepetition(_) | NodeState::Unexpanded
    )
}

fn edge_lcb(edge: &Edge, u: f64) -> f64 {
    let n = f64::from(edge.visits);
    let q = edge.value_sum / n;
    let m2 = (n * q * (1.0 - q) - u).max(0.0);
    q - 4.5 * (m2 + 0.25).sqrt() / n
}

/// 根の辺を指定した LCB 規則で順位付けし、降順の辺インデックス列を返す。
fn rank_root_edges_lcb(
    root: &Node,
    root_u: &[f64],
    ratio_r: u32,
    exclude_fixed_leaf: bool,
) -> Vec<usize> {
    let n_max = root
        .edges
        .iter()
        .filter(|e| e.parent_proof().is_none())
        .map(|e| u64::from(e.visits))
        .max()
        .unwrap_or(0);

    let is_elig = |idx: usize| -> bool {
        let e = &root.edges[idx];
        if e.parent_proof().is_some() || e.visits < 2 {
            return false;
        }
        if exclude_fixed_leaf && is_fixed_value_leaf_child(e) {
            return false;
        }
        100 * u64::from(e.visits) > u64::from(ratio_r) * n_max
    };

    let band = |e: &Edge| match e.parent_proof() {
        Some(p) if p.outcome == Outcome::Win => 2,
        Some(_) => 0,
        None => 1,
    };

    let cmp_desc = |&ia: &usize, &ib: &usize| -> Ordering {
        let a = &root.edges[ia];
        let b = &root.edges[ib];
        // 降順ソートのため b と a を比べる（同点は元のインデックス順を保つため sort_by の安定性を使う）
        band(b)
            .cmp(&band(a))
            .then_with(|| match (b.parent_proof(), a.parent_proof()) {
                (Some(pb), Some(pa)) => pb.score().cmp(&pa.score()),
                (None, None) => {
                    let eb = is_elig(ib);
                    let ea = is_elig(ia);
                    eb.cmp(&ea).then_with(|| {
                        if eb && ea {
                            let lb = edge_lcb(b, root_u[ib]);
                            let la = edge_lcb(a, root_u[ia]);
                            lb.total_cmp(&la)
                                .then_with(|| b.visits.cmp(&a.visits))
                                .then_with(|| {
                                    b.q()
                                        .unwrap()
                                        .partial_cmp(&a.q().unwrap())
                                        .expect("finite Q")
                                })
                        } else {
                            b.visits.cmp(&a.visits).then_with(|| {
                                let (vb, va) = if b.visits > 0 {
                                    (b.q().unwrap(), a.q().unwrap())
                                } else {
                                    (b.logit, a.logit)
                                };
                                vb.partial_cmp(&va).expect("finite edge value")
                            })
                        }
                    })
                }
                _ => Ordering::Equal,
            })
    };

    let mut indices: Vec<usize> = (0..root.edges.len()).collect();
    indices.sort_by(cmp_desc);
    indices
}

fn score_for_edge(root: &Node, edge_idx: usize) -> i32 {
    if let NodeState::Proven(proof) = root.state {
        return proof.score();
    }
    let val = root.edges[edge_idx]
        .q()
        .or(root.value)
        .expect("evaluated root");
    probability_to_score(val, CP_PER_LOGIT)
}

fn has_valid_ponder(tree: &Tree, game_at_root: &Game, edge_idx: usize) -> bool {
    let pv = tree.variation_from_edge(edge_idx);
    let Some(&x_mv) = pv.first() else {
        return false;
    };
    let Some(&y_mv) = pv.get(1) else {
        return false;
    };
    let mut g = game_at_root.clone();
    if !matches!(g.play(x_mv), Ok(GameStatus::Ongoing)) {
        return false;
    }
    matches!(g.play(y_mv), Ok(GameStatus::Ongoing))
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

#[derive(Debug, Serialize)]
struct LcbRatioMetrics {
    ratio_r: u32,
    diff_from_baseline_plies: u64,
    diff_from_baseline_fraction: f64,
    games_with_any_diff: usize,
    games_with_any_diff_fraction: f64,
    swapped_visit_ratio: HistSummary,
    swapped_q_diff_new_minus_base: HistSummary,
    swapped_lower_q_than_baseline_count: u64,
    swapped_lower_q_fraction_of_swaps: f64,
    swapped_lower_q_fraction_of_all_plies: f64,
    pv_len_ge_2_count: u64,
    pv_len_ge_2_fraction: f64,
    valid_ponder_count: u64,
    valid_ponder_fraction: f64,
    swapped_to_fixed_leaf_if_not_excluded_count: u64,
    swapped_to_fixed_leaf_if_not_excluded_fraction: f64,
}

#[derive(Debug, Serialize)]
struct LcbBudgetReport {
    u_verification_searches: usize,
    u_verification_edges: u64,
    u_verification_max_abs_err: f64,
    r100_best_move_mismatches: u64,
    r100_ranking_mismatches: u64,
    r100_score_mismatches: u64,
    baseline_pv_len_ge_2_fraction: f64,
    baseline_valid_ponder_fraction: f64,
    diff_r35_vs_r65_plies: u64,
    diff_r35_vs_r65_fraction: f64,
    games_with_diff_r35_vs_r65_fraction: f64,
    diff_r16_vs_r84_plies: u64,
    diff_r16_vs_r84_fraction: f64,
    games_with_diff_r16_vs_r84_fraction: f64,
    by_ratio: Vec<LcbRatioMetrics>,
}

#[derive(Debug, Serialize)]
struct FpuBaselineInteriorReport {
    total_interior_selections: u64,
    proven_win_shortcut_selections: u64,
    a_cumulative: HistSummary,
    d_including_pending: HistSummary,
    d_excluding_pending: HistSummary,
    parent_q: HistSummary,
    unvisited_moves: HistSummary,
    node_virtual_loss: HistSummary,
    replace_fraction_including_pending_080: f64,
    replace_fraction_including_pending_120: f64,
    replace_fraction_excluding_pending_080: f64,
    replace_fraction_excluding_pending_120: f64,
    conversion_c_fpu_including_pending: HistSummary,
    conversion_c_fpu_excluding_pending: HistSummary,
    conversion_c_fpu_all_pos_d_including_pending: HistSummary,
    conversion_c_fpu_all_pos_d_excluding_pending: HistSummary,
}

#[derive(Debug, Serialize)]
struct FpuModeRunReport {
    mode: String,
    plies: usize,
    total_simulations: u64,
    total_non_root_simulations: u64,
    total_edge_visits: u64,
    mean_leaf_depth_over_non_root: f64,
    mean_leaf_depth_including_root: f64,
    total_collisions: u64,
    collision_per_descent_attempt: f64,
    collision_per_simulation: f64,
    elapsed_sec: f64,
    simulations_per_sec: f64,
    best_move_diff_from_baseline_plies: u64,
    best_move_diff_from_baseline_fraction: f64,
}

#[derive(Debug, Serialize)]
struct BudgetDiagnosticReport {
    target_nodes: u64,
    total_games: usize,
    total_plies: usize,
    lcb: LcbBudgetReport,
    fpu_baseline_interior: FpuBaselineInteriorReport,
    fpu_modes: Vec<FpuModeRunReport>,
    reverse_order_speed_check: Option<Vec<FpuModeRunReport>>,
}

#[derive(Debug, Serialize)]
struct ActivationRawOutput {
    commit_m: String,
    net_path: String,
    rules: String,
    n_stc: u64,
    n_ltc: u64,
    budgets: Vec<BudgetDiagnosticReport>,
}

fn parse_rules(codes: &[String]) -> Result<Rules, String> {
    let joined = codes.join(",");
    let parsed = parse_rule_set(&joined).map_err(|e| format!("parse_rule_set({joined}): {e}"))?;
    Rules::from_codes(&parsed).map_err(|e| format!("Rules::from_codes({joined}): {e}"))
}

fn load_samples(run_dir: &Path) -> Result<(String, usize, Vec<SamplePly>), String> {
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
    for file in files {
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
                if turn.response.kind == "move" {
                    let u = turn.response.usi.as_deref().ok_or("missing usi")?;
                    let mv =
                        usi::parse(game.position(), u).map_err(|e| format!("parse {u}: {e}"))?;
                    game.play(mv).map_err(|e| format!("play {u}: {e}"))?;
                }
            }
        }
    }
    Ok((rules_str, normal_games, samples))
}

fn init_engine(net_path: &Path, cache_dir: &Path) -> Result<Engine, String> {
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
    Ok(engine)
}

fn summarize_interior(diag: &InteriorFpuDiag) -> FpuBaselineInteriorReport {
    let denom = diag.total_interior_selections.max(1) as f64;
    FpuBaselineInteriorReport {
        total_interior_selections: diag.total_interior_selections,
        proven_win_shortcut_selections: diag.proven_win_shortcut_selections,
        a_cumulative: summarize_fine_hist(&diag.a_hist),
        d_including_pending: summarize_fine_hist(&diag.d_incl_hist),
        d_excluding_pending: summarize_fine_hist(&diag.d_excl_hist),
        parent_q: summarize_fine_hist(&diag.q_hist),
        unvisited_moves: summarize_int_hist(&diag.unvisited_hist, diag.unvisited_sum),
        node_virtual_loss: summarize_int_hist(&diag.vl_hist, diag.vl_sum),
        replace_fraction_including_pending_080: diag.replace_incl_080 as f64 / denom,
        replace_fraction_including_pending_120: diag.replace_incl_120 as f64 / denom,
        replace_fraction_excluding_pending_080: diag.replace_excl_080 as f64 / denom,
        replace_fraction_excluding_pending_120: diag.replace_excl_120 as f64 / denom,
        conversion_c_fpu_including_pending: summarize_fine_hist(&diag.conv_incl_hist),
        conversion_c_fpu_excluding_pending: summarize_fine_hist(&diag.conv_excl_hist),
        conversion_c_fpu_all_pos_d_including_pending: summarize_fine_hist(
            &diag.conv_all_pos_d_incl_hist,
        ),
        conversion_c_fpu_all_pos_d_excluding_pending: summarize_fine_hist(
            &diag.conv_all_pos_d_excl_hist,
        ),
    }
}

fn run_uninstrumented_mode(
    engine: &mut Engine,
    samples: &[SamplePly],
    indices: &[usize],
    target_nodes: u64,
    mode: FpuSumMode,
    mode_name: &str,
    baseline_moves: &[Move],
) -> Result<FpuModeRunReport, String> {
    set_diag_fpu_mode(mode, false);
    let mut total_sims = 0u64;
    let mut total_non_root = 0u64;
    let mut total_edge_vis = 0u64;
    let mut total_collisions = 0u64;
    let mut total_elapsed_sec = 0.0_f64;
    let mut diff_plies = 0u64;

    let n_plies = indices.len();
    for (pos_i, &idx) in indices.iter().enumerate() {
        let sp = &samples[idx];
        let (drv, collisions, elapsed) = engine
            .diag_search(sp.snapshot.clone(), target_nodes, true)
            .map_err(|e| format!("diag_search({mode_name}) pair {} ply {}: {e}", sp.pair_number, sp.turn_index))?;
        let sims = drv.simulations();
        let non_root = sims.saturating_sub(1);
        let evis = sum_all_edge_visits(drv.tree().root());
        let bm = drv.tree().best_move().ok_or("missing best_move")?;
        if bm != baseline_moves[idx] {
            diff_plies += 1;
        }
        total_sims += sims;
        total_non_root += non_root;
        total_edge_vis += evis;
        total_collisions += collisions;
        total_elapsed_sec += elapsed.as_secs_f64();
        if (pos_i + 1) % 5000 == 0 {
            let sps = if total_elapsed_sec > 0.0 {
                total_sims as f64 / total_elapsed_sec
            } else {
                0.0
            };
            eprintln!(
                "  [{mode_name} nodes={target_nodes}] {}/{n_plies} plies, elapsed={total_elapsed_sec:.1}s, sps={sps:.1}, diff={diff_plies}",
                pos_i + 1
            );
        }
    }
    Ok(FpuModeRunReport {
        mode: mode_name.to_owned(),
        plies: n_plies,
        total_simulations: total_sims,
        total_non_root_simulations: total_non_root,
        total_edge_visits: total_edge_vis,
        mean_leaf_depth_over_non_root: if total_non_root > 0 {
            total_edge_vis as f64 / total_non_root as f64
        } else {
            0.0
        },
        mean_leaf_depth_including_root: if total_sims > 0 {
            total_edge_vis as f64 / total_sims as f64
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
        elapsed_sec: total_elapsed_sec,
        simulations_per_sec: if total_elapsed_sec > 0.0 {
            total_sims as f64 / total_elapsed_sec
        } else {
            0.0
        },
        best_move_diff_from_baseline_plies: diff_plies,
        best_move_diff_from_baseline_fraction: diff_plies as f64 / n_plies.max(1) as f64,
    })
}

fn evaluate_budget(
    engine: &mut Engine,
    samples: &[SamplePly],
    total_games: usize,
    target_nodes: u64,
    do_reverse_speed_check: bool,
) -> Result<BudgetDiagnosticReport, String> {
    let n_plies = samples.len();
    eprintln!(
        "[nodes={target_nodes}] Pass 0: Baseline + LCB + FPU interior observation across {n_plies} plies..."
    );

    set_diag_fpu_mode(FpuSumMode::Cumulative, true);
    reset_interior_fpu_diag();

    let mut baseline_moves = Vec::with_capacity(n_plies);
    let mut base_sims = 0u64;
    let mut base_non_root = 0u64;
    let mut base_edge_vis = 0u64;
    let mut base_collisions = 0u64;
    let mut base_elapsed_sec = 0.0_f64;

    let mut u_ver_searches = 0usize;
    let mut u_ver_edges = 0u64;
    let mut u_ver_max_err = 0.0_f64;

    let mut r100_bm_mismatch = 0u64;
    let mut r100_rank_mismatch = 0u64;
    let mut r100_score_mismatch = 0u64;

    let mut base_pv_ge_2 = 0u64;
    let mut base_ponder_ok = 0u64;

    let mut diff_35_65 = 0u64;
    let mut game_diff_35_65 = vec![false; total_games];
    let mut diff_16_84 = 0u64;
    let mut game_diff_16_84 = vec![false; total_games];

    // 各 ratio_r ごとの集計器
    #[derive(Default)]
    struct RatioAcc {
        diff_plies: u64,
        game_diff: Vec<bool>,
        visit_ratios: Vec<f64>,
        q_diffs: Vec<f64>,
        lower_q_cnt: u64,
        pv_ge_2_cnt: u64,
        ponder_ok_cnt: u64,
        fixed_leaf_swap_cnt: u64,
    }
    let mut ratio_accs: Vec<RatioAcc> = LCB_RATIOS
        .iter()
        .map(|_| RatioAcc {
            game_diff: vec![false; total_games],
            ..RatioAcc::default()
        })
        .collect();

    for (idx, sp) in samples.iter().enumerate() {
        let verify_u = idx < 50;
        if verify_u {
            start_direct_backup_recording();
        }
        let (drv, collisions, elapsed) = engine
            .diag_search(sp.snapshot.clone(), target_nodes, true)
            .map_err(|e| format!("baseline diag_search ply {idx}: {e}"))?;

        if verify_u {
            let direct_entries = stop_direct_backup_recording();
            let mut direct_map: HashMap<Vec<usize>, f64> = HashMap::new();
            for (path, x) in direct_entries {
                *direct_map.entry(path).or_insert(0.0) += x * (1.0 - x);
            }
            let mut prefix = Vec::new();
            verify_tree_u_against_direct(
                drv.tree().root(),
                &mut prefix,
                &direct_map,
                &mut u_ver_edges,
                &mut u_ver_max_err,
            )?;
            u_ver_searches += 1;
        }

        let sims = drv.simulations();
        base_sims += sims;
        base_non_root += sims.saturating_sub(1);
        base_edge_vis += sum_all_edge_visits(drv.tree().root());
        base_collisions += collisions;
        base_elapsed_sec += elapsed.as_secs_f64();

        let tree = drv.tree();
        let root = tree.root();
        let base_ranked = root.ranked_edges();
        let base_best_idx = base_ranked[0];
        let base_best_mv = root.edges[base_best_idx].mv;
        baseline_moves.push(base_best_mv);
        let base_score = Driver::score(drv, CP_PER_LOGIT).map_err(|e| format!("score: {e}"))?;

        if tree.variation_from_edge(base_best_idx).len() >= 2 {
            base_pv_ge_2 += 1;
        }
        if has_valid_ponder(tree, &sp.game, base_best_idx) {
            base_ponder_ok += 1;
        }

        let root_u: Vec<f64> = root.edges.iter().map(reconstruct_edge_u).collect();
        let n_max = root
            .edges
            .iter()
            .filter(|e| e.parent_proof().is_none())
            .map(|e| u64::from(e.visits))
            .max()
            .unwrap_or(0);

        let mut chosen_by_r = [0usize; 7];
        for (r_pos, &r_val) in LCB_RATIOS.iter().enumerate() {
            let ranked = rank_root_edges_lcb(root, &root_u, r_val, true);
            let best_idx = ranked[0];
            chosen_by_r[r_pos] = best_idx;

            if r_val == 100 {
                if root.edges[best_idx].mv != base_best_mv {
                    r100_bm_mismatch += 1;
                }
                if ranked != base_ranked {
                    r100_rank_mismatch += 1;
                }
                if score_for_edge(root, best_idx) != base_score {
                    r100_score_mismatch += 1;
                }
            }

            let acc = &mut ratio_accs[r_pos];
            if tree.variation_from_edge(best_idx).len() >= 2 {
                acc.pv_ge_2_cnt += 1;
            }
            if has_valid_ponder(tree, &sp.game, best_idx) {
                acc.ponder_ok_cnt += 1;
            }

            if best_idx != base_best_idx {
                acc.diff_plies += 1;
                acc.game_diff[sp.game_uid] = true;
                let e_new = &root.edges[best_idx];
                let e_old = &root.edges[base_best_idx];
                if n_max > 0 {
                    acc.visit_ratios.push(e_new.visits as f64 / n_max as f64);
                }
                if let (Some(qn), Some(qo)) = (e_new.q(), e_old.q()) {
                    let diff_q = f64::from(qn) - f64::from(qo);
                    acc.q_diffs.push(diff_q);
                    if qn < qo {
                        acc.lower_q_cnt += 1;
                    }
                }
            }

            let ranked_no_excl = rank_root_edges_lcb(root, &root_u, r_val, false);
            let no_excl_idx = ranked_no_excl[0];
            if no_excl_idx != best_idx && is_fixed_value_leaf_child(&root.edges[no_excl_idx]) {
                acc.fixed_leaf_swap_cnt += 1;
            }
        }

        // LCB_RATIOS = [10, 16, 35, 50, 65, 84, 100] -> idx 1=16, 2=35, 4=65, 5=84
        if root.edges[chosen_by_r[2]].mv != root.edges[chosen_by_r[4]].mv {
            diff_35_65 += 1;
            game_diff_35_65[sp.game_uid] = true;
        }
        if root.edges[chosen_by_r[1]].mv != root.edges[chosen_by_r[5]].mv {
            diff_16_84 += 1;
            game_diff_16_84[sp.game_uid] = true;
        }
        if (idx + 1) % 5000 == 0 {
            let sps = if base_elapsed_sec > 0.0 {
                base_sims as f64 / base_elapsed_sec
            } else {
                0.0
            };
            eprintln!(
                "  [pass0 nodes={target_nodes}] {}/{n_plies} plies, elapsed={base_elapsed_sec:.1}s, sps={sps:.1}",
                idx + 1
            );
        }
    }

    let interior_diag = take_interior_fpu_diag();
    set_diag_fpu_mode(FpuSumMode::Cumulative, false);

    if r100_bm_mismatch != 0 || r100_rank_mismatch != 0 || r100_score_mismatch != 0 {
        return Err(format!(
            "r=100 control check failed: bm={r100_bm_mismatch}, rank={r100_rank_mismatch}, score={r100_score_mismatch}"
        ));
    }

    let mut by_ratio = Vec::with_capacity(LCB_RATIOS.len());
    for (&r_val, mut acc) in LCB_RATIOS.iter().zip(ratio_accs) {
        let g_cnt = acc.game_diff.iter().filter(|&&b| b).count();
        by_ratio.push(LcbRatioMetrics {
            ratio_r: r_val,
            diff_from_baseline_plies: acc.diff_plies,
            diff_from_baseline_fraction: acc.diff_plies as f64 / n_plies.max(1) as f64,
            games_with_any_diff: g_cnt,
            games_with_any_diff_fraction: g_cnt as f64 / total_games.max(1) as f64,
            swapped_visit_ratio: summarize_f64_vec(&mut acc.visit_ratios),
            swapped_q_diff_new_minus_base: summarize_f64_vec(&mut acc.q_diffs),
            swapped_lower_q_than_baseline_count: acc.lower_q_cnt,
            swapped_lower_q_fraction_of_swaps: if acc.diff_plies > 0 {
                acc.lower_q_cnt as f64 / acc.diff_plies as f64
            } else {
                0.0
            },
            swapped_lower_q_fraction_of_all_plies: acc.lower_q_cnt as f64 / n_plies.max(1) as f64,
            pv_len_ge_2_count: acc.pv_ge_2_cnt,
            pv_len_ge_2_fraction: acc.pv_ge_2_cnt as f64 / n_plies.max(1) as f64,
            valid_ponder_count: acc.ponder_ok_cnt,
            valid_ponder_fraction: acc.ponder_ok_cnt as f64 / n_plies.max(1) as f64,
            swapped_to_fixed_leaf_if_not_excluded_count: acc.fixed_leaf_swap_cnt,
            swapped_to_fixed_leaf_if_not_excluded_fraction: acc.fixed_leaf_swap_cnt as f64
                / n_plies.max(1) as f64,
        });
    }

    let g35_65 = game_diff_35_65.iter().filter(|&&b| b).count();
    let g16_84 = game_diff_16_84.iter().filter(|&&b| b).count();
    let lcb_report = LcbBudgetReport {
        u_verification_searches: u_ver_searches,
        u_verification_edges: u_ver_edges,
        u_verification_max_abs_err: u_ver_max_err,
        r100_best_move_mismatches: r100_bm_mismatch,
        r100_ranking_mismatches: r100_rank_mismatch,
        r100_score_mismatches: r100_score_mismatch,
        baseline_pv_len_ge_2_fraction: base_pv_ge_2 as f64 / n_plies.max(1) as f64,
        baseline_valid_ponder_fraction: base_ponder_ok as f64 / n_plies.max(1) as f64,
        diff_r35_vs_r65_plies: diff_35_65,
        diff_r35_vs_r65_fraction: diff_35_65 as f64 / n_plies.max(1) as f64,
        games_with_diff_r35_vs_r65_fraction: g35_65 as f64 / total_games.max(1) as f64,
        diff_r16_vs_r84_plies: diff_16_84,
        diff_r16_vs_r84_fraction: diff_16_84 as f64 / n_plies.max(1) as f64,
        games_with_diff_r16_vs_r84_fraction: g16_84 as f64 / total_games.max(1) as f64,
        by_ratio,
    };

    let base_mode_report = FpuModeRunReport {
        mode: "cumulative_observed".to_owned(),
        plies: n_plies,
        total_simulations: base_sims,
        total_non_root_simulations: base_non_root,
        total_edge_visits: base_edge_vis,
        mean_leaf_depth_over_non_root: if base_non_root > 0 {
            base_edge_vis as f64 / base_non_root as f64
        } else {
            0.0
        },
        mean_leaf_depth_including_root: if base_sims > 0 {
            base_edge_vis as f64 / base_sims as f64
        } else {
            0.0
        },
        total_collisions: base_collisions,
        collision_per_descent_attempt: if base_non_root + base_collisions > 0 {
            base_collisions as f64 / (base_non_root + base_collisions) as f64
        } else {
            0.0
        },
        collision_per_simulation: if base_sims > 0 {
            base_collisions as f64 / base_sims as f64
        } else {
            0.0
        },
        elapsed_sec: base_elapsed_sec,
        simulations_per_sec: if base_elapsed_sec > 0.0 {
            base_sims as f64 / base_elapsed_sec
        } else {
            0.0
        },
        best_move_diff_from_baseline_plies: 0,
        best_move_diff_from_baseline_fraction: 0.0,
    };

    let forward_indices: Vec<usize> = (0..n_plies).collect();
    eprintln!("[nodes={target_nodes}] Pass 1: Per-child FPU (including pending) uninstrumented...");
    let incl_report = run_uninstrumented_mode(
        engine,
        samples,
        &forward_indices,
        target_nodes,
        FpuSumMode::PerChildIncludingPending,
        "per_child_including_pending",
        &baseline_moves,
    )?;

    eprintln!("[nodes={target_nodes}] Pass 2: Per-child FPU (excluding pending) uninstrumented...");
    let excl_report = run_uninstrumented_mode(
        engine,
        samples,
        &forward_indices,
        target_nodes,
        FpuSumMode::PerChildExcludingPending,
        "per_child_excluding_pending",
        &baseline_moves,
    )?;

    let reverse_check = if do_reverse_speed_check {
        // 速度比較の順序効果を排除するため、逆順（excluding -> including -> cumulative_uninstrumented）でも
        // 各ペア第1局の40/80/120/160/200手目（速度差確認と同じ代表局面群）で計測する
        let speed_subset: Vec<usize> = samples
            .iter()
            .enumerate()
            .filter_map(|(i, sp)| {
                (sp.game_index == 0 && matches!(sp.turn_index + 1, 40 | 80 | 120 | 160 | 200))
                    .then_some(i)
            })
            .collect();
        eprintln!(
            "[nodes={target_nodes}] Reverse-order speed check on {} representative positions...",
            speed_subset.len()
        );
        let r_excl = run_uninstrumented_mode(
            engine,
            samples,
            &speed_subset,
            target_nodes,
            FpuSumMode::PerChildExcludingPending,
            "subset_rev_per_child_excluding_pending",
            &baseline_moves,
        )?;
        let r_incl = run_uninstrumented_mode(
            engine,
            samples,
            &speed_subset,
            target_nodes,
            FpuSumMode::PerChildIncludingPending,
            "subset_rev_per_child_including_pending",
            &baseline_moves,
        )?;
        let r_cum = run_uninstrumented_mode(
            engine,
            samples,
            &speed_subset,
            target_nodes,
            FpuSumMode::Cumulative,
            "subset_rev_cumulative_uninstrumented",
            &baseline_moves,
        )?;
        Some(vec![r_excl, r_incl, r_cum])
    } else {
        None
    };

    Ok(BudgetDiagnosticReport {
        target_nodes,
        total_games,
        total_plies: n_plies,
        lcb: lcb_report,
        fpu_baseline_interior: summarize_interior(&interior_diag),
        fpu_modes: vec![base_mode_report, incl_report, excl_report],
        reverse_order_speed_check: reverse_check,
    })
}

fn run_cli() -> Result<(), String> {
    let mut run_dir = None;
    let mut net_path = None;
    let mut cache_dir = None;
    let mut commit_m = None;
    let mut n_stc = None;
    let mut n_ltc = None;
    let mut out_json = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--run-dir" => run_dir = args.next().map(PathBuf::from),
            "--net" => net_path = args.next().map(PathBuf::from),
            "--cache-dir" => cache_dir = args.next().map(PathBuf::from),
            "--commit-m" => commit_m = args.next(),
            "--n-stc" => {
                n_stc = Some(
                    args.next()
                        .ok_or("missing --n-stc value")?
                        .parse::<u64>()
                        .map_err(|e| format!("bad --n-stc: {e}"))?,
                )
            }
            "--n-ltc" => {
                n_ltc = Some(
                    args.next()
                        .ok_or("missing --n-ltc value")?
                        .parse::<u64>()
                        .map_err(|e| format!("bad --n-ltc: {e}"))?,
                )
            }
            "--out" => out_json = args.next().map(PathBuf::from),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let run_dir = run_dir.ok_or("missing --run-dir")?;
    let net_path = net_path.ok_or("missing --net")?;
    let cache_dir = cache_dir.ok_or("missing --cache-dir")?;
    let commit_m = commit_m.unwrap_or_else(|| "46f0f331".to_owned());
    let n_stc = n_stc.ok_or("missing --n-stc")?;
    let n_ltc = n_ltc.ok_or("missing --n-ltc")?;
    let out_json = out_json.ok_or("missing --out")?;

    fs::create_dir_all(&cache_dir).map_err(|e| format!("create cache_dir: {e}"))?;
    let (rules_str, total_games, samples) = load_samples(&run_dir)?;
    eprintln!(
        "Loaded {} normal games, {} plies (rules={rules_str}).",
        total_games,
        samples.len()
    );

    let mut engine = init_engine(&net_path, &cache_dir)?;
    let rep_stc = evaluate_budget(&mut engine, &samples, total_games, n_stc, true)?;
    let rep_ltc = evaluate_budget(&mut engine, &samples, total_games, n_ltc, false)?;

    let out = ActivationRawOutput {
        commit_m,
        net_path: net_path.display().to_string(),
        rules: rules_str,
        n_stc,
        n_ltc,
        budgets: vec![rep_stc, rep_ltc],
    };
    let text = serde_json::to_string_pretty(&out).map_err(|e| format!("serialize: {e}"))?;
    if let Some(parent) = out_json.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create parent: {e}"))?;
    }
    fs::write(&out_json, format!("{text}\n")).map_err(|e| format!("write out: {e}"))?;
    eprintln!("All done! Wrote {}", out_json.display());
    Ok(())
}

fn main() {
    if let Err(e) = run_cli() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
