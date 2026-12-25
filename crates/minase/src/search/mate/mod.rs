//! Check-only mate search for chu shogi.
//!
//! The attacker is the side to move. The defender must start with one or two royal pieces.
//! The attacker may give check or capture all remaining defending royals; the defender may
//! play any legal reply. A move gives check if it allows the attacker to capture all
//! remaining defending royals in a single move from the resulting position.
//! A verified no-mate result rules out a forced win only under that restriction.
//!
//! Use the verified status when acting on a result. The core's status is based on an
//! approximation of the mate-search rules and may differ from the verified status.
//!
//! Choose a [`MateGoal`] to control how much the solver establishes:
//!
//! - [`MateGoal::Any`] stops after verifying one mate or a disproof. For a mate, it
//!   returns the longest branch of that proof without determining the shortest mate length.
//! - [`MateGoal::Shortest`] seeks to prove the shortest mate length by ruling out
//!   shorter mates, then restores a principal line on which the attacker mates as
//!   quickly as possible and the defender delays mate as long as possible. The length
//!   counts both sides' moves up to and including the move on which the referee
//!   adjudicates the attacker's win.
//! - [`MateGoal::ShortestAndCooks`] also checks for alternative mating moves (cooks)
//!   on the attacker's turns along that principal line.
//!
//! Regardless of the goal, a verified mate retains the latest accepted upper-bound line
//! ([`MateResult::upper_bound_moves`]) and its length ([`MateResult::upper_bound`]).
//! When replies on the defender's last turn are equally long, the upper-bound line
//! prefers a reply that prevents the attacker from capturing all remaining defending
//! royals on the next move. [`MateResult::moves`] returns the principal line if restored,
//! or the upper-bound line otherwise. With either shortest-mate goal, the progress
//! callback reports accepted stages through [`MateProgress::stage`].
//!
//! A cook search uses [`MateCookScope`] to set its scope. [`MateCook::None`] rules out
//! cooks only along the returned principal line and within that scope. It does not rule
//! out mates longer than `N + extra_plies` from the root (where `N` is the shortest mate
//! length), cooks after other equally long defensive replies, or immediate wins on the
//! final attacking turn that were excluded by the scope. In a one-ply mate, alternative
//! final moves always count.
//!
//! The solver does not require an evaluation function or the `native` Cargo feature.
//!
//! The core uses depth-first proof-number search, then a referee verifies its claims.
//! Search starts from a position and [`MateRules`], without applying terminal adjudication
//! to the starting position. Earlier game history and the game's repetition rule do not apply.
//! A legal move by either side that recreates a position on the current line, including the
//! starting position, ends that line as the attacker's failure. Positions must match in board
//! layout, side to move, lion-capture restriction, and deferred promotion rights.
//! The recurrence rule applies to moves played on the line, not to hypothetical replies
//! examined when adjudicating checkmate.
//!
//! Verification can reuse disproofs that do not depend on a return to a position above the
//! recorded node. It can also reuse a verified mate subtree when the position matches exactly
//! and the recorded length fits in the remaining plies. Verified lower bounds are shared
//! across shortest-length searches, principal-line restoration, and cook checking. The
//! shortest-length stage starts a new transposition-table generation seeded with verified
//! mate bounds.
//! The core, verification, and any re-searches share one visit budget.
//!
//! # Example
//!
//! Reuse the solver to verify a royal capture, rule out a mate between distant kings,
//! and check the capture position for the shortest mate and alternative attacks:
//!
//! ```
//! use std::num::NonZeroU32;
//! use std::sync::atomic::AtomicBool;
//! use minase::search::mate::{
//!     MateCook, MateCookScope, MateGoal, MateMainLine, MateRules, MateShortest, MateSolver,
//!     MateStatus, ZeroClock,
//! };
//! use minase_core::{Rules, notation::sfen::parse_extended_sfen};
//!
//! let rules = MateRules::from(Rules::LISHOGI);
//! let position = |sfen| {
//!     parse_extended_sfen(sfen, rules.moves).unwrap().restore_position().unwrap()
//! };
//! let capture = position("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
//! let distant_kings = position("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1");
//! let mut solver = MateSolver::new(1)?;
//! let stop = AtomicBool::new(false);
//! let result = solver.solve(&capture, rules, MateGoal::Any, 100, NonZeroU32::MIN, &stop, &ZeroClock)?;
//! assert_eq!(result.verified_status(), MateStatus::Mate);
//! assert_eq!(result.upper_bound(), Some(1));
//! assert_eq!(result.upper_bound_moves(), Some(result.moves()));
//!
//! let result = solver.solve(
//!     &distant_kings, rules, MateGoal::Any, 100, NonZeroU32::MIN, &stop, &ZeroClock,
//! )?;
//! assert_eq!(result.verified_status(), MateStatus::NoMate);
//! assert!(result.moves().is_empty());
//!
//! let result = solver.solve(
//!     &capture, rules, MateGoal::Shortest, 100, NonZeroU32::MIN, &stop, &ZeroClock,
//! )?;
//! assert_eq!(result.shortest(), MateShortest::Exact(1));
//! assert_eq!(result.main_line(), MateMainLine::Restored);
//!
//! let goal = MateGoal::ShortestAndCooks(MateCookScope {
//!     extra_plies: 0,
//!     count_final_move: false,
//! });
//! let result = solver.solve(&capture, rules, goal, 100, NonZeroU32::MIN, &stop, &ZeroClock)?;
//! // The rook can capture with or without promotion, so this one-ply mate has a cook.
//! assert!(matches!(result.cook(), MateCook::Found(_)));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// Design decisions:
// docs/adr/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins-excluding-attacking-moves-that-return-along-the-path.md
// docs/adr/generate-checking-moves-by-royal-dependency-filter-and-reject-tree-altering-df-pn-variants.md
// docs/adr/track-diagram-relative-depths-in-the-mate-core-path-table-and-store-disproofs-whose-returns-close-at-or-below-the-node.md
// docs/adr/keep-mate-bounds-in-one-solved-slot-and-share-one-work-estimate-per-position-in-a-four-way-16-byte-table.md
// docs/adr/verify-mate-trees-in-height-order-with-one-move-immediate-capture-frames-and-three-sixteenths-subtree-reuse-by-exact-position-and-remaining-plies.md
// docs/adr/pass-returning-moves-in-mate-disproof-verification-and-share-verified-lower-bounds-that-do-not-depend-on-shallower-returns-across-stages.md
// docs/adr/adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md
// docs/adr/take-the-diagram-position-and-mate-rules-without-a-repetition-rule-in-the-mate-search-api.md
// docs/adr/expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md
// docs/adr/determine-shortest-mate-and-cooks-with-bounded-df-pn-verified-upper-bound-handoff-stepwise-restoration-and-shared-lower-bounds-under-recurrence-as-the-attackers-failure.md
// docs/adr/restore-principal-mate-lines-from-recorded-defending-replies-and-the-records-of-the-latest-proof-verification.md
// docs/adr/do-not-prove-shortest-mates-by-defence-sets-for-each-alternative-check.md
// docs/adr/reuse-the-royal-capture-witness-in-the-mate-core-and-in-verifier-advice-undo-moves-and-keep-reuse-records-uncompressed.md
mod dfpn;
mod error;
mod lower_bound;
mod packed;
mod referee;
mod reuse;
mod tt;
mod verifier;

