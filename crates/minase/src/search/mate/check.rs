use minase_core::movegen::CheckContext;
use minase_core::{Move, MoveGenerator, MoveRules, Position};

use super::MateRules;
use crate::search::alphabeta::royal::captures_last_royal;

/// Which capture threats after an attacking move qualify as checks during mate search.
///
/// Both conditions admit moves that capture all remaining defending royals and agree
/// when only one defending royal remains. Neither changes what the defender may play
/// or how the referee decides the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MateCheck {
    /// A single move must be able to capture all remaining defending royals.
    #[default]
    AllRoyals,
    /// A single move must be able to capture at least one remaining defending royal.
    /// Taking just one royal is not sufficient unless a threat remains after the move.
    AnyRoyal,
}

fn uses_any_royal(position: &Position, check: MateCheck) -> bool {
    check == MateCheck::AnyRoyal
        && position
            .royal_pieces(position.side_to_move().opposite())
            .popcount()
            >= 2
}

// 第35条の条件は攻め方の候補手だけを変える。受け方の合法手、逃れの判定、終局・再出現の裁定は変えない。
// 捕獲・遮蔽・成りを反映した着手後の盤面で残る王駒への利きを調べる。
// 次に取る側は攻め方なので、受け方に課される獅子取りの制約は適用しない。
fn allows_any_royal_attack(position: &mut Position, rules: MoveRules, mv: Move) -> bool {
    let attacker = position.side_to_move();
    let undo = position.make_move_unchecked(mv, rules);
    let royals = position.royal_pieces(attacker.opposite());
    let check = royals.is_empty()
        || royals.into_iter().any(|royal| {
            !position
                .attackers_to_by(attacker, royal, position.occupied())
                .is_empty()
        });
    position.unmake_move(undo);
    check
}

pub(super) fn generate_attacks(
    position: &mut Position,
    check: MateCheck,
    rules: MoveRules,
    generator: &MoveGenerator,
    captures: &mut Vec<Move>,
    moves: &mut Vec<Move>,
) {
    moves.clear();
    if uses_any_royal(position, check) {
        generator.generate_moves(position, moves);
        moves.retain(|&mv| allows_any_royal_attack(position, rules, mv));
    } else {
        generator.generate_checking_moves(position, captures, moves);
    }
}

// Only an AnyRoyal node with multiple defending royals needs a mutable probe.
pub(super) struct AttackCandidates {
    all: CheckContext,
    any: Option<Position>,
}

impl AttackCandidates {
    pub(super) fn new(position: &Position, rules: MateRules) -> Self {
        Self {
            all: CheckContext::default(),
            any: uses_any_royal(position, rules.check).then(|| position.clone()),
        }
    }

    // None excludes the move; Some reports whether it captures all remaining royals.
    pub(super) fn classify(
        &mut self,
        position: &Position,
        rules: MoveRules,
        generator: &MoveGenerator,
        mv: Move,
    ) -> Option<bool> {
        let full_capture = captures_last_royal(position, mv);
        let allowed = match &mut self.any {
            Some(probe) => allows_any_royal_attack(probe, rules, mv),
            None => full_capture || self.all.gives_check(position, generator, mv),
        };
        allowed.then_some(full_capture)
    }
}

#[cfg(test)]
mod tests;
