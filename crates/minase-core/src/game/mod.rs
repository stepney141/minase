//! Game progression, history-dependent move validation, and terminal adjudication.
//!
//! [`Game`] owns the full referee state (current [`Position`](crate::Position), complete
//! [`Rules`](crate::Rules), repetition history, piece-exhaustion grace state, ply count, and
//! final [`GameResult`]), enforcing repetition rules (repetition:fourfold-draw to repetition:forbid-fourth) and bare-king or piece-exhaustion
//! adjudication while keeping [`Position`](crate::Position) and
//! [`MoveGenerator`](crate::MoveGenerator) history-free.

// `adjudication` は chu-shogi.md 第25条や第32条exhaustion:immediate-bare-kingの「裁定」に対応する名前である。
// 終局裁定の `adjudication` と反復の `repetition` は、審判 `Game` の内部で使う子モジュールである。

mod adjudication;
mod error;
mod referee;
mod repetition;
mod result;
mod root_repetition;

pub use error::{GameError, IllegalMoveCause};
pub use referee::{Game, GameUndo};
pub use repetition::{move_was_attacking, repetition_key};
pub use result::{DrawReason, GameResult, GameStatus, WinReason};
pub use root_repetition::RepetitionRootMoves;

#[cfg(test)]
mod tests;
