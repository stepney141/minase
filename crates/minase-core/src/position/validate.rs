//! 局面の不変条件の検査。

use super::Position;
use crate::board::{Bitboard, RAW_SQUARE_COUNT, Square};
use crate::piece::{Color, PieceKind};
use core::fmt;

/// Invalid position state detected by a [`Position`] operation or [`Position::validate`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PositionError {
    /// The lion-capture square is occupied by a piece belonging to the side to move.
    InvalidLionCapture {
        /// The invalid lion-capture square.
        square: Square,
    },
    /// A sentinel padding slot in the board array holds a value other than [`PieceCode::WALL`](crate::PieceCode::WALL).
    PaddingIsNotWall {
        /// The raw board byte found in the padding slot.
        raw: u8,
    },
    /// A valid 12×12 board square holds [`PieceCode::WALL`](crate::PieceCode::WALL).
    ValidSquareIsWall {
        /// The affected board square.
        square: Square,
    },
    /// A non-empty board square holds a piece code whose color or kind cannot be decoded.
    InvalidPieceCode {
        /// The affected board square.
        square: Square,
    },
    /// The board array and the occupied bitboard disagree on whether a square is occupied.
    OccupancyMismatch {
        /// The affected board square.
        square: Square,
    },
    /// The per-color bitboards for Black and White overlap.
    ColorOverlap,
    /// A per-color bitboard disagrees with occupancy or is not a disjoint union of its per-kind bitboards.
    ColorAggregateMismatch {
        /// The color whose aggregate bitboard is inconsistent.
        color: Color,
    },
    /// A piece on the board is missing from its corresponding per-color, per-kind bitboard.
    KindMismatch {
        /// The affected board square.
        square: Square,
        /// The color of the piece on `square`.
        color: Color,
        /// The kind of the piece on `square`.
        kind: PieceKind,
    },
    /// One or more padding bits outside the 12×12 board are set in an internal bitboard.
    PaddingBitSet,
    /// A bit is set in the deferred promotion set for a square without an eligible piece.
    InvalidPromotionDeferred {
        /// The ineligible square.
        square: Square,
    },
    /// The incremental main Zobrist hash does not match the value recomputed from the board,
    /// side to move, and lion capture trigger.
    ZobristMismatch,
    /// The incremental deferred-promotion Zobrist hash does not match the value recomputed from
    /// the deferred promotion bitboard.
    RightsZobristMismatch,
}

impl fmt::Display for PositionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLionCapture { square } => write!(
                formatter,
                "invalid lion-capture square occupied by the side to move: {square:?}"
            ),
            _ => write!(formatter, "position invariant failed: {self:?}"),
        }
    }
}

impl std::error::Error for PositionError {}

impl Position {
    /// Validates internal representation invariants across the board array, bitboard aggregates,
    /// deferred promotion flags, and both Zobrist hashes.
    /// Each per-color bitboard must be the disjoint union of its per-kind bitboards.
    /// The lion-capture square must not contain a piece belonging to the side to move.
    ///
    /// Both the main Zobrist hash (board, side to move, and lion capture trigger) and the
    /// deferred-promotion Zobrist hash are recomputed from scratch and compared against the
    /// incrementally maintained values.
    ///
    /// # Errors
    ///
    /// Returns the first [`PositionError`] variant describing any detected inconsistency.
    pub fn validate(&self) -> Result<(), PositionError> {
        if let Some(square) = self.lion_capture_square()
            && self.by_color[self.side_to_move().index()].contains(square)
        {
            return Err(PositionError::InvalidLionCapture { square });
        }

        let union = self.by_color[0] | self.by_color[1];
        if union != self.occupied {
            return Err(PositionError::ColorAggregateMismatch {
                color: Color::Black,
            });
        }
        if self.by_color[0].intersects(self.by_color[1]) {
            return Err(PositionError::ColorOverlap);
        }

        for color in Color::ALL {
            let mut kinds = Bitboard::EMPTY;
            for kind in PieceKind::ALL {
                let squares = self.by_kind[color.index()][kind.index()];
                if kinds.intersects(squares) {
                    return Err(PositionError::ColorAggregateMismatch { color });
                }
                kinds |= squares;
            }
            if kinds != self.by_color[color.index()] {
                return Err(PositionError::ColorAggregateMismatch { color });
            }
        }

        for raw in 0..RAW_SQUARE_COUNT {
            match Square::from_raw(raw as u8) {
                None => {
                    if !self.board[raw].is_wall() {
                        return Err(PositionError::PaddingIsNotWall { raw: raw as u8 });
                    }
                }
                Some(square) => {
                    let piece = self.board[raw];
                    if piece.is_wall() {
                        return Err(PositionError::ValidSquareIsWall { square });
                    }
                    if piece.is_empty() {
                        if self.occupied.contains(square) {
                            return Err(PositionError::OccupancyMismatch { square });
                        }
                    } else {
                        let color = piece
                            .color()
                            .ok_or(PositionError::InvalidPieceCode { square })?;
                        let kind = piece
                            .kind()
                            .ok_or(PositionError::InvalidPieceCode { square })?;
                        if !self.occupied.contains(square) {
                            return Err(PositionError::OccupancyMismatch { square });
                        }
                        if !self.by_kind[color.index()][kind.index()].contains(square) {
                            return Err(PositionError::KindMismatch {
                                square,
                                color,
                                kind,
                            });
                        }
                    }
                }
            }
        }

        let padding_mask = [!Bitboard::VALID_WORD; 3];
        let has_padding = |board: Bitboard| {
            board
                .words()
                .iter()
                .zip(padding_mask)
                .any(|(word, mask)| word & mask != 0)
        };
        if has_padding(self.occupied)
            || self.by_color.into_iter().any(has_padding)
            || self.by_kind.into_iter().flatten().any(has_padding)
            || has_padding(self.promotion_deferred)
        {
            return Err(PositionError::PaddingBitSet);
        }
        for square in self.promotion_deferred {
            if !self.promotion_deferred_is_valid(square) {
                return Err(PositionError::InvalidPromotionDeferred { square });
            }
        }
        if self.zobrist != self.recompute_zobrist() {
            return Err(PositionError::ZobristMismatch);
        }
        if self.rights_zobrist != self.recompute_rights_zobrist() {
            return Err(PositionError::RightsZobristMismatch);
        }
        Ok(())
    }
}
