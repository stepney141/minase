use minase_core::movegen::CheckContext;
use minase_core::{Color, GameResult, Move, MoveGenerator};

use super::{
    InternalAnswer, MateReason, MateReferee, MateStage, Status, Work, captures_last_royal,
};

/// Whether examination was run after restoring the principal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MateExamination {
    /// Examination was not requested, or no mate was accepted.
    NotRequested,
    /// The shortest length or provisional line could not be established.
    NotStarted(MateReason),
    /// Examination ran, possibly without finishing.
    Examined(MateExaminationReport),
}

/// Why an examination step could not be completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateExaminationReason {
    /// The search, verification or referee stopped the step.
    Search(MateReason),
    /// The graph's memory limit was reached.
    GraphLimit,
    /// Some candidates or branches remain unresolved.
    Undecided,
}

/// Whether the principal line was selected from the complete graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateSelection {
    /// The graph determined the principal line.
    Selected,
    /// The line is provisional for this reason.
    Provisional(MateExaminationReason),
}

/// Coverage of the search for longer alternative mates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateLonger {
    /// No extra plies were requested.
    Off,
    /// The entire principal line was scanned.
    Complete,
    /// The scan stopped before reaching the diagram.
    Partial {
        /// Earliest fully scanned position, measured from the diagram.
        from: u32,
        /// Why the scan stopped.
        reason: MateExaminationReason,
    },
    /// The requested scan did not run.
    Skipped(MateExaminationReason),
}

/// The result of looking for a merge back into the principal line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateMerge {
    /// The earliest merge was established at this ply.
    Earliest(u32),
    /// A merge was found at this ply, but an earlier merge may exist.
    Found(u32),
    /// The branch was fully explored and does not merge.
    None,
    /// No merge has been found and the branch is not fully explored.
    Unknown,
}

/// Classification and details of an alternative move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MateNoteKind {
    /// An equally long defensive alternative.
    Variation {
        /// Its merge status.
        merge: MateMerge,
        /// Verified continuation, when available.
        moves: Vec<Move>,
    },
    /// An equally long alternative on the last defensive turn before an attacking win.
    FinalReplyVariation {
        /// Its merge status.
        merge: MateMerge,
        /// Whether the reply prevents capture of all remaining royals on the next turn.
        escaping: bool,
        /// Verified continuation, when available.
        moves: Vec<Move>,
    },
    /// An equally long attack known not to merge.
    Cook {
        /// Verified continuation.
        moves: Vec<Move>,
    },
    /// An equally long attack known to merge.
    NonLimiting {
        /// Ply of the known merge.
        merge: u32,
        /// Whether this is the earliest merge.
        explored: bool,
        /// Verified continuation.
        moves: Vec<Move>,
    },
    /// An equally long attack whose merge is not known.
    SameLengthAttack {
        /// Verified continuation.
        moves: Vec<Move>,
    },
    /// An immediate win alternative on the final attacking turn.
    FinalMoveCook,
    /// A verified attack that requires more plies than the principal line.
    LongerCook {
        /// Verified upper bound after the alternative move.
        plies: u32,
        /// Verified continuation.
        moves: Vec<Move>,
    },
    /// A candidate whose query was inconclusive.
    Undecided {
        /// The query that could not reach a conclusion.
        scope: MateQueryScope,
        /// Why that query was inconclusive.
        reason: MateUndecidedReason,
    },
}

/// Which query could not classify a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateQueryScope {
    /// The query at the shortest mate length.
    SameLength,
    /// The query allowing additional plies.
    Longer,
}

/// A query failure that does not interrupt examination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateUndecidedReason {
    /// Verification reached the maximum ply.
    MaxPly,
    /// Verification could not obtain a witness move.
    NoWitness,
    /// The core omitted an immediate win.
    ApproxImmediateWin,
    /// The core omitted an immediate draw.
    ApproxImmediateDraw,
    /// The core's repetition approximation invalidated the conclusion.
    ApproxRepetition,
    /// The core's ply cutoff invalidated the conclusion.
    ApproxMaxPly,
}

