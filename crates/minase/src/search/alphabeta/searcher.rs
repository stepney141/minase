//! ワーカーごとの探索状態と停止判定。

use std::sync::atomic::Ordering as AtomicOrdering;
use std::time::Duration;

use crate::eval::search::{SearchEvaluator, SearchWeights};
use crate::search::events::StopReason;
use crate::search::{DRAW_SCORE, MAX_PLY, REPETITION_WIN, SearchRepetition, TranspositionTable};
use minase_core::board::{BOARD_SQUARE_COUNT, Square};
use minase_core::mv::Move;
use minase_core::piece::{COLOR_COUNT, PieceCode, PieceKind};
use minase_core::position::{Position, Undo};
use minase_core::rules::MoveRules;
use minase_core::{Color, MoveGenerator, move_was_attacking, repetition_key};

use super::capture_history::{CaptureHistory, captured_kind_for_history};
use super::correction::{
    ContinuationCorrectionHistory, CorrectionTable, CorrectionValues, correction_piece_keys,
    material_key,
};
use super::history::{
    ContinuationHistory, HistoryTable, LOW_PLY_HISTORY_INITIAL, LOW_PLY_HISTORY_PLY_COUNT,
    LowPlyHistory, PawnHistory, pawn_key,
};
use super::ordering::MovePicker;
use super::pruning::qsearch_see_floor;
use super::quiesce::{CaptureRanks, QsearchBuffers};
use super::root::{RootMoveStats, RootResults};
use super::team::SharedSearch;
use super::time::iteration_prediction_fits;
use crate::search::budget::TimeBudget;
use crate::search::params;

/// 時計を検査するワーカーごとのノード数間隔。
/// 外部停止とチーム停止は[`Searcher::enter_node`]を呼ぶたびに読み、4096ノードごとなのは時計の確認だけである。
pub(super) const STOP_CHECK_INTERVAL: u64 = 4096;

/// 1つのplyに記録するkiller手の数。
pub(super) const KILLER_COUNT: usize = 2;

/// plyごとに新しい順で保持するkiller表。
type KillerTable = [[Option<Move>; KILLER_COUNT]; MAX_PLY as usize + 1];

/// 対局履歴と、キーの下位15ビットを登録した4 KiBのフィルタ。
/// ビットの衝突は線形走査で解決するため、最も新しい出現位置を変えない。
pub(super) struct RepetitionHistory {
    keys: Vec<u64>,
    bits: [u64; 512],
}

impl RepetitionHistory {
    /// 探索開始時に1回構築し、全ワーカーで不変の参照を共有する。
    pub(super) fn new(keys: &[u64]) -> Self {
        let mut history = Self {
            keys: keys.to_vec(),
            bits: [0; 512],
        };
        for &key in keys {
            history.bits[(key as usize >> 6) & 511] |= 1 << (key & 63);
        }
        history
    }

    /// 偽なら履歴に存在しない。真の場合は完全なキーの照合が必要である。
    fn may_contain(&self, key: u64) -> bool {
        self.bits[(key as usize >> 6) & 511] & (1 << (key & 63)) != 0
    }

    /// 最も近い出現を、経路、対局履歴の順に新しい方から探す。
    /// null moveの部分木では、直近のnull move直後の局面以降だけを照合する。
    /// null moveをまたぐ反復を除く理由は`docs/adr/detect-repetition-only-after-latest-null-move.md`にある。
    pub(super) fn find_repetition(
        &self,
        path_keys: &[u64],
        null_move_boundary: Option<usize>,
        key: u64,
    ) -> Option<RepetitionMatch> {
        if let Some(boundary) = null_move_boundary {
            return path_keys[boundary..]
                .iter()
                .rposition(|&past| past == key)
                .map(|index| RepetitionMatch::Path(boundary + index));
        }
        path_keys
            .iter()
            .rposition(|&past| past == key)
            .map(RepetitionMatch::Path)
            .or_else(|| {
                if !self.may_contain(key) {
                    return None;
                }
                self.keys
                    .iter()
                    .rposition(|&past| past == key)
                    .map(RepetitionMatch::History)
            })
    }
}

