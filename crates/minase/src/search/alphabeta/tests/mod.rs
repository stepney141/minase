//! 探索の共通試験補助。

// chu-shogi.md第20条から第23条により、最後の王駒の捕獲と合法手なしを負けとし、王駒が残る間は探索を続ける。
// 探索は捕獲までを含む手数で詰み値を表し、深さ0では静止探索へ移る。
// 第31条R1の反復は1周で攻撃側の負けを近似し、双方またはどちらも攻撃側でなければ引き分けとする。
// 近似の理由は docs/adr/archive/approximate-adjudication-inside-search-tree.md にある。
// 個々の期待値はこの契約と各テストの仕様から求め、期待定数を実装から写さない。
// 座標は筋段表記（筋1=先手から見て右端、段1=後手側最奥）を
// `fs`ヘルパで内部座標へ写して使う。

mod capture_history;
mod captures;
mod correction;
mod draw_value;
mod handle;
mod history;
mod history_forms;
mod improving;
mod late_move;
mod lazy_accumulators;
mod limits;
mod multipv;
mod negamax;
mod network;
mod null_move;
mod ordering;
mod partial;
mod path_state;
mod ponder;
mod pruning;
mod qsearch_exemptions;
mod qsearch_move_limit;
mod quiesce;
mod quiet_ordering;
mod repetition_band;
mod repetition_prohibition;
mod repetition_tree;
mod root;
mod root_repetition;
mod royal;
mod scoring;
#[cfg(feature = "search-stats")]
mod stats;
mod team;
mod time;
mod tt;
mod tuning;

use core::cmp::Reverse;
use core::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use crate::eval::nnue::Network;
use crate::eval::search::{SearchEvaluator, SearchWeights};

use crate::search::alphabeta::INFINITY;
#[cfg(feature = "tuning")]
use crate::search::alphabeta::correction::correction_from_weighted_sum;
use crate::search::alphabeta::correction::{
    CorrectionTableKind, correction_piece_keys, material_key, new_correction_values,
};
use crate::search::alphabeta::deepening::{
    IterationScalingCoefficients, auxiliary_depths, run_auxiliary_worker, run_main_worker,
    run_main_worker_with_iteration_hook, update_ponder_mate_early_stop,
};
use crate::search::alphabeta::engine::{Settings, start_search_with_clock};
use crate::search::alphabeta::history::{
    HistoryTable, LOW_PLY_HISTORY_INITIAL, LOW_PLY_HISTORY_PLY_COUNT, LowPlyHistory, pawn_key,
};
use crate::search::alphabeta::ordering::{
    MoveOrderKey, MovePicker, MovePickerContext, MovePickerStage, QuietOrderingCoefficients,
    move_order_key, order_captures,
};
#[cfg(feature = "tuning")]
use crate::search::alphabeta::pruning::allows_null_move;
use crate::search::alphabeta::pruning::{lmr_reduction, lmr_table, null_move_reduction};
use crate::search::alphabeta::quiesce::{CaptureRanks, QsearchBuffers};
use crate::search::alphabeta::root::{AspirationWindow, RootLine};
use crate::search::alphabeta::royal::{captures_last_royal, royal_under_attack};
use crate::search::alphabeta::searcher::{
    KILLER_COUNT, MoveRecord, PathMove, PathStateSnapshot, PonderIteration, RepetitionHistory,
    RepetitionMatch, STOP_CHECK_INTERVAL, Searcher, new_searcher,
};
use crate::search::alphabeta::see::see_prunes;
use crate::search::alphabeta::team::{
    HardLimit, SharedSearch, WorkerOutcome, prepare_root, run_search_team, run_worker_team,
    select_worker_outcome, summarize_worker_outcomes,
};
use crate::search::alphabeta::time::{
    FallingEvalCoefficients, InstabilityScaling, PreviousSearch, TimeEffortCoefficients,
    TimeInstabilityCoefficients, TimeReductionCoefficients, best_move_effort_factor,
    best_move_effort_ratio, best_move_instability_factor, best_move_stability_distance,
    best_move_stability_factor, falling_eval_factor, iteration_prediction_fits, mate_early_stop,
    ponder_bonus_time_budget, scaled_soft_millis, scaled_time_budget, should_increase_depth,
    should_start_next_iteration, stable_signal, time_reduction,
};
use crate::search::alphabeta::tt::{
    ADVISORY_GENERATION_MASK, ADVISORY_GENERATION_SHIFT, ADVISORY_MOVE_MASK, Bound,
    CRITICAL_BOUND_MASK, CRITICAL_DEPTH_MASK, CRITICAL_NO_VALUE_MASK, CRITICAL_PV_MASK,
    CRITICAL_RESERVED_MASK, CRITICAL_SCORE_MASK, NO_MOVE, pack_move, unpack_move,
};
#[cfg(feature = "tuning")]
use crate::search::budget::ClockCoefficients;
use crate::search::budget::{TimeBudget, time_budget};
use crate::search::clock::SearchClock;
use crate::search::error::SearchError;
use crate::search::events::{SearchEvent, SearchResult, StopReason};
use crate::search::handle::SearchHandle;
use crate::search::limits::{ClockLimits, SearchLimits};
use crate::search::snapshot::{SearchRepetition, SearchSnapshot, search_key};
use crate::search::{
    DEFAULT_THREADS, DRAW_SCORE, MATE, MATE_THRESHOLD, MAX_PLY, REPETITION_BAND_START,
    REPETITION_WIN, TranspositionTable, TranspositionTableError,
};
use minase_core::board::BOARD_SQUARE_COUNT;
use minase_core::mv::Move;
use minase_core::piece::{COLOR_COUNT, Color, PieceCode, PieceKind};
use minase_core::position::Position;
use minase_core::rules::MoveRules;
use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{MoveGenerator, Square, repetition_key};

