// USI mate search design:
// docs/adr/expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md

use std::fmt;
use std::io::{self, Write};
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use minase_core::notation::usi;
use minase_core::{Move, MoveRules, Position};

use crate::search::SearchClock;
use crate::search::mate::{
    MAX_PLY, MateCook, MateCookLine, MateCoreStatus, MateGoal, MateMainLine, MateProgress,
    MateReason, MateResult, MateRules, MateShortest, MateSolveError, MateSolver, MateSolverError,
    MateStage, MateStatus, VerificationStatus,
};

use super::{
    ActiveSearch, GoError, SearchEnd, UsiProtocol, nodes_per_second, parse_spin, write_error,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MateGoalOption {
    Any,
    Shortest,
    ShortestAndCooks,
}

/// Inputs for an accepted `go mate` request, without the moves that led to the starting position.
///
/// The normal searcher stays in the session, but any alpha-beta transposition table
/// has been released.
pub struct MateRequest {
    /// Complete starting position, including lion-capture restrictions and deferred promotions.
    pub position: Position,
    /// Active [mate-search rules](MateRules). A return to an earlier position on the
    /// searched line fails for the attacker regardless of the game's repetition rule.
    pub rules: MateRules,
    /// Search goal selected when the command was received.
    pub goal: MateGoal,
    /// Requested mate transposition table size in MiB, from the last accepted `USI_Hash`.
    pub hash_size_mib: usize,
    /// Time limit measured from command receipt, or `None` for `mate infinite`.
    pub movetime: Option<Duration>,
    /// Limit on total search and verification visits, or `None` if not specified.
    pub nodes: Option<NonZeroU64>,
    /// Maximum distance from the root in plies.
    pub max_ply: NonZeroU32,
    /// Identifier used to match progress, completion, and abandonment to this request.
    pub search_id: u64,
}

/// Failure to create a solver or start solving an accepted mate request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateSearchError {
    /// The requested table capacity was invalid, or allocation of the transposition table
    /// or verification reuse table failed.
    Table(MateSolverError),
    /// The root or ply limit did not meet the solver's preconditions.
    Solve(MateSolveError),
}

impl fmt::Display for MateSearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table(error) => error.fmt(formatter),
            Self::Solve(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for MateSearchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Table(error) => error,
            Self::Solve(error) => error,
        })
    }
}

impl MateRequest {
    pub(super) fn solve(
        &self,
        clock: &dyn SearchClock,
        stop: &AtomicBool,
        on_progress: &mut dyn FnMut(MateProgress),
        mut on_poll: Option<&mut dyn FnMut(u32)>,
    ) -> (Result<MateResult, MateSearchError>, bool) {
        let mut solver = match MateSolver::new(self.hash_size_mib) {
            Ok(solver) => solver,
            Err(error) => return (Err(MateSearchError::Table(error)), false),
        };
        let mut timed_out = false;
        let mut check_deadline = || {
            if !timed_out && self.movetime.is_some_and(|limit| clock.elapsed() >= limit) {
                timed_out = true;
                stop.store(true, Ordering::Relaxed);
            }
            timed_out
        };
        check_deadline();
        let needs_poll = self.movetime.is_some() || on_poll.is_some();
        let mut poll_deadline = |ply| {
            if !check_deadline()
                && let Some(poll) = &mut on_poll
            {
                poll(ply);
                // ホストへ制御を譲っている間も時間予算を消費する。
                check_deadline();
            }
        };
        let result = solver.solve_with_callbacks(
            &self.position,
            self.rules,
            self.goal,
            self.nodes.map_or(u64::MAX, NonZeroU64::get),
            self.max_ply,
            stop,
            clock,
            Some(on_progress),
            needs_poll.then_some(&mut poll_deadline),
        );
        (result.map_err(MateSearchError::Solve), check_deadline())
    }
}

impl UsiProtocol {
    pub(super) fn set_mate_goal(
        &mut self,
        value: Option<&str>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        self.mate_goal = match value {
            Some(value) if value.eq_ignore_ascii_case("any") => MateGoalOption::Any,
            Some(value) if value.eq_ignore_ascii_case("shortest") => MateGoalOption::Shortest,
            Some(value) if value.eq_ignore_ascii_case("shortest_and_cooks") => {
                MateGoalOption::ShortestAndCooks
            }
            Some(value) => {
                return write_error(output, &format!("invalid MateGoal value '{value}'"));
            }
            None => return write_error(output, "MateGoal requires a value"),
        };
        Ok(())
    }

