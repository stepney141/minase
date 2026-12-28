//! Board position representation, construction, and move application.

use crate::board::{Bitboard, RAW_SQUARE_COUNT, Square};
use crate::mv::Move;
use crate::piece::{COLOR_COUNT, Color, PIECE_KIND_COUNT, PieceCode, PieceKind};

mod builder;
mod lion_trigger;
mod make_move;
mod placement;
mod promotion_rights;
mod setup;
mod validate;
mod zobrist;

pub use builder::{PositionBuildError, PositionBuilder};
pub use make_move::Undo;
pub use validate::PositionError;

// 履歴を分離する理由は `docs/adr/keep-game-history-out-of-position-and-movegen.md` にある。
// 同一局面の判定（chu-shogi.md 第24条）は対局管理層の局面キーが担う。
/// A chu shogi position holding the 12×12 board state, side to move, and transient state.
///
/// The transient state tracks the lion capture restriction trigger (*sakijishi*) and the set of
/// pieces with deferred promotion rights (under rules promotion:one-move-recovery, promotion:zone-with-entry-delay, and deferred-pawn-last-rank-only). Move history is intentionally
/// omitted; repetition detection and game adjudication live in [`Game`](crate::Game) and
/// [`repetition_key`](crate::repetition_key).
///
/// The derived [`PartialEq`] and [`Eq`] implementations compare every field, including cached
/// Zobrist hashes. Use [`repetition_key`](crate::repetition_key) rather than direct equality when
/// checking game-level position repetition.
///
/// Applying a move via [`Self::make_move_unchecked`] incrementally updates only the affected
/// squares, bitboards, and Zobrist hashes. Calling [`Self::unmake_move`] restores all fields from
/// the returned [`Undo`] token without cloning the position.
///
/// # Examples
///
/// ```
/// use minase_core::{Color, MoveGenerator, MoveRules, Position};
///
/// let mut position = Position::initial();
/// assert_eq!(position.side_to_move(), Color::Black);
/// assert_eq!(position.occupied().popcount(), 92);
///
/// let generator = MoveGenerator::standard();
/// let mut moves = Vec::new();
/// generator.generate_moves(&position, &mut moves);
///
/// let initial = position.clone();
/// let undo = position.make_move_unchecked(moves[0], MoveRules::standard());
/// assert_eq!(position.side_to_move(), Color::White);
///
/// position.unmake_move(undo);
/// assert_eq!(position, initial);
/// ```
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Position {
    /// 各升の駒コード。番兵込みの生インデックスで引く。
    board: [PieceCode; RAW_SQUARE_COUNT],
    /// 駒がある升の集合。
    occupied: Bitboard,
    /// 対局者別の駒の集合。
    by_color: [Bitboard; COLOR_COUNT],
    /// 対局者別・駒種別の駒の集合。
    by_kind: [[Bitboard; PIECE_KIND_COUNT]; COLOR_COUNT],
    /// 手番側。
    side_to_move: Color,
    /// 直前の着手で獅子以外の駒に獅子を取られた升。先獅子(第15条)の判定に使う。
    lion_taken_by_non_lion: Option<Square>,
    /// 現局面のzobristハッシュ。着手のたびに増分更新する。
    zobrist: u64,
    /// 成り権を保留中(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)の駒がある升の集合。
    promotion_deferred: Bitboard,
    /// 成り権保留状態(promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only)のzobristハッシュ。
    rights_zobrist: u64,
}

impl Position {
    /// Returns the piece on `square`, or `None` if the square is empty.
    #[inline]
    pub fn piece_at(&self, square: Square) -> Option<PieceCode> {
        let piece = self.code_at(square);
        (!piece.is_empty()).then_some(piece)
    }

    /// 指定升の駒コードを空升も含めて返す。
    #[inline]
    pub(crate) fn code_at(&self, square: Square) -> PieceCode {
        self.board[square.raw_index()]
    }

    /// Returns the bitboard of all occupied squares on the 12×12 board.
    #[inline]
    pub const fn occupied(&self) -> Bitboard {
        self.occupied
    }

    /// Returns the bitboard of all pieces belonging to `color`.
    #[inline]
    pub const fn pieces_of(&self, color: Color) -> Bitboard {
        self.by_color[color.index()]
    }

    /// Returns the bitboard of all pieces of `kind` belonging to `color`.
    #[inline]
    pub const fn pieces_of_kind(&self, color: Color, kind: PieceKind) -> Bitboard {
        self.by_kind[color.index()][kind.index()]
    }

    /// Returns the side to move.
    #[inline]
    pub const fn side_to_move(&self) -> Color {
        self.side_to_move
    }

    // 王駒（王将・玉将・太子、第3条）。
    /// Returns the bitboard of royal pieces ([`PieceKind::King`] and [`PieceKind::CrownPrince`])
    /// belonging to `color`.
    pub fn royal_pieces(&self, color: Color) -> Bitboard {
        self.pieces_of_kind(color, PieceKind::King)
            | self.pieces_of_kind(color, PieceKind::CrownPrince)
    }

    // 獅子・角鷹・飛鷲の2段階移動による最大2升捕獲（第11条第3項・第12条第4項）。
    /// Returns up to two squares from which `mv` captures an opponent piece, in capture order.
    ///
    /// Two-step moves by a lion, horned falcon, or soaring eagle can capture on both the
    /// intermediate square (`mv.mid`) and the destination square (`mv.to`). Stationary captures
    /// (*igui*) and adjacent round-trip non-capturing moves (*jitto*) end on the mover's own
    /// origin square and therefore never report `mv.to` as a capture.
    ///
    /// # Panics
    ///
    /// Panics if `mv.from` does not contain a piece.
    pub fn captured_squares(&self, mv: Move) -> [Option<Square>; 2] {
        let enemy = self.board[mv.from.raw_index()]
            .color()
            .expect("move origin must contain a piece")
            .opposite();
        let mid = match mv.mid {
            Some(square) if self.board[square.raw_index()].color() == Some(enemy) => Some(square),
            _ => None,
        };
        let to = (self.board[mv.to.raw_index()].color() == Some(enemy)).then_some(mv.to);
        [mid, to]
    }
}

#[cfg(test)]
mod tests;
