use std::fmt;

use super::MAX_PLY;

/// The requested transposition table could not be created.
///
/// See [`MateSolver::new`](super::MateSolver::new) for examples of invalid capacities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateSolverError {
    /// The requested capacity was zero MiB.
    Empty,
    /// Converting the capacity from MiB to bytes overflowed `usize`.
    SizeOverflow,
    /// Reserving the backing storage failed.
    AllocationFailed,
}

/// Describes the capacity or allocation problem for a human reader.
impl fmt::Display for MateSolverError {
    /// Formats the error without discarding its typed classification.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "mate transposition table capacity must be at least 1 MiB",
            Self::SizeOverflow => "mate transposition table capacity overflowed in bytes",
            Self::AllocationFailed => "mate transposition table allocation failed",
        })
    }
}

/// Allows construction errors to be returned through the standard error interface.
impl std::error::Error for MateSolverError {}

/// The supplied game or ply limit does not meet the solver's preconditions.
///
/// See [`MateSolver::solve`](super::MateSolver::solve) for an example of an invalid ply limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateSolveError {
    /// The requested maximum ply exceeds [`MAX_PLY`].
    MaxPlyExceeded {
        /// The requested limit, counting moves by both sides.
        max_ply: u32,
    },
    /// The input game is already over.
    GameOver,
    /// The defending side does not have exactly one royal piece.
    InvalidDefenderRoyals {
        /// The number of defending royal pieces at the root.
        count: u32,
    },
    /// The side to move has no royal piece.
    NoAttackerRoyal,
    /// The side to move has no legal move under the rules and history of this game.
    NoLegalMoves,
}

/// Describes the failed precondition for a human reader.
impl fmt::Display for MateSolveError {
    /// Formats the error, including the rejected ply limit or royal count when applicable.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaxPlyExceeded { max_ply } => {
                write!(
                    formatter,
                    "mate search ply limit {max_ply} exceeds {MAX_PLY}"
                )
            }
            Self::GameOver => formatter.write_str("mate search requires an ongoing game"),
            Self::InvalidDefenderRoyals { count } => write!(
                formatter,
                "mate search requires exactly one defending royal, found {count}"
            ),
            Self::NoAttackerRoyal => {
                formatter.write_str("mate search requires at least one attacking royal")
            }
            Self::NoLegalMoves => {
                formatter.write_str("mate search requires a legal attacking move")
            }
        }
    }
}

/// Allows precondition errors to be returned through the standard error interface.
impl std::error::Error for MateSolveError {}
