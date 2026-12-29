//! 反復規則repetition:fourfold-draw・repetition:forbid-any・repetition:forbid-fourthに応じた履歴の切り替え。

mod fourfold;
mod prohibition;

use crate::position::Position;
use crate::rules::RepetitionRule;
use fourfold::FourfoldHistory;
pub use fourfold::move_was_attacking;
pub(crate) use fourfold::{FourfoldUndo, move_is_irreversible};
use prohibition::{ForbidAnyHistory, ForbidFourthHistory};
pub(crate) use prohibition::{repetition_is_forbidden, retain_repetition_allowed_moves};

// 根拠: chu-shogi.md 第24条第1項a〜d、第31条repetition:forbid-any・repetition:forbid-fourthの補充規定。
/// Computes the position identity key used for repetition tracking under `rule`.
///
/// Under [`RepetitionRule::FourfoldDraw`], combines [`Position::zobrist`] (board, side to move, and lion
/// counter-capture state) with [`Position::rights_zobrist`] (deferred promotion state) via XOR.
/// Under [`RepetitionRule::ForbidAny`] and [`RepetitionRule::ForbidFourth`], returns [`Position::zobrist`] alone
/// without deferred promotion state.
pub fn repetition_key(rule: RepetitionRule, position: &Position) -> u64 {
    match rule {
        RepetitionRule::FourfoldDraw => position.zobrist() ^ position.rights_zobrist(),
        RepetitionRule::ForbidAny | RepetitionRule::ForbidFourth => position.zobrist(),
    }
}

/// 採用中の反復規則に必要な履歴だけを保持する内部状態。
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum RepetitionHistory {
    /// repetition:fourfold-drawの出現履歴。
    FourfoldDraw(FourfoldHistory),
    /// repetition:forbid-anyの既出集合。
    ForbidAny(ForbidAnyHistory),
    /// repetition:forbid-fourthの出現回数。
    ForbidFourth(ForbidFourthHistory),
}

impl RepetitionHistory {
    /// repetition:fourfold-drawの攻撃連続数を返し、repetition:forbid-anyとrepetition:forbid-fourthでは`None`を返す。
    pub(crate) const fn consecutive_attacking_moves(&self) -> Option<[u32; 2]> {
        match self {
            Self::FourfoldDraw(history) => Some(history.consecutive_attacking_moves()),
            Self::ForbidAny(_) | Self::ForbidFourth(_) => None,
        }
    }

    pub(super) fn fourfold_undo_state(&self) -> Option<FourfoldUndo> {
        match self {
            Self::FourfoldDraw(history) => Some(history.undo_state()),
            Self::ForbidAny(_) | Self::ForbidFourth(_) => None,
        }
    }

    pub(super) fn unrecord(&mut self, key: u64, fourfold: Option<FourfoldUndo>) {
        match (self, fourfold) {
            (Self::FourfoldDraw(history), Some(undo)) => history.unrecord(key, undo),
            (Self::ForbidAny(history), None) => history.unrecord(key),
            (Self::ForbidFourth(history), None) => history.unrecord(key),
            _ => panic!("undo repetition rule mismatch"),
        }
    }

    /// 採用規則に対応する履歴を、開始局面を第1回として作る。
    pub(crate) fn new(rule: RepetitionRule, position: &Position) -> Self {
        match rule {
            RepetitionRule::FourfoldDraw => Self::FourfoldDraw(FourfoldHistory::new(position)),
            RepetitionRule::ForbidAny => Self::ForbidAny(ForbidAnyHistory::new(position)),
            RepetitionRule::ForbidFourth => Self::ForbidFourth(ForbidFourthHistory::new(position)),
        }
    }
}
