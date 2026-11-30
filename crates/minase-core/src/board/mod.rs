//! Squares, compass directions, and bitboards for the 12×12 chu shogi board.
//!
//! Coordinates use 0-based internal indices `(file, rank)` in `0..12`:
//!
//! - `file` increases from west to east (left to right from [`Color::Black`](crate::Color::Black)'s
//!   perspective), corresponding to USI files `12` down to `1`.
//! - `rank` increases from south to north, starting at rank `0` on
//!   [`Color::Black`](crate::Color::Black)'s home edge and ending at rank `11` on
//!   [`Color::White`](crate::Color::White)'s home edge, corresponding to USI ranks `l` up to `a`.
//!
//! See [`Square`] for coordinate conversions, [`Direction`] for the eight absolute compass
//! directions, and [`Bitboard`] for compact square sets.

mod bitboard;
mod direction;
mod square;

pub use bitboard::{Bitboard, SquareIter};
pub use direction::{DIRECTION_COUNT, Direction, step_square};
pub use square::{
    BOARD_FILES, BOARD_RANKS, BOARD_SQUARE_COUNT, RAW_SQUARE_COUNT, Square, SquareRange,
};
