//! Search-algorithm-independent inputs, outputs, execution handles, and score constants.
//!
//! [`Searcher`] owns algorithm-specific state and options and transfers ownership to and from
//! [`SearchHandle`] while an asynchronous search is running. [`SearchLimits`],
//! [`SearchSnapshot`], and [`SearchEvent`] are shared across search algorithms.
//!
//! Alpha-beta search lives in [`alphabeta`], and synchronous entry points [`search()`] and
//! [`search_on_current_thread()`] execute alpha-beta search using caller-managed
//! [`TranspositionTable`] and [`HistoryTables`] instances. [`mate_in_three`] detects forced
//! check-only wins within three plies using rule adjudication without depending on any search
//! algorithm or evaluation function. [`mate`] provides a reusable check-only solver with
//! proof and disproof verification. USI `go mate` uses that solver in both threaded and
//! single-threaded sessions.
//! Policy-value Monte Carlo tree search (`mcts`) is available when the `native` Cargo feature
//! is enabled.
//!
//! # Example
//!
//! Run a one-ply synchronous alpha-beta search from the initial chu shogi position with a minimal
//! in-memory NNUE network:
//!
//! ```
//! use minase::eval::nnue::input::FeatureSet;
//! use minase::eval::nnue::{LayerStackNetwork, LayerStackParameters, Network};
//! use minase::search::{
//!     DEFAULT_THREADS, HistoryTables, SearchLimits, SearchSnapshot, TranspositionTable, search,
//! };
//! use minase_core::{Game, Rules};
//!
//! let features = FeatureSet::A.spec().piece_inputs();
//! let width = 2;
//! let nnue = Network::LayerStack(LayerStackNetwork::new(LayerStackParameters {
//!     width,
//!     fv_scale: 16,
//!     ft_biases: vec![0; width],
//!     ft_weights: vec![0; features * width],
//!     psqt_bias: 0,
//!     psqt_weights: vec![0; features],
//!     l1_biases: vec![0; 16],
//!     l1_weights: vec![0; 16 * width],
//!     l2_biases: vec![0; 32],
//!     l2_weights: vec![0; 32 * 30],
//!     output_bias: 0,
//!     output_weights: vec![0; 32],
//! })?);
//!
//! let game = Game::new(Rules::JCSA);
//! let snapshot = SearchSnapshot::from_game(&game)?;
//! let limits = SearchLimits::new(Some(1), None, None, None)?;
//! let mut tt = TranspositionTable::new(1)?;
//! let mut histories = HistoryTables::new(DEFAULT_THREADS);
//!
//! let result = search(
//!     &nnue,
//!     &snapshot,
//!     &limits,
//!     DEFAULT_THREADS,
//!     &mut tt,
//!     &mut histories,
//! )?;
//! assert!(snapshot.root_moves().contains(&result.best_move));
//! assert_eq!(result.depth, 1);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// αβ探索と時間配分の係数表は `params` に、MCTSの係数表は `mcts::params` に置き、マクロは共有する。
// 持ち時間の配分は `budget` に置く。

pub mod alphabeta;
mod budget;
mod clock;
mod error;
mod events;
mod handle;
#[cfg(test)]
pub(crate) mod history_test_support;
#[cfg(feature = "native")]
mod inference;
mod limits;
pub mod mate;
pub mod mate_in_three;
#[cfg(feature = "native")]
pub mod mcts;
pub(crate) mod params;
mod searcher;
mod snapshot;
#[cfg(feature = "search-stats")]
mod stats;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(any(test, feature = "test-util"))]
mod test_util;
#[cfg(feature = "search-stats")]
pub use stats::SearchStats;

pub use alphabeta::history::HistoryTables;
pub(crate) use alphabeta::tt::{Bound, Hit};
pub use alphabeta::tt::{
    DEFAULT_SIZE_MB as DEFAULT_TT_SIZE_MB, TranspositionTable, TranspositionTableError,
};
pub(crate) use clock::MonotonicClock;
pub use clock::SearchClock;
pub use error::SearchError;
pub use events::{PvLine, SearchCompletion, SearchEvent, SearchProgress, SearchResult, StopReason};
pub use handle::{
    CurrentThreadSearchControl, SearchHandle, SearchJoinError, search, search_on_current_thread,
};
#[cfg(feature = "native")]
pub use inference::EvaluationError;
pub use limits::{ClockLimits, SearchLimits};
pub use searcher::{
    PrepareError, SearchOption, SearchOptionKind, SearchOptionValue, Searcher, SetOptionError,
    StartError, StartFailure,
};
pub use snapshot::{SearchRepetition, SearchSnapshot};