pub use error::{MateSolveError, MateSolverError};
pub use referee::MateRules;

use std::borrow::Cow;
use std::num::NonZeroU32;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use minase_core::movegen::CheckContext;
use minase_core::{Color, GameResult, Move, MoveGenerator, Position};

use crate::search::alphabeta::royal::captures_last_royal;

use super::SearchClock;
use dfpn::Dfpn;
use lower_bound::LowerBoundTable;
use referee::{MateReferee, Status};
use reuse::{Lookup, ReuseTable};
use tt::{Entry, Table, search_key};
use verifier::{
    Advice, Claim, DisproofLine, Research, Verification, VerifyClaim, VerifyRequest, VerifyTables,
    Work, priority, verify,
};

/// The largest ply limit accepted by the mate solver, counting moves by either side from the root.
pub const MAX_PLY: u32 = 8_192;

/// A search clock that always reports zero elapsed time.
///
/// Use it when the caller does not need timing information.
///
/// ```
/// use std::time::Duration;
/// use minase::search::{SearchClock, mate::ZeroClock};
///
/// assert_eq!(ZeroClock.elapsed(), Duration::ZERO);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZeroClock;

/// Provides a clock without accessing a system timer.
impl SearchClock for ZeroClock {
    /// Returns [`Duration::ZERO`].
    fn elapsed(&self) -> Duration {
        Duration::ZERO
    }
}

/// What a mate search should establish before returning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MateGoal {
    /// Stop after verifying one mate or disproof. For a mate, return the longest branch of
    /// the verified proof without determining the shortest mate length.
    #[default]
    Any,
    /// Determine the shortest mate length in plies and restore the principal line.
    Shortest,
    /// Determine the shortest mate and its principal line, then look for an alternative attack.
    ShortestAndCooks(MateCookScope),
}

/// The scope of a cook search along the restored principal mate line.
///
/// An alternative shares the principal line up to its first different move. A return
/// to any position already seen on that line's shared prefix or its new continuation
/// is a failure for the attacker, even within the extra plies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MateCookScope {
    /// Additional plies to allow beyond the shortest mate length.
    pub extra_plies: u8,
    /// Count alternative moves that win immediately on the final attacking turn.
    /// Such moves always count when the shortest mate length is one ply.
    pub count_final_move: bool,
}

/// How far the solver got in determining a verified cook's length and line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateCookLine {
    /// The length is exact and the line is optimal from the position after the alternative move.
    Restored,
    /// The length is exact, but the line comes from the latest verified proof.
    ExactLengthUpperBoundLine(MateReason),
    /// The length and line come from the latest verified proof; a shorter cook may exist.
    UpperBound(MateReason),
}

/// A verified alternative attack diverging from the restored principal mate line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateCookFound {
    limit: u32,
    final_move_counted: bool,
    ply: u32,
    line_status: MateCookLine,
    moves: Vec<Move>,
}

impl MateCookFound {
    /// Returns the shortest mate length plus the requested extra plies.
    pub fn limit(&self) -> u32 {
        self.limit
    }

    /// Returns whether alternative immediate wins on the final attacking turn were counted.
    pub fn final_move_counted(&self) -> bool {
        self.final_move_counted
    }

    /// Returns the number of shared plies before the alternative move.
    pub fn ply(&self) -> u32 {
        self.ply
    }

    /// Returns the attacking move at the divergence from the principal line.
    pub fn alternative(&self) -> Move {
        self.moves[self.ply as usize]
    }

    /// Returns the number of plies in the cook line, including the shared prefix.
    pub fn plies(&self) -> u32 {
        self.moves.len() as u32
    }

    /// Returns whether the length and line were established as optimal for this branch.
    pub fn line_status(&self) -> MateCookLine {
        self.line_status
    }

    /// Returns the verified cook line, including the shared prefix from the original root.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }
}

/// The result of checking the attacking turns on the restored principal mate line for cooks.
///
/// The result does not cover alternative defensive replies, wins beyond the requested
/// limit, or immediate final moves excluded by the scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MateCook {
    /// The goal did not request cooks, or no verified mate was accepted.
    NotRequested,
    /// An alternative mate was verified within the requested scope.
    Found(MateCookFound),
    /// All alternative mates within the requested scope were ruled out.
    None {
        /// The shortest mate length plus the requested extra plies.
        limit: u32,
        /// Whether alternative immediate wins on the final attacking turn were counted.
        final_move_counted: bool,
    },
    /// The principal line was restored, but the cook search did not reach a conclusion.
    Unknown {
        /// The shortest mate length plus the requested extra plies.
        limit: u32,
        /// Whether alternative immediate wins on the final attacking turn count.
        final_move_counted: bool,
        /// Why the cook search could not reach a conclusion.
        reason: MateReason,
    },
    /// Cooks were requested, but the shortest length or the principal line was not established.
    Unstarted(MateReason),
}

/// Whether the shortest mate length was determined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateShortest {
    /// Shortest length was not sought because the goal was [`MateGoal::Any`] or no mate was accepted.
    NotRequested,
    /// The shortest mate takes exactly this many plies.
    Exact(u32),
    /// A mate was verified, but tightening stopped for this reason; see [`MateResult::upper_bound`].
    UpperBound(MateReason),
}

/// Whether the principal mate line (shortest attack against longest defence) was restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateMainLine {
    /// Main-line restoration was not run.
    NotRequested,
    /// The returned [`MateResult::moves`] is a restored main line.
    Restored,
    /// The shortest length was confirmed, but restoration stopped for this reason.
    /// [`MateResult::moves`] holds the upper-bound line of that length.
    UpperBound(MateReason),
}

/// A stage conclusion accepted during a non-default mate search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateStage {
    /// Initial mate existence was verified with this upper bound.
    Exists,
    /// The upper bound on the shortest mate was tightened.
    UpperBound,
    /// The shortest mate length was confirmed.
    Shortest,
    /// The principal mate line was restored.
    MainLine,
    /// A cook was found, or all alternatives within scope were ruled out.
    /// The reported ply count is the shortest length of the principal mate.
    Cooks,
}

/// The search core's outcome, before verification under the mate-search rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateCoreStatus {
    /// The core found a mate, starting with this move.
    Mate(Move),
    /// The core found no mate under its check-only search rules.
    NoMate,
    /// The core did not reach a conclusion.
    Unknown,
}

