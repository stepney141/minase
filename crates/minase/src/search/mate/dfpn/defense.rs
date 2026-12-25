use minase_core::{Move, MoveGenerator, Position};

use crate::search::alphabeta::royal::captures_last_royal;

// This shortcut is only for the search core. When verification requires all
// legal alternatives, the verifier obtains and replays them through MateReferee.

/// Finds the first legal counter-capture of all opposing royals, or fills `moves`
/// with every position-legal reply in generation order.
pub(super) fn generate(
    position: &Position,
    generator: &MoveGenerator,
    moves: &mut Vec<Move>,
) -> Option<Move> {
    moves.clear();
    if may_capture_all_royals(position) {
        // Capture generation preserves the full generator's order. This keeps the same witness.
        generator.generate_captures(position, moves);
        if let Some(capture) = moves
            .iter()
            .copied()
            .find(|&mv| captures_last_royal(position, mv))
        {
            return Some(capture);
        }
        moves.clear();
    }

    // Keep replies that leave the defender in check: df-pn may still find
    // a path return or reach the ply cutoff before the next royal capture.
    generator.generate_moves(position, moves);
    None
}

fn may_capture_all_royals(position: &Position) -> bool {
    let side = position.side_to_move();
    let royals = position.royal_pieces(side.opposite());
    // Every captured royal must be attacked, including one captured at an intermediate square.
    // This is only a filter: two individual attacks need not be realizable in a single legal move.
    (1..=2).contains(&royals.popcount())
        && royals.into_iter().all(|royal| {
            !position
                .attackers_to_by(side, royal, position.occupied())
                .is_empty()
        })
}

#[cfg(test)]
mod tests;
