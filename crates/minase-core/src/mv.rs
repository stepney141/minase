//! Canonical representation of a single chu shogi move.

use crate::board::Square;

// 規則参照: chu-shogi.md 第3条（着手と2段階移動の定義）。
// 設計根拠: docs/adr/represent-moves-in-canonical-form.md
/// Canonical representation of a single chu shogi move.
///
/// Every legal move produced by [`MoveGenerator`](crate::MoveGenerator) satisfies the following
/// canonical invariants:
///
/// - When `mid` is `Some(m)`, square `m` holds an opponent piece before the move, and the first
///   step of a two-step move captures that piece.
/// - A two-step move passing through an empty intermediate square is represented as a direct move
///   with `mid: None`.
/// - *jitto* (adjacent round-trip non-capturing move) is represented with `mid: None` and
///   `to == from`.
/// - *igui* (stationary capture of an adjacent piece) is represented with `mid: Some(m)` and
///   `to == from`.
/// - Single-step moves, sliding moves, fixed leaps of [`PieceKind::Kirin`](crate::PieceKind::Kirin)
///   and [`PieceKind::Phoenix`](crate::PieceKind::Phoenix), and direct lion leaps all use
///   `mid: None` and `to != from`.
///
/// Captured pieces are not stored on `Move`; they are derived from the pre-move
/// [`Position`](crate::Position) at `mid` and, when `to != from`, at `to`. This type does not
/// validate move geometry on its own; [`MoveGenerator`](crate::MoveGenerator) guarantees canonical
/// form and legality. For full move definitions, see the
/// [chu shogi rules specification](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).
///
/// # Examples
///
/// ```
/// use minase_core::{Move, Square};
///
/// let from = Square::new(5, 5).unwrap();
/// let mid = Square::new(5, 6).unwrap();
/// let to = Square::new(5, 7).unwrap();
///
/// // Single-step, sliding, or direct leap move.
/// let direct = Move { from, mid: None, to, promote: false };
/// assert_eq!(direct.mid, None);
///
/// // Stationary capture of an adjacent piece (igui).
/// let igui = Move { from, mid: Some(mid), to: from, promote: false };
/// assert_eq!(igui.to, igui.from);
/// assert_eq!(igui.mid, Some(mid));
///
/// // Adjacent round-trip non-capturing move (jitto).
/// let jitto = Move { from, mid: None, to: from, promote: false };
/// assert_eq!(jitto.to, jitto.from);
/// assert_eq!(jitto.mid, None);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Move {
    /// Origin square of the moving piece.
    pub from: Square,
    /// Intermediate capture square for a two-step move, or `None` for single-step, sliding,
    /// direct-leap, and *jitto* moves.
    pub mid: Option<Square>,
    /// Destination square at the end of the move. Equals `from` for *igui* and *jitto*.
    pub to: Square,
    /// Whether the moving piece promotes at the end of the move.
    pub promote: bool,
}

impl Move {
    /// 捕獲が起こりうる升(経由升と到達升)を返す。移動元へ戻る着手では到達升を候補から除く。
    pub(crate) const fn capture_candidates(self) -> [Option<Square>; 2] {
        [
            self.mid,
            if self.to.raw() == self.from.raw() {
                None
            } else {
                Some(self.to)
            },
        ]
    }
}
