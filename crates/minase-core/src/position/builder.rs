//! 駒の配置による局面の構築。

use super::zobrist::zobrist_keys;
use super::{Position, PositionError};
use crate::board::Square;
use crate::piece::{Color, PieceCode};
use core::fmt;

/// Error returned when constructing a [`Position`] with [`PositionBuilder`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PositionBuildError {
    /// Attempted to place a piece on a square that is already occupied.
    SquareOccupied {
        /// The occupied square.
        square: Square,
    },
    /// Attempted to place [`PieceCode::EMPTY`] or [`PieceCode::WALL`] as a board piece.
    EmptyOrWallPiece,
    /// The resulting position failed invariant validation.
    InvalidPosition(PositionError),
}

impl fmt::Display for PositionBuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "position construction failed: {self:?}")
    }
}

impl std::error::Error for PositionBuildError {}

/// Builder for assembling a [`Position`] piece by piece.
///
/// The builder checks internal representation invariants on [`Self::finish`], but does not check
/// whether the resulting position is reachable in a legal game. Positions with zero royal pieces
/// can also be constructed.
///
/// # Examples
///
/// ```
/// use minase_core::{Color, PieceCode, PieceKind, PositionBuilder, Square};
///
/// let mut builder = PositionBuilder::new(Color::Black);
/// let black_king = Square::new(5, 0).unwrap();
/// let white_king = Square::new(6, 11).unwrap();
/// builder.put(black_king, PieceCode::new(Color::Black, PieceKind::King).unwrap())?;
/// builder.put(white_king, PieceCode::new(Color::White, PieceKind::King).unwrap())?;
///
/// let position = builder.finish()?;
/// assert_eq!(position.occupied().popcount(), 2);
/// assert_eq!(position.royal_pieces(Color::Black).popcount(), 1);
/// # Ok::<(), minase_core::PositionBuildError>(())
/// ```
pub struct PositionBuilder {
    /// 構築中の局面。
    pub(super) position: Position,
}

impl PositionBuilder {
    /// Starts building from an empty 12×12 board with `side_to_move`.
    pub fn new(side_to_move: Color) -> Self {
        Self {
            position: Position::empty(side_to_move),
        }
    }

    /// Places `piece` on `square`.
    ///
    /// # Errors
    ///
    /// Returns [`PositionBuildError::EmptyOrWallPiece`] if `piece` is empty or a sentinel wall,
    /// or [`PositionBuildError::SquareOccupied`] if `square` already holds a piece.
    pub fn put(&mut self, square: Square, piece: PieceCode) -> Result<(), PositionBuildError> {
        self.position.put_piece(square, piece, zobrist_keys())
    }

    /// Marks the piece on `square` as having deferred promotion rights (under rules promotion:one-move-recovery, promotion:zone-with-entry-delay, or deferred-pawn-last-rank-only).
    ///
    /// # Errors
    ///
    /// Returns [`PositionBuildError::InvalidPosition`] wrapping
    /// [`PositionError::InvalidPromotionDeferred`] if `square` does not contain an unpromoted,
    /// promotable piece inside its owner's promotion zone.
    pub fn mark_promotion_deferred(&mut self, square: Square) -> Result<(), PositionBuildError> {
        if !self.position.promotion_deferred_is_valid(square) {
            return Err(PositionBuildError::InvalidPosition(
                PositionError::InvalidPromotionDeferred { square },
            ));
        }
        self.position.set_promotion_deferred(square, zobrist_keys());
        Ok(())
    }

    // 検査後に再計算値で上書きしないことで、増分更新の誤りを隠さず検出する。
    /// Validates all position invariants, including both Zobrist hashes, and returns the built
    /// [`Position`].
    ///
    /// [`Self::put`] incrementally updates the main Zobrist hash and
    /// [`Self::mark_promotion_deferred`] incrementally updates the deferred-promotion Zobrist
    /// hash. [`Position::validate`] verifies both hashes against full recomputation before
    /// returning the position.
    ///
    /// # Errors
    ///
    /// Returns [`PositionBuildError::InvalidPosition`] if [`Position::validate`] detects an
    /// invariant violation.
    pub fn finish(self) -> Result<Position, PositionBuildError> {
        self.position
            .validate()
            .map_err(PositionBuildError::InvalidPosition)?;
        Ok(self.position)
    }
}