    pub(super) fn set_mate_cook_extra_plies(
        &mut self,
        value: Option<&str>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(value) = value else {
            return write_error(output, "MateCookExtraPlies requires a value");
        };
        let Some(value) = parse_spin(value, 0, usize::from(u8::MAX)) else {
            return write_error(
                output,
                "MateCookExtraPlies must be an integer from 0 to 255",
            );
        };
        self.mate_cook_scope.extra_plies = value as u8;
        Ok(())
    }

    pub(super) fn set_mate_cook_final_move(
        &mut self,
        value: Option<&str>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        self.mate_cook_scope.count_final_move = match value {
            Some(value) if value.eq_ignore_ascii_case("true") => true,
            Some(value) if value.eq_ignore_ascii_case("false") => false,
            Some(_) => return write_error(output, "MateCookFinalMove must be true or false"),
            None => return write_error(output, "MateCookFinalMove requires a value"),
        };
        Ok(())
    }

    pub(super) fn mate_search_goal(&self) -> MateGoal {
        match self.mate_goal {
            MateGoalOption::Any => MateGoal::Any,
            MateGoalOption::Shortest => MateGoal::Shortest,
            MateGoalOption::ShortestAndCooks => MateGoal::ShortestAndCooks(self.mate_cook_scope),
        }
    }

    pub(super) fn start_go_mate(
        &mut self,
        tokens: &[&str],
        output: &mut dyn Write,
    ) -> io::Result<Option<MateRequest>> {
        let Some(engine) = self.go_game(output)? else {
            return Ok(None);
        };
        let (movetime, nodes) = match parse_go_mate_config(tokens) {
            Ok(config) => config,
            Err(error) => {
                write_error(output, &error.to_string())?;
                return Ok(None);
            }
        };
        let searcher = self
            .searcher
            .as_ref()
            .expect("idle protocol must own its searcher");
        if !self.isready_completed || !searcher.is_evaluation_prepared() {
            write_error(output, &searcher.not_prepared_error().to_string())?;
            return Ok(None);
        }
        let game = engine.game();
        let position = game.position().clone();
        let rules = MateRules::from(game.rules());
        let hash_size_mib = searcher.hash_size_mib();
        self.searcher
            .as_mut()
            .expect("idle protocol must own its searcher")
            .release_transposition_table_for_mate();
        let search_id = self.allocate_search_id();
        let goal = self.mate_search_goal();
        self.active = Some(ActiveSearch::RunningMate {
            id: search_id,
            unbounded: movetime.is_none() && nodes.is_none(),
            end: SearchEnd::Natural,
            goal,
        });
        Ok(Some(MateRequest {
            position,
            rules,
            goal,
            hash_size_mib,
            movetime,
            nodes,
            max_ply: NonZeroU32::new(MAX_PLY).unwrap(),
            search_id,
        }))
    }

    /// Reports periodic visit statistics or the acceptance of a mate search stage.
    /// Ignores progress from stale IDs or cancelled searches.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if writing to `output` fails.
    pub fn handle_mate_progress(
        &mut self,
        search_id: u64,
        progress: MateProgress,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        if matches!(self.active, Some(ActiveSearch::RunningMate { id, end, .. })
            if id == search_id && end != SearchEnd::Discard)
        {
            let elapsed = progress.elapsed();
            let visits = progress.visits();
            if let Some((stage, plies)) = progress.stage() {
                let name = match stage {
                    MateStage::Exists => "exists",
                    MateStage::UpperBound => "upper",
                    MateStage::Shortest => "shortest",
                    MateStage::MainLine => "main_line",
                    MateStage::Cooks => "cooks",
                };
                writeln!(
                    output,
                    "info string mate-stage name={name} plies={plies} visits={visits} time_us={}",
                    elapsed.as_micros()
                )?;
            } else {
                writeln!(
                    output,
                    "info time {} nodes {visits} nps {}",
                    elapsed.as_millis(),
                    nodes_per_second(visits, elapsed)
                )?;
            }
            output.flush()?;
        }
        Ok(())
    }