// ---------------------------------------------------------------------------
// ヘルパ
// ---------------------------------------------------------------------------

#[cfg(feature = "tuning")]
fn clock_budget(clock: ClockLimits) -> TimeBudget {
    ClockCoefficients::current().budget(clock, 30)
}

/// 対角の隅に王将だけを置き、先手が指す静穏局面。
fn bare_kings() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    )
}

fn engine_rules() -> MoveRules {
    MoveRules::standard()
}

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

/// 黒飛は3筋の白歩、白飛は8筋の黒歩を、それぞれ往復する2升から照準する。
fn rook_cycle(black_attacks: bool, white_attacks: bool) -> (Position, [Move; 4]) {
    let mut pieces = vec![
        (sq(0, 0), Color::Black, PieceKind::King),
        (sq(3, 3), Color::Black, PieceKind::Rook),
        (sq(8, 8), Color::White, PieceKind::Rook),
        (sq(11, 11), Color::White, PieceKind::King),
    ];
    if black_attacks {
        pieces.push((sq(3, 9), Color::White, PieceKind::Pawn));
    }
    if white_attacks {
        pieces.push((sq(8, 1), Color::Black, PieceKind::Pawn));
    }
    (
        position(Color::Black, &pieces),
        [
            step(sq(3, 3), sq(3, 4)),
            step(sq(8, 8), sq(8, 7)),
            step(sq(3, 4), sq(3, 3)),
            step(sq(8, 7), sq(8, 8)),
        ],
    )
}

fn complete_cycle(searcher: &mut Searcher<'_>, current: &mut Position, mv: Move) -> i32 {
    let before = current.clone();
    let keys = searcher.path_keys.clone();
    let ply = searcher.path_moves.len() as u32;
    let score = searcher
        .search_move(
            current, mv, 1, -INFINITY, INFINITY, ply, true, 0, None, false,
        )
        .unwrap();
    assert_eq!(*current, before);
    assert_eq!(searcher.path_keys, keys);
    assert_eq!(searcher.path_moves.len() + 1, searcher.path_keys.len());
    score
}

/// 実着手またはnull moveを適用し、対応する経路と各plyの局面状態を積む。
fn push_path_move(searcher: &mut Searcher<'_>, position: &mut Position, mv: Option<Move>) {
    let record = if let Some(mv) = mv {
        let mut moves = Vec::new();
        searcher.generator.generate_moves(position, &mut moves);
        assert!(moves.contains(&mv));
        let undo = position.make_move_unchecked(mv, searcher.rules);
        Some(MoveRecord::from_undo(&undo))
    } else {
        position.make_null_move();
        searcher.null_move_boundary = Some(searcher.path_keys.len());
        searcher.null_move_ply = Some(searcher.path_keys.len() as u32);
        None
    };
    searcher
        .path_keys
        .push(repetition_key(searcher.repetition.rule(), position));
    searcher.path_moves.push(PathMove {
        record,
        attacking: None,
    });
    let ply = searcher.path_moves.len();
    searcher.evaluator.refresh_for_test(position, ply);
    searcher.material_keys[ply] = material_key(position);
    searcher.pawn_keys[ply] = pawn_key(position);
    let correction_keys = correction_piece_keys(position);
    searcher.minor_keys[ply] = correction_keys.minor;
    searcher.non_pawn_keys[ply] = correction_keys.non_pawn;
    assert_eq!(searcher.path_moves.len() + 1, searcher.path_keys.len());
}

