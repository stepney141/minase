use std::env;
use std::fs::{self, File};
use std::io::BufReader;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use minase::datagen::hex;
use minase::nn::{Evaluator, ExecutionProvider, Network, OnnxEvaluator, Query};
use minase::search::SearchSnapshot;
use minase::search::mcts::puct::PuctConfig;
use minase::search::mcts::tree::{NodeState, SelectionRule};
use minase::search::mcts::{DrawValue, Driver, EvaluationRequest, Step};
use minase::training::records::Reader;
use minase_core::notation::usi;
use minase_core::rules::parse_rule_set;
use minase_core::{Game, GameStatus, Move, Rules};
use serde::{Deserialize, Serialize};

const TREE_CAPACITY: usize = 256 * 1024 * 1024;
const NN_CACHE_BYTES: usize = 512 * 1024 * 1024;
const COLLECT_BATCH_WIDTH: usize = 16;
const GPU_MAX_BATCH: usize = 256;
const POLICY_TEMPERATURE: f32 = 1.4;
const CP_PER_LOGIT: f32 = 1072.6529541015625;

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
struct TurnRecord {
    side: String,
    think_time_ns: u64,
    ponder: Option<String>,
    response: ResponseRecord,
}

#[derive(Debug, Deserialize)]
struct StoredGame {
    candidate_color: String,
    turns: Vec<TurnRecord>,
}

#[derive(Debug, Deserialize)]
struct PairRecord {
    pair_number: u64,
    category: Option<u8>,
    opening: OpeningRecord,
    games: Vec<StoredGame>,
}

#[derive(Debug, Default, Serialize)]
struct TurnCensus {
    turns: u64,
    legal_1: u64,
    legal_2: u64,
    root_1: u64,
    root_1_via_rep_win: u64,
    root_1_via_rep_loss_filter: u64,
    total_think_time_ns: u128,
    legal_1_think_time_ns: u128,
    root_1_think_time_ns: u128,
    ponder_eligible_transitions: u64,
    ponder_emitted: u64,
    ponder_hits: u64,
    legal_counts_hist: Vec<u64>, // index = min(legal_len, 500)
}

impl TurnCensus {
    fn new() -> Self {
        Self {
            legal_counts_hist: vec![0; 501],
            ..Self::default()
        }
    }