/// The conclusion after verification under [`MateRules`], where a recurrence on the line
/// counts as the attacker's failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateStatus {
    /// A check-only forced win was verified.
    Mate,
    /// The absence of a check-only forced win was verified.
    NoMate,
    /// Neither conclusion was verified.
    Unknown,
}

/// How far verification of the core's conclusion got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationStatus {
    /// The proof or disproof passed verification.
    Passed,
    /// Verification found that the proof or disproof did not hold.
    Rejected,
    /// Verification started but could not reach a conclusion.
    Incomplete,
    /// Verification did not start.
    NotStarted,
}

/// Why the solver could not verify or complete a requested stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateReason {
    /// The shared visit budget was exhausted.
    NodeBudget,
    /// The caller's stop flag was set. The caller can distinguish a deadline from other stops.
    Stopped,
    /// Verification reached the maximum ply, or the requested cook limit exceeded it.
    MaxPly,
    /// Verification could not obtain a witness move at a node where one move suffices.
    NoWitness,
    /// An immediate win omitted by the core invalidated the conclusion.
    ApproxImmediateWin,
    /// An immediate draw omitted by the core invalidated the conclusion.
    ApproxImmediateDraw,
    /// A proposed mate revisited an earlier position on the line, or the core counted
    /// a defender's returning reply as an escape where the referee adjudicated mate.
    ApproxRepetition,
    /// The core's ply cutoff invalidated the conclusion.
    ApproxMaxPly,
    /// An inconsistency not explained by a known approximation was found, such as
    /// distinct positions sharing a search key during verification.
    Contradiction,
}

/// A snapshot reported to the progress callback during a mate search.
///
/// See [`MateSolver::solve_with_callbacks`] for an example using all three measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MateProgress {
    visits: u64,
    expanded_nodes: u64,
    elapsed: Duration,
    stage: Option<(MateStage, u32)>,
}

impl MateProgress {
    /// Returns the accepted stage and its ply count, or `None` for periodic progress.
    pub fn stage(&self) -> Option<(MateStage, u32)> {
        self.stage
    }

    /// Returns the number of visits charged to the shared visit budget so far.
    pub fn visits(&self) -> u64 {
        self.visits
    }

    /// Returns the number of nodes expanded by the core, including re-searches.
    pub fn expanded_nodes(&self) -> u64 {
        self.expanded_nodes
    }

    /// Returns the value of `clock.elapsed()`, measured from the caller's clock origin.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }
}

/// Work and timings for one mate search.
///
/// With no visit budget, neither search nor verification consumes visits or expands nodes:
///
/// ```
/// use std::{num::NonZeroU32, sync::atomic::AtomicBool, time::Duration};
/// use minase::search::mate::{MateGoal, MateRules, MateSolver, ZeroClock};
/// use minase_core::{Game, Rules};
///
/// let game = Game::new(Rules::JCSA);
/// let mut solver = MateSolver::new(1)?;
/// let result = solver.solve(
///     game.position(), MateRules::from(game.rules()), MateGoal::Any, 0, NonZeroU32::MIN,
///     &AtomicBool::new(false), &ZeroClock,
/// )?;
/// let stats = result.stats();
/// assert_eq!(stats.visits(), 0);
/// assert_eq!(stats.expanded_nodes(), 0);
/// assert_eq!(stats.research_nodes(), 0);
/// assert_eq!(stats.verifier_positions(), 0);
/// assert_eq!(stats.store_failures(), 0);
/// assert_eq!(stats.researches(), 0);
/// assert_eq!(stats.same_threshold_reentries(), 0);
/// assert_eq!(stats.contradictions(), 0);
/// assert_eq!(stats.reuses(), 0);
/// assert_eq!(stats.core_duration(), Duration::ZERO);
/// assert_eq!(stats.verify_duration(), Duration::ZERO);
/// assert_eq!(stats.research_duration(), Duration::ZERO);
/// assert_eq!(stats.total_duration(), Duration::ZERO);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MateStats {
    visits: u64,
    expanded_nodes: u64,
    research_nodes: u64,
    verifier_positions: u64,
    store_failures: u64,
    researches: u64,
    same_threshold_reentries: u64,
    contradictions: u64,
    reuses: u64,
    core_duration: Duration,
    verify_duration: Duration,
    research_duration: Duration,
    total_duration: Duration,
}

impl MateStats {
    const EMPTY: Self = Self {
        visits: 0,
        expanded_nodes: 0,
        research_nodes: 0,
        verifier_positions: 0,
        store_failures: 0,
        researches: 0,
        same_threshold_reentries: 0,
        contradictions: 0,
        reuses: 0,
        core_duration: Duration::ZERO,
        verify_duration: Duration::ZERO,
        research_duration: Duration::ZERO,
        total_duration: Duration::ZERO,
    };

    /// Returns the total visits by the core and the verifier, including re-searches and cache hits.
    pub fn visits(&self) -> u64 {
        self.visits
    }

    /// Returns the number of nodes expanded by the core, including re-searches.
    pub fn expanded_nodes(&self) -> u64 {
        self.expanded_nodes
    }

    /// Returns the number of expanded nodes attributable to re-searches.
    pub fn research_nodes(&self) -> u64 {
        self.research_nodes
    }

    /// Returns the number of positions visited by the verifier.
    pub fn verifier_positions(&self) -> u64 {
        self.verifier_positions
    }

    /// Returns the number of solved values not stored because all slots in their
    /// transposition-table set held current-generation bounds for other positions.
    pub fn store_failures(&self) -> u64 {
        self.store_failures
    }

    /// Returns the number of re-searches started during verification.
    pub fn researches(&self) -> u64 {
        self.researches
    }

    /// Returns the number of same-key, same-threshold re-entries observed in the bounded
    /// recent-visit cache. This diagnostic is a lower bound, not a count over all visits.
    pub fn same_threshold_reentries(&self) -> u64 {
        self.same_threshold_reentries
    }

    /// Returns the number of unexplained inconsistencies found during verification or
    /// later stages, including search-key collisions detected by the referee.
    ///
    /// A line ending normally by recurrence does not count as a contradiction.
    pub fn contradictions(&self) -> u64 {
        self.contradictions
    }

    /// Returns the number of hits in the verifier's subtree reuse and lower-bound tables.
    ///
    /// Recurrence terminals are not counted.
    pub fn reuses(&self) -> u64 {
        self.reuses
    }

    /// Returns the time spent in the core, excluding re-searches during verification.
    pub fn core_duration(&self) -> Duration {
        self.core_duration
    }

    /// Returns the time spent in the verifier, excluding re-searches.
    pub fn verify_duration(&self) -> Duration {
        self.verify_duration
    }

    /// Returns the total time spent on re-searches during verification.
    pub fn research_duration(&self) -> Duration {
        self.research_duration
    }

    /// Returns the elapsed time for the entire solve call.
    pub fn total_duration(&self) -> Duration {
        self.total_duration
    }
}