/// ワーカー固有の探索状態を構築する。
#[expect(
    clippy::too_many_arguments,
    reason = "置換表・反復履歴の共有借用と、ワーカーごとに分割された履歴表の可変借用を区別する"
)]
pub(super) fn new_searcher<'a>(
    weights: SearchWeights<'a>,
    position: &Position,
    rules: MoveRules,
    repetition: SearchRepetition,
    draw_value: i32,
    worker_index: usize,
    repetition_history: &'a RepetitionHistory,
    shared: &'a SharedSearch<'a>,
    tt: &'a TranspositionTable,
    history: &'a mut HistoryTable,
    capture_history: &'a mut CaptureHistory,
    correction_values: &'a CorrectionValues,
    continuation_correction: &'a mut ContinuationCorrectionHistory,
    continuation_history: &'a ContinuationHistory,
    pawn_history: &'a PawnHistory,
) -> Searcher<'a> {
    let evaluator = SearchEvaluator::new(weights, position);
    let root_pawn_key = pawn_key(position);
    let root_correction_keys = correction_piece_keys(position);
    Searcher {
        root_results: None,
        root_move_stats: Vec::new(),
        completed_root_nodes: Vec::new(),
        current_root_nodes: Vec::new(),
        #[cfg(feature = "search-stats")]
        stats: crate::search::SearchStats::default(),
        evaluation: weights,
        rules,
        repetition,
        draw_value,
        worker_index,
        root_position: position.clone(),
        generator: MoveGenerator::new(rules),
        repetition_history,
        path_keys: vec![repetition_key(repetition.rule(), position)],
        path_moves: Vec::new(),
        null_move_ply: None,
        nmp_min_ply: None,
        prior_nmp_fail_high: [0; MAX_PLY as usize + 1],
        previous_move_to: [None; MAX_PLY as usize + 1],
        null_move_boundary: None,
        nodes: 0,
        shared,
        on_poll: None,
        stop_reason: None,
        ponder_iteration: None,
        root_depth: 0,
        fail_high_recovery: 0,
        search_again_counter: 0,
        seek_mate: false,
        cutoff_counts: [0; MAX_PLY as usize + 3],
        tt_pv: [false; MAX_PLY as usize + 1],
        stat_scores: [0; MAX_PLY as usize + 1],
        move_counts: [0; MAX_PLY as usize + 1],
        tt_hits: [false; MAX_PLY as usize + 1],
        previous_pv: Vec::new(),
        follow_pv: [false; MAX_PLY as usize + 1],
        pv: (0..=MAX_PLY)
            .map(|ply| Vec::with_capacity((MAX_PLY - ply) as usize))
            .collect(),
        capture_ranks: CaptureRanks::new(),
        move_pickers: (0..=MAX_PLY)
            .map(|_| MovePicker::new(None, [None; KILLER_COUNT]))
            .collect(),
        qsearch: (0..=MAX_PLY).map(|_| QsearchBuffers::default()).collect(),
        evaluator,
        pending_accumulators: (0..=MAX_PLY).map(|_| None).collect(),
        material_keys: [material_key(position); MAX_PLY as usize + 1],
        pawn_keys: [root_pawn_key; MAX_PLY as usize + 1],
        minor_keys: [root_correction_keys.minor; MAX_PLY as usize + 1],
        non_pawn_keys: [root_correction_keys.non_pawn; MAX_PLY as usize + 1],
        static_evals: [0; MAX_PLY as usize + 1],
        correction: CorrectionTable::new(correction_values),
        continuation_correction,
        delta_margin: crate::eval::piece_values::pawn_value() * params::delta_margin() / 100,
        qsearch_see_floor: qsearch_see_floor(
            crate::eval::piece_values::pawn_value(),
            params::qsearch_see_margin(),
        ),
        history,
        capture_history,
        continuation_history,
        pawn_history,
        low_ply_history: Box::new(
            [[[LOW_PLY_HISTORY_INITIAL; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT];
                LOW_PLY_HISTORY_PLY_COUNT],
        ),
        killers: [[None; KILLER_COUNT]; MAX_PLY as usize + 1],
        tt,
    }
}