/// 前段の着手自体を検査しないテストで、指定plyに対応する経路の長さだけを用意する。
fn set_test_path_ply(searcher: &mut Searcher<'_>, ply: u32) {
    assert!(searcher.path_moves.len() <= ply as usize);
    // 経路を省略して内部探索へ入る試験は、その深さの局面も明示的に準備する。
    if searcher.path_moves.len() < ply as usize {
        searcher
            .evaluator
            .refresh_for_test(&searcher.root_position, ply as usize);
    }
    while searcher.path_moves.len() < ply as usize {
        let index = searcher.path_moves.len() as u64;
        searcher.path_moves.push(PathMove {
            record: None,
            attacking: None,
        });
        searcher.path_keys.push(0xd1ff_0000_0000_0000 ^ index);
    }
    assert_eq!(searcher.path_moves.len() + 1, searcher.path_keys.len());
}

/// 筋段表記（筋1〜12、段1〜12）を内部座標へ写す。
/// 段12が先手側最奥（内部rank 0）、筋1が内部file 11に対応する。
fn fs(file: u8, dan: u8) -> Square {
    sq(12 - file, 12 - dan)
}

fn legal_moves(position: &Position) -> Vec<Move> {
    let mut moves = Vec::new();
    MoveGenerator::new(engine_rules()).generate_moves(position, &mut moves);
    moves
}

/// 成駒を含むテスト局面を駒種と成否から構築する。
fn position_with_promoted_pieces(
    side_to_move: Color,
    pieces: &[(Square, Color, PieceKind, bool)],
) -> Position {
    let codes: Vec<_> = pieces
        .iter()
        .map(|&(square, color, kind, promoted)| {
            let piece = if promoted {
                PieceCode::new_promoted(color, kind).expect("test fixture promotion must be valid")
            } else {
                PieceCode::new(color, kind).expect("test fixture piece must allow unpromoted state")
            };
            (square, piece)
        })
        .collect();
    position_from_codes(side_to_move, &codes)
}

fn depth_limits(depth: u32) -> SearchLimits {
    SearchLimits::new(Some(depth), None, None, None).expect("test depth must be valid")
}

fn nodes_limits(nodes: u64) -> SearchLimits {
    SearchLimits::new(None, Some(nodes), None, None).expect("test node limit must be valid")
}

fn movetime_limits(milliseconds: u64) -> SearchLimits {
    SearchLimits::new(None, None, Some(milliseconds), None).expect("test movetime must be valid")
}

fn infinite_limits() -> SearchLimits {
    SearchLimits::infinite()
}

fn clock(remaining_ms: u64, increment_ms: u64, byoyomi_ms: u64) -> ClockLimits {
    clock_at_ply(remaining_ms, increment_ms, byoyomi_ms, 0)
}

fn clock_at_ply(remaining_ms: u64, increment_ms: u64, byoyomi_ms: u64, ply: u32) -> ClockLimits {
    ClockLimits::new(
        remaining_ms,
        increment_ms,
        byoyomi_ms,
        Some(remaining_ms),
        ply,
    )
    .expect("test clock must contain non-zero time")
}

fn small_tt() -> TranspositionTable {
    TranspositionTable::new(1).unwrap()
}

/// 学習済みネットに依存せず、全探索テストで同じ固定ネットを使う。
pub(super) fn test_network() -> &'static Network {
    shared_test_network()
}

/// 非同期探索にも同じネットを渡せるよう、所有権を共有する。
fn shared_test_network() -> &'static Arc<Network> {
    static NNUE: OnceLock<Arc<Network>> = OnceLock::new();
    NNUE.get_or_init(|| Arc::new(fixed_network()))
}

fn fixed_network() -> Network {
    Network::LayerStack(crate::eval::nnue::test_util::fixed_layer_stack())
}

/// 時間制限のない単一ワーカーで根の窓と置換表を検査する。
fn with_root_searcher(position: &Position, history: &[u64], test: impl FnOnce(&mut Searcher<'_>)) {
    with_network_root_searcher(test_network(), position, history, test);
}

/// 履歴更新以外の条件を分離するため、捕獲履歴を明示的に0にしたテスト用の表を返す。
fn empty_capture_history() -> crate::search::alphabeta::capture_history::CaptureHistory {
    let mut history = crate::search::alphabeta::capture_history::CaptureHistory::new();
    history.values_mut().fill(0);
    history
}

/// 手選択器の段階制御だけを検査するときに、追加の並べ替え係数を0にした状態を返す。
/// 係数が0でも王手、SEE、および脅威の集合は通常どおり計算される。
fn isolated_move_picker_context<'a>(
    history: &'a HistoryTable,
    capture_history: &'a crate::search::alphabeta::capture_history::CaptureHistory,
) -> MovePickerContext<'a> {
    static RANKS: OnceLock<CaptureRanks> = OnceLock::new();
    static SHARED_HISTORIES: OnceLock<crate::search::HistoryTables> = OnceLock::new();
    static LOW_PLY_HISTORY: OnceLock<Box<LowPlyHistory>> = OnceLock::new();
    let shared =
        SHARED_HISTORIES.get_or_init(|| crate::search::HistoryTables::new(DEFAULT_THREADS));
    let low_ply_history = LOW_PLY_HISTORY.get_or_init(|| {
        Box::new(
            [[[LOW_PLY_HISTORY_INITIAL; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT];
                LOW_PLY_HISTORY_PLY_COUNT],
        )
    });
    MovePickerContext {
        quiet_sort_limit: None,
        ranks: RANKS.get_or_init(CaptureRanks::new),
        history,
        capture_history,
        continuation_history: &shared.continuation,
        pawn_history: &shared.pawn,
        low_ply_history,
        path_moves: &[],
        pawn_key: 0,
        ply: 0,
        coefficients: QuietOrderingCoefficients {
            check_bonus: 0,
            threat_weight: 0,
        },
    }
}

