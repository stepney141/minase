//! 探索の進捗通知と完了結果。

use std::time::Duration;

use minase_core::mv::Move;

/// Condition that terminated a search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StopReason {
    /// The requested search depth was completed (or a forced outcome was proven).
    DepthCompleted,
    /// The requested node or simulation limit was reached.
    NodeLimit,
    /// Time management stopped the search at the soft limit or after evaluating a completed
    /// iteration.
    SoftLimit,
    /// The hard time limit expired during search.
    HardLimit,
    /// The caller explicitly requested termination.
    ExternalStop,
}

impl StopReason {
    /// Returns the stable lowercase identifier for this stop reason (`"depth"`, `"nodes"`,
    /// `"soft"`, `"hard"`, or `"external"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DepthCompleted => "depth",
            Self::NodeLimit => "nodes",
            Self::SoftLimit => "soft",
            Self::HardLimit => "hard",
            Self::ExternalStop => "external",
        }
    }
}

/// One ranked principal variation line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PvLine {
    /// Search depth (or variation length in PV-MCTS) of this line.
    pub depth: u32,
    /// Evaluation score from the root side-to-move's perspective, or `None` for unvisited
    /// secondary root edges in PV-MCTS.
    pub score: Option<i32>,
    /// Sequence of moves starting from the root position; the first element is the root candidate.
    pub moves: Vec<Move>,
}

/// Progress reported after the main worker completes an iteration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SearchProgress {
    /// Total node count across all workers at the time of notification (counted as in
    /// [`SearchResult::nodes`]).
    pub nodes: u64,
    /// Elapsed time since the start of the search.
    pub elapsed: Duration,
    /// Principal variations for the completed iteration, ordered from best to worst.
    pub lines: Vec<PvLine>,
}

/// Final search outcome together with metadata emitted in [`SearchEvent::Finished`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SearchCompletion {
    /// Best move, score, completed depth, and total node count.
    pub result: SearchResult,
    /// Lower-bound score from a partial iteration adopted on a hard stop, kept separate from the
    /// last completed iteration's score.
    pub partial_score: Option<i32>,
    /// Elapsed time since the start of the search.
    pub elapsed: Duration,
    /// Adopted principal variations, ordered from best to worst.
    pub lines: Vec<PvLine>,
    /// Condition that stopped the search.
    pub stop_reason: StopReason,
}

/// Progress or completion notification emitted by a background search thread.
///
/// `lines` always contains at least one [`PvLine`] ordered from best to worst, with the primary
/// variation at index `0`. When `MultiPV` is `1`, `lines` has length `1` and matches the single
/// principal variation.
///
/// In alpha-beta search, let `N` be the minimum of the configured `MultiPV` value and the number
/// of root candidates. Completed iterations report all `N` lines at the same depth in descending
/// score order; incomplete `MultiPV` iterations are discarded, and if depth 1 does not finish,
/// only the first root candidate is reported at depth `0`. For `N >= 2`, partial iteration results
/// are not adopted and the selected worker's `N` lines are returned unchanged. In PV-MCTS, up to
/// `N` ranked root variations are reported upon completion.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SearchEvent {
    /// Emitted when the main worker finishes an iterative-deepening iteration within the
    /// aspiration window.
    ///
    /// Helper workers and in-progress aspiration re-searches do not emit progress events.
    Progress {
        /// Identifier of the search that produced this event.
        search_id: u64,
        /// Total node count across the search team (counted as in [`SearchResult::nodes`]).
        nodes: u64,
        /// Elapsed time since the start of the search.
        elapsed: Duration,
        /// Completed iteration's principal variations ordered from best to worst.
        lines: Vec<PvLine>,
    },
    /// Emitted once after all search workers finish.
    ///
    /// The reported depth is at least that of the last [`Self::Progress`] event, though the chosen
    /// best move and score may differ if a helper worker's deeper result is selected. If a partial
    /// iteration result is adopted on a hard stop, `best_move` and `lines[0].moves` reflect the
    /// partial result while `score` and `depth` remain from the last completed iteration. This
    /// event is not sent if a worker panics or inference fails.
    Finished {
        /// Lower-bound score of a partial iteration adopted on a hard stop, distinct from `score`.
        partial_score: Option<i32>,
        /// Identifier of the search that produced this event.
        search_id: u64,
        /// Chosen move for the root position.
        best_move: Move,
        /// Evaluation score from the last fully completed depth.
        score: i32,
        /// Last fully completed search depth.
        depth: u32,
        /// Total node count across the search team (counted as in [`SearchResult::nodes`]).
        nodes: u64,
        /// Elapsed time since the start of the search.
        elapsed: Duration,
        /// Adopted principal variations ordered from best to worst.
        ///
        /// When a partial result is adopted, `lines[0].moves` holds the partial variation and
        /// `partial_score` holds its lower bound, while `lines[0].depth` and `lines[0].score`
        /// remain from the last completed iteration.
        lines: Vec<PvLine>,
        /// Condition that stopped the search.
        stop_reason: StopReason,
    },
}

impl SearchEvent {
    /// Returns the identifier of the search that emitted this event.
    ///
    /// Callers can match this against the active search identifier to discard late events from a
    /// previously stopped search.
    pub fn search_id(&self) -> u64 {
        match self {
            Self::Progress { search_id, .. } | Self::Finished { search_id, .. } => *search_id,
        }
    }
}

/// Summary of a completed search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SearchResult {
    /// Aggregated search counters summed across all workers upon completion.
    #[cfg(feature = "search-stats")]
    pub stats: super::SearchStats,
    /// Chosen move for the root position.
    pub best_move: Move,
    /// Evaluation score from the last fully completed iteration; unchanged if a partial result is
    /// adopted.
    pub score: i32,
    /// Last fully completed iterative-deepening depth.
    pub depth: u32,
    /// Total number of real moves applied to the board across all workers.
    ///
    /// In alpha-beta search, each move is counted immediately before it is applied in normal
    /// search or quiescence search, excluding null moves, the root position itself, and terminal
    /// captures of the opponent's last royal piece. Child positions that immediately cut off by
    /// repetition or transposition-table hit are still counted as one node because the move was
    /// applied to reach them. In PV-MCTS, this field records the total simulation count including
    /// the root evaluation.
    pub nodes: u64,
}
