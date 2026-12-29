//! 先獅子の状態の参照と設定。

use super::zobrist::zobrist_keys;
use super::{Position, PositionError};
use crate::board::Square;
use crate::piece::PieceKind;

impl Position {
    // Zobrist値は記録の有無と升を区別する（chu-shogi.md 第24条第1項c）。
    /// Returns the square where a non-lion piece captured an opponent lion on the previous move,
    /// if any. This record activates the lion capture restriction (*sakijishi*) for the reply.
    ///
    /// If the square is currently empty on the board, the lion was captured on the intermediate
    /// square of a horned falcon or soaring eagle two-step move. When two lions are captured in a
    /// single move, the destination capture square is recorded as documented on
    /// [`Position::make_move_with_captures_unchecked`].
    #[inline]
    pub const fn lion_capture_square(&self) -> Option<Square> {
        self.lion_taken_by_non_lion
    }

    // 麒麟成獅子の同一升例外（第15条第7項・第29条kirin-promotion-recapture）の対象を盤面から導く。
    /// Returns whether the non-lion piece that captured a lion on the previous move promoted to a
    /// lion on that same move.
    ///
    /// The result is a predicate on the board: the square returned by
    /// [`Self::lion_capture_square`] holds a promoted lion belonging to the side that just moved.
    /// If a legal non-lion capture leaves a lion on the recorded square, the capturing piece
    /// promoted there on that move; in chu shogi, this is a kirin. A capture on the intermediate
    /// square of a two-step move leaves that square empty, so the result is `false`. For positions
    /// set up directly, the result describes the board and does not certify that such a capture
    /// occurred.
    pub fn lion_capturer_promoted_to_lion(&self) -> bool {
        self.lion_taken_by_non_lion.is_some_and(|square| {
            self.piece_at(square).is_some_and(|piece| {
                piece.color() == Some(self.side_to_move.opposite())
                    && piece.kind() == Some(PieceKind::Lion)
                    && piece.is_promoted()
            })
        })
    }

    // 先獅子および麒麟成獅子の同一升例外（第15条・第29条kirin-promotion-recapture）。
    /// Sets the lion capture restriction trigger (*sakijishi*) from an extended SFEN lion-capture
    /// square.
    ///
    /// An empty square is accepted to represent a lion captured on the intermediate square of a
    /// horned falcon or soaring eagle two-step move.
    ///
    /// # Errors
    ///
    /// Returns [`PositionError::InvalidLionCapture`] without modifying the position if
    /// `lion_capture` specifies a square occupied by a piece belonging to the side to move.
    pub fn set_lion_capture(&mut self, lion_capture: Option<Square>) -> Result<(), PositionError> {
        if let Some(square) = lion_capture
            && self
                .piece_at(square)
                .is_some_and(|piece| piece.color() == Some(self.side_to_move))
        {
            return Err(PositionError::InvalidLionCapture { square });
        }

        let keys = zobrist_keys();
        self.zobrist ^= keys.lion_trigger_state(self.lion_taken_by_non_lion)
            ^ keys.lion_trigger_state(lion_capture);
        self.lion_taken_by_non_lion = lion_capture;
        Ok(())
    }
}