fn searcher_move_picker_context<'a>(searcher: &'a Searcher<'_>, ply: u32) -> MovePickerContext<'a> {
    MovePickerContext {
        quiet_sort_limit: None,
        ranks: &searcher.capture_ranks,
        history: searcher.history,
        capture_history: searcher.capture_history,
        continuation_history: searcher.continuation_history,
        pawn_history: searcher.pawn_history,
        low_ply_history: searcher.low_ply_history.as_ref(),
        path_moves: &searcher.path_moves,
        pawn_key: searcher.pawn_keys[ply as usize],
        ply,
        coefficients: QuietOrderingCoefficients::current(),
    }
}

/// 明示した重みを使い、時間制限のない単一ワーカーで根を検査する。
fn with_network_root_searcher(
    nnue: &Network,
    position: &Position,
    history: &[u64],
    test: impl FnOnce(&mut Searcher<'_>),
) {
    with_repetition_root_searcher(
        nnue,
        position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        history,
        test,
    );
}

/// 着手規則と反復規則を指定し、時間制限のない単一ワーカーで検査する。
fn with_repetition_root_searcher(
    nnue: &Network,
    position: &Position,
    rules: MoveRules,
    repetition: SearchRepetition,
    history: &[u64],
    test: impl FnOnce(&mut Searcher<'_>),
) {
    with_draw_value_root_searcher(nnue, position, rules, repetition, DRAW_SCORE, history, test);
}

/// chu-shogi.md第31条R1の引き分けの値も指定し、時間制限のない単一ワーカーで検査する。
fn with_draw_value_root_searcher(
    nnue: &Network,
    position: &Position,
    rules: MoveRules,
    repetition: SearchRepetition,
    draw_value: i32,
    history: &[u64],
    test: impl FnOnce(&mut Searcher<'_>),
) {
    let external_stop = AtomicBool::new(false);
    let shared = SharedSearch {
        external_stop: &external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock: &ManualClock::new(Duration::ZERO),
        hard_limit: None,
    };
    let table = small_tt();
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let correction_values = new_correction_values();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let repetition_history = RepetitionHistory::new(history);
    let mut searcher = new_searcher(
        nnue.into(),
        position,
        rules,
        repetition,
        draw_value,
        0,
        &repetition_history,
        &shared,
        &table,
        &mut butterfly_history,
        &mut capture_history,
        &correction_values,
        &mut shared_histories.continuation_correction[0],
        &shared_histories.continuation,
        &shared_histories.pawn,
    );
    test(&mut searcher);
}

/// 現在の全表から、探索と同じ処理で静的評価へ加える補正量を求める。
#[cfg(feature = "tuning")]
fn position_correction(searcher: &Searcher<'_>, side: Color, ply: u32) -> i32 {
    correction_from_weighted_sum(
        searcher.correction_weighted_sum_at(side, ply),
        crate::eval::piece_values::pawn_value(),
    )
}

fn position_correction_entries(position: &Position) -> [(u64, CorrectionTableKind); 5] {
    let placement = correction_piece_keys(position);
    [
        (material_key(position), CorrectionTableKind::Material),
        (pawn_key(position), CorrectionTableKind::Pawn),
        (placement.minor, CorrectionTableKind::Minor),
        (
            placement.non_pawn[Color::Black.index()],
            CorrectionTableKind::BlackNonPawn,
        ),
        (
            placement.non_pawn[Color::White.index()],
            CorrectionTableKind::WhiteNonPawn,
        ),
    ]
}

fn store_position_correction(searcher: &Searcher<'_>, position: &Position, value: i16) {
    let side = position.side_to_move();
    for (key, table) in position_correction_entries(position) {
        searcher.correction.store(side, key, table, value);
    }
}

/// 補正を検査しない探索で、局面表とcontinuation correction historyの全要素を0にする。
fn zero_correction_histories(histories: &mut crate::search::HistoryTables) {
    for value in histories.correction.values() {
        value.store(0, AtomicOrdering::Relaxed);
    }
    for history in &mut histories.continuation_correction {
        history.values_mut().fill(0);
    }
}

fn zero_current_correction(searcher: &mut Searcher<'_>, position: &Position) {
    store_position_correction(searcher, position, 0);
    if let Some(indices) = searcher
        .continuation_correction_indices(position.side_to_move(), searcher.path_moves.len() as u32)
    {
        for index in indices {
            searcher.continuation_correction.store(index, 0);
        }
    }
}

/// 補正以外の境界を検査するとき、現在の局面が引く全表の要素を直接0にする。
fn zero_position_correction(searcher: &mut Searcher<'_>, position: &Position) {
    let side = position.side_to_move();
    for (key, table) in position_correction_entries(position) {
        assert_eq!(searcher.correction.read(side, key, table), -5);
    }
    zero_current_correction(searcher, position);
    for (key, table) in position_correction_entries(position) {
        assert_eq!(searcher.correction.read(side, key, table), 0);
    }
    if let Some(indices) =
        searcher.continuation_correction_indices(side, searcher.path_moves.len() as u32)
    {
        for index in indices {
            searcher.continuation_correction.store(index, 0);
        }
        for index in indices {
            assert_eq!(searcher.continuation_correction.read(index), 0);
        }
    }
}

/// 深さ1の通常探索が現在の局面と各子局面で読む補正を0にする。
fn zero_depth_one_corrections(searcher: &mut Searcher<'_>, position: &Position, moves: &[Move]) {
    zero_current_correction(searcher, position);
    let path_len = searcher.path_moves.len();
    let child_ply = path_len + 1;
    let evaluator = searcher.evaluator.clone();
    let material_key = searcher.material_keys[child_ply];
    let pawn_key = searcher.pawn_keys[child_ply];
    let minor_key = searcher.minor_keys[child_ply];
    let non_pawn_keys = searcher.non_pawn_keys[child_ply];
    for &mv in moves {
        let mut child = position.clone();
        push_path_move(searcher, &mut child, Some(mv));
        zero_current_correction(searcher, &child);
        searcher.path_moves.pop();
        searcher.path_keys.pop();
    }
    searcher.evaluator = evaluator;
    searcher.material_keys[child_ply] = material_key;
    searcher.pawn_keys[child_ply] = pawn_key;
    searcher.minor_keys[child_ply] = minor_key;
    searcher.non_pawn_keys[child_ply] = non_pawn_keys;
    assert_eq!(searcher.path_moves.len(), path_len);
    assert_eq!(searcher.path_moves.len() + 1, searcher.path_keys.len());
}

/// 全ルート手が反復による引き分けとなる履歴を作る。
fn repeated_root_children(position: &Position, moves: &[Move]) -> Vec<u64> {
    moves
        .iter()
        .map(|&mv| {
            let mut child = position.clone();
            child.make_move_unchecked(mv, engine_rules());
            search_key(&child)
        })
        // 根を履歴の末尾に含め、どの子についても両対局者の非攻撃的な履歴を含む長さにする。
        .chain([search_key(position); 2])
        .collect()
}

/// 補正表を0にして静止探索を直接実行し、評価値と当該Searcherの実着手の適用回数を返す。
fn run_quiesce(
    position: &Position,
    alpha: i32,
    beta: i32,
    ply: u32,
    table: &TranspositionTable,
) -> (i32, u64) {
    let external_stop = AtomicBool::new(false);
    let shared = SharedSearch {
        external_stop: &external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock: &ManualClock::new(Duration::ZERO),
        hard_limit: None,
    };
    let history: Vec<u64> = Vec::new();
    let mut current = position.clone();
    let nnue = test_network();
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let correction_values = new_correction_values();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let repetition_history = RepetitionHistory::new(&history);
    let mut searcher = new_searcher(
        nnue.into(),
        position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        0,
        &repetition_history,
        &shared,
        table,
        &mut butterfly_history,
        &mut capture_history,
        &correction_values,
        &mut shared_histories.continuation_correction[0],
        &shared_histories.continuation,
        &shared_histories.pawn,
    );
    set_test_path_ply(&mut searcher, ply);
    zero_position_correction(&mut searcher, position);
    let score = searcher
        .quiesce(&mut current, alpha, beta, ply)
        .expect("unlimited quiescence search must complete");
    (score, searcher.nodes)
}

/// 通常探索を直接実行し、評価値と当該Searcherの実着手の適用回数を返す。
fn run_negamax(
    position: &Position,
    depth: u32,
    alpha: i32,
    beta: i32,
    ply: u32,
    table: &TranspositionTable,
) -> (i32, u64) {
    run_configured_negamax(position, depth, alpha, beta, ply, table, |searcher| {
        zero_position_correction(searcher, position);
    })
}

fn run_configured_negamax(
    position: &Position,
    depth: u32,
    alpha: i32,
    beta: i32,
    ply: u32,
    table: &TranspositionTable,
    configure: impl FnOnce(&mut Searcher<'_>),
) -> (i32, u64) {
    let external_stop = AtomicBool::new(false);
    let shared = SharedSearch {
        external_stop: &external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock: &ManualClock::new(Duration::ZERO),
        hard_limit: None,
    };
    let history: Vec<u64> = Vec::new();
    let mut current = position.clone();
    let nnue = test_network();
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let correction_values = new_correction_values();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let repetition_history = RepetitionHistory::new(&history);
    let mut searcher = new_searcher(
        nnue.into(),
        position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        0,
        &repetition_history,
        &shared,
        table,
        &mut butterfly_history,
        &mut capture_history,
        &correction_values,
        &mut shared_histories.continuation_correction[0],
        &shared_histories.continuation,
        &shared_histories.pawn,
    );
    set_test_path_ply(&mut searcher, ply);
    configure(&mut searcher);
    let score = searcher
        .negamax(&mut current, depth, alpha, beta, ply, false)
        .expect("unlimited negamax search must complete");
    (score, searcher.nodes)
}

fn worker_count(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).expect("test worker count must be non-zero")
}

/// 現在のワーカーが持つ入力を、反復の照合に渡す。
fn path_repetition(searcher: &Searcher<'_>, key: u64) -> Option<RepetitionMatch> {
    searcher.repetition_history.find_repetition(
        &searcher.path_keys,
        searcher.null_move_boundary,
        key,
    )
}

fn idle_shared_search<'a>(
    external_stop: &'a AtomicBool,
    clock: &'a dyn SearchClock,
) -> SharedSearch<'a> {
    SharedSearch {
        external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock,
        hard_limit: None,
    }
}

/// 検証済み入力で非同期探索を開始するテスト用ヘルパ。
fn start(
    snapshot: SearchSnapshot,
    limits: SearchLimits,
    search_id: u64,
    threads: NonZeroUsize,
    tt: TranspositionTable,
) -> SearchHandle {
    start_with_clock(
        snapshot,
        limits,
        search_id,
        threads,
        tt,
        Arc::new(crate::search::clock::MonotonicClock::new()),
    )
}

fn start_with_clock(
    snapshot: SearchSnapshot,
    limits: SearchLimits,
    search_id: u64,
    threads: NonZeroUsize,
    tt: TranspositionTable,
    clock: Arc<dyn SearchClock>,
) -> SearchHandle {
    start_search_with_clock(
        crate::search::alphabeta::Engine {
            settings: Settings::Native {
                eval_file: String::new(),
            },
            evaluation: None,
            transposition_table: Some(tt),
            histories: Some(crate::search::HistoryTables::new(threads)),
            threads,
        },
        Arc::clone(shared_test_network()),
        snapshot,
        limits,
        search_id,
        false,
        clock,
    )
}

/// 個別の探索入力をスナップショットへまとめて同期探索するテスト用ヘルパ。
fn run_search(
    position: &Position,
    rules: MoveRules,
    root_moves: &[Move],
    history_keys: &[u64],
    limits: &SearchLimits,
    threads: NonZeroUsize,
    tt: &mut TranspositionTable,
) -> SearchResult {
    run_search_with_histories(
        position,
        rules,
        root_moves,
        history_keys,
        limits,
        threads,
        tt,
        &mut crate::search::HistoryTables::new(threads),
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "テスト間で再利用する履歴表と置換表を別々に借り、各ケースの探索条件を指定する"
)]
fn run_search_with_histories(
    position: &Position,
    rules: MoveRules,
    root_moves: &[Move],
    history_keys: &[u64],
    limits: &SearchLimits,
    threads: NonZeroUsize,
    tt: &mut TranspositionTable,
    histories: &mut crate::search::HistoryTables,
) -> SearchResult {
    let snapshot = SearchSnapshot::from_parts(
        position.clone(),
        rules,
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        history_keys.to_vec(),
        root_moves.to_vec(),
    )
    .expect("test root moves must not be empty");
    let nnue = test_network();
    crate::search::search(nnue, &snapshot, limits, threads, tt, histories)
        .expect("valid test input must be searchable")
}

fn snapshot_for(position: &Position) -> SearchSnapshot {
    SearchSnapshot::from_parts(
        position.clone(),
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        vec![search_key(position)],
        legal_moves(position),
    )
    .expect("test position must have a legal move")
}

/// 静穏な中盤フィクスチャ。浅い深さで王駒捕獲や強制手順が現れないよう、
/// 双方の駒を離して置く。
fn quiet_midgame() -> Position {
    position(
        Color::Black,
        &[
            (fs(7, 12), Color::Black, PieceKind::King),
            (fs(6, 11), Color::Black, PieceKind::GoldGeneral),
            (fs(10, 9), Color::Black, PieceKind::Rook),
            (fs(5, 11), Color::Black, PieceKind::SilverGeneral),
            (fs(7, 9), Color::Black, PieceKind::Pawn),
            (fs(6, 1), Color::White, PieceKind::King),
            (fs(7, 2), Color::White, PieceKind::GoldGeneral),
            (fs(3, 3), Color::White, PieceKind::Bishop),
            (fs(8, 2), Color::White, PieceKind::CopperGeneral),
            (fs(6, 4), Color::White, PieceKind::Pawn),
        ],
    )
}

/// 捕獲手と静かな手を同時に持つ手選択フィクスチャ。
fn staged_picker_fixture() -> Position {
    position(
        Color::Black,
        &[
            (fs(7, 12), Color::Black, PieceKind::King),
            (fs(6, 8), Color::Black, PieceKind::Rook),
            (fs(6, 5), Color::White, PieceKind::Pawn),
            (fs(6, 1), Color::White, PieceKind::King),
        ],
    )
}

/// 反復判定と置換表の検証で共有するフィクスチャ。先手王将は飛車（十二段の横利き）
/// と奔王（12一〜1十二の斜線）の利きに入っており、反車6六→6七だけが
/// 履歴と同一キーの子局面を作る。
fn repetition_fixture() -> Position {
    position(
        Color::Black,
        &[
            (fs(1, 12), Color::Black, PieceKind::King),
            (fs(6, 6), Color::Black, PieceKind::ReverseChariot),
            (fs(12, 2), Color::White, PieceKind::King),
            (fs(12, 1), Color::White, PieceKind::FreeKing),
            (fs(1, 1), Color::White, PieceKind::VerticalMover),
            (fs(12, 12), Color::White, PieceKind::Rook),
        ],
    )
}

/// 反車6六→6七（非捕獲手）。repetition_fixtureの反復再現手。
fn repetition_move() -> Move {
    Move {
        from: fs(6, 6),
        mid: None,
        to: fs(6, 7),
        promote: false,
    }
}

/// `Finished`イベントの中身。
struct FinishedReport {
    best_move: Move,
    score: i32,
    depth: u32,
    nodes: u64,
    elapsed: Duration,
    pv: Vec<Move>,
    stop_reason: StopReason,
}

/// `Finished`が届くまで全イベントを受信して返す。
fn drain_raw(handle: &SearchHandle) -> Vec<SearchEvent> {
    let mut events = Vec::new();
    loop {
        let event = handle
            .events()
            .recv_timeout(Duration::from_secs(60))
            .expect("search must finish within the timeout");
        let finished = matches!(event, SearchEvent::Finished { .. });
        events.push(event);
        if finished {
            return events;
        }
    }
}

/// イベント列を`Progress`の内訳と`Finished`へ分解する。
#[expect(
    clippy::type_complexity,
    reason = "イベントの検査で進捗の各項目を分解して比較し、完了報告とは別に取り出す"
)]
fn event_reports(
    events: Vec<SearchEvent>,
) -> (Vec<(u32, i32, u64, Duration, Vec<Move>)>, FinishedReport) {
    let mut progress = Vec::new();
    for event in events {
        match event {
            SearchEvent::Progress {
                lines,
                nodes,
                elapsed,
                ..
            } => {
                assert_eq!(lines.len(), 1);
                let line = lines.into_iter().next().unwrap();
                progress.push((line.depth, line.score.unwrap(), nodes, elapsed, line.moves));
            }
            SearchEvent::Finished {
                best_move,
                score,
                depth,
                nodes,
                elapsed,
                lines,
                stop_reason,
                ..
            } => {
                assert_eq!(lines.len(), 1);
                assert_eq!(lines[0].depth, depth);
                assert_eq!(lines[0].score, Some(score));
                let pv = lines.into_iter().next().unwrap().moves;
                return (
                    progress,
                    FinishedReport {
                        best_move,
                        score,
                        depth,
                        nodes,
                        elapsed,
                        pv,
                        stop_reason,
                    },
                );
            }
        }
    }
    unreachable!("drain_raw always ends with a Finished event");
}