/// 主ワーカーが先読みから継続した反復の判定材料。
pub(super) struct PonderIteration {
    pub(super) started: Duration,
    pub(super) stable: bool,
    /// 反復を始めた時点で、最新の完了反復が詰みによる早期停止の条件を満たしていたか。
    pub(super) mate_early_stop: bool,
    pub(super) checked: bool,
    pub(super) budget: TimeBudget,
}

impl PonderIteration {
    /// 的中前に始めた反復の最初の時計検査だけで予算を当て直す。
    /// 最新の完了反復が詰みの条件を満たす場合は、予算にかかわらず止める。
    fn stops_on_hit(&mut self, hit: Duration) -> bool {
        if self.mate_early_stop {
            return true;
        }
        if self.budget.deadline || self.checked {
            return false;
        }
        self.checked = true;
        self.started < hit
            && !iteration_prediction_fits(self.started, hit, self.budget, self.stable)
    }
}

/// 的中後の時計検査では時間の上限を優先し、次に先読み反復の当て直しを行う。
fn clock_stop_reason(
    elapsed: Duration,
    hit: Duration,
    hard_limit: Duration,
    ponder_iteration: Option<&mut PonderIteration>,
) -> Option<StopReason> {
    if elapsed.saturating_sub(hit) >= hard_limit {
        Some(StopReason::HardLimit)
    } else if ponder_iteration.is_some_and(|iteration| iteration.stops_on_hit(hit)) {
        Some(StopReason::SoftLimit)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

/// 探索経路上の1着手を、着手前の局面に基づいて記録する。
///
/// ply `p`の通常探索と静止探索のノードでは`path_moves.len() == p`であり、
/// `path_moves[p - i]`はply `p - i`のノードで指した手である。
/// 通常探索と静止探索の実着手は記録を持ち、null moveは記録を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MoveRecord {
    /// 指した手。
    pub(super) mv: Move,
    /// 着手前の盤上の駒。所有者と成りの状態を含む。
    pub(super) piece: PieceCode,
    /// 捕獲履歴の添字に使う被捕獲駒種。静かな手では`None`。
    pub(super) captured: Option<PieceKind>,
}

impl MoveRecord {
    /// 適用済みの着手について、`Undo`が保持する着手前の情報から記録を作る。
    pub(super) fn from_undo(undo: &Undo) -> Self {
        Self {
            mv: undo.mv,
            piece: undo.moved_piece_before,
            captured: captured_kind_for_history(
                undo.captured
                    .iter()
                    .flatten()
                    .map(|captured| captured.piece),
            ),
        }
    }
}

/// 探索経路上の1着手。再現を検出したときの攻撃側の判定にも使う。
pub(super) struct PathMove {
    /// 実着手の記録。null moveは`None`。
    pub(super) record: Option<MoveRecord>,
    /// 再現時に初めて計算する攻撃的着手の判定結果。着手を取り消すときに捨てる。
    pub(super) attacking: Option<bool>,
}

/// 再現した局面に最も近い、同一局面の出現位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepetitionMatch {
    /// 探索経路の局面キーの添字。
    Path(usize),
    /// 対局履歴の局面キーの添字。
    History(usize),
}

/// 累算値を確定するときに反映する実着手またはnull move。
pub(super) enum AccumulatorUpdate {
    Move(Undo),
    Null(Option<Square>),
}

/// 子の探索中に保持する更新記録。実着手のUndoは子から戻るときに回収する。
pub(super) struct PendingAccumulator {
    pub(super) update: AccumulatorUpdate,
    pub(super) computed: bool,
}