/// The core's outcome, the verified conclusion, and diagnostics for one solve call.
///
/// The verified move sequence is present only when the verified status is [`MateStatus::Mate`].
/// It need not start with the same move as the core's proposed mate.
/// See the [module example](self) for a verified mate and no-mate result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateResult {
    core_status: MateCoreStatus,
    verification_status: VerificationStatus,
    moves: Vec<Move>,
    upper_bound_moves: Option<Vec<Move>>,
    shortest: MateShortest,
    main_line: MateMainLine,
    cook: MateCook,
    reason: Option<MateReason>,
    failure_key: Option<u64>,
    stats: MateStats,
}

impl MateResult {
    /// Returns the core's outcome, including its proposed first move if it found a mate.
    pub fn core_status(&self) -> MateCoreStatus {
        self.core_status
    }

    /// Returns the conclusion that passed verification, or [`MateStatus::Unknown`].
    pub fn verified_status(&self) -> MateStatus {
        match (self.verification_status, self.core_status) {
            (VerificationStatus::Passed, MateCoreStatus::Mate(_)) => MateStatus::Mate,
            (VerificationStatus::Passed, MateCoreStatus::NoMate) => MateStatus::NoMate,
            _ => MateStatus::Unknown,
        }
    }

    /// Returns the restored principal line, or the latest [upper-bound line](Self::upper_bound_moves)
    /// if no principal line was restored, including with [`MateGoal::Any`].
    /// The line includes the move that ends it, which may be a defensive reply.
    /// Replay it from the complete starting position without earlier game history.
    /// Returns an empty slice if no mate was verified.
    pub fn moves(&self) -> &[Move] {
        match (&self.main_line, &self.upper_bound_moves) {
            (MateMainLine::Restored, _) | (_, None) => &self.moves,
            (_, Some(line)) => line,
        }
    }

    /// Returns the outcome of restoring the principal mate line.
    pub fn main_line(&self) -> MateMainLine {
        self.main_line
    }

    /// Returns the length in plies of the latest accepted [upper-bound line](Self::upper_bound_moves),
    /// or `None` if no mate was verified. This is an upper bound on the shortest mate length.
    pub fn upper_bound(&self) -> Option<u32> {
        self.upper_bound_moves
            .as_ref()
            .map(|moves| moves.len() as u32)
    }

    /// Returns the outcome of determining the shortest mate length.
    pub fn shortest(&self) -> MateShortest {
        self.shortest
    }

    /// Returns the longest branch of the latest accepted mate proof, or `None` if no mate
    /// was verified. This line is available for every goal, including [`MateGoal::Any`].
    ///
    /// When replies on the defender's last turn tie in length, a reply that prevents the
    /// attacker from capturing all remaining defending royals on the next move is preferred.
    pub fn upper_bound_moves(&self) -> Option<&[Move]> {
        self.upper_bound_moves.as_deref()
    }

    /// Returns the cook search result for the restored principal line.
    pub fn cook(&self) -> &MateCook {
        &self.cook
    }

    /// Returns whether verification passed, was rejected, was incomplete, or did not start.
    pub fn verification_status(&self) -> VerificationStatus {
        self.verification_status
    }

    /// Returns the reported reason why the search did not reach a verified conclusion, if any.
    ///
    /// A verified result has no reason. If the core was interrupted before reaching a
    /// conclusion, the reason is [`MateReason::Stopped`] or [`MateReason::NodeBudget`].
    pub fn reason(&self) -> Option<MateReason> {
        self.reason
    }

    /// Returns the failed verification position's search key, if available.
    ///
    /// The key incorporates the board, side to move, lion-capture restriction, and deferred
    /// promotion rights. Recurrence requires equality of the positions, not just of their keys.
    pub fn failure_key(&self) -> Option<u64> {
        self.failure_key
    }

    /// Returns the visit counts and timings for this solve call.
    pub fn stats(&self) -> &MateStats {
        &self.stats
    }
}

/// A reusable mate solver with a transposition table and separate tables for reusing
/// verified subtree results and bounded disproofs.
///
/// Construct one solver per worker if solving positions in parallel. Each call starts a fresh
/// search and does not reuse conclusions from earlier calls.
/// See the [module example](self) for construction and reuse.
pub struct MateSolver {
    table: Table,
    reuse: ReuseTable,
    lower_bound: LowerBoundTable,
}

impl MateSolver {
    /// Allocates the transposition table and reserves storage for reusing verified results.
    ///
    /// The transposition table holds the largest power-of-two number of 16-byte slots
    /// that fits within `size_mib` MiB. Each four-slot set can hold solved bounds and
    /// working estimates. In addition, the subtree reuse table (`ReuseTable`)
    /// reserves at most three sixteenths of the transposition table's size in bytes, and the
    /// lower-bound table reserves at most one eighth. Together, the three table budgets
    /// total at most `21H/16` bytes, where `H` is the transposition table size in bytes.
    /// Each subtree reuse record stores an uncompressed position and costs 200 bytes
    /// including its share of the index.
    /// Verifications that use the table reset it and initialize the index on
    /// their first insertion.
    /// Each lower-bound generation's index is
    /// initialized on its first insertion. Verified lower bounds can be reused while
    /// determining the shortest mate length, restoring its line, and checking for alternative mates.
    ///
    /// The lower-bound budget is split equally between two generations. Given `B` bytes
    /// per generation, each holds at most `min(floor(B / 120), floor((B - 144) / 80))`
    /// records (zero when `B < 144`). Each record uses 80 bytes for fixed fields and index
    /// slots; the remaining bytes hold one byte per occupied square.
    ///
    /// # Errors
    ///
    /// Returns [`MateSolverError`] if the size is zero, if the byte count or a table index
    /// cannot be represented, or if storage for any table cannot be reserved.
    ///
    /// ```
    /// use minase::search::mate::{MateSolver, MateSolverError};
    ///
    /// assert_eq!(MateSolver::new(0).err(), Some(MateSolverError::Empty));
    /// assert_eq!(MateSolver::new(usize::MAX).err(), Some(MateSolverError::SizeOverflow));
    /// ```
    pub fn new(size_mib: usize) -> Result<Self, MateSolverError> {
        Self::with_entry_count(entry_count(size_mib)?)
    }

    fn with_entry_count(count: usize) -> Result<Self, MateSolverError> {
        let bytes = count
            .checked_mul(size_of::<Entry>())
            .ok_or(MateSolverError::SizeOverflow)?;
        Ok(Self {
            table: Table::new(count)?,
            reuse: ReuseTable::with_budget((bytes / 16) * 3)?,
            lower_bound: LowerBoundTable::with_budget(bytes / 8)?,
        })
    }

