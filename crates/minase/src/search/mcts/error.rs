// MCTSの入力と木の操作の失敗。

use std::fmt;

use minase_core::{GameError, GameResult, Move};

use super::tree::TreeError;

/// Errors returned when initializing or driving PV-MCTS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The input [`crate::search::SearchSnapshot`] does not carry a [`minase_core::Game`] for
    /// path replay.
    MissingGame,
    /// [`minase_core::Game::play`] rejected a move along a selected tree path.
    Replay {
        /// Move sequence from the root to the selected leaf.
        path: Vec<Move>,
        /// One-based ply index of the rejected move.
        ply: usize,
        /// Underlying [`GameError`] returned by game adjudication.
        source: GameError,
    },
    /// The game reached a terminal state before the end of the selected path.
    PrematureTerminal {
        /// Move sequence from the root to the selected leaf.
        path: Vec<Move>,
        /// One-based ply index where the game ended.
        ply: usize,
        /// Adjudicated game result at `ply`.
        result: GameResult,
    },
    /// No neural-network evaluator has been prepared.
    MissingEvaluator,
    /// The channel to the inference worker disconnected.
    InferenceDisconnected,
    /// A depth limit was requested, which PV-MCTS does not support.
    DepthLimitUnsupported,
    /// The `cp_per_logit` win-probability scale was not finite and positive.
    InvalidScale,
    /// An underlying [`super::tree::Tree`] operation violated its contract or exhausted capacity.
    Tree(TreeError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingGame => f.write_str("MCTS requires a snapshot from a game"),
            Self::Replay { path, ply, source } => {
                write!(
                    f,
                    "MCTS replay failed at ply {ply} on path {path:?}: {source}"
                )
            }
            Self::PrematureTerminal { path, ply, result } => {
                write!(
                    f,
                    "MCTS path {path:?} finished before its leaf at ply {ply}: {result:?}"
                )
            }
            Self::MissingEvaluator => f.write_str("MCTS requires isready before go"),
            Self::InferenceDisconnected => f.write_str("MCTS inference worker disconnected"),
            Self::DepthLimitUnsupported => f.write_str("MCTS does not support a depth limit"),
            Self::InvalidScale => f.write_str("MCTS cp_per_logit must be finite and positive"),
            Self::Tree(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Tree(error) => Some(error),
            Self::Replay { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<TreeError> for Error {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
