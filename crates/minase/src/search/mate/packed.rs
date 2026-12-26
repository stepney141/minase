use minase_core::{Bitboard, Color, PieceCode, Position, Square};

use super::tt::search_key;

// 第24条第1項 a〜d の同一性は、盤上の全駒（升・種類・持ち主・成否）、手番、
// 先獅子の制約、成り権の保留で決める。駒の符号はこの構造の外に升順で保持する。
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