    /// Searches from `position` under `rules`, without progress or polling callbacks.
    /// See [`Self::solve_with_callbacks`] for recurrence, budgets, timing, and cancellation.
    ///
    /// # Errors
    ///
    /// Returns the same [`MateSolveError`] as [`Self::solve_with_callbacks`].
    ///
    /// ```
    /// use std::{num::NonZeroU32, sync::atomic::AtomicBool};
    /// use minase::search::mate::{MAX_PLY, MateGoal, MateRules, MateSolveError, MateSolver, ZeroClock};
    /// use minase_core::{Game, Rules};
    ///
    /// let game = Game::new(Rules::JCSA);
    /// let mut solver = MateSolver::new(1)?;
    /// let max_ply = NonZeroU32::new(MAX_PLY + 1).unwrap();
    /// let result = solver.solve(
    ///     game.position(), MateRules::from(game.rules()), MateGoal::Any, 100, max_ply,
    ///     &AtomicBool::new(false), &ZeroClock,
    /// );
    /// assert_eq!(result.unwrap_err(), MateSolveError::MaxPlyExceeded { max_ply: MAX_PLY + 1 });
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[expect(
        clippy::too_many_arguments,
        reason = "The caller supplies a position, rules, goal, independent limits, and a clock."
    )]
    pub fn solve(
        &mut self,
        position: &Position,
        rules: MateRules,
        goal: MateGoal,
        node_budget: u64,
        max_ply: NonZeroU32,
        stop: &AtomicBool,
        clock: &dyn SearchClock,
    ) -> Result<MateResult, MateSolveError> {
        self.solve_with_callbacks(
            position,
            rules,
            goal,
            node_budget,
            max_ply,
            stop,
            clock,
            None,
            None,
        )
    }

    /// Searches from `position` under `rules` without changing the input position.
    ///
    /// A move by either side that returns to `position` or to any later position already
    /// seen on the current line ends that line as the attacker's failure. Earlier game
    /// history and the game's repetition rule do not apply.
    ///
    /// `node_budget` bounds visits across the core, verification, and re-searches. Use `u64::MAX`
    /// for no practical visit limit. `max_ply` counts moves by either side from the root and may
    /// not exceed [`MAX_PLY`]. A set `stop` flag cancels unfinished work without discarding an
    /// already known core conclusion. The solver does not impose its own time limit.
    ///
    /// `on_poll` receives the current ply every 4,096 visits. The caller can use it to regain
    /// control or check a deadline and set `stop`. For goals other than [`MateGoal::Any`],
    /// it also polls before accepting a conclusion, passing its proposed or current length
    /// (zero for a verified no-mate result). A stop at that point discards only the new conclusion.
    /// `on_progress` receives a snapshot every 65,536 visits and when a [`MateStage`] is accepted.
    /// Both callbacks use the same combined visit count. The clock must be monotonic;
    /// use [`ZeroClock`] if timing is not needed.
    ///
    /// # Errors
    ///
    /// Rejects, in order: a ply limit above [`MAX_PLY`], a defender with a royal count other
    /// than one or two, and an attacker without a legal move at the start. The attacker does not
    /// need a royal piece, so mate problems that omit the attacking king are accepted.
    /// These checks apply even if the stop flag is already set or the visit budget is zero.
    ///
    /// ```
    /// use std::{num::NonZeroU32, sync::atomic::AtomicBool};
    /// use minase::search::mate::{MateGoal, MateProgress, MateReason, MateRules, MateSolver, ZeroClock};
    /// use minase_core::{Game, Rules};
    ///
    /// let game = Game::new(Rules::JCSA);
    /// let mut solver = MateSolver::new(1)?;
    /// let stop = AtomicBool::new(false);
    /// let mut progress = |p: MateProgress| {
    ///     println!("{} visits, {} expanded in {:?}", p.visits(), p.expanded_nodes(), p.elapsed());
    /// };
    /// let result = solver.solve_with_callbacks(
    ///     game.position(), MateRules::from(game.rules()), MateGoal::Any, 0, NonZeroU32::MIN,
    ///     &stop, &ZeroClock, Some(&mut progress), None,
    /// )?;
    /// assert_eq!(result.reason(), Some(MateReason::NodeBudget));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[expect(
        clippy::too_many_arguments,
        reason = "The caller supplies independent limits, a clock, and two optional callbacks."
    )]
    pub fn solve_with_callbacks(
        &mut self,
        position: &Position,
        rules: MateRules,
        goal: MateGoal,
        node_budget: u64,
        max_ply: NonZeroU32,
        stop: &AtomicBool,
        clock: &dyn SearchClock,
        on_progress: Option<&mut dyn FnMut(MateProgress)>,
        on_poll: Option<&mut dyn FnMut(u32)>,
    ) -> Result<MateResult, MateSolveError> {
        let started = clock.elapsed();
        let mut referee = MateReferee::new(position, rules);
        validate_root(&referee, max_ply)?;
        self.table.advance();
        let mut work = Work {
            limit: node_budget,
            stats: MateStats::EMPTY,
            stop,
            clock,
            on_progress,
            on_poll,
        };
        let attacker = referee.position().side_to_move();
        let mut adviser = Dfpn::new(&mut self.table, attacker, rules.moves);
        let max_ply = max_ply.get();
        let core_started = clock.elapsed();
        let report = adviser.search(
            Research::new(&referee, attacker, 0, max_ply, false, false),
            &mut work,
        );
        work.stats.core_duration = clock.elapsed().saturating_sub(core_started);
        let mut verified_root_move = None;
        let (core_status, verification_status, upper_bound_moves, reason, failure_key) =
            match report {
                Err(reason) => (
                    MateCoreStatus::Unknown,
                    VerificationStatus::NotStarted,
                    None,
                    Some(reason),
                    None,
                ),
                Ok(report) => {
                    let claim = report
                        .claim()
                        .expect("unbounded root thresholds require a claim");
                    let core_status = match claim {
                        Claim::Proof => MateCoreStatus::Mate(
                            report.first_move.expect("a root proof has a first move"),
                        ),
                        Claim::Disproof => MateCoreStatus::NoMate,
                    };
                    let verification = verify(
                        &mut self.reuse,
                        VerifyRequest {
                            referee: &mut referee,
                            attacker,
                            claim: match claim {
                                Claim::Proof => VerifyClaim::UnboundedProof,
                                Claim::Disproof => VerifyClaim::UnboundedDisproof,
                            },
                            max_ply,
                            used_max_ply_cutoff: report.used_max_ply_cutoff(),
                            prefer_escaping_reply: false,
                            root_witness: report.first_move,
                            disproof_line: None,
                        },
                        &mut work,
                        &mut adviser,
                    );
                    let (status, upper_bound_moves, reason, key) = match verification {
                        Verification::Passed(verified)
                            if goal != MateGoal::Any
                                && !work.accept(
                                    verified.height,
                                    (claim == Claim::Proof).then_some(MateStage::Exists),
                                ) =>
                        {
                            (
                                VerificationStatus::Incomplete,
                                None,
                                Some(MateReason::Stopped),
                                None,
                            )
                        }
                        Verification::Passed(verified) => {
                            verified_root_move = verified.root_move;
                            (
                                VerificationStatus::Passed,
                                (claim == Claim::Proof).then_some(verified.upper_bound_line),
                                None,
                                None,
                            )
                        }
                        Verification::Rejected(failure) => (
                            VerificationStatus::Rejected,
                            None,
                            Some(failure.reason),
                            Some(failure.key),
                        ),
                        Verification::Incomplete(failure) => (
                            VerificationStatus::Incomplete,
                            None,
                            Some(failure.reason),
                            Some(failure.key),
                        ),
                    };
                    (core_status, status, upper_bound_moves, reason, key)
                }
            };
        let mut result = MateResult {
            core_status,
            verification_status,
            moves: Vec::new(),
            upper_bound_moves,
            shortest: MateShortest::NotRequested,
            main_line: MateMainLine::NotRequested,
            cook: MateCook::NotRequested,
            reason,
            failure_key,
            stats: work.stats,
        };
        if goal != MateGoal::Any
            && let Some(upper_bound) = result.upper_bound()
        {
            adviser.enter_bounded_with_verified(&self.reuse, &mut work);
            let mut root_move = verified_root_move.expect("the verified root proof has a move");
            let query = InternalQuery {
                attacker,
                limit: upper_bound - 1,
                prefer_escaping_reply: false,
                disproof_line: None,
            };
            self.lower_bound.clear();
            let tightened = tighten_shortest(
                &mut referee,
                query,
                &mut result,
                &mut root_move,
                VerifyTables {
                    reuse: &mut self.reuse,
                    lower_bound: Some(&mut self.lower_bound),
                },
                &mut work,
                &mut adviser,
            );
            match tightened {
                Ok((n, recorded)) => {
                    result.shortest = MateShortest::Exact(n);
                    result.main_line = match restore_line(
                        &mut referee,
                        InternalQuery { limit: n, ..query },
                        RestoreGuide {
                            root_move: Some(root_move),
                            recorded,
                            upper_bound_line: result.upper_bound_moves.as_deref(),
                        },
                        VerifyTables {
                            reuse: &mut self.reuse,
                            lower_bound: Some(&mut self.lower_bound),
                        },
                        &mut work,
                        &mut adviser,
                        propose_bounded,
                    ) {
                        Ok(line) if work.accept(n, Some(MateStage::MainLine)) => {
                            result.moves = line;
                            MateMainLine::Restored
                        }
                        Ok(_) => MateMainLine::UpperBound(MateReason::Stopped),
                        Err(reason) => MateMainLine::UpperBound(reason),
                    };
                }
                Err(reason) => result.shortest = MateShortest::UpperBound(reason),
            }
            if let MateGoal::ShortestAndCooks(scope) = goal {
                result.cook = match (result.shortest, result.main_line) {
                    (MateShortest::UpperBound(reason), _)
                    | (_, MateMainLine::UpperBound(reason)) => MateCook::Unstarted(reason),
                    (MateShortest::Exact(n), MateMainLine::Restored) => check_cooks(
                        &mut referee,
                        InternalQuery { limit: n, ..query },
                        &result.moves,
                        scope,
                        max_ply,
                        VerifyTables {
                            reuse: &mut self.reuse,
                            lower_bound: Some(&mut self.lower_bound),
                        },
                        &mut work,
                        &mut adviser,
                    ),
                    _ => unreachable!("an accepted mate was passed to the shortest search"),
                };
            }
        }
        work.stats.total_duration = clock.elapsed().saturating_sub(started);
        result.stats = work.stats;
        Ok(result)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum InternalAnswer {
    Mate {
        first_move: Option<Move>,
        upper_bound: u32,
        upper_bound_line: Vec<Move>,
    },
    NoMate {
        reply: Option<Move>,
        line: Vec<Move>,
    },
    Unknown(MateReason),
}

#[derive(Clone, Copy)]
struct InternalQuery<'a> {
    attacker: Color,
    limit: u32,
    prefer_escaping_reply: bool,
    disproof_line: Option<DisproofLine<'a>>,
}

