//! Check-only mate search for chu shogi.
//!
//! The attacker is the side to move. The defender must start with one or two royal pieces.
//! The attacker may give check or capture all remaining defending royals; the defender may
//! play any legal reply. A move gives check if it allows the attacker to capture all
//! remaining defending royals in a single move from the resulting position.
//! A verified no-mate result rules out a forced win only under that restriction.
//!
//! Use the verified status when acting on a result. The core's status is based on an
//! approximation of the game rules and may differ from the verified status.
//!
//! The solver does not require an evaluation function or the `native` Cargo feature.
//!
//! The core uses depth-first proof-number search. Verification checks proofs and disproofs
//! against the game's rules and history. With repetition rule R1, it can reuse verified
//! subtrees within the repetition bounds. When verifying a disproof under R1 with no
//! history before the root, it can also close branches that return to an ancestor position
//! on the current path. The core, verification, and any re-searches share one visit budget.
//!
//! # Example
//!
//! Reuse the solver to verify a royal capture and then rule out a mate between distant kings:
//!
//! ```
//! use std::num::NonZeroU32;
//! use std::sync::atomic::AtomicBool;
//! use minase::search::mate::{MateGoal, MateSolver, MateStatus, ZeroClock};
//! use minase_core::{Game, Rules, notation::sfen::parse_extended_sfen};
//!
//! let rules = Rules::LISHOGI;
//! let game = |sfen| {
//!     let position = parse_extended_sfen(sfen, rules.moves).unwrap().restore_position().unwrap();
//!     Game::from_position(rules, position)
//! };
//! let capture = game("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
//! let distant_kings = game("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1");
//! let mut solver = MateSolver::new(1)?;
//! let stop = AtomicBool::new(false);
//! let result = solver.solve(&capture, MateGoal::Any, 100, NonZeroU32::MIN, &stop, &ZeroClock)?;
//! assert_eq!(result.verified_status(), MateStatus::Mate);
//! assert_eq!(result.moves().len(), 1);
//!
//! let result = solver.solve(&distant_kings, MateGoal::Any, 100, NonZeroU32::MIN, &stop, &ZeroClock)?;
//! assert_eq!(result.verified_status(), MateStatus::NoMate);
//! assert!(result.moves().is_empty());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// Design decisions:
// docs/adr/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md
// docs/adr/store-subtree-heights-in-the-16-byte-generational-mate-transposition-table-and-omit-path-dependent-entries.md
// docs/adr/verify-mate-trees-in-height-order-with-single-node-research-and-r1-subtree-reuse.md
// docs/adr/close-back-edges-in-r1-root-only-disproof-verification-with-return-depth-bounds.md
// docs/adr/expose-iterative-mate-search-across-native-and-wasm-usi-behind-isready.md
mod dfpn;
mod error;
mod reuse;
mod tt;
mod verifier;

pub use error::{MateSolveError, MateSolverError};

use std::num::NonZeroU32;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use minase_core::{Color, Game, GameResult, GameStatus, Move};

use super::{MAX_PLY, SearchClock};
use dfpn::Dfpn;
use reuse::ReuseTable;
use tt::{Entry, Table};
use verifier::{Advice, Claim, Research, Verification, VerifyClaim, VerifyRequest, Work, verify};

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
    /// Stop after verifying one mate or disproof.
    #[default]
    Any,
    /// Determine the shortest mate length in referee plies and restore the principal line.
    Shortest,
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
}

/// The outcome of the search core, before checking it against the full game rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateCoreStatus {
    /// The core found a mate, starting with this move.
    Mate(Move),
    /// The core found no mate under its check-only search rules.
    NoMate,
    /// The core did not reach a conclusion.
    Unknown,
}

/// The conclusion after verification against the full game rules.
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

