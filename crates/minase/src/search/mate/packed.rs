use minase_core::{Bitboard, Color, PieceCode, Position, Square};

use super::tt::search_key;

// The remaining fields of Position are derived from these fields.
pub(super) struct PositionIdentity {
    occupied: Bitboard,
    side: Color,
    lion_capture: Option<Square>,
    deferred: Bitboard,
}

impl PositionIdentity {
    pub(super) fn new(position: &Position) -> Self {
        Self {
            occupied: position.occupied(),
            side: position.side_to_move(),
            lion_capture: position.lion_capture_square(),
            deferred: position.promotion_deferred(),
        }
    }

    pub(super) fn piece_count(&self) -> usize {
        self.occupied.popcount() as usize
    }

    pub(super) fn occupied_squares(&self) -> impl Iterator<Item = Square> + use<> {
        self.occupied.into_iter()
    }

    // Bitboard iteration yields occupied squares in ascending order.
    pub(super) fn pieces<'a>(
        &self,
        position: &'a Position,
    ) -> impl Iterator<Item = PieceCode> + use<'a> {
        self.occupied.into_iter().map(|square| {
            position
                .piece_at(square)
                .expect("occupied square has a piece")
        })
    }

    // Compare the full identity after a key hit; the key alone can collide.
    pub(super) fn matches(&self, position: &Position, piece: impl Fn(usize) -> PieceCode) -> bool {
        self.occupied == position.occupied()
            && self.side == position.side_to_move()
            && self.lion_capture == position.lion_capture_square()
            && self.deferred == position.promotion_deferred()
            && self
                .pieces(position)
                .enumerate()
                .all(|(offset, actual)| actual == piece(offset))
    }
}

pub(super) struct PackedPosition {
    pub(super) key: u64,
    identity: PositionIdentity,
    pieces: Box<[PieceCode]>,
}

impl PackedPosition {
    pub(super) fn new(position: &Position) -> Self {
        let identity = PositionIdentity::new(position);
        let pieces = identity.pieces(position).collect();
        Self {
            key: search_key(position),
            identity,
            pieces,
        }
    }

    pub(super) fn matches(&self, position: &Position) -> bool {
        self.identity
            .matches(position, |offset| self.pieces[offset])
    }
}

#[cfg(test)]
mod tests;