// Establish the lower bound by verifying bounded df-pn results from the root.
fn tighten_shortest(
    referee: &mut MateReferee,
    mut query: InternalQuery<'_>,
    result: &mut MateResult,
    root_move: &mut Move,
    mut tables: VerifyTables<'_>,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> Result<(u32, Vec<Move>), MateReason> {
    while query.limit != 0 {
        match query_internal(
            referee,
            InternalQuery {
                disproof_line: Some(DisproofLine {
                    root_attacker_move: Some(*root_move),
                    upper_bound_line: result.upper_bound_moves.as_deref(),
                }),
                ..query
            },
            tables.reborrow(),
            work,
            adviser,
            propose_bounded,
        ) {
            InternalAnswer::Mate {
                first_move: Some(mv),
                upper_bound,
                upper_bound_line,
            } => {
                if !work.accept(upper_bound, Some(MateStage::UpperBound)) {
                    return Err(MateReason::Stopped);
                }
                debug_assert!((1..=query.limit).contains(&upper_bound));
                result.upper_bound_moves = Some(upper_bound_line);
                *root_move = mv;
                query.limit = upper_bound - 1;
            }
            InternalAnswer::NoMate { line, .. } => {
                return if work.accept(query.limit + 1, Some(MateStage::Shortest)) {
                    Ok((query.limit + 1, line))
                } else {
                    Err(MateReason::Stopped)
                };
            }
            InternalAnswer::Unknown(reason) => return Err(reason),
            InternalAnswer::Mate {
                first_move: None, ..
            } => return Err(work.contradiction()),
        }
    }
    if work.accept(1, Some(MateStage::Shortest)) {
        Ok((1, Vec::new()))
    } else {
        Err(MateReason::Stopped)
    }
}

#[derive(Default)]
struct RestoreGuide<'a> {
    root_move: Option<Move>,
    recorded: Vec<Move>,
    upper_bound_line: Option<&'a [Move]>,
}