    /// Accepts the result of a mate search without reclaiming a normal searcher.
    ///
    /// Callers driving [`super::IdleAction::StartMate`] directly must monitor the time limit
    /// and determine `timed_out`.
    /// Pass `timed_out` if the time limit expired. With goals other than [`MateGoal::Any`], the
    /// deadline must also be checked before the solver accepts each stage via its poll callback; passing
    /// `timed_out` here does not revoke an accepted conclusion. A matching completion returns
    /// the session to idle and reports `checkmate` unless cancelled. Completion from a stale ID
    /// is ignored.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if writing to `output` fails or if a driver supplies a solver
    /// error that cannot arise from a valid [`MateRequest`].
    pub fn handle_mate_finished(
        &mut self,
        search_id: u64,
        result: Result<MateResult, MateSearchError>,
        timed_out: bool,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(ActiveSearch::RunningMate { id, end, goal, .. }) = self.active else {
            return Ok(());
        };
        if search_id != id {
            return Ok(());
        }
        self.active = None;
        if end == SearchEnd::Discard {
            return Ok(());
        }
        match result {
            Ok(result) => {
                let game = self.engine()?.game();
                write_result(
                    output,
                    game.position(),
                    game.rules().moves,
                    &result,
                    goal,
                    timed_out,
                    end,
                )?;
            }
            Err(error) => {
                let reason = match error {
                    MateSearchError::Table(_) => "tt_alloc_failed",
                    MateSearchError::Solve(MateSolveError::InvalidDefenderRoyals { .. }) => {
                        "invalid_defender_royals"
                    }
                    MateSearchError::Solve(MateSolveError::NoLegalMoves) => "no_legal_moves",
                    MateSearchError::Solve(MateSolveError::MaxPlyExceeded { .. }) => {
                        return Err(io::Error::other(error));
                    }
                };
                writeln!(output, "info string mate-stats error={reason}")?;
                writeln!(output, "checkmate timeout")?;
            }
        }
        output.flush()
    }

    /// Clears the matching mate search without output. Does nothing for stale IDs.
    pub fn abandon_mate_search(&mut self, search_id: u64) {
        if matches!(self.active, Some(ActiveSearch::RunningMate { id, .. }) if id == search_id) {
            self.active = None;
        }
    }
}

fn parse_go_mate_config(
    tokens: &[&str],
) -> Result<(Option<Duration>, Option<NonZeroU64>), GoError> {
    let mut mate_limit = None;
    let mut nodes = None;
    let mut tokens = tokens.iter().copied();
    while let Some(argument) = tokens.next() {
        match argument {
            "mate" => {
                if mate_limit.is_some() {
                    return Err(GoError::Repeated("mate"));
                }
                mate_limit = Some(match tokens.next() {
                    Some("infinite") => None,
                    Some(value) => Some(Duration::from_millis(
                        value
                            .parse::<NonZeroU64>()
                            .map_err(|_| GoError::InvalidMateLimit)?
                            .get(),
                    )),
                    None => return Err(GoError::InvalidMateLimit),
                });
            }
            "nodes" => {
                if nodes.is_some() {
                    return Err(GoError::Repeated("nodes"));
                }
                let value = tokens
                    .next()
                    .and_then(|value| value.parse::<NonZeroU64>().ok());
                nodes = Some(value.ok_or(GoError::InvalidNumber {
                    name: "nodes",
                    positive: true,
                })?);
            }
            _ => return Err(GoError::UnsupportedArgument(argument.to_owned())),
        }
    }
    Ok((mate_limit.ok_or(GoError::InvalidMateLimit)?, nodes))
}