/// PVの各手を先頭から適用し、それぞれの局面で合法であることを確認する。
fn assert_pv_is_legal(root: &Position, pv: &[Move]) {
    let mut current = root.clone();
    for &mv in pv {
        assert!(
            legal_moves(&current).contains(&mv),
            "PVの各手はその変化を順に進めた局面で合法でなければならない"
        );
        current.make_move_unchecked(mv, engine_rules());
    }
}

fn start_ponder(limits: SearchLimits, threads: usize) -> SearchHandle {
    start_search_with_clock(
        crate::search::alphabeta::Engine {
            settings: Settings::Native {
                eval_file: String::new(),
            },
            evaluation: None,
            transposition_table: Some(small_tt()),
            histories: Some(crate::search::HistoryTables::new(worker_count(threads))),
            threads: worker_count(threads),
        },
        Arc::clone(shared_test_network()),
        snapshot_for(&Position::initial()),
        limits,
        700,
        true,
        Arc::new(crate::search::clock::MonotonicClock::new()),
    )
}

/// テストが明示した経過時間だけを返す時計。
struct ManualClock {
    nanos: AtomicU64,
}

impl ManualClock {
    fn new(elapsed: Duration) -> Self {
        Self {
            nanos: AtomicU64::new(elapsed.as_nanos().try_into().unwrap()),
        }
    }