fn restore_line<'a, A: Advice>(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    guide: RestoreGuide<'_>,
    tables: impl Into<VerifyTables<'a>>,
    work: &mut Work<'_, '_, '_>,
    advice: &mut A,
    mut propose: impl FnMut(
        &mut A,
        Research<'_>,
        &mut Work<'_, '_, '_>,
    ) -> Result<(Claim, Option<Move>, bool), MateReason>,
) -> Result<Vec<Move>, MateReason> {
    let mut tables = tables.into();
    let n = query.limit;
    let mut line = Vec::with_capacity(n as usize);
    let mut cursor = 0;
    let RestoreGuide {
        mut root_move,
        mut recorded,
        upper_bound_line,
    } = guide;
    let mut upper = upper_bound_line.map(|moves| (0, Cow::Borrowed(moves)));

    referee.with_undos(n as usize, |current, undos| {
        for remaining in (1..=n).rev() {
            let attacking = current.position().side_to_move() == query.attacker;
            let mv = if attacking {
                let mv = if let Some(mv) = root_move.take() {
                    mv
                } else {
                    let position = current.position();
                    let reused = match tables.reuse.lookup(search_key(position), position) {
                        Lookup::Match {
                            remaining_plies,
                            next_move: Some(mv),
                        } if remaining_plies <= remaining => Some(mv),
                        // The proof need not record a frame closed by royal capture.
                        Lookup::Miss | Lookup::KeyCollision if remaining == 1 => current
                            .legal_moves()
                            .into_iter()
                            .find(|&mv| captures_last_royal(position, mv)),
                        _ => None,
                    };
                    if let Some(mv) = reused {
                        mv
                    } else if let Some((start, moves)) = &upper
                        && moves.len() == line.len() - start + remaining as usize
                    {
                        moves[line.len() - start]
                    } else {
                        match query_internal(
                            current,
                            InternalQuery {
                                limit: remaining,
                                prefer_escaping_reply: false,
                                disproof_line: None,
                                ..query
                            },
                            tables.reborrow(),
                            work,
                            advice,
                            &mut propose,
                        ) {
                            InternalAnswer::Mate {
                                first_move: Some(mv),
                                upper_bound_line,
                                ..
                            } => {
                                upper = Some((line.len(), Cow::Owned(upper_bound_line)));
                                mv
                            }
                            InternalAnswer::Unknown(reason) => return Err(reason),
                            _ => return Err(work.contradiction()),
                        }
                    }
                };
                // The recorded attacking move is only a marker, not a verified proof.
                if recorded.get(cursor) == Some(&mv) {
                    cursor += 1;
                } else {
                    recorded.clear();
                    cursor = 0;
                }
                mv
            } else if remaining >= 3
                && let Some(&mv) = recorded.get(cursor)
            {
                cursor += 1;
                mv
            } else if remaining >= 2 {
                recorded.clear();
                cursor = 0;
                let query_limit = remaining - 1;
                match query_internal(
                    current,
                    InternalQuery {
                        limit: query_limit,
                        prefer_escaping_reply: remaining == 2,
                        disproof_line: (query_limit >= 4).then_some(DisproofLine {
                            root_attacker_move: None,
                            upper_bound_line: None,
                        }),
                        ..query
                    },
                    tables.reborrow(),
                    work,
                    advice,
                    &mut propose,
                ) {
                    InternalAnswer::NoMate {
                        reply: Some(mv),
                        line,
                    } => {
                        if query_limit >= 4 {
                            if line.first() != Some(&mv) {
                                return Err(work.contradiction());
                            }
                            recorded = line;
                            cursor = 1;
                        }
                        mv
                    }
                    InternalAnswer::Unknown(reason) => return Err(reason),
                    _ => return Err(work.contradiction()),
                }
            } else {
                *current
                    .legal_moves()
                    .first()
                    .ok_or_else(|| work.contradiction())?
            };
            let (status, undo) = current.play(mv).map_err(|_| work.contradiction())?;
            undos.push(undo);
            if let Some((start, moves)) = &upper
                && moves.get(line.len() - start) != Some(&mv)
            {
                upper = None;
            }
            line.push(mv);
            match status {
                Status::Ongoing => {}
                Status::Finished(GameResult::Win { winner, .. })
                    if remaining == 1 && winner == query.attacker =>
                {
                    return Ok(line);
                }
                Status::Finished(_) | Status::Recurrence { .. } => {
                    return Err(work.contradiction());
                }
            }
        }
        Err(work.contradiction())
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "Cook scope extends the query limit but still respects the solve's overall ply limit."
)]
fn check_cooks<'a>(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    main_line: &[Move],
    scope: MateCookScope,
    max_ply: u32,
    tables: impl Into<VerifyTables<'a>>,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> MateCook {
    let mut tables = tables.into();
    let n = query.limit;
    let limit = n + u32::from(scope.extra_plies);
    let final_move_counted = scope.count_final_move || n == 1;
    let unknown = |reason| MateCook::Unknown {
        limit,
        final_move_counted,
        reason,
    };
    if limit > max_ply {
        return unknown(MateReason::MaxPly);
    }

    // Replay the main line once, then undo it to check alternatives from the end.
    referee.with_undos(n as usize, |referee, undos| {
        for &mv in main_line.iter().take(n as usize) {
            let Ok((status, undo)) = referee.play(mv) else {
                return unknown(work.contradiction());
            };
            undos.push(undo);
            if matches!(status, Status::Recurrence { .. }) {
                return unknown(work.contradiction());
            }
        }

        let generator = MoveGenerator::new(referee.rules().moves);
        let mut unknown_reason = None;
        for (p, &main_move) in (0..n).zip(main_line).rev() {
            referee.unplay(undos.pop().expect("the main-line move was replayed"));
            if referee.position().side_to_move() != query.attacker
                || (p + 1 == n && scope.extra_plies == 0 && !final_move_counted)
            {
                continue;
            }
            let mut checks = CheckContext::default();
            for mv in referee.legal_moves() {
                if mv == main_move
                    || !(captures_last_royal(referee.position(), mv)
                        || checks.gives_check(referee.position(), &generator, mv))
                {
                    continue;
                }
                let Ok((status, undo)) = referee.play(mv) else {
                    return unknown(work.contradiction());
                };
                undos.push(undo);
                let found = match status {
                    Status::Finished(GameResult::Win { winner, .. })
                        if winner == query.attacker =>
                    {
                        if p + 1 != n {
                            return unknown(work.contradiction());
                        }
                        if final_move_counted {
                            if !work.accept(n, Some(MateStage::Cooks)) {
                                return unknown(MateReason::Stopped);
                            }
                            Some((MateCookLine::Restored, Vec::new()))
                        } else {
                            None
                        }
                    }
                    // A recurrence into the shared prefix ends the alternative before any query.
                    Status::Finished(_) | Status::Recurrence { .. } => None,
                    Status::Ongoing => {
                        let child = InternalQuery {
                            limit: limit - p - 1,
                            disproof_line: None,
                            ..query
                        };
                        match query_bounded(referee, child, tables.reborrow(), work, adviser) {
                            InternalAnswer::NoMate { .. } => None,
                            InternalAnswer::Unknown(
                                reason @ (MateReason::Stopped | MateReason::NodeBudget),
                            ) => return unknown(reason),
                            InternalAnswer::Unknown(reason) => {
                                if unknown_reason.is_none_or(|old| priority(reason) > priority(old))
                                {
                                    unknown_reason = Some(reason);
                                }
                                None
                            }
                            InternalAnswer::Mate {
                                upper_bound,
                                upper_bound_line,
                                ..
                            } => {
                                let lower = (n - p - 1).max(1);
                                if !(lower..=child.limit).contains(&upper_bound) {
                                    return unknown(work.contradiction());
                                }
                                if !work.accept(n, Some(MateStage::Cooks)) {
                                    return unknown(MateReason::Stopped);
                                }
                                Some(complete_cook(
                                    referee,
                                    InternalQuery {
                                        limit: upper_bound,
                                        ..child
                                    },
                                    lower,
                                    upper_bound_line,
                                    tables.reborrow(),
                                    work,
                                    adviser,
                                ))
                            }
                        }
                    }
                };
                referee.unplay(undos.pop().expect("the alternative move was played"));
                let Some((line_status, suffix)) = found else {
                    continue;
                };
                let prefix = &main_line[..p as usize];
                let mut moves = Vec::with_capacity(prefix.len() + 1 + suffix.len());
                moves.extend_from_slice(prefix);
                moves.push(mv);
                moves.extend(suffix);
                return MateCook::Found(MateCookFound {
                    limit,
                    final_move_counted,
                    ply: p,
                    line_status,
                    moves,
                });
            }
        }

        if let Some(reason) = unknown_reason {
            unknown(reason)
        } else if work.accept(n, Some(MateStage::Cooks)) {
            MateCook::None {
                limit,
                final_move_counted,
            }
        } else {
            unknown(MateReason::Stopped)
        }
    })
}

