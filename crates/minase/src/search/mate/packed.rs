use minase_core::{Bitboard, Color, PieceCode, Position, Square};

use super::tt::search_key;

// The remaining fields of Position are derived from these fields.
pub(super) struct PackedPosition {
    pub(super) key: u64,
    occupied: Bitboard,
    pieces: Box<[PieceCode]>,
    side: Color,
    lion_capture: Option<Square>,
    deferred: Bitboard,
}

impl PackedPosition {
    pub(super) fn new(position: &Position) -> Self {
        let occupied = position.occupied();
        Self {
            key: search_key(position),
            occupied,
            // Bitboard iteration yields occupied squares in ascending order.
            pieces: occupied
                .into_iter()
                .map(|square| {
                    position
                        .piece_at(square)
                        .expect("occupied square has a piece")
                })
                .collect(),
            side: position.side_to_move(),
            lion_capture: position.lion_capture_square(),
            deferred: position.promotion_deferred(),
        }
    }

    // Compare the full identity after a key hit; the key alone can collide.
    pub(super) fn matches(&self, position: &Position) -> bool {
        self.occupied == position.occupied()
            && self.side == position.side_to_move()
            && self.lion_capture == position.lion_capture_square()
            && self.deferred == position.promotion_deferred()
            && self
                .occupied
                .into_iter()
                .zip(&self.pieces)
                .all(|(square, &piece)| position.piece_at(square) == Some(piece))
    }
}

#[cfg(test)]
mod tests;
