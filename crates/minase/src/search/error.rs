//! 探索入力と初期化のエラー。

use core::fmt;

use crate::search::{DRAW_VALUE_LIMIT, MAX_PLY, MULTI_PV_LIMIT};

/// Reasons why search inputs or synchronous search initialization failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchError {
    /// The NNUE network does not support the root position's royal piece configuration.
    UnsupportedRoot(crate::eval::nnue::input::AnchorError),
    /// No stopping condition was supplied for a finite search.
    MissingLimit,
    /// The requested depth is outside `1..=MAX_PLY` (see [`MAX_PLY`]).
    InvalidDepth {
        /// Requested depth value.
        depth: u32,
    },
    /// The configured draw value is outside `-DRAW_VALUE_LIMIT..=DRAW_VALUE_LIMIT`
    /// (see [`DRAW_VALUE_LIMIT`]).
    InvalidDrawValue {
        /// Requested draw value in centipawns.
        value: i32,
    },
    /// The `MultiPV` setting is outside `1..=MULTI_PV_LIMIT` (see [`MULTI_PV_LIMIT`]).
    InvalidMultiPv {
        /// Requested number of principal variations.
        value: usize,
    },
    /// The node limit was zero.
    ZeroNodeLimit,
    /// The fixed move time was 0 ms.
    ZeroMoveTime,
    /// Remaining time, increment, and byoyomi were all 0 ms.
    EmptyClock,
    /// A clock without byoyomi and without a fixed move time omitted the opponent's remaining
    /// time.
    MissingOpponentClock,
    /// The root position has no legal moves to search.
    NoLegalMoves,
    /// The supplied game has already finished.
    FinishedGame,
    /// An infinite limit was passed to a synchronous search entry point.
    InfiniteSynchronousSearch,
}

impl fmt::Display for SearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedRoot(error) => error.fmt(formatter),
            Self::MissingLimit => formatter.write_str("search requires at least one limit"),
            Self::InvalidDepth { depth } => write!(
                formatter,
                "search depth must be between 1 and {MAX_PLY}, got {depth}"
            ),
            Self::InvalidDrawValue { value } => write!(
                formatter,
                "draw value {value} is outside -{DRAW_VALUE_LIMIT}..={DRAW_VALUE_LIMIT}"
            ),
            Self::InvalidMultiPv { value } => write!(
                formatter,
                "MultiPV must be between 1 and {MULTI_PV_LIMIT}, got {value}"
            ),
            Self::ZeroNodeLimit => formatter.write_str("search node limit must be non-zero"),
            Self::ZeroMoveTime => formatter.write_str("search movetime must be non-zero"),
            Self::EmptyClock => formatter.write_str("search clock must contain non-zero time"),
            Self::MissingOpponentClock => formatter
                .write_str("search clock without byoyomi requires the opponent's remaining time"),
            Self::NoLegalMoves => formatter.write_str("search requires at least one legal move"),
            Self::FinishedGame => formatter.write_str("search requires an ongoing game"),
            Self::InfiniteSynchronousSearch => {
                formatter.write_str("synchronous search cannot use an infinite limit")
            }
        }
    }
}

impl std::error::Error for SearchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::UnsupportedRoot(error) => Some(error),
            _ => None,
        }
    }
}