fn complete_cook(
    referee: &mut MateReferee,
    mut query: InternalQuery<'_>,
    lower: u32,
    mut line: Vec<Move>,
    mut tables: VerifyTables<'_>,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> (MateCookLine, Vec<Move>) {
    while query.limit > lower {
        match query_bounded(
            referee,
            InternalQuery {
                limit: query.limit - 1,
                disproof_line: None,
                ..query
            },
            tables.reborrow(),
            work,
            adviser,
        ) {
            InternalAnswer::Mate {
                upper_bound,
                upper_bound_line,
                ..
            } => {
                if !(lower..query.limit).contains(&upper_bound) {
                    return (MateCookLine::UpperBound(work.contradiction()), line);
                }
                if !work.accept(upper_bound, None) {
                    return (MateCookLine::UpperBound(MateReason::Stopped), line);
                }
                query.limit = upper_bound;
                line = upper_bound_line;
            }
            InternalAnswer::NoMate { .. } => {
                if !work.accept(query.limit, None) {
                    return (MateCookLine::UpperBound(MateReason::Stopped), line);
                }
                break;
            }
            InternalAnswer::Unknown(reason) => return (MateCookLine::UpperBound(reason), line),
        }
    }
    match restore_line(
        referee,
        query,
        RestoreGuide {
            upper_bound_line: Some(&line),
            ..RestoreGuide::default()
        },
        tables,
        work,
        adviser,
        propose_bounded,
    ) {
        Ok(restored) if work.accept(query.limit, None) => (MateCookLine::Restored, restored),
        Ok(_) => (
            MateCookLine::ExactLengthUpperBoundLine(MateReason::Stopped),
            line,
        ),
        Err(reason) => (MateCookLine::ExactLengthUpperBoundLine(reason), line),
    }
}

fn query_bounded<'a>(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    tables: impl Into<VerifyTables<'a>>,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> InternalAnswer {
    query_internal(referee, query, tables, work, adviser, propose_bounded)
}

fn propose_bounded(
    adviser: &mut Dfpn<'_>,
    request: Research<'_>,
    work: &mut Work<'_, '_, '_>,
) -> Result<(Claim, Option<Move>, bool), MateReason> {
    adviser.enter_bounded();
    let report = adviser.search(request, work)?;
    let claim = report.claim().expect("root thresholds require a claim");
    Ok((claim, report.first_move, report.used_max_ply_cutoff()))
}

fn query_internal<'a, A: Advice>(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    tables: impl Into<VerifyTables<'a>>,
    work: &mut Work<'_, '_, '_>,
    advice: &mut A,
    propose: impl FnOnce(
        &mut A,
        Research<'_>,
        &mut Work<'_, '_, '_>,
    ) -> Result<(Claim, Option<Move>, bool), MateReason>,
) -> InternalAnswer {
    let InternalQuery {
        attacker,
        limit,
        prefer_escaping_reply,
        disproof_line,
    } = query;
    match referee.status() {
        Status::Finished(GameResult::Win { winner, .. }) if winner == attacker => {
            return InternalAnswer::Mate {
                first_move: None,
                upper_bound: 0,
                upper_bound_line: Vec::new(),
            };
        }
        Status::Ongoing if limit != 0 => {}
        Status::Ongoing | Status::Finished(_) | Status::Recurrence { .. } => {
            return InternalAnswer::NoMate {
                reply: None,
                line: Vec::new(),
            };
        }
    }
    let core_started = work.clock.elapsed();
    let candidate = propose(
        advice,
        Research::new(referee, attacker, 0, limit, true, true),
        work,
    );
    work.stats.core_duration += work.clock.elapsed().saturating_sub(core_started);
    let (claim, root_witness, used_max_ply_cutoff) = match candidate {
        Ok(candidate) => candidate,
        Err(reason) => return InternalAnswer::Unknown(reason),
    };
    let verification = verify(
        tables,
        VerifyRequest {
            referee,
            attacker,
            claim: match claim {
                Claim::Proof => VerifyClaim::BoundedProof,
                Claim::Disproof => VerifyClaim::BoundedDisproof,
            },
            max_ply: limit,
            used_max_ply_cutoff,
            prefer_escaping_reply,
            root_witness,
            disproof_line,
        },
        work,
        advice,
    );
    match verification {
        Verification::Passed(verified) => match claim {
            Claim::Proof => InternalAnswer::Mate {
                first_move: verified.root_move,
                upper_bound: verified.height,
                upper_bound_line: verified.upper_bound_line,
            },
            Claim::Disproof => InternalAnswer::NoMate {
                reply: verified.root_move,
                line: verified.disproof_line,
            },
        },
        Verification::Rejected(failure) | Verification::Incomplete(failure) => {
            InternalAnswer::Unknown(failure.reason)
        }
    }
}

fn entry_count(size_mib: usize) -> Result<usize, MateSolverError> {
    if size_mib == 0 {
        return Err(MateSolverError::Empty);
    }
    let bytes = size_mib
        .checked_mul(1024 * 1024)
        .ok_or(MateSolverError::SizeOverflow)?;
    let count = bytes / size_of::<Entry>();
    Ok(1 << count.ilog2())
}

fn validate_root(referee: &MateReferee, max_ply: NonZeroU32) -> Result<(), MateSolveError> {
    let max_ply = max_ply.get();
    if max_ply > MAX_PLY {
        return Err(MateSolveError::MaxPlyExceeded { max_ply });
    }
    let position = referee.position();
    let attacker = position.side_to_move();
    let count = position.royal_pieces(attacker.opposite()).popcount();
    if !matches!(count, 1 | 2) {
        return Err(MateSolveError::InvalidDefenderRoyals { count });
    }
    if referee.legal_moves().is_empty() {
        return Err(MateSolveError::NoLegalMoves);
    }
    Ok(())
}

#[cfg(test)]
mod reference;

#[cfg(test)]
mod tests;