// 通常形の16キーを次の順で出す:
// verified, core, verification, reason, visits, nodes, research_nodes, verifier_positions,
// store_failures, researches, contradictions, reuses, core_us, verify_us, research_us, total_us。
// verified と core は mate / nomate / unknown。時間はマイクロ秒で、nodes は展開節点数、
// visits は節点予算を消費した訪問数、reuses は記録表と下界表の命中数を指す。
// 再出現による通常の終端は reuses にも contradictions にも数えない。
// verification=passed の reason は none。rejected の理由は、優先順に contradiction,
// approx_immediate_win, approx_immediate_draw, approx_repetition, approx_max_ply。
// incomplete の理由の優先順は stopped, timeout, node_budget, max_ply, no_witness。
// not_started の理由は stopped, timeout, node_budget に限る。
// 停止フラグによる中断では外部停止が期限に優先する。後着の stop は既に確定した
// 理由を変えない。目標が any の場合は、応答時点の期限切れで通過結果も incomplete / timeout にする。
// エラー形は error=<理由> だけを持ち、理由は tt_alloc_failed, invalid_defender_royals,
// no_legal_moves のいずれか。取消しでは統計行も出さない。
pub(super) fn write_result(
    output: &mut dyn Write,
    position: &Position,
    move_rules: MoveRules,
    result: &MateResult,
    goal: MateGoal,
    timed_out: bool,
    end: SearchEnd,
) -> io::Result<()> {
    let core = match result.core_status() {
        MateCoreStatus::Mate(_) => "mate",
        MateCoreStatus::NoMate => "nomate",
        MateCoreStatus::Unknown => "unknown",
    };
    let mut verification = result.verification_status();
    let mut verified = result.verified_status();
    if goal == MateGoal::Any && timed_out && verification == VerificationStatus::Passed {
        // 定期照会の間に検証まで完走しても、期限後の結果は受理しない。
        verification = VerificationStatus::Incomplete;
        verified = MateStatus::Unknown;
    }
    let verified_text = match verified {
        MateStatus::Mate => "mate",
        MateStatus::NoMate => "nomate",
        MateStatus::Unknown => "unknown",
    };
    let solver_reason = result.reason();
    let (verification_text, reason) = match verification {
        VerificationStatus::Passed => ("passed", "none"),
        VerificationStatus::Rejected => ("rejected", reason_text(solver_reason)),
        VerificationStatus::Incomplete | VerificationStatus::NotStarted => {
            let phase = if verification == VerificationStatus::Incomplete {
                "incomplete"
            } else {
                "not_started"
            };
            let reason = match solver_reason {
                None if timed_out => "timeout",
                Some(MateReason::Stopped) if timed_out && end != SearchEnd::Report => "timeout",
                reason => reason_text(reason),
            };
            (phase, reason)
        }
    };
    if verified == MateStatus::NoMate {
        writeln!(
            output,
            "info string mate search considers checks and captures of the last royal only"
        )?;
    }
    let stats = result.stats();
    writeln!(
        output,
        "info string mate-stats verified={verified_text} core={core} verification={verification_text} reason={reason} visits={} nodes={} research_nodes={} verifier_positions={} store_failures={} researches={} contradictions={} reuses={} core_us={} verify_us={} research_us={} total_us={}",
        stats.visits(),
        stats.expanded_nodes(),
        stats.research_nodes(),
        stats.verifier_positions(),
        stats.store_failures(),
        stats.researches(),
        stats.contradictions(),
        stats.reuses(),
        stats.core_duration().as_micros(),
        stats.verify_duration().as_micros(),
        stats.research_duration().as_micros(),
        stats.total_duration().as_micros(),
    )?;
    match verified {
        MateStatus::Mate => {
            if goal != MateGoal::Any {
                write_shortest(output, result, timed_out, end)?;
            }
            if matches!(goal, MateGoal::ShortestAndCooks(_)) {
                write_cook(output, position, move_rules, result.cook(), timed_out, end)?;
            }
            write!(output, "checkmate")?;
            write_mate_moves(output, position, move_rules, result.moves())
        }
        MateStatus::NoMate => writeln!(output, "checkmate nomate"),
        MateStatus::Unknown => writeln!(output, "checkmate timeout"),
    }
}

