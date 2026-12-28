//! 着手後の終局裁定。王駒捕獲、反復、駒枯れ、裸玉、合法手なし、詰みを判定する。

mod bare_king;
mod exhaustion;
mod mate;

#[cfg(test)]
mod tests;

use super::repetition::{
    FourfoldUndo, RepetitionHistory, move_is_irreversible, move_was_attacking,
};
use super::result::GameResult;
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::Color;
use crate::position::{Position, Undo};
use crate::rules::{ExhaustionRule, RepetitionRule, Rules};
use bare_king::bare_king_result;
use exhaustion::{PieceExhaustionTransition, piece_exhaustion_transition};
pub(super) use mate::can_capture_last_royal;
use mate::{royal_capture_result, stalemate_or_mate};

/// 対局裁定に必要な履歴依存状態。
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct AdjudicationState {
    /// 採用中の反復規則の局面出現履歴。
    repetition: RepetitionHistory,
    /// 駒枯れの1手猶予(第22条第5項)が進行中かどうか。
    piece_exhaustion_grace: bool,
    /// 対局開始からの手数。
    ply: u32,
}

pub(super) struct AdjudicationUndo {
    fourfold: Option<FourfoldUndo>,
    piece_exhaustion_grace: bool,
}

impl AdjudicationState {
    /// 開始局面を反復履歴の第1回として記録した初期状態を作る。
    pub(crate) fn new(repetition_rule: RepetitionRule, position: &Position) -> Self {
        Self {
            repetition: RepetitionHistory::new(repetition_rule, position),
            piece_exhaustion_grace: false,
            ply: 0,
        }
    }

    /// 反復履歴を返す。
    pub(crate) const fn repetition(&self) -> &RepetitionHistory {
        &self.repetition
    }

    /// repetition:fourfold-drawの攻撃連続数を返し、repetition:forbid-anyとrepetition:forbid-fourthでは`None`を返す。
    pub(crate) const fn consecutive_attacking_moves(&self) -> Option<[u32; 2]> {
        self.repetition.consecutive_attacking_moves()
    }

    /// 駒枯れの1手猶予が進行中かどうかを返す。
    pub(crate) const fn piece_exhaustion_grace(&self) -> bool {
        self.piece_exhaustion_grace
    }

    /// 駒枯れの1手猶予の状態を更新する。
    pub(crate) fn set_piece_exhaustion_grace(&mut self, grace: bool) {
        self.piece_exhaustion_grace = grace;
    }

    /// 対局開始からの手数を返す。
    pub(crate) const fn ply(&self) -> u32 {
        self.ply
    }

    pub(super) fn undo_state(&self) -> AdjudicationUndo {
        AdjudicationUndo {
            fourfold: self.repetition.fourfold_undo_state(),
            piece_exhaustion_grace: self.piece_exhaustion_grace,
        }
    }

    pub(super) fn unrecord_move(&mut self, key: u64, undo: AdjudicationUndo) {
        self.repetition.unrecord(key, undo.fourfold);
        self.piece_exhaustion_grace = undo.piece_exhaustion_grace;
        self.ply -= 1;
    }

    /// 手数と反復履歴を着手後の局面で更新し、repetition:fourfold-drawの裁定結果を返す。
    ///
    /// repetition:fourfold-drawの裁定は対局開始または直前の不可逆手から可逆手が12手以上続くことを
    /// 前提とする(第31条repetition:fourfold-draw)。不可逆手の判定には着手前の駒と捕獲情報を使う。
    pub(crate) fn record_move(
        &mut self,
        position: &Position,
        generator: &MoveGenerator,
        mover: Color,
        played: Move,
        undo: &Undo,
    ) -> Option<GameResult> {
        self.ply = self
            .ply
            .checked_add(1)
            .expect("a game cannot exceed u32::MAX plies");

        match &mut self.repetition {
            RepetitionHistory::FourfoldDraw(history) => history.record_move(
                position,
                self.ply,
                mover,
                move_was_attacking(position, generator, mover, played),
                move_is_irreversible(played, undo),
            ),
            RepetitionHistory::ForbidAny(history) => {
                history.record(position);
                None
            }
            RepetitionHistory::ForbidFourth(history) => {
                history.record(position);
                None
            }
        }
    }
}

/// 仮想着手を含む裁定が参照する対局文脈。
///
/// 審判状態は反復履歴と手数を供給し、生成器は合法手と採用規則を供給する。
/// 駒枯れ猶予は確定着手の純粋な次状態を仮想裁定へ渡すために保持する。
pub(crate) struct AdjudicationContext<'a> {
    /// 反復履歴と手数を供給する審判状態。
    state: &'a AdjudicationState,
    /// 合法手を供給する生成器。
    generator: &'a MoveGenerator,
    /// 採用しているローカルルールの集合。
    rules: Rules,
    /// 仮想裁定へ渡す駒枯れ猶予の状態。
    piece_exhaustion_grace: bool,
}

impl<'a> AdjudicationContext<'a> {
    /// 完全な規則集合、審判状態、生成器から裁定文脈を作る。
    pub(crate) fn new(
        rules: Rules,
        state: &'a AdjudicationState,
        generator: &'a MoveGenerator,
    ) -> Self {
        Self {
            state,
            generator,
            rules,
            piece_exhaustion_grace: state.piece_exhaustion_grace(),
        }
    }

    /// 駒枯れ猶予だけを差し替えた文脈を返す。
    fn with_piece_exhaustion_grace(mut self, grace: bool) -> Self {
        self.piece_exhaustion_grace = grace;
        self
    }