impl MateUndecidedReason {
    fn from_query(reason: MateReason) -> Result<Self, MateReason> {
        match reason {
            MateReason::MaxPly => Ok(Self::MaxPly),
            MateReason::NoWitness => Ok(Self::NoWitness),
            MateReason::ApproxImmediateWin => Ok(Self::ApproxImmediateWin),
            MateReason::ApproxImmediateDraw => Ok(Self::ApproxImmediateDraw),
            MateReason::ApproxRepetition => Ok(Self::ApproxRepetition),
            MateReason::ApproxMaxPly => Ok(Self::ApproxMaxPly),
            MateReason::NodeBudget | MateReason::Stopped | MateReason::Contradiction => Err(reason),
        }
    }
}

impl From<MateUndecidedReason> for MateReason {
    fn from(reason: MateUndecidedReason) -> Self {
        match reason {
            MateUndecidedReason::MaxPly => Self::MaxPly,
            MateUndecidedReason::NoWitness => Self::NoWitness,
            MateUndecidedReason::ApproxImmediateWin => Self::ApproxImmediateWin,
            MateUndecidedReason::ApproxImmediateDraw => Self::ApproxImmediateDraw,
            MateUndecidedReason::ApproxRepetition => Self::ApproxRepetition,
            MateUndecidedReason::ApproxMaxPly => Self::ApproxMaxPly,
        }
    }
}

/// An individual finding on the returned principal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateNote {
    ply: u32,
    alternative: Move,
    kind: MateNoteKind,
}

impl MateNote {
    /// Number of principal-line plies before the branch.
    pub fn ply(&self) -> u32 {
        self.ply
    }

    /// The alternative move at the branch.
    pub fn alternative(&self) -> Move {
        self.alternative
    }

    /// The finding, including any continuation after the alternative move.
    pub fn kind(&self) -> &MateNoteKind {
        &self.kind
    }
}

/// Coverage of the same-length scan on the provisional principal line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateExaminedRange {
    /// The scan reached the diagram and its conclusion was accepted.
    Complete,
    /// The scan stopped or its conclusion was not accepted.
    Partial {
        /// Earliest accepted position, measured from the diagram.
        from: u32,
        /// Why the scan stopped.
        reason: MateExaminationReason,
    },
}

/// Findings and coverage of principal-line examination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateExaminationReport {
    selection: MateSelection,
    examined: MateExaminedRange,
    branches_complete: bool,
    longer: MateLonger,
    notes: Vec<MateNote>,
    not_same_length: usize,
    shorter_variation: usize,
    final_unescaping: usize,
}

impl MateExaminationReport {
    /// Whether the line was selected or remains provisional.
    pub fn selection(&self) -> MateSelection {
        self.selection
    }

    /// Coverage of the same-length scan.
    pub fn examined(&self) -> MateExaminedRange {
        self.examined
    }

    /// Whether every branch was fully explored.
    pub fn branches_complete(&self) -> bool {
        self.branches_complete
    }

    /// Coverage of the extended search.
    pub fn longer(&self) -> MateLonger {
        self.longer
    }

    /// Findings in branch-ply and move-generation order.
    pub fn notes(&self) -> &[MateNote] {
        &self.notes
    }

    /// Attacking candidates ruled out at the shortest length.
    pub fn not_same_length(&self) -> usize {
        self.not_same_length
    }

    /// Defensive replies that lose faster.
    pub fn shorter_variation(&self) -> usize {
        self.shorter_variation
    }

    /// Final defensive replies excluded for leaving the royals capturable.
    pub fn final_unescaping(&self) -> usize {
        self.final_unescaping
    }

    /// Whether every requested part of examination was completed.
    pub fn is_complete(&self) -> bool {
        self.examined == MateExaminedRange::Complete
            && self.branches_complete
            && self.selection == MateSelection::Selected
            && matches!(self.longer, MateLonger::Off | MateLonger::Complete)
    }
}

struct Candidate {
    ply: u32,
    order: usize,
    mv: Move,
}