fn write_shortest(
    output: &mut dyn Write,
    result: &MateResult,
    timed_out: bool,
    end: SearchEnd,
) -> io::Result<()> {
    let (status, plies, reason) = match (result.shortest(), result.main_line()) {
        (MateShortest::UpperBound(reason), _) => (
            "upper_bound",
            result.upper_bound().expect("verified mate has upper bound"),
            reason,
        ),
        (MateShortest::Exact(plies), MateMainLine::UpperBound(reason)) => ("exact", plies, reason),
        (MateShortest::Exact(plies), MateMainLine::Restored) => {
            return writeln!(
                output,
                "info string mate-shortest status=exact plies={plies} line=restored"
            );
        }
        _ => return Err(io::Error::other("verified mate lacks shortest outcome")),
    };
    let reason = stage_reason(reason, timed_out, end);
    writeln!(
        output,
        "info string mate-shortest status={status} plies={plies} line=upper_bound reason={reason}"
    )
}

fn write_cook(
    output: &mut dyn Write,
    root: &Position,
    move_rules: MoveRules,
    cook: &MateCook,
    timed_out: bool,
    end: SearchEnd,
) -> io::Result<()> {
    let final_move = |counted| if counted { "counted" } else { "skipped" };
    let reason = |reason| stage_reason(reason, timed_out, end);
    match cook {
        MateCook::Found(cook) => {
            let ply = cook.ply();
            let mut position = root.clone();
            for &mv in &cook.moves()[..ply as usize] {
                position.make_move_unchecked(mv, move_rules);
            }
            let alternative = usi::text_generated(&position, cook.alternative());
            let (plies_status, line, stop_reason) = match cook.line_status() {
                MateCookLine::Restored => ("exact", "restored", None),
                MateCookLine::ExactLengthUpperBoundLine(r) => ("exact", "upper_bound", Some(r)),
                MateCookLine::UpperBound(r) => ("upper_bound", "upper_bound", Some(r)),
            };
            write!(
                output,
                "info string mate-cook status=found limit={} final_move={} ply={ply} move={alternative} plies={} plies_status={plies_status} line={line}",
                cook.limit(),
                final_move(cook.final_move_counted()),
                cook.plies()
            )?;
            if let Some(r) = stop_reason {
                write!(output, " reason={}", reason(r))?;
            }
            write!(output, " moves")?;
            write_mate_moves(output, root, move_rules, cook.moves())
        }
        MateCook::None {
            limit,
            final_move_counted,
        } => writeln!(
            output,
            "info string mate-cook status=none limit={limit} final_move={}",
            final_move(*final_move_counted)
        ),
        MateCook::Unknown {
            limit,
            final_move_counted,
            reason: r,
        } => writeln!(
            output,
            "info string mate-cook status=unknown limit={limit} final_move={} reason={}",
            final_move(*final_move_counted),
            reason(*r)
        ),
        MateCook::Unstarted(r) => writeln!(
            output,
            "info string mate-cook status=unknown reason={}",
            reason(*r)
        ),
        MateCook::NotRequested => Err(io::Error::other("verified mate lacks cook outcome")),
    }
}

fn write_mate_moves(
    output: &mut dyn Write,
    root: &Position,
    move_rules: MoveRules,
    line: &[Move],
) -> io::Result<()> {
    let mut position = root.clone();
    let mut moves = line.iter().copied().peekable();
    while let Some(mv) = moves.next() {
        write!(output, " {}", usi::text_generated(&position, mv))?;
        if moves.peek().is_some() {
            position.make_move_unchecked(mv, move_rules);
        }
    }
    writeln!(output)
}

fn stage_reason(reason: MateReason, timed_out: bool, end: SearchEnd) -> &'static str {
    if reason == MateReason::Stopped && timed_out && end != SearchEnd::Report {
        "timeout"
    } else {
        reason_text(Some(reason))
    }
}

fn reason_text(reason: Option<MateReason>) -> &'static str {
    match reason {
        None => "none",
        Some(MateReason::NodeBudget) => "node_budget",
        Some(MateReason::Stopped) => "stopped",
        Some(MateReason::MaxPly) => "max_ply",
        Some(MateReason::NoWitness) => "no_witness",
        Some(MateReason::ApproxImmediateWin) => "approx_immediate_win",
        Some(MateReason::ApproxImmediateDraw) => "approx_immediate_draw",
        Some(MateReason::ApproxRepetition) => "approx_repetition",
        Some(MateReason::ApproxMaxPly) => "approx_max_ply",
        Some(MateReason::Contradiction) => "contradiction",
    }
}
