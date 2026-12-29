//! 反復規則repetition:forbid-any・repetition:forbid-fourthの局面出現履歴と着手の禁止。

use super::{RepetitionHistory, repetition_key};
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::position::Position;
use crate::rules::RepetitionRule;
use std::collections::{HashMap, HashSet, hash_map::Entry};

/// repetition:forbid-anyとrepetition:forbid-fourthで同一局面を判定するキー。
///
/// 成り権保留状態（promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only）を除外し、局面本体のZobrist値だけを保持する
/// (第24条第1項d)。値の衝突は実用上無視できるものとし、完全な局面署名とは
/// 照合しない。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ProhibitionKey(u64);

impl ProhibitionKey {
    /// 局面からrepetition:forbid-any・repetition:forbid-fourthの同一局面キーを作る。
    fn from_position(position: &Position) -> Self {
        Self(repetition_key(RepetitionRule::ForbidAny, position))
    }
}

/// repetition:forbid-anyの既出局面集合。
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct ForbidAnyHistory {
    /// 出現済み局面のキー集合。
    positions: HashSet<ProhibitionKey>,
}

impl ForbidAnyHistory {
    /// 開始局面を既出として記録した履歴を作る。
    pub(super) fn new(position: &Position) -> Self {
        Self {
            positions: HashSet::from([ProhibitionKey::from_position(position)]),
        }
    }

    /// 着手後の局面を既出集合へ記録する。
    pub(crate) fn record(&mut self, position: &Position) {
        let inserted = self
            .positions
            .insert(ProhibitionKey::from_position(position));
        debug_assert!(
            inserted,
            "repetition:forbid-any must reject repeated positions"
        );
    }

    pub(super) fn unrecord(&mut self, key: u64) {
        assert!(
            self.positions.remove(&ProhibitionKey(key)),
            "missing repetition:forbid-any occurrence to undo"
        );
    }
}

/// repetition:forbid-fourthの局面出現回数。
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct ForbidFourthHistory {
    /// 出現済み局面ごとの出現回数。
    positions: HashMap<ProhibitionKey, u8>,
}

impl ForbidFourthHistory {
    /// 開始局面を第1回として記録した履歴を作る。
    pub(super) fn new(position: &Position) -> Self {
        Self {
            positions: HashMap::from([(ProhibitionKey::from_position(position), 1)]),
        }
    }

    /// 着手後の局面の出現回数を1増やす。
    pub(crate) fn record(&mut self, position: &Position) {
        let occurrences = self
            .positions
            .entry(ProhibitionKey::from_position(position))
            .or_insert(0);
        *occurrences = occurrences
            .checked_add(1)
            .expect("a position cannot occur more than u8::MAX times");
    }

    pub(super) fn unrecord(&mut self, key: u64) {
        let Entry::Occupied(mut entry) = self.positions.entry(ProhibitionKey(key)) else {
            panic!("missing repetition:forbid-fourth occurrence to undo");
        };
        if *entry.get() == 1 {
            entry.remove();
        } else {
            *entry.get_mut() -= 1;
        }
    }
}

/// 着手後の局面が採用中のrepetition:forbid-anyまたはrepetition:forbid-fourthで禁止されるかを返す。
pub(crate) fn repetition_is_forbidden(history: &RepetitionHistory, position: &Position) -> bool {
    match history {
        RepetitionHistory::FourfoldDraw(_) => false,
        RepetitionHistory::ForbidAny(history) => history
            .positions
            .contains(&ProhibitionKey::from_position(position)),
        RepetitionHistory::ForbidFourth(history) => history
            .positions
            .get(&ProhibitionKey::from_position(position))
            .is_some_and(|&occurrences| occurrences >= 3),
    }
}

/// repetition:forbid-anyまたはrepetition:forbid-fourthが禁止する着手を候補列から除く。
///
/// 各候補を一時的に適用して同一の禁止判定を呼び、判定後に局面を復元する。
pub(crate) fn retain_repetition_allowed_moves(
    position: &mut Position,
    generator: &MoveGenerator,
    history: &RepetitionHistory,
    moves: &mut Vec<Move>,
) {
    if matches!(history, RepetitionHistory::FourfoldDraw(_)) {
        return;
    }

    moves.retain(|candidate| {
        let undo = position.make_move_unchecked(*candidate, generator.rules());
        let allowed = !repetition_is_forbidden(history, position);
        position.unmake_move(undo);
        allowed
    });
}