    fn set(&self, elapsed: Duration) {
        let nanos = elapsed.as_nanos().try_into().unwrap();
        let previous = self.nanos.swap(nanos, AtomicOrdering::Relaxed);
        assert!(nanos >= previous, "manual clock must be monotonic");
    }
}

impl SearchClock for ManualClock {
    fn elapsed(&self) -> Duration {
        Duration::from_nanos(self.nanos.load(AtomicOrdering::Relaxed))
    }
}

/// 0方向への整数丸めを、商を再計算せず剰余の符号と幅で検査する。
fn assert_truncated_ratio(actual: i64, numerator: i64, denominator: i64) {
    let residual = numerator - actual * denominator;
    assert!(
        residual.abs() < denominator,
        "actual={actual}, numerator={numerator}, denominator={denominator}"
    );
    assert!(residual == 0 || residual.signum() == numerator.signum());
    assert!(actual == 0 || actual.signum() == numerator.signum());
}

// 手を展開した後の枝刈りを検査するため、ノード入口の枝刈りを条件で除外する。
fn run_move_pruning(
    position: &Position,
    depth: u32,
    alpha: i32,
    beta: i32,
    ply: u32,
    table: &TranspositionTable,
) -> (i32, u64) {
    let mv = table
        .probe(search_key(position), ply)
        .and_then(|h| h.best_move);
    table.store(
        search_key(position),
        0,
        alpha,
        None,
        Bound::Upper,
        mv,
        ply,
        true,
    );
    run_configured_negamax(position, depth, alpha, beta, ply, table, |s| {
        zero_position_correction(s, position);
        s.seek_mate = true;
        s.null_move_ply = Some(ply);
    })
}