    /// 仮想着手の直後に成立する反復・駒枯れ（exhaustion:immediate-bare-kingを含む）の裁定結果を返す。
    ///
    /// 第21条第3項c・dの詰み回避では、着手側の勝利と引き分けを認め、敗北は認めない。
    /// 王駒の先取り（同項b）は呼び出し側で判定し、ここでは履歴を変更しない。
    /// repetition:fourfold-drawの仮想着手は実着手と同じ`updated_attacking_counters`で攻撃連続数を更新する。
    fn candidate_immediate_result(
        &self,
        position: &Position,
        candidate: Move,
        undo: &Undo,
    ) -> Option<GameResult> {
        let mover = position.side_to_move().opposite();
        if let RepetitionHistory::FourfoldDraw(history) = self.state.repetition()
            && let Some(result) = history.candidate_result(
                position,
                self.state.ply(),
                mover,
                || move_was_attacking(position, self.generator, mover, candidate),
                move_is_irreversible(candidate, undo),
            )
        {
            return Some(result);
        }

        self.exhaustion_transition(position).result
    }

    /// 確定着手と仮想着手に共通する駒枯れ・裸玉の裁定を返す。
    fn exhaustion_transition(&self, position: &Position) -> PieceExhaustionTransition {
        if self.rules.exhaustion == ExhaustionRule::ImmediateBareKing {
            PieceExhaustionTransition {
                result: bare_king_result(position),
                next_grace: false,
            }
        } else {
            piece_exhaustion_transition(
                position,
                self.generator,
                self.piece_exhaustion_grace,
                self.rules.exhaustion == ExhaustionRule::None,
            )
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// 確定着手後の裁定結果と駒枯れ猶予の次状態。
pub(crate) struct PostMoveAdjudication {
    /// 終局が確定すればその結果。
    result: Option<GameResult>,
    /// 次の着手時点で駒枯れ猶予が進行中かどうか。
    piece_exhaustion_grace: bool,
}

impl PostMoveAdjudication {
    /// 終局が確定していればその結果を返す。
    pub(crate) const fn result(self) -> Option<GameResult> {
        self.result
    }

    /// 次の着手時点で駒枯れ猶予が進行中かどうかを返す。
    pub(crate) const fn piece_exhaustion_grace(self) -> bool {
        self.piece_exhaustion_grace
    }
}

/// 確定した着手後の局面を、王駒捕獲、repetition:fourfold-draw、駒枯れ（exhaustion:immediate-bare-kingを含む）、合法手なし、詰みの順で裁定する。
///
/// 仮想着手による局面変更は呼出し前の状態へ復元し、履歴依存状態は変更しない。
/// 初期局面から進める対局では、駒枯れの猶予は捕獲、成り、または歩兵・香車が最奥段で
/// 移動不能となる着手の直後に始まる（第22条第2項から第5項）。
/// これらの着手はいずれも不可逆であり、猶予が解消するまでの高々1手では
/// 同一局面の4回目の出現に達せず、repetition:fourfold-drawとの順序で結果は変わらない。
/// 第22条第5項の猶予が始まった場合は、相手駒の捕獲を認めるため詰みを裁定しない。
/// 駒枯れによる勝利と合法手なしまたは詰みが同時に成立する場合も、勝者は余分な駒を持つ側で一致し、
/// 優先順位が変えるのは[`WinReason`](super::result::WinReason)だけである。
/// exhaustion:immediate-bare-kingは駒枯れの位置で裸玉を裁定し、repetition:forbid-anyとrepetition:forbid-fourthは裁定の位置を持たず着手の受理で働く。
/// 合法手なしと詰みは駒ごとの生成を共有して判定し、逃れる手が見つかれば打ち切る。
/// royal-capture-onlyは詰みの裁定だけを止め、反復で禁じられない合法手が1つあれば打ち切る。
/// `opponent_had_royal`は、着手前に着手側の相手が王駒を持っていたかどうかである。
pub(crate) fn adjudicate_after_move(
    position: &mut Position,
    context: AdjudicationContext<'_>,
    mover: Color,
    opponent_had_royal: bool,
    repetition_result: Option<GameResult>,
) -> PostMoveAdjudication {
    let current_grace = context.state.piece_exhaustion_grace();
    if let Some(result) = royal_capture_result(position, mover, opponent_had_royal) {
        return PostMoveAdjudication {
            result: Some(result),
            piece_exhaustion_grace: current_grace,
        };
    }
    if let Some(result) = repetition_result {
        return PostMoveAdjudication {
            result: Some(result),
            piece_exhaustion_grace: current_grace,
        };
    }

    let exhaustion = context.exhaustion_transition(position);
    // 第22条第5項・第9項の捕獲は、相手の王将と太子が互いを守っていても認める。
    // 猶予の開始時には捕獲手があるため、合法手なしの裁定も必要ない。
    if exhaustion.result.is_some() || exhaustion.next_grace {
        return PostMoveAdjudication {
            result: exhaustion.result,
            piece_exhaustion_grace: exhaustion.next_grace,
        };
    }

    let context = context.with_piece_exhaustion_grace(exhaustion.next_grace);
    let side_to_move = position.side_to_move();
    let result = stalemate_or_mate(position, &context).map(|reason| GameResult::Win {
        winner: side_to_move.opposite(),
        reason,
    });
    PostMoveAdjudication {
        result,
        piece_exhaustion_grace: exhaustion.next_grace,
    }
}