    fn record_turn(
        &mut self,
        game: &Game,
        think_time_ns: u64,
        ponder_and_next: Option<(&Option<String>, &str)>,
    ) -> Result<(), String> {
        let legal = game.legal_moves();
        let legal_len = legal.len();
        let snap = SearchSnapshot::from_game(game)
            .map_err(|e| format!("SearchSnapshot::from_game failed: {e}"))?;
        let root_len = snap.root_moves().len();

        self.turns += 1;
        let bucket = legal_len.min(500);
        self.legal_counts_hist[bucket] += 1;
        self.total_think_time_ns += u128::from(think_time_ns);

        if legal_len == 1 {
            self.legal_1 += 1;
            self.legal_1_think_time_ns += u128::from(think_time_ns);
        } else if legal_len == 2 {
            self.legal_2 += 1;
        }

        if root_len == 1 {
            self.root_1 += 1;
            self.root_1_think_time_ns += u128::from(think_time_ns);
            if legal_len > 1 {
                let classified = game.repetition_root_moves();
                if !classified.winning().is_empty() {
                    self.root_1_via_rep_win += 1;
                } else {
                    self.root_1_via_rep_loss_filter += 1;
                }
            }
        }

        if let Some((ponder_opt, next_usi)) = ponder_and_next {
            self.ponder_eligible_transitions += 1;
            if let Some(p) = ponder_opt {
                self.ponder_emitted += 1;
                if p == next_usi {
                    self.ponder_hits += 1;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct MatchDatasetCensus {
    name: String,
    rules: String,
    total_pairs: u64,
    valid_pairs: u64,
    discarded_pairs: u64,
    valid_games: u64,
    mcts_turns: TurnCensus,
    all_turns: TurnCensus,
}

#[derive(Debug, Serialize)]
struct MnsdDatasetCensus {
    name: String,
    rules: String,
    games: u64,
    all_turns: TurnCensus,
}

#[derive(Debug, Clone, Serialize)]
struct TransitionObservation {
    pair_number: u64,
    game_index: usize,
    turn_index: usize,
    best_matched_recorded: bool,
    ponder_emitted: bool,
    ponder_hit: bool,
    carried_no_ponder: u64,
    carried_predicted_ponder: u64,
    carried_opponent_ponder: u64,
    opp_tree_actual_edge_visits: u64,
    opp_tree_actual_edge_rank: usize, // 1-based rank by visits in opponent tree
    opp_tree_root_legal_moves: usize,
}

#[derive(Debug, Serialize)]
struct PonderConditionOutput {
    name: String,
    rules: String,
    net_sha256: String,
    self_simulations: u64,
    ponder_simulations: u64,
    trajectories: usize,
    transitions: Vec<TransitionObservation>,
}

#[derive(Debug, Serialize)]
struct RawCensusOutput {
    match_datasets: Vec<MatchDatasetCensus>,
    mnsd_datasets: Vec<MnsdDatasetCensus>,
    ponder_simulations: Vec<PonderConditionOutput>,
}

fn parse_rules(codes: &[String]) -> Result<Rules, String> {
    let joined = codes.join(",");
    let parsed = parse_rule_set(&joined).map_err(|e| format!("parse_rule_set({joined}): {e}"))?;
    Rules::from_codes(&parsed).map_err(|e| format!("Rules::from_codes({joined}): {e}"))
}

fn sorted_pair_files(pairs_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(pairs_dir).map_err(|e| format!("read_dir {}: {e}", pairs_dir.display()))? {
        let path = entry.map_err(|e| format!("dir entry: {e}"))?.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn census_match_dir(
    name: &str,
    dir: &Path,
    both_sides_mcts: bool,
) -> Result<MatchDatasetCensus, String> {
    let manifest: MatchManifest = serde_json::from_reader(BufReader::new(
        File::open(dir.join("manifest.json")).map_err(|e| format!("open manifest {}: {e}", dir.display()))?,
    ))
    .map_err(|e| format!("parse manifest {}: {e}", dir.display()))?;
    let rules = parse_rules(&manifest.canonical_rules)?;
    let rules_str = manifest.canonical_rules.join(",");

    let files = sorted_pair_files(&dir.join("pairs"))?;
    let mut total_pairs = 0u64;
    let mut valid_pairs = 0u64;
    let mut discarded_pairs = 0u64;
    let mut valid_games = 0u64;
    let mut mcts_turns = TurnCensus::new();
    let mut all_turns = TurnCensus::new();

    for file in files {
        let pair: PairRecord = serde_json::from_reader(BufReader::new(
            File::open(&file).map_err(|e| format!("open {}: {e}", file.display()))?,
        ))
        .map_err(|e| format!("parse {}: {e}", file.display()))?;
        total_pairs += 1;
        if pair.category.is_none() {
            discarded_pairs += 1;
            continue;
        }
        valid_pairs += 1;

        for g_rec in &pair.games {
            valid_games += 1;
            let mut game = Game::new(rules);
            for mv_str in &pair.opening.moves {
                let mv = usi::parse(game.position(), mv_str)
                    .map_err(|e| format!("opening usi::parse({mv_str}): {e}"))?;
                game.play(mv).map_err(|e| format!("opening play({mv_str}): {e}"))?;
            }

            for (idx, turn) in g_rec.turns.iter().enumerate() {
                if turn.response.kind != "move" {
                    break;
                }
                let mv_str = turn
                    .response
                    .usi
                    .as_deref()
                    .ok_or("move response missing usi")?;
                let next_move_usi = g_rec.turns.get(idx + 1).and_then(|nt| {
                    if nt.response.kind == "move" {
                        nt.response.usi.as_deref()
                    } else {
                        None
                    }
                });
                let is_mcts = both_sides_mcts || turn.side == g_rec.candidate_color;
                let p_info = next_move_usi.map(|nu| (&turn.ponder, nu));

                all_turns.record_turn(&game, turn.think_time_ns, p_info)?;
                if is_mcts {
                    mcts_turns.record_turn(&game, turn.think_time_ns, p_info)?;
                }

                let mv = usi::parse(game.position(), mv_str)
                    .map_err(|e| format!("turn usi::parse({mv_str}): {e}"))?;
                game.play(mv).map_err(|e| format!("turn play({mv_str}): {e}"))?;
            }
        }
    }

    Ok(MatchDatasetCensus {
        name: name.to_owned(),
        rules: rules_str,
        total_pairs,
        valid_pairs,
        discarded_pairs,
        valid_games,
        mcts_turns,
        all_turns,
    })
}

fn census_mnsd_files(name: &str, paths: &[PathBuf]) -> Result<MnsdDatasetCensus, String> {
    let mut games = 0u64;
    let mut all_turns = TurnCensus::new();
    let mut rules_str = String::new();

    for path in paths {
        let mut reader = Reader::new(BufReader::new(
            File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?,
        ))
        .map_err(|e| format!("Reader::new {}: {e}", path.display()))?;
        let rules = reader.header().rules();
        if rules_str.is_empty() {
            rules_str = reader.header().rule_set().to_owned();
        }
        while let Some(decoded) = reader
            .read_game()
            .map_err(|e| format!("read_game {}: {e}", path.display()))?
        {
            games += 1;
            let rec = decoded.record();
            let mut game = Game::from_position(rules, rec.start_position().clone());
            for entry in rec.entries() {
                let Some(mv) = entry.played_move() else {
                    break;
                };
                all_turns.record_turn(&game, 0, None)?;
                game.play(mv).map_err(|e| format!("MNSD play: {e}"))?;
            }
        }
    }

    Ok(MnsdDatasetCensus {
        name: name.to_owned(),
        rules: rules_str,
        games,
        all_turns,
    })
}

/// 1つのDriverから`NnBatchSize = 16`と同じ規則（最初の衝突または残り上限まで）で保留葉を集める。
fn collect_from_driver(
    driver: &mut Driver,
    target_simulations: u64,
    puct: &PuctConfig,
) -> Result<Vec<EvaluationRequest>, String> {
    let mut reqs = Vec::new();
    loop {
        if matches!(driver.tree().root().state, NodeState::Proven(_)) {
            break;
        }
        let completed_plus_pending = driver.simulations() + reqs.len() as u64;
        if completed_plus_pending >= target_simulations {
            break;
        }
        if reqs.len() >= COLLECT_BATCH_WIDTH {
            break;
        }
        // 根が未評価のときは根1件だけを集めて先に評価・展開させる（SearchLoop::evaluate_rootと同じ）。
        let is_root_unexpanded = driver.simulations() == 0
            && matches!(driver.tree().root().state, NodeState::Pending { .. })
            && reqs.is_empty();
        match driver
            .select_leaf(SelectionRule::Puct(puct))
            .map_err(|e| format!("select_leaf failed: {e}"))?
        {
            Step::Evaluate(req) => {
                let root_req = is_root_unexpanded || driver.tree().root().value.is_none() && reqs.is_empty();
                reqs.push(req);
                if root_req {
                    break;
                }
            }
            Step::BackedUp => {}
            Step::Collision | Step::Capacity => break,
        }
    }
    Ok(reqs)
}

/// 複数のDriverをそれぞれの目標シミュレーション数まで、`NnBatchSize=16`の収集と共有GPUバッチ推論で同時に進める。
fn run_drivers_batched(
    tasks: &mut [(&mut Driver, u64)],
    puct: &PuctConfig,
    evaluator: &mut dyn Evaluator,
) -> Result<(), String> {
    let mut logits_buf = Vec::new();
    let mut values_buf = Vec::new();

    loop {
        let mut all_pending: Vec<(usize, EvaluationRequest)> = Vec::new();
        for (idx, (driver, target)) in tasks.iter_mut().enumerate() {
            let reqs = collect_from_driver(driver, *target, puct)?;
            for r in reqs {
                all_pending.push((idx, r));
            }
        }
        if all_pending.is_empty() {
            break;
        }

        for chunk in all_pending.chunks(GPU_MAX_BATCH) {
            let queries: Vec<Query<'_>> = chunk.iter().map(|(_, r)| r.query()).collect();
            evaluator
                .evaluate(&queries, &mut logits_buf, &mut values_buf)
                .map_err(|e| format!("GPU batch evaluate failed: {e}"))?;
            let inv_temp = 1.0_f32 / POLICY_TEMPERATURE;
            for l in &mut logits_buf {
                *l *= inv_temp;
            }
            let mut offset = 0usize;
            for ((task_idx, req), &val) in chunk.iter().zip(values_buf.iter()) {
                let mlen = req.query().moves.len();
                let slice = &logits_buf[offset..offset + mlen];
                offset += mlen;
                tasks[*task_idx]
                    .0
                    .evaluate(req, slice, val)
                    .map_err(|e| format!("driver.evaluate failed: {e}"))?;
            }
        }
    }
    Ok(())
}

fn root_edge_visits_sum(driver: &Driver) -> u64 {
    driver
        .tree()
        .root()
        .edges
        .iter()
        .map(|e| u64::from(e.visits))
        .sum()
}

/// `best_move` (ここでは棋譜の `x_mv`) の辺から読み筋2手目を取り、`validated_ponder_move` と同じ条件で検査する。
fn extract_validated_ponder(driver: &Driver, game_at_t: &Game, x_mv: Move) -> Option<Move> {
    let edge_idx = driver
        .tree()
        .root()
        .edges
        .iter()
        .position(|e| e.mv == x_mv)?;
    let pv = driver.tree().variation_from_edge(edge_idx);
    let &y_pred = pv.get(1)?;
    let mut g = game_at_t.clone();
    g.play(x_mv).ok()?;
    (g.play(y_pred).ok()? == GameStatus::Ongoing).then_some(y_pred)
}

struct TrajectoryStep {
    turn_index: usize,
    game_t: Game,
    x_mv: Move,
    y_actual: Option<Move>, // 次の相手手番があり、かつその後も自分手番が Ongoing で続く場合のみ Some
}

struct TrajectoryRunner {
    pair_number: u64,
    game_index: usize,
    steps: Vec<TrajectoryStep>,
    cursor: usize,
    drv_no_ponder: Driver,
    drv_pred: Driver,
    drv_opp: Driver,
    target_pred_self: u64,
    obs: Vec<TransitionObservation>,
}

fn simulate_ponder_condition(
    name: &str,
    match_dir: &Path,
    net_path: &Path,
    cache_root: &Path,
    max_valid_pairs: usize,
    n_self: u64,
    b_ponder: u64,
) -> Result<PonderConditionOutput, String> {
    let manifest: MatchManifest = serde_json::from_reader(BufReader::new(
        File::open(match_dir.join("manifest.json")).map_err(|e| format!("open manifest: {e}"))?,
    ))
    .map_err(|e| format!("parse manifest: {e}"))?;
    let rules = parse_rules(&manifest.canonical_rules)?;
    let rules_str = manifest.canonical_rules.join(",");

    let network = Network::read(net_path).map_err(|e| format!("read net {}: {e}", net_path.display()))?;
    let net_sha = hex(network.sha256());
    let mut evaluator = OnnxEvaluator::new(
        &network,
        &ExecutionProvider::TensorRt {
            cache_root: cache_root.to_path_buf(),
            device_id: 0,
        },
        NonZeroUsize::new(GPU_MAX_BATCH).unwrap(),
    )
    .map_err(|e| format!("init OnnxEvaluator: {e}"))?
    .with_output_cache(NonZeroUsize::new(NN_CACHE_BYTES).unwrap());

    let draw = DrawValue::Game {
        cp_per_logit: CP_PER_LOGIT,
    };
    let puct = PuctConfig::default();

    let files = sorted_pair_files(&match_dir.join("pairs"))?;
    let mut runners = Vec::new();
    let mut taken_pairs = 0usize;

    for file in files {
        if taken_pairs >= max_valid_pairs {
            break;
        }
        let pair: PairRecord = serde_json::from_reader(BufReader::new(
            File::open(&file).map_err(|e| format!("open {}: {e}", file.display()))?,
        ))
        .map_err(|e| format!("parse {}: {e}", file.display()))?;
        if pair.category.is_none() {
            continue;
        }
        taken_pairs += 1;

        for (g_idx, g_rec) in pair.games.iter().enumerate() {
            let mut game = Game::new(rules);
            for mv_str in &pair.opening.moves {
                let mv = usi::parse(game.position(), mv_str)
                    .map_err(|e| format!("opening parse: {e}"))?;
                game.play(mv).map_err(|e| format!("opening play: {e}"))?;
            }

            let mut parsed_turns: Vec<(String, Move)> = Vec::new();
            let mut replay = game.clone();
            for turn in &g_rec.turns {
                if turn.response.kind != "move" {
                    break;
                }
                let u = turn.response.usi.as_deref().ok_or("missing usi")?;
                let mv = usi::parse(replay.position(), u).map_err(|e| format!("parse {u}: {e}"))?;
                parsed_turns.push((turn.side.clone(), mv));
                replay.play(mv).map_err(|e| format!("play {u}: {e}"))?;
            }

            let mut steps = Vec::new();
            let mut g_cur = game;
            for idx in 0..parsed_turns.len() {
                let (ref side, mv) = parsed_turns[idx];
                if side == &g_rec.candidate_color {
                    // 次の相手手番 idx+1 と、その次の自分手番 idx+2 が存在し Ongoing であるか確認
                    let y_actual = if idx + 2 < parsed_turns.len() {
                        Some(parsed_turns[idx + 1].1)
                    } else {
                        None
                    };
                    steps.push(TrajectoryStep {
                        turn_index: idx,
                        game_t: g_cur.clone(),
                        x_mv: mv,
                        y_actual,
                    });
                }
                g_cur.play(mv).map_err(|e| format!("advance g_cur: {e}"))?;
            }

            if let Some(first) = steps.first() {
                // 遷移が1つもない極短対局はスキップ可能だが、一般には数十手以上ある
                let snap0 = SearchSnapshot::from_game(&first.game_t)
                    .map_err(|e| format!("snap0: {e}"))?;
                let d0 = Driver::new(snap0.clone(), TREE_CAPACITY, draw)
                    .map_err(|e| format!("d0: {e}"))?;
                let d1 = Driver::new(snap0.clone(), TREE_CAPACITY, draw)
                    .map_err(|e| format!("d1: {e}"))?;
                let d2 = Driver::new(snap0, TREE_CAPACITY, draw)
                    .map_err(|e| format!("d2: {e}"))?;
                runners.push(TrajectoryRunner {
                    pair_number: pair.pair_number,
                    game_index: g_idx,
                    steps,
                    cursor: 0,
                    drv_no_ponder: d0,
                    drv_pred: d1,
                    drv_opp: d2,
                    target_pred_self: n_self,
                    obs: Vec::new(),
                });
            }
        }
    }

    eprintln!(
        "[{name}] Simulating {} trajectories (N={n_self}, B={b_ponder})...",
        runners.len()
    );

    loop {
        // 1. まだ遷移（y_actual.is_some()）が残っているランナーについて、自分の手番の探索 N 回を実行する
        let active_indices: Vec<usize> = runners
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (r.cursor < r.steps.len() && r.steps[r.cursor].y_actual.is_some()).then_some(i)
            })
            .collect();
        if active_indices.is_empty() {
            break;
        }

        {
            let mut self_tasks: Vec<(&mut Driver, u64)> = Vec::with_capacity(active_indices.len() * 3);
            for r in &mut runners {
                if r.cursor < r.steps.len() && r.steps[r.cursor].y_actual.is_some() {
                    let t_pred = r.target_pred_self;
                    self_tasks.push((&mut r.drv_no_ponder, n_self));
                    self_tasks.push((&mut r.drv_pred, t_pred));
                    self_tasks.push((&mut r.drv_opp, n_self));
                }
            }
            run_drivers_batched(&mut self_tasks, &puct, &mut evaluator)?;
        }

        // 2. 先読み木の準備（方式1は予想手があれば [X, y_pred]、方式2は常に相手番 [X]）
        let mut pred_ponder_moves: Vec<Option<Move>> = vec![None; runners.len()];
        let mut best_matched_flags: Vec<bool> = vec![false; runners.len()];

        for &i in &active_indices {
            let r = &mut runners[i];
            let step = &r.steps[r.cursor];
            best_matched_flags[i] = r.drv_pred.tree().best_move() == Some(step.x_mv);

            // 方式1: 予想手の抽出と先読みDriver準備
            let y_pred = extract_validated_ponder(&r.drv_pred, &step.game_t, step.x_mv);
            pred_ponder_moves[i] = y_pred;
            if let Some(yp) = y_pred {
                let mut g_ponder = step.game_t.clone();
                g_ponder.play(step.x_mv).map_err(|e| format!("g_ponder x: {e}"))?;
                g_ponder.play(yp).map_err(|e| format!("g_ponder yp: {e}"))?;
                let snap_ponder = SearchSnapshot::from_game(&g_ponder)
                    .map_err(|e| format!("snap_ponder: {e}"))?;
                let reused = r
                    .drv_pred
                    .reuse(&snap_ponder, draw)
                    .map_err(|e| format!("reuse pred ponder: {e}"))?;
                if !reused {
                    r.drv_pred = Driver::new(snap_ponder, TREE_CAPACITY, draw)
                        .map_err(|e| format!("new pred ponder: {e}"))?;
                }
            }

            // 方式2: 相手番 [X] の先読みDriver準備
            let mut g_opp = step.game_t.clone();
            g_opp.play(step.x_mv).map_err(|e| format!("g_opp x: {e}"))?;
            let snap_opp =
                SearchSnapshot::from_game(&g_opp).map_err(|e| format!("snap_opp: {e}"))?;
            let reused_opp = r
                .drv_opp
                .reuse(&snap_opp, draw)
                .map_err(|e| format!("reuse opp ponder: {e}"))?;
            if !reused_opp {
                r.drv_opp = Driver::new(snap_opp, TREE_CAPACITY, draw)
                    .map_err(|e| format!("new opp ponder: {e}"))?;
            }
        }

        // 3. 先読み探索 B 回をバッチ実行する
        {
            let mut ponder_tasks: Vec<(&mut Driver, u64)> = Vec::new();
            for (i, r) in runners.iter_mut().enumerate() {
                if r.cursor < r.steps.len() && r.steps[r.cursor].y_actual.is_some() {
                    if pred_ponder_moves[i].is_some() {
                        ponder_tasks.push((&mut r.drv_pred, b_ponder));
                    }
                    ponder_tasks.push((&mut r.drv_opp, b_ponder));
                }
            }
            run_drivers_batched(&mut ponder_tasks, &puct, &mut evaluator)?;
        }

        // 4. 相手の実際の手 Y_actual が届いた後の引き継ぎ訪問数を計測し、次の手番へ進める
        for &i in &active_indices {
            let r = &mut runners[i];
            let step_turn_idx = r.steps[r.cursor].turn_index;
            let y_act = r.steps[r.cursor].y_actual.unwrap();
            let next_game = r.steps[r.cursor + 1].game_t.clone();
            let snap_next =
                SearchSnapshot::from_game(&next_game).map_err(|e| format!("snap_next: {e}"))?;

            // 方式0: 先読みなしでの [X, Y_actual] 2手 reuse
            let reused0 = r
                .drv_no_ponder
                .reuse(&snap_next, draw)
                .map_err(|e| format!("reuse0: {e}"))?;
            let carried0 = if reused0 {
                root_edge_visits_sum(&r.drv_no_ponder)
            } else {
                r.drv_no_ponder = Driver::new(snap_next.clone(), TREE_CAPACITY, draw)
                    .map_err(|e| format!("new0: {e}"))?;
                0
            };

            // 方式1: 現行の予想手先読み
            let y_pred = pred_ponder_moves[i];
            let hit = y_pred == Some(y_act);
            let carried1 = match y_pred {
                Some(_) if hit => {
                    // ponderhit: 同じDriverをそのまま継続し、追加で n_self シミュレーション回す
                    let c = root_edge_visits_sum(&r.drv_pred);
                    r.target_pred_self = r.drv_pred.simulations() + n_self;
                    c
                }
                Some(_) => {
                    // 外れ: 先読み木は履歴不一致のため破棄され新規木になる
                    r.drv_pred = Driver::new(snap_next.clone(), TREE_CAPACITY, draw)
                        .map_err(|e| format!("new1 miss: {e}"))?;
                    r.target_pred_self = n_self;
                    0
                }
                None => {
                    // 予想手が出せなかった手番: 先読みしていないので元の木から2手 reuse を試みる
                    let reused1 = r
                        .drv_pred
                        .reuse(&snap_next, draw)
                        .map_err(|e| format!("reuse1 no-ponder: {e}"))?;
                    r.target_pred_self = n_self;
                    if reused1 {
                        root_edge_visits_sum(&r.drv_pred)
                    } else {
                        r.drv_pred = Driver::new(snap_next.clone(), TREE_CAPACITY, draw)
                            .map_err(|e| format!("new1 no-ponder: {e}"))?;
                        0
                    }
                }
            };

            // 方式2: 相手番先読みからの [Y_actual] 1手 reuse
            let opp_root = r.drv_opp.tree().root();
            let opp_legal = opp_root.edges.len();
            let mut opp_visits_sorted: Vec<(u32, Move)> =
                opp_root.edges.iter().map(|e| (e.visits, e.mv)).collect();
            opp_visits_sorted.sort_by(|a, b| b.0.cmp(&a.0));
            let (opp_actual_visits, opp_actual_rank) = opp_visits_sorted
                .iter()
                .enumerate()
                .find(|(_, (_, m))| *m == y_act)
                .map(|(idx, (v, _))| (u64::from(*v), idx + 1))
                .unwrap_or((0, opp_legal + 1));

            let reused2 = r
                .drv_opp
                .reuse(&snap_next, draw)
                .map_err(|e| format!("reuse2: {e}"))?;
            let carried2 = if reused2 {
                root_edge_visits_sum(&r.drv_opp)
            } else {
                r.drv_opp = Driver::new(snap_next, TREE_CAPACITY, draw)
                    .map_err(|e| format!("new2: {e}"))?;
                0
            };

            r.obs.push(TransitionObservation {
                pair_number: r.pair_number,
                game_index: r.game_index,
                turn_index: step_turn_idx,
                best_matched_recorded: best_matched_flags[i],
                ponder_emitted: y_pred.is_some(),
                ponder_hit: hit,
                carried_no_ponder: carried0,
                carried_predicted_ponder: carried1,
                carried_opponent_ponder: carried2,
                opp_tree_actual_edge_visits: opp_actual_visits,
                opp_tree_actual_edge_rank: opp_actual_rank,
                opp_tree_root_legal_moves: opp_legal,
            });
            r.cursor += 1;
        }
    }

    let trajectories = runners.len();
    let mut transitions = Vec::new();
    for r in runners {
        transitions.extend(r.obs);
    }
    eprintln!(
        "[{name}] Done: {} trajectories, {} transitions.",
        trajectories,
        transitions.len()
    );

    Ok(PonderConditionOutput {
        name: name.to_owned(),
        rules: rules_str,
        net_sha256: net_sha,
        self_simulations: n_self,
        ponder_simulations: b_ponder,
        trajectories,
        transitions,
    })
}

fn run() -> Result<(), String> {
    let mut repo_root = None;
    let mut extracted_ab500 = None;
    let mut rl2_extra_net = None;
    let mut rl2_c100_selfplay = None;
    let mut lishogi_val_mnsd = None;
    let mut cache_root = None;
    let mut out_json = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--repo-root" => repo_root = args.next().map(PathBuf::from),
            "--extracted-ab500" => extracted_ab500 = args.next().map(PathBuf::from),
            "--rl2-extra-net" => rl2_extra_net = args.next().map(PathBuf::from),
            "--rl2-c100-selfplay" => rl2_c100_selfplay = args.next().map(PathBuf::from),
            "--lishogi-val-mnsd" => lishogi_val_mnsd = args.next().map(PathBuf::from),
            "--cache-root" => cache_root = args.next().map(PathBuf::from),
            "--out" => out_json = args.next().map(PathBuf::from),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let repo_root = repo_root.ok_or("missing --repo-root")?;
    let extracted_ab500 = extracted_ab500.ok_or("missing --extracted-ab500")?;
    let rl2_extra_net = rl2_extra_net.ok_or("missing --rl2-extra-net")?;
    let rl2_c100_selfplay = rl2_c100_selfplay.ok_or("missing --rl2-c100-selfplay")?;
    let lishogi_val_mnsd = lishogi_val_mnsd.ok_or("missing --lishogi-val-mnsd")?;
    let cache_root = cache_root.ok_or("missing --cache-root")?;
    let out_json = out_json.ok_or("missing --out")?;

    fs::create_dir_all(&cache_root).map_err(|e| format!("create cache_root: {e}"))?;

    let hachu_dir = repo_root.join("data/matches/mcts-fixed-opponents-hachu-baseline-c0032");
    let stc_jcsa_dir = repo_root.join("data/matches/mcts-repetition-approximation-stc");
    let ltc_jcsa_dir = repo_root.join("data/matches/mcts-search-gpu-speedup-bundle-ltc");
    let rl1_c32_net = repo_root.join("data/nets/rl1-cycle-0032-u8f16.onnx");

    eprintln!("Part 1: Running forced-move and recorded ponder census across 6 datasets...");
    let match_datasets = vec![
        census_match_dir("rl2_extra_vs_ab500", &extracted_ab500, false)?,
        census_match_dir("rl1_c32_vs_hachu_d3", &hachu_dir, false)?,
        census_match_dir("rl1_c32_stc_jcsa", &stc_jcsa_dir, true)?,
        census_match_dir("rl1_c32_ltc_jcsa", &ltc_jcsa_dir, true)?,
    ];

    let mut c100_chunks = Vec::new();
    for i in 0..20 {
        c100_chunks.push(rl2_c100_selfplay.join(format!("chunk-{i:05}.mnsd")));
    }
    let mnsd_datasets = vec![
        census_mnsd_files("lishogi_human_811", &[lishogi_val_mnsd])?,
        census_mnsd_files("rl2_c100_selfplay_1986", &c100_chunks)?,
    ];

    eprintln!("Part 2: Simulating tree carry-over across 3 pondering modes...");
    let ponder_simulations = vec![
        simulate_ponder_condition(
            "rl2_extra_vs_ab500_n800_b800",
            &extracted_ab500,
            &rl2_extra_net,
            &cache_root,
            10,
            800,
            800,
        )?,
        simulate_ponder_condition(
            "rl1_c32_vs_hachu_n800_b800",
            &hachu_dir,
            &rl1_c32_net,
            &cache_root,
            10,
            800,
            800,
        )?,
        simulate_ponder_condition(
            "rl1_c32_self_jcsa_n800_b800",
            &stc_jcsa_dir,
            &rl1_c32_net,
            &cache_root,
            10,
            800,
            800,
        )?,
        simulate_ponder_condition(
            "rl1_c32_self_jcsa_n2000_b2000",
            &stc_jcsa_dir,
            &rl1_c32_net,
            &cache_root,
            10,
            2000,
            2000,
        )?,
    ];

    let raw = RawCensusOutput {
        match_datasets,
        mnsd_datasets,
        ponder_simulations,
    };
    let text = serde_json::to_string_pretty(&raw).map_err(|e| format!("serialize: {e}"))?;
    if let Some(parent) = out_json.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create parent: {e}"))?;
    }
    fs::write(&out_json, format!("{text}\n")).map_err(|e| format!("write out: {e}"))?;
    eprintln!("All done! Wrote {}", out_json.display());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
