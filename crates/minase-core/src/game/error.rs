//! 着手または対局操作が受理されなかった原因。

use core::fmt;

use crate::movegen::IllegalMove;
use crate::mv::Move;

/// Reason why [`Game::play`](super::Game::play) rejected a move as illegal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IllegalMoveCause {
    /// The move violates piece movement, promotion rules, or lion capture restrictions.
    Movement,
    // 根拠: chu-shogi.md 第31条。
    /// The move is forbidden by repetition rule repetition:forbid-any or repetition:forbid-fourth.
    Repetition,
}

impl fmt::Display for IllegalMoveCause {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Movement => formatter.write_str("illegal movement"),
            Self::Repetition => formatter.write_str("forbidden repetition"),
        }
    }
}

impl std::error::Error for IllegalMoveCause {}

/// Error returned when a move or game action is rejected by [`Game`](super::Game).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameError {
    // 根拠: chu-shogi.md 第26条第12項。
    /// The game has already finished.
    GameAlreadyOver,
    // 根拠: chu-shogi.md 第26条。
    /// The submitted move is illegal.
    IllegalMove {
        /// The rejected move.
        mv: Move,
        /// The reason why the move was rejected.
        cause: IllegalMoveCause,
    },
}

impl fmt::Display for GameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GameAlreadyOver => formatter.write_str("the game is already over"),
            Self::IllegalMove {
                mv,
                cause: IllegalMoveCause::Movement,
            } => IllegalMove(*mv).fmt(formatter),
            Self::IllegalMove {
                mv,
                cause: IllegalMoveCause::Repetition,
            } => write!(formatter, "the move is forbidden by repetition: {mv:?}"),
        }
    }
}

impl std::error::Error for GameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::IllegalMove { cause, .. } => Some(cause),
            Self::GameAlreadyOver => None,
        }
    }
}

impl From<IllegalMove> for GameError {
    fn from(IllegalMove(mv): IllegalMove) -> Self {
        Self::IllegalMove {
            mv,
            cause: IllegalMoveCause::Movement,
        }
    }
}