impl Candidate {
    fn note(self, kind: MateNoteKind) -> (usize, MateNote) {
        (
            self.order,
            MateNote {
                ply: self.ply,
                alternative: self.mv,
                kind,
            },
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Attack {
    Main,
    NotSameLength,
    Note(MateNoteKind),
}

fn classify_attack(
    status: Status,
    attacker: Color,
    remaining: u32,
    main: bool,
    work: &mut Work<'_, '_, '_>,
    query: impl FnOnce(u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> Result<Attack, MateReason> {
    match (status, remaining) {
        (Status::Finished(GameResult::Win { winner, .. }), r) if winner == attacker => {
            if r != 1 {
                Err(work.contradiction())
            } else if main {
                Ok(Attack::Main)
            } else {
                Ok(Attack::Note(MateNoteKind::FinalMoveCook))
            }
        }
        (Status::Ongoing, 2..) if main => Ok(Attack::Main),
        (_, _) if main => Err(work.contradiction()),
        (Status::Ongoing, 2..) => match query(remaining - 1, work) {
            InternalAnswer::Mate {
                upper_bound,
                upper_bound_line,
                ..
            } => {
                if upper_bound != remaining - 1 {
                    return Err(work.contradiction());
                }
                Ok(Attack::Note(MateNoteKind::SameLengthAttack {
                    moves: upper_bound_line,
                }))
            }
            InternalAnswer::NoMate { .. } => Ok(Attack::NotSameLength),
            InternalAnswer::Unknown(reason) => Ok(Attack::Note(MateNoteKind::Undecided {
                scope: MateQueryScope::SameLength,
                reason: MateUndecidedReason::from_query(reason)?,
            })),
        },
        _ => Ok(Attack::NotSameLength),
    }
}

fn expand_attack(
    referee: &mut MateReferee,
    remaining: u32,
    main_move: Move,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
    mut record: impl FnMut(usize, Move, Attack),
) -> Result<(), MateReason> {
    let attacker = referee.position().side_to_move();
    visit_attacks(
        referee,
        work,
        |_, _| true,
        |referee, order, mv, status, work| {
            let answer = classify_attack(
                status,
                attacker,
                remaining,
                mv == main_move,
                work,
                |limit, work| query(referee, limit, work),
            )?;
            record(order, mv, answer);
            Ok(())
        },
    )
}

fn visit_attacks(
    referee: &mut MateReferee,
    work: &mut Work<'_, '_, '_>,
    mut include: impl FnMut(usize, Move) -> bool,
    mut inspect: impl FnMut(
        &mut MateReferee,
        usize,
        Move,
        Status,
        &mut Work<'_, '_, '_>,
    ) -> Result<(), MateReason>,
) -> Result<(), MateReason> {
    let generator = MoveGenerator::new(referee.rules().moves);
    let mut checks = CheckContext::default();
    for (order, mv) in referee.legal_moves().into_iter().enumerate() {
        if !include(order, mv)
            || !(captures_last_royal(referee.position(), mv)
                || checks.gives_check(referee.position(), &generator, mv))
        {
            continue;
        }
        work.visit(referee.ply())?;
        let (status, undo) = referee.play(mv).map_err(|_| work.contradiction())?;
        let result = inspect(referee, order, mv, status, work);
        referee.unplay(undo);
        result?;
    }
    Ok(())
}

fn backwards(
    referee: &mut MateReferee,
    main_line: &[Move],
    work: &mut Work<'_, '_, '_>,
    mut expand: impl FnMut(&mut MateReferee, u32, Move, &mut Work<'_, '_, '_>) -> Result<(), MateReason>,
) -> Result<(), MateReason> {
    referee.with_undos(main_line.len(), |referee, undos| {
        let attacker = referee.position().side_to_move();
        for (p, &mv) in main_line.iter().enumerate() {
            let (status, undo) = referee.play(mv).map_err(|_| work.contradiction())?;
            undos.push(undo);
            let valid = if p + 1 == main_line.len() {
                matches!(status, Status::Finished(GameResult::Win { winner, .. }) if winner == attacker)
            } else {
                status == Status::Ongoing
            };
            if !valid {
                return Err(work.contradiction());
            }
        }
        for (p, &mv) in main_line.iter().enumerate().rev() {
            referee.unplay(undos.pop().expect("replayed principal move"));
            expand(referee, p as u32, mv, work)?;
        }
        Ok(())
    })
}

pub(super) fn after_restoration(
    shortest: super::MateShortest,
    main_line: super::MateMainLine,
    examine: impl FnOnce() -> MateExaminationReport,
) -> MateExamination {
    use super::{MateMainLine, MateShortest};
    match (shortest, main_line) {
        (MateShortest::UpperBound(reason), _) | (_, MateMainLine::UpperBound(reason)) => {
            MateExamination::NotStarted(reason)
        }
        (MateShortest::Exact(_), MateMainLine::Restored) => MateExamination::Examined(examine()),
        _ => unreachable!("an accepted mate was passed to the shortest search"),
    }
}

pub(super) fn examine(
    referee: &mut MateReferee,
    main_line: &[Move],
    extra_plies: u8,
    max_ply: u32,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> MateExaminationReport {
    let n = main_line.len() as u32;
    let limit = n + u32::from(extra_plies);
    let extend = extra_plies != 0 && limit <= max_ply;
    let attacker = referee.position().side_to_move();
    let mut from = n;
    let mut not_same_length = 0;
    let mut notes = Vec::new();
    let scan = backwards(referee, main_line, work, |referee, ply, main, work| {
        let mut excluded = 0;
        if referee.position().side_to_move() == attacker {
            expand_attack(
                referee,
                n - ply,
                main,
                work,
                &mut query,
                |order, mv, decision| match decision {
                    Attack::Main => {}
                    Attack::NotSameLength => excluded += 1,
                    Attack::Note(kind) => notes.push(Candidate { ply, order, mv }.note(kind)),
                },
            )?;
        }
        if ply == 0 && !work.accept(n, Some(MateStage::Examined)) {
            return Err(MateReason::Stopped);
        }
        not_same_length += excluded;
        // Phase 2 does not claim coverage at a defender's turn.
        if referee.position().side_to_move() == attacker {
            from = ply;
        }
        Ok(())
    });
    let examined = match scan {
        Ok(()) => MateExaminedRange::Complete,
        Err(reason) => MateExaminedRange::Partial {
            from,
            reason: MateExaminationReason::Search(reason),
        },
    };
    let mut additional = Vec::new();
    let mut stop_reason = scan.err();
    let longer = if extra_plies == 0 {
        MateLonger::Off
    } else if !extend {
        MateLonger::Skipped(MateExaminationReason::Search(MateReason::MaxPly))
    } else if let Err(reason) = scan {
        MateLonger::Skipped(MateExaminationReason::Search(reason))
    } else {
        let mut from = n;
        let mut undecided = false;
        // The same-length findings are in reverse ply order and generation order per node.
        let mut unvisited = notes.as_slice();
        let extension = backwards(referee, main_line, work, |referee, ply, main, work| {
            if let Some(reason) = work.interruption() {
                return Err(reason);
            }
            if referee.position().side_to_move() == attacker {
                let (at_ply, rest) =
                    unvisited.split_at(unvisited.partition_point(|(_, note)| note.ply == ply));
                unvisited = rest;
                let mut excluded = at_ply.iter().peekable();
                visit_attacks(
                    referee,
                    work,
                    |order, mv| {
                        let noted = excluded.next_if(|(prior, _)| *prior == order).is_some();
                        mv != main && !noted
                    },
                    |referee, order, mv, status, work| {
                        if let Some(kind) = classify_longer(
                            status,
                            n - ply,
                            limit - ply - 1,
                            work,
                            |child_limit, work| query(referee, child_limit, work),
                        )? {
                            undecided |= matches!(kind, MateNoteKind::Undecided { .. });
                            additional.push(Candidate { ply, order, mv }.note(kind));
                        }
                        Ok(())
                    },
                )?;
            }
            if let Some(reason) = work.interruption() {
                return Err(reason);
            }
            if ply == 0 && !work.accept(n, None) {
                return Err(MateReason::Stopped);
            }
            from = ply;
            Ok(())
        });
        match extension {
            Ok(()) if undecided => MateLonger::Partial {
                from,
                reason: MateExaminationReason::Undecided,
            },
            Ok(()) => MateLonger::Complete,
            Err(reason) => {
                stop_reason = Some(reason);
                MateLonger::Partial {
                    from,
                    reason: MateExaminationReason::Search(reason),
                }
            }
        }
    };
    notes.append(&mut additional);
    notes.sort_unstable_by_key(|(order, note)| (note.ply, *order));
    MateExaminationReport {
        selection: MateSelection::Provisional(stop_reason.map_or(
            MateExaminationReason::Undecided,
            MateExaminationReason::Search,
        )),
        examined,
        branches_complete: false,
        longer,
        notes: notes.into_iter().map(|(_, note)| note).collect(),
        not_same_length,
        shorter_variation: 0,
        final_unescaping: 0,
    }
}

fn classify_longer(
    status: Status,
    min: u32,
    limit: u32,
    work: &mut Work<'_, '_, '_>,
    query: impl FnOnce(u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> Result<Option<MateNoteKind>, MateReason> {
    if status != Status::Ongoing {
        return Ok(None);
    }
    match query(limit, work) {
        InternalAnswer::Mate {
            upper_bound,
            upper_bound_line,
            ..
        } => {
            if !(min..=limit).contains(&upper_bound) {
                return Err(work.contradiction());
            }
            Ok(Some(MateNoteKind::LongerCook {
                plies: upper_bound,
                moves: upper_bound_line,
            }))
        }
        InternalAnswer::NoMate { .. } => Ok(None),
        InternalAnswer::Unknown(reason) => Ok(Some(MateNoteKind::Undecided {
            scope: MateQueryScope::Longer,
            reason: MateUndecidedReason::from_query(reason)?,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MateMainLine, MateShortest, MateStats, ZeroClock};
    use super::*;
    use minase_core::notation::{sfen::parse_extended_sfen, usi};
    use minase_core::{DrawReason, Rules, WinReason, rules::parse_rule_set};
    use std::sync::atomic::{AtomicBool, Ordering};

    impl MateNote {
        pub(crate) fn for_usi_test(ply: u32, alternative: Move, kind: MateNoteKind) -> Self {
            Self {
                ply,
                alternative,
                kind,
            }
        }
    }

    impl MateExaminationReport {
        pub(crate) fn for_usi_test(
            selection: MateSelection,
            examined: MateExaminedRange,
            branches_complete: bool,
            longer: MateLonger,
            notes: Vec<MateNote>,
            [not_same_length, shorter_variation, final_unescaping]: [usize; 3],
        ) -> Self {
            Self {
                selection,
                examined,
                branches_complete,
                longer,
                notes,
                not_same_length,
                shorter_variation,
                final_unescaping,
            }
        }
    }

    fn work(stop: &AtomicBool, limit: u64) -> Work<'_, '_, '_> {
        Work {
            limit,
            stats: MateStats::EMPTY,
            stop,
            clock: &ZeroClock,
            on_poll: None,
            on_progress: None,
        }
    }

    fn diagram(sfen: &str, rules: Rules) -> MateReferee {
        let root = parse_extended_sfen(sfen, rules.moves)
            .unwrap()
            .restore_position()
            .unwrap();
        MateReferee::new(&root, rules.into())
    }

    fn three_ply() -> (MateReferee, [Move; 3]) {
        let rules = Rules::from_codes(&parse_rule_set("L0,P0,R1,E2").unwrap()).unwrap();
        let referee = diagram("11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1", rules);
        let main =
            ["2d1c", "1a2a", "3d3a"].map(|text| usi::parse(referee.position(), text).unwrap());
        (referee, main)
    }

    fn no_mate() -> InternalAnswer {
        InternalAnswer::NoMate {
            reply: None,
            line: vec![],
        }
    }

    fn fake_mate(upper_bound: u32) -> InternalAnswer {
        InternalAnswer::Mate {
            first_move: None,
            upper_bound,
            upper_bound_line: vec![],
        }
    }

    #[test]
    fn examination_not_started_preserves_the_reason_from_either_required_stage() {
        for (shortest, main, reason) in [
            (
                MateShortest::UpperBound(MateReason::NodeBudget),
                MateMainLine::NotRequested,
                MateReason::NodeBudget,
            ),
            (
                MateShortest::Exact(3),
                MateMainLine::UpperBound(MateReason::Stopped),
                MateReason::Stopped,
            ),
        ] {
            assert_eq!(
                after_restoration(shortest, main, || panic!("no restored line")),
                MateExamination::NotStarted(reason)
            );
        }
    }

    #[test]
    fn examination_emits_examined_after_the_scan_even_with_unknowns_but_not_after_refusal() {
        for (unknown, refuse) in [(false, false), (true, false), (false, true)] {
            let (mut referee, main) = three_ply();
            let stop = AtomicBool::new(false);
            let mut stages = Vec::new();
            let mut stage = |progress: super::super::MateProgress| stages.extend(progress.stage());
            let mut poll = |_| stop.store(refuse, Ordering::Relaxed);
            let mut work = Work {
                on_progress: Some(&mut stage),
                on_poll: Some(&mut poll),
                ..work(&stop, 64)
            };
            let report = examine(&mut referee, &main, 0, 3, &mut work, |_, limit, _| {
                assert_eq!(limit, 2);
                if unknown {
                    InternalAnswer::Unknown(MateReason::NoWitness)
                } else {
                    no_mate()
                }
            });
            if refuse {
                let reason = MateExaminationReason::Search(MateReason::Stopped);
                assert_eq!(
                    report.examined(),
                    MateExaminedRange::Partial { from: 2, reason }
                );
                assert_eq!(report.selection(), MateSelection::Provisional(reason));
                assert_eq!(report.not_same_length(), 8);
                assert!(stages.is_empty());
            } else {
                assert_eq!(report.examined(), MateExaminedRange::Complete);
                assert_eq!(stages, [(MateStage::Examined, 3)]);
                assert_eq!(
                    report.notes().iter().any(|note| matches!(
                        note.kind(),
                        MateNoteKind::Undecided {
                            scope: MateQueryScope::SameLength,
                            reason: MateUndecidedReason::NoWitness,
                        }
                    )),
                    unknown
                );
            }
        }
    }

    #[test]
    fn article_21_examination_extension_keeps_earlier_notes_when_root_query_stops() {
        let (mut referee, main) = three_ply();
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 64);
        let mut first = true;
        let report = examine(
            &mut referee,
            &main,
            2,
            5,
            &mut work,
            |child, limit, _| match (child.ply(), limit) {
                (3, 2) if first => {
                    first = false;
                    fake_mate(2)
                }
                (_, 2) => no_mate(),
                (1, 4) => InternalAnswer::Unknown(MateReason::Stopped),
                pair => panic!("unexpected query: {pair:?}"),
            },
        );
        let reason = MateExaminationReason::Search(MateReason::Stopped);
        assert_eq!(report.selection(), MateSelection::Provisional(reason));
        assert_eq!(report.longer(), MateLonger::Partial { from: 1, reason });
        let [note] = report.notes() else {
            panic!("{report:?}")
        };
        assert_eq!(note.ply(), 2);
        assert_eq!(
            note.kind(),
            &MateNoteKind::LongerCook {
                plies: 2,
                moves: vec![]
            }
        );
    }

    #[test]
    fn article_21_examination_extension_rejects_wrong_bounds_and_marks_unresolved_queries() {
        for bound in [None, Some(0), Some(3)] {
            let (mut referee, main) = three_ply();
            let stop = AtomicBool::new(false);
            let mut work = work(&stop, 64);
            let mut first = true;
            let report = examine(&mut referee, &main, 2, 5, &mut work, |child, limit, _| {
                if child.ply() == 3 && first {
                    first = false;
                    assert_eq!(limit, 2);
                    bound.map_or(InternalAnswer::Unknown(MateReason::NoWitness), fake_mate)
                } else {
                    no_mate()
                }
            });
            assert_eq!(report.not_same_length(), 15);
            if bound.is_none() {
                assert_eq!(
                    report.longer(),
                    MateLonger::Partial {
                        from: 0,
                        reason: MateExaminationReason::Undecided
                    }
                );
                let [note] = report.notes() else {
                    panic!("{report:?}")
                };
                assert_eq!(note.ply(), 2);
                assert_eq!(
                    note.kind(),
                    &MateNoteKind::Undecided {
                        scope: MateQueryScope::Longer,
                        reason: MateUndecidedReason::NoWitness,
                    }
                );
            } else {
                let reason = MateExaminationReason::Search(MateReason::Contradiction);
                assert_eq!(report.longer(), MateLonger::Partial { from: 3, reason });
                assert_eq!(report.selection(), MateSelection::Provisional(reason));
                assert_eq!(work.stats.contradictions(), 1);
                assert!(report.notes().is_empty());
            }
        }
    }

    #[test]
    fn examination_extension_checks_remaining_budget_and_its_final_acceptance() {
        let stop = AtomicBool::new(false);
        for (limit, refuse, expected) in [
            (
                17,
                false,
                MateLonger::Partial {
                    from: 3,
                    reason: MateExaminationReason::Search(MateReason::NodeBudget),
                },
            ),
            (
                64,
                true,
                MateLonger::Partial {
                    from: 1,
                    reason: MateExaminationReason::Search(MateReason::Stopped),
                },
            ),
        ] {
            let (mut referee, main) = three_ply();
            let mut polls = 0;
            let mut poll = |_| {
                polls += 1;
                stop.store(refuse && polls == 2, Ordering::Relaxed);
            };
            let mut work = Work {
                on_poll: Some(&mut poll),
                ..work(&stop, limit)
            };
            let report = examine(&mut referee, &main, 2, 5, &mut work, |child, limit, _| {
                if !refuse {
                    assert_eq!((child.ply(), limit), (1, 2));
                }
                no_mate()
            });
            assert_eq!(report.examined(), MateExaminedRange::Complete);
            assert_eq!(report.longer(), expected);
        }
    }

    #[test]
    fn article_21_examination_extension_polls_even_without_eligible_candidates() {
        // This diagram has only one destination for the attacker: the last royal.
        for (limit, stop_at_acceptance, reason) in [
            (2, false, MateReason::NodeBudget),
            (64, true, MateReason::Stopped),
        ] {
            let mut referee = diagram(
                "11k/11P/12/12/12/12/12/12/12/12/12/12 b - 1",
                Rules::LISHOGI,
            );
            let main = usi::parse(referee.position(), "1b1a+").unwrap();
            let stop = AtomicBool::new(false);
            let mut polls = 0;
            let mut poll = |_| {
                polls += 1;
                stop.store(polls == 2 && stop_at_acceptance, Ordering::Relaxed);
            };
            let mut work = Work {
                on_poll: Some(&mut poll),
                ..work(&stop, limit)
            };
            let report = examine(&mut referee, &[main], 2, 3, &mut work, |_, _, _| {
                panic!("the pawn's only destination is a royal capture")
            });
            assert_eq!(report.examined(), MateExaminedRange::Complete);
            assert_eq!(work.stats.visits(), 2);
            assert_eq!(
                report.longer(),
                MateLonger::Partial {
                    from: 1,
                    reason: MateExaminationReason::Search(reason),
                }
            );
        }
    }

    #[test]
    fn article_21_attack_expansion_aborts_the_whole_node_on_contradiction() {
        let (mut referee, main) = three_ply();
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 64);
        let mut queries = 0;
        let outcome = expand_attack(
            &mut referee,
            3,
            main[0],
            &mut work,
            |_, limit, _| {
                queries += 1;
                assert_eq!(limit, 2);
                fake_mate(1)
            },
            |_, _, _| {},
        );
        assert_eq!(outcome, Err(MateReason::Contradiction));
        assert_eq!(queries, 1);
        assert_eq!(work.stats.contradictions(), 1);
        assert_eq!(referee.ply(), 0);
    }

    #[test]
    fn article_21_final_principal_move_is_registered_without_query_and_contradicts_a_longer_label()
    {
        let sfen = "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1";
        for remaining in [1, 2] {
            let mut referee = diagram(sfen, Rules::LISHOGI);
            let mv = usi::parse(referee.position(), "1b1a").unwrap();
            let stop = AtomicBool::new(false);
            let mut work = work(&stop, 64);
            let mut principal = Vec::new();
            let outcome = expand_attack(
                &mut referee,
                remaining,
                mv,
                &mut work,
                |_, _, _| {
                    assert!(
                        remaining > 1,
                        "neither principal nor alternative needs querying"
                    );
                    no_mate()
                },
                |_, candidate, attack| {
                    if candidate == mv {
                        principal.push(attack);
                    }
                },
            );
            if remaining == 1 {
                assert_eq!(outcome, Ok(()));
                assert_eq!(principal, [Attack::Main]);
            } else {
                assert_eq!(outcome, Err(MateReason::Contradiction));
                assert_eq!(work.stats.contradictions(), 1);
            }
        }
    }

    #[test]
    fn articles_21_and_34_examination_extension_never_queries_nonongoing_children() {
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 64);
        for status in [
            Status::Recurrence { ply: 0 },
            Status::Finished(GameResult::Win {
                winner: Color::White,
                reason: WinReason::PieceExhaustion,
            }),
            Status::Finished(GameResult::Draw {
                reason: DrawReason::PieceExhaustion,
            }),
        ] {
            assert_eq!(
                classify_longer(status, 1, 2, &mut work, |_, _| panic!(
                    "a terminal or recurrent candidate cannot be extended"
                )),
                Ok(None),
            );
        }
    }

    #[test]
    fn articles_21_and_34_attack_expansion_classifies_referee_outcomes_and_exact_bounds() {
        let stop = AtomicBool::new(false);
        let mut work = Work {
            limit: 0,
            stats: MateStats::EMPTY,
            stop: &stop,
            clock: &ZeroClock,
            on_poll: None,
            on_progress: None,
        };
        let win = |winner| {
            Status::Finished(GameResult::Win {
                winner,
                reason: WinReason::RoyalCapture,
            })
        };
        for (status, r, main, expected) in [
            (
                win(Color::Black),
                1,
                false,
                Ok(Attack::Note(MateNoteKind::FinalMoveCook)),
            ),
            (win(Color::Black), 2, false, Err(MateReason::Contradiction)),
            (win(Color::White), 2, false, Ok(Attack::NotSameLength)),
            (
                Status::Finished(GameResult::Draw {
                    reason: DrawReason::PieceExhaustion,
                }),
                3,
                false,
                Ok(Attack::NotSameLength),
            ),
            (
                Status::Recurrence { ply: 0 },
                3,
                false,
                Ok(Attack::NotSameLength),
            ),
            (Status::Ongoing, 1, false, Ok(Attack::NotSameLength)),
            (Status::Ongoing, 3, true, Ok(Attack::Main)),
        ] {
            assert_eq!(
                classify_attack(status, Color::Black, r, main, &mut work, |_, _| panic!(
                    "this referee result needs no query"
                )),
                expected
            );
        }

        for (answer, expected) in [
            (
                InternalAnswer::Mate {
                    first_move: None,
                    upper_bound: 2,
                    upper_bound_line: vec![],
                },
                Ok(Attack::Note(MateNoteKind::SameLengthAttack {
                    moves: vec![],
                })),
            ),
            (
                InternalAnswer::Mate {
                    first_move: None,
                    upper_bound: 1,
                    upper_bound_line: vec![],
                },
                Err(MateReason::Contradiction),
            ),
            (
                InternalAnswer::Mate {
                    first_move: None,
                    upper_bound: 3,
                    upper_bound_line: vec![],
                },
                Err(MateReason::Contradiction),
            ),
            (
                InternalAnswer::NoMate {
                    reply: None,
                    line: vec![],
                },
                Ok(Attack::NotSameLength),
            ),
            (
                InternalAnswer::Unknown(MateReason::ApproxRepetition),
                Ok(Attack::Note(MateNoteKind::Undecided {
                    scope: MateQueryScope::SameLength,
                    reason: MateUndecidedReason::ApproxRepetition,
                })),
            ),
            (
                InternalAnswer::Unknown(MateReason::Contradiction),
                Err(MateReason::Contradiction),
            ),
            (
                InternalAnswer::Unknown(MateReason::Stopped),
                Err(MateReason::Stopped),
            ),
            (
                InternalAnswer::Unknown(MateReason::NodeBudget),
                Err(MateReason::NodeBudget),
            ),
        ] {
            assert_eq!(
                classify_attack(
                    Status::Ongoing,
                    Color::Black,
                    3,
                    false,
                    &mut work,
                    |limit, _| {
                        assert_eq!(limit, 2);
                        answer
                    }
                ),
                expected
            );
        }
    }
}
