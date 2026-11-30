//! 先獅子の状態の参照と設定。

use super::zobrist::zobrist_keys;
use super::{Position, PositionError};
use crate::board::Square;
use crate::piece::PieceKind;

// Zobrist値は記録の有無、升、およびフラグを区別する（chu-shogi.md 第24条第1項c）。
/// Information about the previous non-lion capture of a lion that activates lion capture
/// restrictions (*sakijishi*).
///
/// If `square` is currently empty on the board, the lion was captured on the intermediate square
/// of a horned falcon or soaring eagle two-step move. When two lions are captured in a single move,
/// `square` records the destination capture square as documented on
/// [`Position::make_move_with_captures_unchecked`].
///
/// `by_kirin_promotion` is true if and only if `square` holds a promoted lion belonging to the
/// side that just moved. Because a promoted lion only arises from kirin promotion at the end of a
/// move, [`Position::set_lion_capture`] derives this flag directly from the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LionTrigger {
    /// Square where the lion was captured.
    pub square: Square,
    /// Whether the capturing kirin promoted to a lion on that same move.
    pub by_kirin_promotion: bool,
}

impl Position {
    /// Returns the square where a non-lion piece captured an opponent lion on the previous move,
    /// if any.
    #[inline]
    pub fn lion_capture_square(&self) -> Option<Square> {
        self.lion_taken_by_non_lion.map(|trigger| trigger.square)
    }

    // 先獅子および麒麟成獅子の同一升例外（第15条・第29条L2）。
    /// Sets the lion capture restriction trigger (*sakijishi*) from an extended SFEN lion-capture
    /// square.
    ///
    /// An empty square is accepted to represent a lion captured on the intermediate square of a
    /// horned falcon or soaring eagle two-step move. If the specified square holds a promoted lion
    /// belonging to the opponent of the side to move, the kirin-promotion flag used by rule L2 is
    /// also restored.
    ///
    /// # Errors
    ///
    /// Returns [`PositionError::InvalidLionCapture`] without modifying the position if
    /// `lion_capture` specifies a square occupied by a piece belonging to the side to move.
    pub fn set_lion_capture(&mut self, lion_capture: Option<Square>) -> Result<(), PositionError> {
        let trigger = match lion_capture {
            None => None,
            Some(square) => {
                let piece = self.piece_at(square);
                if piece.is_some_and(|piece| piece.color() == Some(self.side_to_move)) {
                    return Err(PositionError::InvalidLionCapture { square });
                }
                Some(LionTrigger {
                    square,
                    by_kirin_promotion: piece.is_some_and(|piece| {
                        piece.color() == Some(self.side_to_move.opposite())
                            && piece.kind() == Some(PieceKind::Lion)
                            && piece.is_promoted()
                    }),
                })
            }
        };

        let keys = zobrist_keys();
        self.zobrist ^=
            keys.lion_trigger_state(self.lion_taken_by_non_lion) ^ keys.lion_trigger_state(trigger);
        self.lion_taken_by_non_lion = trigger;
        Ok(())
    }

    // 先獅子（第15条）の判定に使う。
    /// Returns the lion capture trigger recorded from the previous move, if a non-lion piece
    /// captured an opponent lion.
    pub const fn lion_taken_by_non_lion(&self) -> Option<LionTrigger> {
        self.lion_taken_by_non_lion
    }
}