/// 既存の単一読み筋の試験入力を、直前の完了反復として構築する。
fn previous_lines(previous: Option<(Move, i32)>, pv: &[Move]) -> Vec<RootLine> {
    previous
        .into_iter()
        .map(|(mv, score)| RootLine {
            mv,
            score,
            pv: pv.to_vec(),
        })
        .collect()
}

fn worker_outcome(
    worker_index: usize,
    depth: u32,
    nodes: u64,
    lines: Vec<RootLine>,
) -> WorkerOutcome {
    let first = &lines[0];
    WorkerOutcome {
        partial_score: None,
        returned_move_average: (depth > 0).then_some(first.score),
        time_reduction: (worker_index == 0).then_some(1000),
        worker_index,
        result: SearchResult {
            #[cfg(feature = "search-stats")]
            stats: crate::search::SearchStats::default(),
            best_move: first.mv,
            score: first.score,
            depth,
            nodes,
        },
        lines,
        nodes,
    }
}

fn evaluate<'a>(weights: impl Into<SearchWeights<'a>>, position: &Position) -> i32 {
    match weights.into() {
        SearchWeights::Nnue(network) => network
            .evaluate(position)
            .expect("test position has valid anchors"),
        #[cfg(feature = "embedded-pst-search")]
        SearchWeights::EmbeddedPstFm(pst) => crate::eval::pst::evaluate(pst, position),
    }
}

impl SearchEvaluator<'_> {
    fn refresh_for_test(&mut self, position: &Position, ply: usize) {
        match self {
            Self::LayerStack { net, accumulators } => accumulators[ply] = net.refresh(position),
            Self::Simple { net, accumulators } => accumulators[ply] = net.refresh(position),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm { pst, accumulators } => {
                accumulators[ply] = pst.refresh_accumulator(position);
            }
        }
    }
}