use core::num::NonZeroUsize;

// 根拠は `docs/adr/encode-the-zero-policy-as-249-planes-per-from-square.md` にある。
/// Upper bound on the `MultiPV` setting.
///
/// The mapping from legal moves to neural-network policy indices is injective, so no legal
/// position has more than 35,856 legal moves.
pub const MULTI_PV_LIMIT: usize = 35_856;

/// Base score for a forced win or loss by capturing the opponent's last royal piece or leaving no
/// legal moves.
///
/// A win is scored as `MATE - d` and a loss as `-(MATE - d)`, where `d` is the number of plies
/// from the search root to game end, including the final royal capture.
pub const MATE: i32 = 30_000;

/// Maximum search depth in plies.
pub const MAX_PLY: u32 = 256;

/// Score magnitude threshold separating mate scores from non-mate scores.
///
/// Scores with `score.abs() >= MATE_THRESHOLD` belong to the mate band. Static evaluations stay
/// strictly below this threshold, and transposition-table scores remain within `i16` after
/// mate-distance normalization.
pub const MATE_THRESHOLD: i32 = MATE - MAX_PLY as i32;

/// Base score for path-dependent repetition wins and losses.
///
/// A repetition win is scored as `REPETITION_WIN - ply` and a repetition loss as
/// `-(REPETITION_WIN - ply)`. This band represents attacking-side losses under fourfold
/// repetition (`repetition:fourfold-draw`) and losses when all legal moves are forbidden by repetition rules (`repetition:forbid-any` and
/// `repetition:forbid-fourth`). Because these outcomes depend on game history and search path, the transposition table
/// neither adjusts their ply distance nor uses them for cutoffs. Normal NNUE evaluations are
/// clamped to `±28,999` and never reach this band.
pub const REPETITION_WIN: i32 = MATE_THRESHOLD - 1;

/// Lower magnitude bound of the path-dependent repetition win/loss band.
///
/// Scores with `REPETITION_BAND_START <= score.abs() < MATE_THRESHOLD` follow the semantics
/// documented on [`REPETITION_WIN`].
pub const REPETITION_BAND_START: i32 = REPETITION_WIN - MAX_PLY as i32;

const _: () = assert!(crate::eval::nnue::EVALUATION_LIMIT < REPETITION_BAND_START);
const _: () = assert!(REPETITION_BAND_START < MATE_THRESHOLD);

/// 評価値が、経路に依存する反復の勝敗の専用の帯にあるかを返す。
pub(crate) fn in_repetition_band(score: i32) -> bool {
    (REPETITION_BAND_START..MATE_THRESHOLD).contains(&score.abs())
}

/// Default evaluation score representing a neutral draw.
pub const DRAW_SCORE: i32 = 0;

// chu-shogi.md 第31条 repetition:fourfold-draw の引き分けの値の上限。
/// Maximum absolute value allowed for the draw score under fourfold repetition (`repetition:fourfold-draw`).
///
/// This bound matches the static evaluation output range (`±28,999`), keeping configured draw
/// scores strictly below both [`REPETITION_BAND_START`] and [`MATE_THRESHOLD`]. See
/// [the chu shogi rule book](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md)
/// for the repetition adjudication rules.
pub const DRAW_VALUE_LIMIT: i32 = crate::eval::nnue::EVALUATION_LIMIT;

const _: () = assert!(DRAW_VALUE_LIMIT < REPETITION_BAND_START);

// 判断の理由は `docs/adr/keep-default-threads-at-one.md` にある。
/// Default number of search worker threads (`1`).
///
/// The engine does not scale thread count automatically to available CPU cores; callers opt into
/// parallel search explicitly.
pub const DEFAULT_THREADS: NonZeroUsize = NonZeroUsize::new(1).unwrap();

#[cfg(all(test, feature = "native"))]
mod tests {
    const _: () = assert!(super::MULTI_PV_LIMIT == crate::nn::POLICY_SIZE);
}
