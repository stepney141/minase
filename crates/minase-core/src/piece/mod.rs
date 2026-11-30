//! Piece kinds, player colors, and compact board piece codes.
//!
//! [`Color`] identifies the first player ([`Color::Black`]) and second player ([`Color::White`]),
//! [`PieceKind`] enumerates all 29 chu shogi piece kinds including promoted-only kinds, and
//! [`PieceCode`] packs owner, kind, and promotion status into a single byte stored on the board.

mod code;
mod color;
mod kind;

#[cfg(test)]
mod tests;

pub use code::PieceCode;
pub use color::{COLOR_COUNT, Color};
pub use kind::{PIECE_KIND_COUNT, PieceKind};