/// Why the solver did not return a verified conclusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateReason {
    /// The shared visit budget was exhausted.
    NodeBudget,
    /// The caller's stop flag was set. The caller can distinguish a deadline from other stops.
    Stopped,
    /// Verification reached the maximum ply in a game that was still ongoing.
    MaxPly,
    /// Verification could not obtain a witness move at a node where one move suffices.
    NoWitness,
    /// An immediate win omitted by the core invalidated the conclusion.
    ApproxImmediateWin,
    /// An immediate draw omitted by the core invalidated the conclusion.
    ApproxImmediateDraw,
    /// The core's handling of repetition invalidated the conclusion.
    ApproxRepetition,
    /// The core's ply cutoff invalidated the conclusion.
    ApproxMaxPly,
    /// Verification contradicted the core without encountering a known approximation.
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
/// use minase::search::mate::{MateGoal, MateSolver, ZeroClock};
/// use minase_core::{Game, Rules};
///
/// let mut solver = MateSolver::new(1)?;
/// let result = solver.solve(
///     &Game::new(Rules::JCSA), MateGoal::Any, 0, NonZeroU32::MIN, &AtomicBool::new(false), &ZeroClock,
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

    /// Returns the number of solved entries not stored because of transposition-table collisions.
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

    /// Returns the number of unexplained contradictions found across all verified branches.
    pub fn contradictions(&self) -> u64 {
        self.contradictions
    }

    /// Returns the number of branches accepted from a recorded verification result.
    ///
    /// This does not count branches closed by a move back to an ancestor position on the
    /// current path.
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
    upper_bound: Option<u32>,
    upper_bound_moves: Option<Vec<Move>>,
    shortest: MateShortest,
    main_line: MateMainLine,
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

    /// Returns one verified line through the move that ends the game, or an empty slice if no
    /// mate was verified. With [`MateGoal::Shortest`], this is the principal line if restored,
    /// or the latest upper-bound line otherwise. The line may end on a reply.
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

    /// Returns the maximum number of plies in the verified proof, or `None` if no mate was
    /// verified. This bounds the shortest mate from above and need not equal `moves().len()`.
    pub fn upper_bound(&self) -> Option<u32> {
        self.upper_bound
    }

    /// Returns the outcome of determining the shortest mate length.
    pub fn shortest(&self) -> MateShortest {
        self.shortest
    }

    /// Returns the longest branch of the verified proof giving [`Self::upper_bound`].
    ///
    /// This line is collected only with [`MateGoal::Shortest`] and only for a verified mate.
    pub fn upper_bound_moves(&self) -> Option<&[Move]> {
        self.upper_bound_moves.as_deref()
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
    /// A search key includes deferred promotion rights and is not necessarily a repetition key.
    pub fn failure_key(&self) -> Option<u64> {
        self.failure_key
    }

    /// Returns the visit counts and timings for this solve call.
    pub fn stats(&self) -> &MateStats {
        &self.stats
    }
}

/// A reusable mate solver with a transposition table and a separate table for reusing
/// verified subtree results.
///
/// Construct one solver per worker if solving positions in parallel. Each call starts a fresh
/// search and does not reuse conclusions from earlier calls.
/// See the [module example](self) for construction and reuse.
pub struct MateSolver {
    table: Table,
    reuse: ReuseTable,
}