/// 1回の探索実行の可変状態。
pub(super) struct Searcher<'a> {
    /// 対象の探索の主ワーカーだけが保持する途中結果の採用材料。
    pub(super) root_results: Option<RootResults>,
    /// この`go`で累積する、根の手ごとの探索量と評価値の平均。
    pub(super) root_move_stats: Vec<(Move, RootMoveStats)>,
    /// 直前に完了した反復の、根の手ごとの部分木ノード数。
    pub(super) completed_root_nodes: Vec<(Move, u64)>,
    /// 進行中の反復で、窓の読み直しを含めて累積する部分木ノード数。
    pub(super) current_root_nodes: Vec<(Move, u64)>,
    /// このワーカーだけが更新する探索統計。
    #[cfg(feature = "search-stats")]
    pub(super) stats: crate::search::SearchStats,
    /// 静かな手の同点破りにも使う評価源。
    pub(super) evaluation: SearchWeights<'a>,
    /// 探索内の着手適用に使う規則。
    pub(super) rules: MoveRules,
    /// 採用中の反復規則と、規則が要する根の時点の状態。
    pub(super) repetition: SearchRepetition,
    /// 根の手番側から見た、repetition:fourfold-drawの引き分けの再現に返す値。
    pub(super) draw_value: i32,
    /// 探索チーム内で割り当て済みのワーカー番号。
    pub(super) worker_index: usize,
    /// 攻撃的着手の判定で探索経路を再生するための、根の局面の写し。
    pub(super) root_position: Position,
    /// 探索ノードでの合法手生成器。
    pub(super) generator: MoveGenerator,
    /// 対局開始から根までの反復キーとそのフィルタ。repetition:forbid-any・repetition:forbid-fourthのキーは成り権保留状態を含めない。
    pub(super) repetition_history: &'a RepetitionHistory,
    /// 探索経路上の反復規則のキー。repetition:forbid-any・repetition:forbid-fourthでは成り権保留状態を含めない。
    pub(super) path_keys: Vec<u64>,
    /// `path_keys[i + 1]`の局面へ至る着手を`i`番目に持つスタック。
    /// 通常探索と静止探索で同じ契約に従い、根は着手を持たないので長さは`path_keys.len() - 1`となる。
    pub(super) path_moves: Vec<PathMove>,
    /// null moveで到達した直後のノードのply。
    pub(super) null_move_ply: Option<u32>,
    /// 検証探索中にnull moveを再開できる最小のply。検証探索の外では`None`。
    pub(super) nmp_min_ply: Option<u32>,
    /// plyごとのnull move打ち切り回数。同じ親が探索した子とその再探索の間で保持する。
    pub(super) prior_nmp_fail_high: [u32; MAX_PLY as usize + 1],
    /// 直前の手の到達升。根とnull moveの直後では`None`。
    /// 取り返しは、候補が取る駒の升の集合にこの升を含むかで判定する。
    pub(super) previous_move_to: [Option<Square>; MAX_PLY as usize + 1],
    /// 直近のnull move直後の局面キーが探索経路に占める位置。
    /// 部分木内の反復判定はこの境界以降だけを参照する。
    pub(super) null_move_boundary: Option<usize>,
    /// このワーカーが[`Self::enter_node`]で数えた実着手の適用回数。
    pub(super) nodes: u64,
    /// 探索チームで共有する停止状態と予算。
    pub(super) shared: &'a SharedSearch<'a>,
    /// 呼び出したスレッドで動く主ワーカーだけに設定する入力照会。
    pub(super) on_poll: Option<&'a mut dyn FnMut(u32)>,
    /// 中断時に記録する停止条件。
    pub(super) stop_reason: Option<StopReason>,
    /// 先読みで始めた主ワーカーだけが記録する反復。
    pub(super) ponder_iteration: Option<PonderIteration>,
    /// plyごとの主変化。行plyは、その深さ以降の最善応手列を保持する。
    pub(super) pv: Vec<Vec<Move>>,
    /// 前の完了反復の主変化。反復開始時に写し、窓の読み直しでは更新しない（Stockfish src/search.cpp:383）。
    pub(super) previous_pv: Vec<Move>,
    /// plyごとに、前の反復の主変化を辿っているかを保持する（Stockfish src/search.cpp:791-794）。
    pub(super) follow_pv: [bool; MAX_PLY as usize + 1],
    /// 現在の反復の深さ。LMRの延長を許すplyの範囲に使う（Stockfish src/search.cpp:1402）。
    pub(super) root_depth: u32,
    /// 反復をまたいで持ち越すfail highの減深。`go`ごとに0から始める
    /// （Stockfish src/search.cpp:336, 405, 461-462）。
    pub(super) fail_high_recovery: u32,
    /// 共有状態が「深さを増やさない」の間に始めた反復の回数。
    /// 探索ごとに0から始め、窓の読み直しでは増やさない。
    pub(super) search_again_counter: u32,
    /// 前の反復の確定値から決めた、現在の反復で詰みを探すかの印（Stockfish src/search.cpp:395）。
    pub(super) seek_mate: bool,
    /// plyごとのβ打ち切り数。ノード開始時に2手先だけを0に戻す（Stockfish src/search.cpp:829, 1562）。
    pub(super) cutoff_counts: [u32; MAX_PLY as usize + 3],
    /// plyごとのttPv。PVノードまたは照合した印で立て、α以下なら親の印も継ぐ。
    pub(super) tt_pv: [bool; MAX_PLY as usize + 1],
    /// plyごとのstatScore。ノードの開始時に0へ戻す。
    pub(super) stat_scores: [i32; MAX_PLY as usize + 1],
    /// plyごとのノードの手数。禁止手を除き、枝刈りした手を含む。
    pub(super) move_counts: [usize; MAX_PLY as usize + 1],
    /// plyごとに置換表の照合に成功したかを保持する。
    pub(super) tt_hits: [bool; MAX_PLY as usize + 1],
    /// 静止探索の捕獲生成・整列用バッファをplyごとに再利用する。
    pub(super) qsearch: Vec<QsearchBuffers>,
    /// 通常探索の候補と整列領域をplyごとに再利用する。
    pub(super) move_pickers: Vec<MovePicker>,
    /// ワーカー内で共有する捕獲価値の順位。
    pub(super) capture_ranks: CaptureRanks,
    /// plyごとの評価累算値。
    pub(super) evaluator: SearchEvaluator<'a>,
    /// 評価または子の探索まで保留する更新。親は子へ進む前に必ず確定する。
    pub(super) pending_accumulators: Vec<Option<PendingAccumulator>>,
    /// plyごとの駒種別枚数のハッシュ。null moveでは変化しない。
    pub(super) material_keys: [u64; MAX_PLY as usize + 1],
    /// plyごとの歩兵と仲人の絶対配置の鍵。null moveでは変化しない。
    pub(super) pawn_keys: [u64; MAX_PLY as usize + 1],
    /// plyごとの双方の小駒の絶対配置の鍵。null moveでは変化しない。
    pub(super) minor_keys: [u64; MAX_PLY as usize + 1],
    /// plyごとの、所有者別の歩兵と仲人以外の絶対配置の鍵。null moveでは変化しない。
    pub(super) non_pawn_keys: [[u64; COLOR_COUNT]; MAX_PLY as usize + 1],
    /// plyごとの補正後の静的評価。通常探索と根で子を読む前に書き込む。
    pub(super) static_evals: [i32; MAX_PLY as usize + 1],
    /// 対局内で持ち越し、探索チームの全ワーカーで共有する5つの補正表。
    pub(super) correction: CorrectionTable<'a>,
    /// 対局内で持ち越す、このワーカー専用のcontinuation correction history。
    pub(super) continuation_correction: &'a mut ContinuationCorrectionHistory,
    /// 歩兵価値×`DeltaMargin`%で求める、静的評価と同じ単位の余裕値。
    /// 静止探索のdelta pruningとSEEの閾値に使う。
    pub(super) delta_margin: i32,
    /// 歩兵価値と`QsearchSeeMargin`から求める、静止探索のSEEの下限。
    pub(super) qsearch_see_floor: i32,
    /// βカットを起こした非捕獲手の手番側・移動元・移動先別スコア。
    pub(super) history: &'a mut HistoryTable,
    /// ワーカー番号ごとに探索間で持ち越す捕獲履歴。
    pub(super) capture_history: &'a mut CaptureHistory,
    /// 探索チームで共有し、対局内で持ち越すcontinuation history。
    pub(super) continuation_history: &'a ContinuationHistory,
    /// 探索チームで共有し、対局内で持ち越すpawn history。
    pub(super) pawn_history: &'a PawnHistory,
    /// 探索ごとに102で初期化する、根に近い手のワーカー専用履歴。
    pub(super) low_ply_history: Box<LowPlyHistory>,
    /// βカットを起こした非捕獲手をplyごとに新しい順で保持する表。
    pub(super) killers: KillerTable,
    /// 置換表。
    pub(super) tt: &'a TranspositionTable,
}

