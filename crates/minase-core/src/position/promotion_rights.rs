//! 成りを保留した駒の権利の管理。

use super::Position;
use super::zobrist::ZobristKeys;
use crate::board::{Bitboard, Square};
use crate::piece::PieceKind;
use crate::promotion::in_promotion_zone;

impl Position {
    /// Returns the bitboard of squares holding pieces with deferred promotion rights (under rules
    /// promotion:one-move-recovery, promotion:zone-with-entry-delay, or deferred-pawn-last-rank-only).
    #[inline]
    pub const fn promotion_deferred(&self) -> Bitboard {
        self.promotion_deferred
    }

    /// 成り権保留(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)のビットを立て、権利ハッシュを更新する。
    pub(super) fn set_promotion_deferred(&mut self, square: Square, keys: &ZobristKeys) {
        if !self.promotion_deferred.contains(square) {
            self.promotion_deferred.set(square);
            self.rights_zobrist ^= keys.promotion_deferred(square);
        }
    }

    /// 成り権保留(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)のビットを消し、権利ハッシュを更新する。
    pub(super) fn clear_promotion_deferred(&mut self, square: Square, keys: &ZobristKeys) {
        if self.promotion_deferred.contains(square) {
            self.promotion_deferred.clear(square);
            self.rights_zobrist ^= keys.promotion_deferred(square);
        }
    }

    /// 指定升の駒が成り権保留状態(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)を持てるかどうかを返す。
    pub(super) fn promotion_deferred_is_valid(&self, square: Square) -> bool {
        self.piece_at(square).is_some_and(|piece| {
            let Some(color) = piece.color() else {
                return false;
            };
            !piece.is_promoted()
                && piece.kind().is_some_and(PieceKind::can_promote)
                && in_promotion_zone(color, square)
        })
    }
}