impl MateSolver {
    /// Allocates the transposition table and a separate table for reusing verified results.
    ///
    /// The transposition table holds the largest power-of-two number of 16-byte entries
    /// that fits within `size_mib` MiB. The reuse table uses at most one sixteenth of the
    /// transposition table's size in bytes, in addition to the requested capacity.
    ///
    /// # Errors
    ///
    /// Returns [`MateSolverError`] if the size is zero, if conversion to bytes overflows, or if
    /// storage for either table cannot be reserved.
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
        Ok(Self {
            table: Table::new(count)?,
            reuse: ReuseTable::with_budget((count * size_of::<tt::Entry>()) / 16)?,
        })
    }

    /// Searches without progress or polling callbacks. See [`Self::solve_with_callbacks`] for
    /// the budget, timing, and stop contracts.
    ///
    /// # Errors
    ///
    /// Returns the same [`MateSolveError`] as [`Self::solve_with_callbacks`].
    ///
    /// ```
    /// use std::{num::NonZeroU32, sync::atomic::AtomicBool};
    /// use minase::search::{MAX_PLY, mate::{MateGoal, MateSolveError, MateSolver, ZeroClock}};
    /// use minase_core::{Game, Rules};
    ///
    /// let mut solver = MateSolver::new(1)?;
    /// let max_ply = NonZeroU32::new(MAX_PLY + 1).unwrap();
    /// let result = solver.solve(
    ///     &Game::new(Rules::JCSA), MateGoal::Any, 100, max_ply, &AtomicBool::new(false), &ZeroClock,
    /// );
    /// assert_eq!(result.unwrap_err(), MateSolveError::MaxPlyExceeded { max_ply: MAX_PLY + 1 });
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn solve(
        &mut self,
        game: &Game,
        goal: MateGoal,
        node_budget: u64,
        max_ply: NonZeroU32,
        stop: &AtomicBool,
        clock: &dyn SearchClock,
    ) -> Result<MateResult, MateSolveError> {
        self.solve_with_callbacks(game, goal, node_budget, max_ply, stop, clock, None, None)
    }

    /// Searches from the current position without changing the input game.
    ///
    /// `node_budget` bounds visits across the core, verification, and re-searches. Use `u64::MAX`
    /// for no practical visit limit. `max_ply` counts moves by either side from the root and may
    /// not exceed [`MAX_PLY`]. A set `stop` flag cancels unfinished work without discarding an
    /// already known core conclusion. The solver does not impose its own time limit.
    ///
    /// `on_poll` receives the current ply every 4,096 visits. The caller can use it to regain
    /// control or check a deadline and set `stop`. With [`MateGoal::Shortest`], it also polls
    /// before accepting a conclusion, passing the proposed or current upper bound (zero for
    /// a verified no-mate result). A stop at that point discards only the new conclusion.
    /// `on_progress` receives a snapshot every 65,536 visits and when a [`MateStage`] is accepted.
    /// Both callbacks use the same combined visit count. The clock must be monotonic;
    /// use [`ZeroClock`] if timing is not needed.
    ///
    /// # Errors
    ///
    /// Rejects, in order: a ply limit above [`MAX_PLY`], a finished game, a defender with a royal
    /// count other than one or two, and an attacker without a legal move. The attacker does not
    /// need a royal piece, so mate problems that omit the attacking king are accepted.
    /// These checks apply even if the stop flag is already set or the visit budget is zero.
    ///
    /// ```
    /// use std::{num::NonZeroU32, sync::atomic::AtomicBool};
    /// use minase::search::mate::{MateGoal, MateProgress, MateReason, MateSolver, ZeroClock};
    /// use minase_core::{Game, Rules};
    ///
    /// let game = Game::new(Rules::JCSA);
    /// let mut solver = MateSolver::new(1)?;
    /// let stop = AtomicBool::new(false);
    /// let mut progress = |p: MateProgress| {
    ///     println!("{} visits, {} expanded in {:?}", p.visits(), p.expanded_nodes(), p.elapsed());
    /// };
    /// let result = solver.solve_with_callbacks(
    ///     &game, MateGoal::Any, 0, NonZeroU32::MIN, &stop, &ZeroClock, Some(&mut progress), None,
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
        game: &Game,
        goal: MateGoal,
        node_budget: u64,
        max_ply: NonZeroU32,
        stop: &AtomicBool,
        clock: &dyn SearchClock,
        on_progress: Option<&mut dyn FnMut(MateProgress)>,
        on_poll: Option<&mut dyn FnMut(u32)>,
    ) -> Result<MateResult, MateSolveError> {
        let started = clock.elapsed();
        validate_root(game, max_ply)?;
        self.table.advance();
        let mut work = Work {
            limit: node_budget,
            stats: MateStats::EMPTY,
            stop,
            clock,
            on_progress,
            on_poll,
        };
        let attacker = game.position().side_to_move();
        let root_history_len = game.repetition_key_history().len();
        let mut adviser = Dfpn::new(&mut self.table, attacker, game.rules().moves);
        let max_ply = max_ply.get();
        let core_started = clock.elapsed();
        let report = adviser.search(
            Research {
                game,
                attacker,
                ply: 0,
                max_ply,
                root_history_len,
                expand_root: false,
                bounded: false,
            },
            &mut work,
        );
        work.stats.core_duration = clock.elapsed().saturating_sub(core_started);
        let mut verified_root_move = None;
        let (core_status, verification_status, moves, upper_bound, reason, failure_key) =
            match report {
                Err(reason) => (
                    MateCoreStatus::Unknown,
                    VerificationStatus::NotStarted,
                    Vec::new(),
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
                    let collect_upper_bound_line = goal != MateGoal::Any && claim == Claim::Proof;
                    let verification = verify(
                        &mut self.reuse,
                        VerifyRequest {
                            game,
                            attacker,
                            claim: match claim {
                                Claim::Proof => VerifyClaim::UnboundedProof,
                                Claim::Disproof => VerifyClaim::UnboundedDisproof,
                            },
                            max_ply,
                            used_max_ply_cutoff: report.used_max_ply_cutoff(),
                            root_history_len,
                            collect_upper_bound_line,
                            prefer_escaping_reply: false,
                            root_witness: report.first_move,
                        },
                        &mut work,
                        &mut adviser,
                    );
                    let (status, moves, upper_bound, reason, key) = match verification {
                        Verification::Passed(verified)
                            if goal != MateGoal::Any
                                && !work.accept(
                                    verified.height,
                                    (claim == Claim::Proof).then_some(MateStage::Exists),
                                ) =>
                        {
                            (
                                VerificationStatus::Incomplete,
                                Vec::new(),
                                None,
                                Some(MateReason::Stopped),
                                None,
                            )
                        }
                        Verification::Passed(verified) => {
                            verified_root_move = verified.root_move;
                            (
                                VerificationStatus::Passed,
                                if collect_upper_bound_line {
                                    verified.upper_bound_line
                                } else {
                                    verified.moves
                                },
                                (claim == Claim::Proof).then_some(verified.height),
                                None,
                                None,
                            )
                        }
                        Verification::Rejected(failure) => (
                            VerificationStatus::Rejected,
                            Vec::new(),
                            None,
                            Some(failure.reason),
                            Some(failure.key),
                        ),
                        Verification::Incomplete(failure) => (
                            VerificationStatus::Incomplete,
                            Vec::new(),
                            None,
                            Some(failure.reason),
                            Some(failure.key),
                        ),
                    };
                    (core_status, status, moves, upper_bound, reason, key)
                }
            };
        let mut result = MateResult {
            core_status,
            verification_status,
            moves,
            upper_bound,
            upper_bound_moves: None,
            shortest: MateShortest::NotRequested,
            main_line: MateMainLine::NotRequested,
            reason,
            failure_key,
            stats: work.stats,
        };
        if goal != MateGoal::Any
            && let Some(upper_bound) = upper_bound
        {
            result.upper_bound_moves = Some(std::mem::take(&mut result.moves));
            let mut root_move = verified_root_move.expect("the verified root proof has a move");
            let query = InternalQuery {
                game,
                attacker,
                limit: upper_bound - 1,
                root_history_len,
                prefer_escaping_reply: false,
            };
            result.shortest = tighten_shortest(
                query,
                &mut result,
                &mut root_move,
                &mut self.reuse,
                &mut work,
                &mut adviser,
            );
            if let MateShortest::Exact(n) = result.shortest {
                result.main_line = match restore_main_line(
                    InternalQuery { limit: n, ..query },
                    root_move,
                    &mut self.reuse,
                    &mut work,
                    &mut adviser,
                ) {
                    Ok(line) => {
                        result.moves = line;
                        MateMainLine::Restored
                    }
                    Err(reason) => MateMainLine::UpperBound(reason),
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
    },
    Unknown(MateReason),
}

#[derive(Clone, Copy)]
struct InternalQuery<'a> {
    game: &'a Game,
    attacker: Color,
    limit: u32,
    root_history_len: usize,
    prefer_escaping_reply: bool,
}

fn tighten_shortest(
    mut query: InternalQuery<'_>,
    result: &mut MateResult,
    root_move: &mut Move,
    reuse: &mut ReuseTable,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> MateShortest {
    while query.limit != 0 {
        match query_bounded(query, reuse, work, adviser) {
            InternalAnswer::Mate {
                first_move: Some(mv),
                upper_bound,
                upper_bound_line,
            } => {
                if !work.accept(upper_bound, Some(MateStage::UpperBound)) {
                    return MateShortest::UpperBound(MateReason::Stopped);
                }
                debug_assert!((1..=query.limit).contains(&upper_bound));
                result.upper_bound = Some(upper_bound);
                result.upper_bound_moves = Some(upper_bound_line);
                *root_move = mv;
                query.limit = upper_bound - 1;
            }
            InternalAnswer::NoMate { .. } => {
                return if work.accept(query.limit + 1, Some(MateStage::Shortest)) {
                    MateShortest::Exact(query.limit + 1)
                } else {
                    MateShortest::UpperBound(MateReason::Stopped)
                };
            }
            InternalAnswer::Unknown(reason) => return MateShortest::UpperBound(reason),
            InternalAnswer::Mate {
                first_move: None, ..
            } => {
                return MateShortest::UpperBound(work.contradiction());
            }
        }
    }
    if work.accept(1, Some(MateStage::Shortest)) {
        MateShortest::Exact(1)
    } else {
        MateShortest::UpperBound(MateReason::Stopped)
    }
}

fn restore_main_line(
    query: InternalQuery<'_>,
    root_move: Move,
    reuse: &mut ReuseTable,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> Result<Vec<Move>, MateReason> {
    let n = query.limit;
    let mut current = query.game.clone();
    let mut line = Vec::with_capacity(n as usize);
    for p in 0..n {
        let remaining = n - p;
        let attacking = current.position().side_to_move() == query.attacker;
        let mv = if p == 0 {
            root_move
        } else if !attacking && remaining == 1 {
            *current
                .legal_moves()
                .first()
                .ok_or_else(|| work.contradiction())?
        } else {
            let answer = query_bounded(
                InternalQuery {
                    game: &current,
                    limit: remaining - u32::from(!attacking),
                    prefer_escaping_reply: !attacking && remaining == 2,
                    ..query
                },
                reuse,
                work,
                adviser,
            );
            match answer {
                InternalAnswer::Mate {
                    first_move: Some(mv),
                    ..
                } if attacking => mv,
                InternalAnswer::NoMate { reply: Some(mv) } if !attacking => mv,
                InternalAnswer::Unknown(reason) => return Err(reason),
                _ => return Err(work.contradiction()),
            }
        };
        let status = current.play(mv).map_err(|_| work.contradiction())?;
        line.push(mv);
        if let GameStatus::Finished(result) = status {
            if remaining != 1
                || !matches!(result, GameResult::Win { winner, .. } if winner == query.attacker)
            {
                return Err(work.contradiction());
            }
            return if work.accept(n, Some(MateStage::MainLine)) {
                Ok(line)
            } else {
                Err(MateReason::Stopped)
            };
        }
    }
    Err(work.contradiction())
}

fn query_bounded(
    query: InternalQuery<'_>,
    reuse: &mut ReuseTable,
    work: &mut Work<'_, '_, '_>,
    adviser: &mut Dfpn<'_>,
) -> InternalAnswer {
    adviser.enter_bounded();
    query_internal(query, reuse, work, adviser, |adviser, request, work| {
        let report = adviser.search(request, work)?;
        let claim = report.claim().expect("root thresholds require a claim");
        Ok((claim, report.first_move, report.used_max_ply_cutoff()))
    })
}

fn query_internal<A: Advice>(
    query: InternalQuery<'_>,
    reuse: &mut ReuseTable,
    work: &mut Work<'_, '_, '_>,
    advice: &mut A,
    propose: impl FnOnce(
        &mut A,
        Research<'_>,
        &mut Work<'_, '_, '_>,
    ) -> Result<(Claim, Option<Move>, bool), MateReason>,
) -> InternalAnswer {
    let InternalQuery {
        game,
        attacker,
        limit,
        root_history_len,
        prefer_escaping_reply,
    } = query;
    if let Some(result) = game.result() {
        return if matches!(result, GameResult::Win { winner, .. } if winner == attacker) {
            InternalAnswer::Mate {
                first_move: None,
                upper_bound: 0,
                upper_bound_line: Vec::new(),
            }
        } else {
            InternalAnswer::NoMate { reply: None }
        };
    }
    if limit == 0 {
        return InternalAnswer::NoMate { reply: None };
    }
    let core_started = work.clock.elapsed();
    let candidate = propose(
        advice,
        Research {
            game,
            attacker,
            ply: 0,
            max_ply: limit,
            root_history_len,
            expand_root: true,
            bounded: true,
        },
        work,
    );
    work.stats.core_duration += work.clock.elapsed().saturating_sub(core_started);
    let (claim, root_witness, used_max_ply_cutoff) = match candidate {
        Ok(candidate) => candidate,
        Err(reason) => return InternalAnswer::Unknown(reason),
    };
    let verification = verify(
        reuse,
        VerifyRequest {
            game,
            attacker,
            claim: match claim {
                Claim::Proof => VerifyClaim::BoundedProof,
                Claim::Disproof => VerifyClaim::BoundedDisproof,
            },
            max_ply: limit,
            used_max_ply_cutoff,
            root_history_len,
            collect_upper_bound_line: claim == Claim::Proof,
            prefer_escaping_reply,
            root_witness,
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

fn validate_root(game: &Game, max_ply: NonZeroU32) -> Result<(), MateSolveError> {
    let max_ply = max_ply.get();
    if max_ply > MAX_PLY {
        return Err(MateSolveError::MaxPlyExceeded { max_ply });
    }
    if game.result().is_some() {
        return Err(MateSolveError::GameOver);
    }
    let position = game.position();
    let attacker = position.side_to_move();
    let count = position.royal_pieces(attacker.opposite()).popcount();
    if !matches!(count, 1 | 2) {
        return Err(MateSolveError::InvalidDefenderRoyals { count });
    }
    if game.legal_moves().is_empty() {
        return Err(MateSolveError::NoLegalMoves);
    }
    Ok(())
}

#[cfg(test)]
mod reference;

#[cfg(test)]
mod tests;