impl Searcher<'_> {
    /// 子の入口で、経路を現在の局面と親が保持する取り消し情報に照合する。
    #[cfg(feature = "invariants")]
    pub(super) fn assert_path_state(&self, position: &Position, ply: u32) {
        let index = ply as usize;
        assert_eq!(
            self.path_moves.len(),
            index,
            "search path move count at ply {ply}"
        );
        assert_eq!(
            self.path_keys.len(),
            index + 1,
            "search path key count at ply {ply}"
        );

        // 根や先行手を省いた経路では、親の取り消し情報がないため長さだけを検査する。
        let Some(pending) = &self.pending_accumulators[index] else {
            return;
        };
        assert_eq!(
            self.path_keys[index],
            repetition_key(self.repetition.rule(), position),
            "search path repetition key at ply {ply}"
        );
        let expected = match &pending.update {
            AccumulatorUpdate::Move(undo) => Some(MoveRecord {
                mv: undo.mv,
                piece: undo.moved_piece_before,
                captured: captured_kind_for_history(
                    undo.captured.iter().flatten().map(|entry| entry.piece),
                ),
            }),
            AccumulatorUpdate::Null(_) => None,
        };
        assert_eq!(
            self.path_moves[index - 1].record,
            expected,
            "search path move record at ply {ply}"
        );
    }

    /// 現局面の未計算の累算値を1回だけ確定する。根と確定済みの値は更新しない。
    /// 親は着手適用前に確定しているため、従来と同じ親とUndoで差分更新できる。
    pub(super) fn ensure_accumulator(&mut self, position: &Position, ply: u32) {
        let index = ply as usize;
        let Some(pending) = &mut self.pending_accumulators[index] else {
            return;
        };
        if pending.computed {
            return;
        }
        match &pending.update {
            AccumulatorUpdate::Move(undo) => self.evaluator.update_after_move(ply, position, undo),
            AccumulatorUpdate::Null(lion) => self.evaluator.update_after_null(ply, *lion),
        }
        pending.computed = true;
    }

    /// 評価が要求された時点で累算値を確定し、現在の手番側の静的評価を返す。
    pub(super) fn evaluate_at(&mut self, position: &Position, ply: u32) -> i32 {
        self.ensure_accumulator(position, ply);
        #[cfg(feature = "invariants")]
        self.evaluator.assert_accumulator(position, ply);
        self.evaluator.evaluate(ply, position.side_to_move())
    }

    /// 子の探索終了後に実着手のUndoを回収し、保留記録を消す。
    pub(super) fn take_accumulator_move(&mut self, ply: u32) -> Undo {
        match self.pending_accumulators[ply as usize]
            .take()
            .expect("searched child has an accumulator update")
            .update
        {
            AccumulatorUpdate::Move(undo) => undo,
            AccumulatorUpdate::Null(_) => unreachable!("real move requires a move undo"),
        }
    }

    /// 実際に反復を始めるとき、共有状態が偽なら回数を1増やす
    /// （Stockfish src/search.cpp:369-370）。
    pub(super) fn begin_iteration(&mut self) {
        if !self.shared.increase_depth.load(AtomicOrdering::Relaxed) {
            self.search_again_counter += 1;
        }
    }

    /// repetition:forbid-anyまたはrepetition:forbid-fourthの下で、この局面からの着手が禁止手（chu-shogi.md第31条repetition:forbid-any・repetition:forbid-fourth、第26条第11項）かを返す。repetition:fourfold-drawでは常に`false`。
    ///
    /// 着手を適用して反復規則のキーを求め、repetition:forbid-anyでは対局履歴または探索経路に1回でも現れていれば、
    /// repetition:forbid-fourthでは対局履歴と探索経路を通じた出現回数が既に3回なら禁止手とする。根の局面は履歴の末尾と経路の先頭の両方にあるので二重に数えない。
    /// null moveの部分木では、直近のnull move直後以降の探索経路だけを照合し、対局履歴とそれより前の経路は照合しない。
    pub(super) fn move_is_forbidden(&self, position: &mut Position, mv: Move) -> bool {
        let limit = match self.repetition {
            SearchRepetition::FourfoldDraw { .. } => return false,
            SearchRepetition::ForbidAny => 1,
            SearchRepetition::ForbidFourth => 3,
        };
        let undo = position.make_move_unchecked(mv, self.rules);
        let key = repetition_key(self.repetition.rule(), position);
        position.unmake_move(undo);

        let (history, path) = if let Some(boundary) = self.null_move_boundary {
            (&[][..], &self.path_keys[boundary..])
        } else {
            // 履歴があるときは末尾の根を除き、経路の先頭で1回だけ数える。
            let keys = &self.repetition_history.keys;
            let history = &keys[..keys.len().saturating_sub(1)];
            (history, self.path_keys.as_slice())
        };
        history
            .iter()
            .chain(path)
            .filter(|&&past| past == key)
            .take(limit)
            .count()
            == limit
    }

    /// 第31条repetition:fourfold-drawの攻撃側を最も近い出現から現在の着手までの1周で判定する。
    ///
    /// 一方の着手だけがすべて攻撃的なら、その側の負けを専用の帯で返す。
    /// 双方が該当する場合とどちらも該当しない場合は、引き分けの値を返す。
    /// 現在の着手側が根の手番と同じなら`draw_value`、異なれば`-draw_value`とする。
    /// repetition:forbid-any・repetition:forbid-fourthの再現には、周回の損得を表す近似値として設定にかかわらず`DRAW_SCORE`を返す。
    /// 可逆手12手の条件と4回目の出現は調べない探索上の近似であり、値は現在の着手側から見る。
    /// 履歴の部分は根の攻撃連続数で判定し、経路の部分は根から再生して結果を着手ごとに記録する。
    /// null moveは区間より前の局面の再生にだけ使い、双方の非攻撃的着手が見つかれば打ち切る。
    pub(super) fn repetition_score(
        &mut self,
        repeated: RepetitionMatch,
        position: &Position,
        mv: Move,
        ply: u32,
    ) -> i32 {
        let SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves,
        } = self.repetition
        else {
            return DRAW_SCORE;
        };
        debug_assert_eq!(self.path_moves.len() + 1, self.path_keys.len());
        let mut attackers = [true; 2];
        let start = match repeated {
            RepetitionMatch::Path(index) => index,
            RepetitionMatch::History(index) => {
                let plies = self.repetition_history.keys.len() - 1 - index;
                let last_mover = self.root_position.side_to_move().opposite();
                for color in Color::ALL {
                    let moves = plies / 2 + usize::from(plies % 2 == 1 && color == last_mover);
                    attackers[color.index()] =
                        moves <= consecutive_attacking_moves[color.index()] as usize;
                }
                0
            }
        };
        debug_assert!(
            self.path_moves[start..]
                .iter()
                .all(|entry| entry.record.is_some())
        );
        if attackers == [false; 2] {
            return self.fourfold_draw_score(position.side_to_move().opposite());
        }

        let mut replay = self.root_position.clone();
        for (index, entry) in self.path_moves.iter_mut().enumerate() {
            let mover = replay.side_to_move();
            if let Some(record) = entry.record {
                let played = record.mv;
                replay.make_move_unchecked(played, self.rules);
                if index >= start {
                    let attacking = *entry.attacking.get_or_insert_with(|| {
                        move_was_attacking(&replay, &self.generator, mover, played)
                    });
                    attackers[mover.index()] &= attacking;
                    if attackers == [false; 2] {
                        return self.fourfold_draw_score(position.side_to_move().opposite());
                    }
                }
            } else {
                replay.make_null_move();
            }
        }

        let mover = position.side_to_move().opposite();
        attackers[mover.index()] &= move_was_attacking(position, &self.generator, mover, mv);
        match (
            attackers[mover.index()],
            attackers[mover.opposite().index()],
        ) {
            (true, false) => -(REPETITION_WIN - (ply + 1) as i32),
            (false, true) => REPETITION_WIN - (ply + 1) as i32,
            (true, true) | (false, false) => self.fourfold_draw_score(mover),
        }
    }

    /// chu-shogi.md第31条repetition:fourfold-drawの引き分けの値を、現在の着手側から見た符号で返す。
    fn fourfold_draw_score(&self, mover: Color) -> i32 {
        if mover == self.root_position.side_to_move() {
            self.draw_value
        } else {
            -self.draw_value
        }
    }

    /// 実着手の適用直前に停止条件を検査し、続行可能なら共有カウンタと局所カウンタに1ノードを数える。
    ///
    /// [`Self::search_move`]と[`Self::quiesce`]の着手適用直前だけで呼ぶ。
    /// 数える対象と例外は[`crate::search::SearchResult::nodes`]に従う。
    /// 読み直しで同じ子局面の探索関数を呼ぶだけでは加算しない。
    /// 定義の理由は`docs/adr/count-nodes-per-move-on-shared-counter.md`にある。
    pub(super) fn enter_node(&mut self) -> bool {
        if self.shared.observe_external_stop() {
            self.stop_reason = Some(StopReason::ExternalStop);
            return false;
        }
        if self.shared.team_stop.load(AtomicOrdering::Acquire) {
            self.stop_reason = Some(self.shared.reason());
            return false;
        }
        if self.nodes.is_multiple_of(STOP_CHECK_INTERVAL) && !self.check_time() {
            return false;
        }
        if let Some(limit) = self.shared.node_limit {
            if !self.shared.reserve_node(limit) {
                self.stop_reason = Some(self.shared.reason());
                return false;
            }
        } else {
            self.shared
                .total_nodes
                .fetch_add(1, AtomicOrdering::Relaxed);
        }
        self.nodes += 1;
        true
    }

    /// 先読みの的中時刻を先に読み、hard limitを反復の完了時刻予測より先に検査する。
    ///
    /// 入力照会があれば時間上限や的中時刻を読む前に呼び、受け付けた停止を直ちに検査する。
    /// 的中前は時間で止めず、的中後は的中からの経過時間でhard limitを判定する。
    /// 先読みから続く主ワーカーの反復は、最初の時計検査で詰みによる早期停止を判定し、
    /// 的中前に始めていた場合だけ[`iteration_prediction_fits`]を当て直す。
    /// 秒読み期と固定時間だけを指定した探索では、この当て直しを行わず、hard limitだけで中断する。
    fn check_time(&mut self) -> bool {
        if let Some(poll) = &mut self.on_poll {
            poll(self.path_moves.len() as u32);
            if self.shared.observe_external_stop() {
                self.stop_reason = Some(StopReason::ExternalStop);
                return false;
            }
        }
        let Some(limit) = self.shared.hard_limit else {
            return true;
        };
        let hit_ns = limit.hit_ns.load(AtomicOrdering::Relaxed);
        if hit_ns == u64::MAX {
            return true;
        }
        let hit = Duration::from_nanos(hit_ns);
        let elapsed = self.shared.clock.elapsed();
        if let Some(reason) =
            clock_stop_reason(elapsed, hit, limit.duration, self.ponder_iteration.as_mut())
        {
            self.shared.stop(reason);
            self.stop_reason = Some(reason);
            return false;
        }
        true
    }

    /// 指定plyの主変化を、この手と子plyの主変化の連結で置き換える。
    pub(super) fn update_pv(&mut self, ply: u32, mv: Move) {
        let index = ply as usize;
        let (rows, child_rows) = self.pv.split_at_mut(index + 1);
        let row = &mut rows[index];
        row.clear();
        row.push(mv);
        if let Some(child) = child_rows.first() {
            row.extend_from_slice(child);
        }
    }
}
