use super::check::AttackCandidates;
use minase_core::{Color, GameResult, Move, MoveGenerator};

use super::{InternalAnswer, MateReason, MateReferee, MateStage, Status, Work};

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
    /// All eligible moves on the returned line were checked and none remains unresolved.
    Complete,
    /// The scan was interrupted, or some queries were inconclusive.
    Partial {
        /// Earliest position covered by the scan, measured in plies from the diagram.
        /// Zero is possible when all queries were attempted but some were inconclusive.
        from: u32,
        /// Why the scan did not establish a complete result.
        reason: MateExaminationReason,
    },
    /// The requested scan did not run, for example because the requested length
    /// exceeded the search's ply limit.
    Skipped(MateExaminationReason),
}

/// Whether an optimal continuation reaches a later node of the returned principal line.
///
/// A merge can occur immediately after the alternative move or at the finish.
/// The ply is measured from the diagram. One merging route suffices even if
/// other optimal routes do not merge.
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

/// Classification and details of an alternative move on the returned principal line.
///
/// A continuation starts *after* the alternative move. For a fully explored
/// same-length branch it follows the earliest merge if one exists, choosing the
/// first route in move-generation order and continuing along the principal line.
/// Otherwise it follows the same finish criteria as principal-line selection.
/// For an unfinished branch, an attacking alternative retains the verified
/// query witness, which need not use optimal defensive replies; a defensive
/// alternative has no continuation. Longer mates always use their query witness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MateNoteKind {
    /// An equally long defensive alternative.
    Variation {
        /// Its merge status.
        merge: MateMerge,
        /// Verified continuation, when available.
        moves: Vec<Move>,
    },
    /// An equally long defensive alternative two plies before the finish,
    /// when the principal line ends with an attacking move.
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
        /// Whether all reachable off-line nodes were resolved, proving this is the earliest merge.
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
    /// A verified attack that mates within the extension but not at the shortest length.
    /// Longer mates are not classified by merge status.
    LongerCook {
        /// Verified upper bound in plies after the alternative move, not an exact length.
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
    /// The scan reached the diagram and was accepted. This describes coverage, not
    /// whether every candidate was resolved or every off-line branch was explored.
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
///
/// Once the graph is complete, the selected line and same-length findings do not
/// depend on transposition-table capacity. Partial findings and extended-search witnesses can
/// depend on the search's progress. In a partial report, an absent note does not
/// establish that there is no alternative. Even a complete report says nothing about
/// mates beyond the requested length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateExaminationReport {
    selection: MateSelection,
    examined: MateExaminedRange,
    branches_complete: bool,
    graph_complete: bool,
    longer: MateLonger,
    notes: Vec<MateNote>,
    not_same_length: usize,
    shorter_variation: usize,
    final_unescaping: usize,
}

impl MateExaminationReport {
    /// Whether the line was selected or remains provisional.
    ///
    /// Selection minimizes the final piece count, then the area of the smallest
    /// rectangle containing the pieces, then maximizes the attacker's piece value
    /// and minimizes the defender's. Remaining ties use the earliest sequence in
    /// legal move-generation order, starting at the diagram. Selection requires
    /// a fully resolved optimal graph.
    pub fn selection(&self) -> MateSelection {
        self.selection
    }

    /// Coverage of the same-length scan.
    pub fn examined(&self) -> MateExaminedRange {
        self.examined
    }

    /// Whether the line scan was accepted and every off-line branch was resolved
    /// up to its return to the line. This does not require every candidate on
    /// the principal line itself to be resolved.
    pub fn branches_complete(&self) -> bool {
        self.branches_complete
    }

    /// Whether all optimal branches and principal positions were fully resolved.
    pub fn graph_complete(&self) -> bool {
        self.graph_complete
    }

    /// Coverage of the extended search.
    pub fn longer(&self) -> MateLonger {
        self.longer
    }

    /// Findings in branch-ply and move-generation order.
    pub fn notes(&self) -> &[MateNote] {
        &self.notes
    }

    /// Number of attacks ruled out at the shortest length at fully scanned positions
    /// on the returned line. Unresolved or unchecked candidates do not count;
    /// a verified longer mate does not remove its move from this count.
    pub fn not_same_length(&self) -> usize {
        self.not_same_length
    }

    /// Number of defensive replies that lose faster at fully scanned positions
    /// on the returned line.
    pub fn shorter_variation(&self) -> usize {
        self.shorter_variation
    }

    /// Number of replies excluded at the final defensive turn two plies before
    /// the finish: they allow immediate capture of all royals, while at least one
    /// continuing reply prevents it. No replies are counted at an unfinished position.
    pub fn final_unescaping(&self) -> usize {
        self.final_unescaping
    }

    /// Whether the line scan and branches are complete, selection was accepted,
    /// and the extended search either finished or was not requested.
    pub fn is_complete(&self) -> bool {
        self.examined == MateExaminedRange::Complete
            && self.branches_complete
            && self.selection == MateSelection::Selected
            && matches!(self.longer, MateLonger::Off | MateLonger::Complete)
    }
}

mod graph;

impl From<MateReason> for MateExaminationReason {
    fn from(reason: MateReason) -> Self {
        Self::Search(reason)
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

// R は着手前の最短詰み手数。即勝ちは R=1 のときだけ辺で、R>1 なら矛盾。
// 他の終局・再出現、および R=1 での継続は同手数で詰まない。
// R>1 で継続する別の手は、指した1手を引いた R−1 手以内を照会する。
// 詰みの上界は R−1 と一致しなければ矛盾。不詰は除外、不明は理由に従って扱う。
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

fn expand_attack<E: From<MateReason>>(
    referee: &mut MateReferee,
    remaining: u32,
    main_move: impl Into<Option<Move>>,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
    mut record: impl FnMut(
        usize,
        Move,
        Attack,
        &minase_core::Position,
        &mut Work<'_, '_, '_>,
    ) -> Result<(), E>,
) -> Result<(), E> {
    let main_move = main_move.into();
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
                Some(mv) == main_move,
                work,
                |limit, work| query(referee, limit, work),
            )?;
            record(order, mv, answer, referee.position(), work)
        },
    )
}

fn visit_attacks<E: From<MateReason>>(
    referee: &mut MateReferee,
    work: &mut Work<'_, '_, '_>,
    mut include: impl FnMut(usize, Move) -> bool,
    mut inspect: impl FnMut(
        &mut MateReferee,
        usize,
        Move,
        Status,
        &mut Work<'_, '_, '_>,
    ) -> Result<(), E>,
) -> Result<(), E> {
    let rules = referee.rules();
    let generator = MoveGenerator::new(rules.moves);
    let mut candidates = AttackCandidates::new(referee.position(), rules);
    for (order, mv) in referee.legal_moves().into_iter().enumerate() {
        if !include(order, mv)
            || candidates
                .classify(referee.position(), rules.moves, &generator, mv)
                .is_none()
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Defense {
    Edge,
    Deferred,
    Shorter,
    Undecided(MateUndecidedReason),
}

// 即勝ちは R=1 なら辺、それ以外なら短い変化。他の終局・再出現、および
// R=1 での継続は矛盾。継続して逃れない応手は次の1手で全王駒を取れるため、
// R>2 では照会なしで短い変化。R=2 では全応手の結論が出るまで保留する。
// 継続して逃れる応手は R=2 では辺。R>2 では着手後の R−1 より短く詰むか
// （R−2 手以内）を照会する。詰みは短い変化、不詰は辺、範囲外の上界は矛盾。
fn classify_defense(
    status: Status,
    attacker: Color,
    remaining: u32,
    main: bool,
    work: &mut Work<'_, '_, '_>,
    escaping: bool,
    query: impl FnOnce(u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> Result<Defense, MateReason> {
    let outcome = match status {
        Status::Finished(GameResult::Win { winner, .. }) if winner == attacker => {
            if remaining == 1 {
                Defense::Edge
            } else {
                Defense::Shorter
            }
        }
        Status::Ongoing if remaining >= 2 => match (remaining, escaping) {
            (2, false) => Defense::Deferred,
            (_, false) => Defense::Shorter,
            (2, true) => Defense::Edge,
            (_, true) if main => Defense::Edge,
            (_, true) => match query(remaining - 2, work) {
                InternalAnswer::NoMate { .. } => Defense::Edge,
                InternalAnswer::Mate { upper_bound, .. } => {
                    if !(1..=remaining - 2).contains(&upper_bound) {
                        return Err(work.contradiction());
                    }
                    Defense::Shorter
                }
                InternalAnswer::Unknown(reason) => {
                    Defense::Undecided(MateUndecidedReason::from_query(reason)?)
                }
            },
        },
        _ => return Err(work.contradiction()),
    };
    if main && !matches!(outcome, Defense::Edge | Defense::Deferred) {
        return Err(work.contradiction());
    }
    Ok(outcome)
}

#[derive(Debug, Default, PartialEq, Eq)]
struct DefenseCounts {
    shorter: usize,
    final_unescaping: usize,
}

// 残り2手では、継続する逃れが1つでもあれば、保留した応手は件数だけに含める。
// 逃れが一つもなければ保留した応手も生成順の位置に辺として入れる。
fn expand_defense_replies<E: From<MateReason>>(
    referee: &mut MateReferee,
    replies: impl IntoIterator<Item = Move>,
    remaining: u32,
    main: impl Into<Option<Move>>,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
    mut record: impl FnMut(
        usize,
        Move,
        Option<MateNoteKind>,
        Option<&minase_core::Position>,
        &mut Work<'_, '_, '_>,
    ) -> Result<(), E>,
) -> Result<(DefenseCounts, bool), E> {
    let main = main.into();
    let attacker = referee.position().side_to_move().opposite();
    let generator = MoveGenerator::new(referee.rules().moves);
    let mut captures = Vec::new();
    let mut pending = Vec::new();
    let mut has_escaping = false;
    let mut main_pending = false;
    let mut counts = DefenseCounts::default();
    let variation = |escaping| {
        if remaining == 2 {
            MateNoteKind::FinalReplyVariation {
                merge: MateMerge::Unknown,
                escaping,
                moves: Vec::new(),
            }
        } else {
            MateNoteKind::Variation {
                merge: MateMerge::Unknown,
                moves: Vec::new(),
            }
        }
    };
    for (order, mv) in replies.into_iter().enumerate() {
        work.visit(referee.ply())?;
        let (status, undo) = referee.play(mv).map_err(|_| work.contradiction())?;
        let escaping = status == Status::Ongoing
            && remaining >= 2
            && !super::verifier::can_capture_last_royal(
                referee.position(),
                &generator,
                &mut captures,
            );
        let outcome = classify_defense(
            status,
            attacker,
            remaining,
            Some(mv) == main,
            work,
            escaping,
            |limit, work| query(referee, limit, work),
        );
        let result = (|| -> Result<(), E> {
            match outcome? {
                Defense::Edge => {
                    if remaining == 2 {
                        if main_pending {
                            return Err(work.contradiction().into());
                        }
                        has_escaping = true;
                        counts.final_unescaping += pending.len();
                        pending.clear();
                    }
                    record(
                        order,
                        mv,
                        (Some(mv) != main).then(|| variation(true)),
                        Some(referee.position()),
                        work,
                    )?;
                }
                Defense::Deferred => {
                    if Some(mv) == main {
                        if has_escaping {
                            return Err(work.contradiction().into());
                        }
                        main_pending = true;
                    } else if has_escaping {
                        counts.final_unescaping += 1;
                        return Ok(());
                    }
                    // The edge is not decided until every reply has been seen.
                    // Save its reached position, not another move to replay.
                    pending.push((order, mv, referee.position().clone()));
                }
                Defense::Shorter => counts.shorter += 1,
                Defense::Undecided(reason) => record(
                    order,
                    mv,
                    Some(MateNoteKind::Undecided {
                        scope: MateQueryScope::SameLength,
                        reason,
                    }),
                    None,
                    work,
                )?,
            }
            Ok(())
        })();
        referee.unplay(undo);
        result?;
    }
    for (order, mv, position) in pending {
        record(
            order,
            mv,
            (Some(mv) != main).then(|| variation(false)),
            Some(&position),
            work,
        )?;
    }
    Ok((counts, has_escaping))
}

fn backwards<E: From<MateReason>>(
    referee: &mut MateReferee,
    main_line: &[Move],
    work: &mut Work<'_, '_, '_>,
    mut expand: impl FnMut(&mut MateReferee, u32, Move, &mut Work<'_, '_, '_>) -> Result<(), E>,
) -> Result<(), E> {
    backwards_with_tip(referee, main_line, work, |referee, step, work| match step {
        LineStep::Tip => Ok(()),
        LineStep::Node { ply, mv } => expand(referee, ply, mv, work),
    })
}

enum LineStep {
    Tip,
    Node { ply: u32, mv: Move },
}

fn backwards_with_tip<E: From<MateReason>>(
    referee: &mut MateReferee,
    main_line: &[Move],
    work: &mut Work<'_, '_, '_>,
    mut expand: impl FnMut(&mut MateReferee, LineStep, &mut Work<'_, '_, '_>) -> Result<(), E>,
) -> Result<(), E> {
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
                return Err(work.contradiction().into());
            }
        }
        expand(referee, LineStep::Tip, work)?;
        for (p, &mv) in main_line.iter().enumerate().rev() {
            referee.unplay(undos.pop().expect("replayed principal move"));
            expand(referee, LineStep::Node { ply: p as u32, mv }, work)?;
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

fn graph_node(
    graph: &mut graph::Graph,
    position: &minase_core::Position,
    remaining: u32,
    main: bool,
    work: &mut Work<'_, '_, '_>,
) -> Result<graph::Id, MateExaminationReason> {
    graph
        .intern(position, remaining, main)
        .inspect_err(|reason| {
            if *reason == MateExaminationReason::Search(MateReason::Contradiction) {
                work.contradiction();
            }
        })
}

// 暫定の本手順の手は照会し直さないが、裁定と分類は辺に入る条件を満たす必要がある。
// 照会が予算切れ・停止・矛盾を返したら打ち切り、他の不明は候補手の結論として残す。
// 審判が着手を受理できない場合や、検証済みの最短手数に反する分類も矛盾とする。
fn expand_graph_node(
    graph: &mut graph::Graph,
    id: graph::Id,
    referee: &mut MateReferee,
    (attacker, main): (Color, Option<Move>),
    work: &mut Work<'_, '_, '_>,
    query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
    mut note: impl FnMut(usize, Move, MateNoteKind),
) -> Result<graph::Counts, MateExaminationReason> {
    graph.begin(id);
    let remaining = graph.remaining(id);
    let mut send = |order,
                    mv,
                    kind: Option<MateNoteKind>,
                    position: Option<&minase_core::Position>,
                    work: &mut Work<'_, '_, '_>| {
        let is_main = kind.is_none();
        let unknown = match kind.as_ref() {
            Some(MateNoteKind::Undecided { reason, .. }) => Some(*reason),
            _ => None,
        };
        if let Some(kind) = kind {
            note(order, mv, kind);
        }
        if let Some(reason) = unknown {
            graph.add_unknown(id, mv, reason)?;
        } else {
            let child = graph_node(
                graph,
                position.expect("only proven edges have a destination"),
                remaining - 1,
                is_main,
                work,
            )?;
            graph.add_generated_edge(id, mv, child, order)?;
        }
        Ok::<_, MateExaminationReason>(())
    };
    let mut counts = graph::Counts::default();
    let outcome = if referee.position().side_to_move() == attacker {
        expand_attack(
            referee,
            remaining,
            main,
            work,
            query,
            |order, mv, decision, position, work| match decision {
                Attack::Main => send(order, mv, None, Some(position), work),
                Attack::NotSameLength => {
                    counts.not_same_length += 1;
                    Ok(())
                }
                Attack::Note(kind) => send(order, mv, Some(kind), Some(position), work),
            },
        )
    } else {
        let replies = referee.legal_moves();
        expand_defense_replies(referee, replies, remaining, main, work, query, send).map(
            |(defense, final_escaping)| {
                counts.shorter = defense.shorter as u32;
                counts.final_unescaping = defense.final_unescaping as u32;
                counts.final_escaping = final_escaping;
            },
        )
    };
    match outcome {
        Ok(()) if graph.has_decision(id) => Ok(counts),
        Ok(()) => Err(work.contradiction().into()),
        Err(reason @ MateExaminationReason::Search(MateReason::Contradiction)) => {
            graph.discard(id);
            Err(reason)
        }
        Err(reason) => Err(reason),
    }
}

fn walk_graph(
    graph: &mut graph::Graph,
    referee: &mut MateReferee,
    start: graph::Edge,
    attacker: Color,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> Result<(), MateExaminationReason> {
    if graph.is_main(start.to) || graph.scanned(start.to) {
        return Ok(());
    }
    referee.with_undos(0, |referee, undos| {
        let mut enter = |referee: &mut MateReferee,
                         undos: &mut Vec<super::referee::Undo>,
                         graph: &mut graph::Graph,
                         edge: graph::Edge,
                         work: &mut Work<'_, '_, '_>| {
            if let Some(reason) = work.interruption() {
                return Err(reason.into());
            }
            let (status, undo) = referee.play(edge.mv).map_err(|_| work.contradiction())?;
            undos.push(undo);
            if status != Status::Ongoing {
                return Err(work.contradiction().into());
            }
            let counts = expand_graph_node(
                graph,
                edge.to,
                referee,
                (attacker, None),
                work,
                &mut query,
                |_, _, _| {},
            )?;
            graph.finish(edge.to, counts);
            Ok::<_, MateExaminationReason>(())
        };
        // The referee undo stack and graph traversal stack advance in lockstep.
        let mut stack = vec![(start.to, 0)];
        // Keep undo ownership in this closure so every early return also unwinds the path.
        enter(referee, undos, graph, start, work)?;
        while let Some((id, offset)) = stack.last_mut() {
            if let Some(&edge) = graph.edges(*id).get(*offset) {
                *offset += 1;
                if !graph.is_main(edge.to) && !graph.scanned(edge.to) {
                    enter(referee, undos, graph, edge, work)?;
                    stack.push((edge.to, 0));
                }
            } else {
                stack.pop();
                referee.unplay(undos.pop().expect("each DFS frame owns one undo"));
            }
        }
        Ok(())
    })
}

fn annotate_graph(
    graph: &graph::Graph,
    principal: &[Option<graph::Id>],
    line: &[Move],
    notes: &mut [(usize, MateNote)],
    best: &graph::BestPaths,
) -> (bool, bool) {
    let summary = graph.summarize(line.len() as u32, best);
    for (_, note) in notes {
        let Some(id) = principal[note.ply as usize] else {
            continue;
        };
        let Some(edge) = graph
            .edges(id)
            .iter()
            .find(|edge| edge.mv == note.alternative)
        else {
            continue;
        };
        let merge = summary.merge(edge.to);
        let explored = matches!(merge, MateMerge::Earliest(_) | MateMerge::None);
        let suffix = || graph.suffix(edge.to, &summary, line, best);
        match &mut note.kind {
            MateNoteKind::SameLengthAttack { moves } => match merge {
                MateMerge::Earliest(ply) => {
                    note.kind = MateNoteKind::NonLimiting {
                        merge: ply,
                        explored: true,
                        moves: suffix(),
                    };
                }
                MateMerge::Found(ply) => {
                    note.kind = MateNoteKind::NonLimiting {
                        merge: ply,
                        explored: false,
                        moves: std::mem::take(moves),
                    };
                }
                MateMerge::None => note.kind = MateNoteKind::Cook { moves: suffix() },
                MateMerge::Unknown => {}
            },
            MateNoteKind::Variation {
                merge: status,
                moves,
            }
            | MateNoteKind::FinalReplyVariation {
                merge: status,
                moves,
                ..
            } => {
                *status = merge;
                if explored {
                    *moves = suffix();
                }
            }
            _ => {}
        }
    }
    summary.coverage(graph, principal)
}

fn selected_notes(
    graph: &graph::Graph,
    principal: &[Option<graph::Id>],
    line: &[Move],
    notes: &mut Vec<(usize, MateNote)>,
) {
    let n = line.len();
    notes.clear();
    for (p, &main) in line.iter().enumerate() {
        let id = principal[p].expect("a selected line has all its graph nodes");
        let remaining = n - p;
        for edge in graph.edges(id).iter().filter(|edge| edge.mv != main) {
            let kind = match (p % 2, remaining) {
                (0, 1) => MateNoteKind::FinalMoveCook,
                (0, _) => MateNoteKind::SameLengthAttack { moves: Vec::new() },
                (_, 2) => MateNoteKind::FinalReplyVariation {
                    merge: MateMerge::Unknown,
                    escaping: graph.counts(id).final_escaping,
                    moves: Vec::new(),
                },
                _ => MateNoteKind::Variation {
                    merge: MateMerge::Unknown,
                    moves: Vec::new(),
                },
            };
            notes.push(
                Candidate {
                    ply: p as u32,
                    order: usize::from(edge.order),
                    mv: edge.mv,
                }
                .note(kind),
            );
        }
    }
}

pub(super) fn examine(
    referee: &mut MateReferee,
    main_line: &[Move],
    extra_plies: u8,
    (max_ply, graph_budget): (u32, usize),
    work: &mut Work<'_, '_, '_>,
    query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> (MateExaminationReport, Option<Vec<Move>>) {
    examine_graph(
        referee,
        main_line,
        extra_plies,
        max_ply,
        &mut graph::Graph::new(graph_budget),
        work,
        query,
    )
}

struct GraphScan {
    from: u32,
    notes: Vec<(usize, MateNote)>,
    principal: Vec<Option<graph::Id>>,
    examined: MateExaminedRange,
    branches: Result<(), MateExaminationReason>,
}

// 暫定の本手順を終局から問題図へ走査し、続いて同じ順で分岐の先を深さ優先に展開する。
// 候補手を指す前に予算と停止を確認し、分類のために指す1手を1訪問と数える。
// 照会の探索・検証も同じ予算を使う。中断時は、確定した注記と受理済みの走査範囲を残す。
// 展開途中の局面の件数は集計しない。矛盾した局面の辺は使わない。
fn scan_graph(
    referee: &mut MateReferee,
    main_line: &[Move],
    graph: &mut graph::Graph,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> GraphScan {
    let n = main_line.len() as u32;
    let attacker = referee.position().side_to_move();
    let mut from = n;
    let mut notes = Vec::new();
    let mut principal = vec![None; main_line.len() + 1];
    let scan: Result<(), MateExaminationReason> =
        backwards_with_tip(referee, main_line, work, |referee, step, work| {
            let LineStep::Node { ply, mv } = step else {
                principal[n as usize] = Some(graph_node(graph, referee.position(), 0, true, work)?);
                return Ok(());
            };
            let id = graph_node(graph, referee.position(), n - ply, true, work)?;
            principal[ply as usize] = Some(id);
            let counts = expand_graph_node(
                graph,
                id,
                referee,
                (attacker, Some(mv)),
                work,
                &mut query,
                |order, mv, kind| notes.push(Candidate { ply, order, mv }.note(kind)),
            )?;
            if ply == 0 && !work.accept(n, Some(MateStage::Examined)) {
                return Err(MateReason::Stopped.into());
            }
            graph.finish(id, counts);
            from = ply;
            Ok(())
        });
    let examined = match scan {
        Ok(()) => MateExaminedRange::Complete,
        Err(reason) => MateExaminedRange::Partial { from, reason },
    };
    let branches = scan.and_then(|()| {
        backwards(referee, main_line, work, |referee, ply, main, work| {
            let id = principal[ply as usize].expect("examined principal node was registered");
            for i in 0..graph.edges(id).len() {
                let edge = graph.edges(id)[i];
                if edge.mv != main {
                    walk_graph(graph, referee, edge, attacker, work, &mut query)?;
                }
            }
            Ok(())
        })
    });
    GraphScan {
        from,
        notes,
        principal,
        examined,
        branches,
    }
}

fn examine_graph(
    referee: &mut MateReferee,
    main_line: &[Move],
    extra_plies: u8,
    max_ply: u32,
    graph: &mut graph::Graph,
    work: &mut Work<'_, '_, '_>,
    mut query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
) -> (MateExaminationReport, Option<Vec<Move>>) {
    let n = main_line.len() as u32;
    let limit = n + u32::from(extra_plies);
    let attacker = referee.position().side_to_move();
    let GraphScan {
        from,
        mut notes,
        mut principal,
        examined,
        branches,
    } = scan_graph(referee, main_line, graph, work, &mut query);
    let best = graph.best_paths(attacker);
    let mut stopped = branches.err();
    let selected = if stopped.is_none() {
        let root = principal[0].expect("a completed principal scan has a diagram node");
        graph.choose(root, &best).and_then(|(line, chosen)| {
            if work.accept(n, Some(MateStage::Selected)) {
                graph.mark_principal(&chosen);
                selected_notes(graph, &chosen, &line, &mut notes);
                principal = chosen;
                Some(line)
            } else {
                stopped = Some(MateReason::Stopped.into());
                None
            }
        })
    } else {
        None
    };
    let selection = if selected.is_some() {
        MateSelection::Selected
    } else {
        MateSelection::Provisional(stopped.unwrap_or(MateExaminationReason::Undecided))
    };
    let main_line = selected.as_deref().unwrap_or(main_line);
    let (branches_complete, graph_complete) =
        annotate_graph(graph, &principal, main_line, &mut notes, &best);
    let branches_complete = branches_complete && examined == MateExaminedRange::Complete;
    let graph_complete = graph_complete && examined == MateExaminedRange::Complete;
    // 選択を受理して注記を付け直した後で、返す本手順に対して延長を走査する。
    // N+n が手数上限を超える場合は切り詰めない。各局面で辺と同手数の不明を除き、
    // 指した後も継続する攻め手だけを N+n-p−1 手以内で照会する。
    // 延長は経路によらない保証の範囲外なので、最善手順のグラフや合流に含めない。
    let mut additional = Vec::new();
    let longer = if extra_plies == 0 {
        MateLonger::Off
    } else if let Some(reason) = stopped.filter(|&reason| {
        reason != MateExaminationReason::GraphLimit || examined != MateExaminedRange::Complete
    }) {
        MateLonger::Skipped(reason)
    } else if limit > max_ply {
        MateLonger::Skipped(MateReason::MaxPly.into())
    } else {
        let mut from = n;
        let mut undecided = false;
        let extension: Result<(), MateReason> =
            backwards(referee, main_line, work, |referee, ply, main, work| {
                if let Some(reason) = work.interruption() {
                    return Err(reason);
                }
                if referee.position().side_to_move() == attacker {
                    let id =
                        principal[ply as usize].expect("the same-length scan reached this node");
                    let mut best = graph.edges(id).iter().peekable();
                    visit_attacks(
                        referee,
                        work,
                        |order, mv| {
                            let edge = best
                                .next_if(|edge| usize::from(edge.order) == order)
                                .is_some();
                            mv != main && !edge && !graph.is_unknown(id, mv)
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
                            Ok::<(), MateReason>(())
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
            Err(reason) => MateLonger::Partial {
                from,
                reason: reason.into(),
            },
        }
    };
    notes.append(&mut additional);
    notes.sort_unstable_by_key(|(order, note)| (note.ply, *order));
    let counts = principal[from as usize..n as usize]
        .iter()
        .flatten()
        .map(|&id| graph.counts(id))
        .fold(graph::Counts::default(), |mut total, counts| {
            total.not_same_length += counts.not_same_length;
            total.shorter += counts.shorter;
            total.final_unescaping += counts.final_unescaping;
            total
        });
    (
        MateExaminationReport {
            selection,
            examined,
            branches_complete,
            graph_complete,
            longer,
            notes: notes.into_iter().map(|(_, note)| note).collect(),
            not_same_length: counts.not_same_length as usize,
            shorter_variation: counts.shorter as usize,
            final_unescaping: counts.final_unescaping as usize,
        },
        selected,
    )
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
    use minase_core::{DrawReason, Rules, WinReason};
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
                graph_complete: branches_complete && examined == MateExaminedRange::Complete,
                longer,
                notes,
                not_same_length,
                shorter_variation,
                final_unescaping,
            }
        }
    }

    fn expand_attack(
        referee: &mut MateReferee,
        remaining: u32,
        main: Move,
        work: &mut Work<'_, '_, '_>,
        query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
        mut record: impl FnMut(usize, Move, Attack),
    ) -> Result<(), MateReason> {
        super::expand_attack(
            referee,
            remaining,
            main,
            work,
            query,
            |order, mv, attack, _, _| {
                record(order, mv, attack);
                Ok(())
            },
        )
    }

    fn expand_defense(
        referee: &mut MateReferee,
        remaining: u32,
        main: Move,
        work: &mut Work<'_, '_, '_>,
        query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
        record: impl FnMut(usize, Move, MateNoteKind),
    ) -> Result<DefenseCounts, MateReason> {
        let replies = referee.legal_moves();
        expand_defense_replies(referee, replies, remaining, main, work, query, record)
    }

    fn expand_defense_replies(
        referee: &mut MateReferee,
        replies: impl IntoIterator<Item = Move>,
        remaining: u32,
        main: Move,
        work: &mut Work<'_, '_, '_>,
        query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
        mut record: impl FnMut(usize, Move, MateNoteKind),
    ) -> Result<DefenseCounts, MateReason> {
        super::expand_defense_replies(
            referee,
            replies,
            remaining,
            main,
            work,
            query,
            |order, mv, kind, _, _| {
                if let Some(kind) = kind {
                    record(order, mv, kind);
                }
                Ok(())
            },
        )
        .map(|(counts, _)| counts)
    }

    fn examine(
        referee: &mut MateReferee,
        main: &[Move],
        extra_plies: u8,
        limits: (u32, usize),
        work: &mut Work<'_, '_, '_>,
        query: impl FnMut(&mut MateReferee, u32, &mut Work<'_, '_, '_>) -> InternalAnswer,
    ) -> MateExaminationReport {
        super::examine(referee, main, extra_plies, limits, work, query).0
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
        let rules =
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none"
                .parse::<Rules>()
                .unwrap();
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
            let report = examine(
                &mut referee,
                &main,
                0,
                (3, 65536),
                &mut work,
                |_, limit, _| {
                    assert_eq!(limit, 2);
                    if unknown {
                        InternalAnswer::Unknown(MateReason::NoWitness)
                    } else {
                        no_mate()
                    }
                },
            );
            if refuse {
                let reason = MateExaminationReason::Search(MateReason::Stopped);
                assert_eq!(
                    report.examined(),
                    MateExaminedRange::Partial { from: 1, reason }
                );
                assert_eq!(report.selection(), MateSelection::Provisional(reason));
                assert_eq!(report.not_same_length(), 8);
                assert!(stages.is_empty());
            } else {
                assert_eq!(report.examined(), MateExaminedRange::Complete);
                let expected = if unknown {
                    &[(MateStage::Examined, 3)][..]
                } else {
                    &[(MateStage::Examined, 3), (MateStage::Selected, 3)]
                };
                assert_eq!(stages, expected);
                assert_eq!(
                    report.selection(),
                    if unknown {
                        MateSelection::Provisional(MateExaminationReason::Undecided)
                    } else {
                        MateSelection::Selected
                    }
                );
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
    fn selection_stage_is_emitted_only_when_selection_is_accepted() {
        let (mut referee, main) = branching_line();
        let stop = AtomicBool::new(false);
        let mut stages = Vec::new();
        let mut progress = |p: super::super::MateProgress| stages.extend(p.stage());
        let mut polls = 0;
        let mut poll = |_| {
            polls += 1;
            stop.store(polls == 2, Ordering::Relaxed);
        };
        let mut work = Work {
            on_poll: Some(&mut poll),
            on_progress: Some(&mut progress),
            ..work(&stop, 4096)
        };
        let (report, selected) = super::examine(
            &mut referee,
            &main,
            1,
            (6, 65536),
            &mut work,
            |after, limit, _| oracle_query(after, limit),
        );
        let stopped = MateExaminationReason::Search(MateReason::Stopped);
        assert_eq!(stages, [(MateStage::Examined, 5)]);
        assert!(selected.is_none());
        assert!(report.graph_complete());
        assert_eq!(report.selection(), MateSelection::Provisional(stopped));
        assert_eq!(report.longer(), MateLonger::Skipped(stopped));
        assert!(report.notes().iter().any(|note| note.ply() == 0
            && note.alternative() == usi::parse(referee.position(), "3d3c").unwrap()
            && matches!(note.kind(), MateNoteKind::NonLimiting { .. })));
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
            (5, 65536),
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
        assert_eq!(report.selection(), MateSelection::Selected);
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
            let report = examine(
                &mut referee,
                &main,
                2,
                (5, 65536),
                &mut work,
                |child, limit, _| {
                    if child.ply() == 3 && first {
                        first = false;
                        assert_eq!(limit, 2);
                        bound.map_or(InternalAnswer::Unknown(MateReason::NoWitness), fake_mate)
                    } else {
                        no_mate()
                    }
                },
            );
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
                assert_eq!(report.selection(), MateSelection::Selected);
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
                20,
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
                stop.store(refuse && polls == 3, Ordering::Relaxed);
            };
            let mut work = Work {
                on_poll: Some(&mut poll),
                ..work(&stop, limit)
            };
            let report = examine(
                &mut referee,
                &main,
                2,
                (5, 65536),
                &mut work,
                |child, limit, _| {
                    if !refuse {
                        assert_eq!((child.ply(), limit), (1, 2));
                    }
                    no_mate()
                },
            );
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
                stop.store(polls == 3 && stop_at_acceptance, Ordering::Relaxed);
            };
            let mut work = Work {
                on_poll: Some(&mut poll),
                ..work(&stop, limit)
            };
            let report = examine(
                &mut referee,
                &[main],
                2,
                (3, 65536),
                &mut work,
                |_, _, _| panic!("the pawn's only destination is a royal capture"),
            );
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
    fn articles_8_21_and_34_defense_classifies_all_terminal_and_exposure_rows() {
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 64);
        let won = Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::PieceExhaustion,
        });
        let lost = Status::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::RoyalCapture,
        });
        let draw = Status::Finished(GameResult::Draw {
            reason: DrawReason::PieceExhaustion,
        });
        use Defense::{Deferred, Edge, Shorter};
        use Status::Ongoing;
        let contradiction = Err(MateReason::Contradiction);
        for (status, remaining, main, escapes, expected) in [
            (won, 1, false, false, Ok(Edge)),
            (won, 1, true, false, Ok(Edge)),
            (won, 2, false, false, Ok(Shorter)),
            (won, 2, true, false, contradiction),
            (lost, 3, false, false, contradiction),
            (draw, 2, false, false, contradiction),
            (
                Status::Recurrence { ply: 0 },
                2,
                false,
                false,
                contradiction,
            ),
            (Ongoing, 1, false, true, contradiction),
            (Ongoing, 2, false, false, Ok(Deferred)),
            (Ongoing, 2, false, true, Ok(Edge)),
            (Ongoing, 3, false, false, Ok(Shorter)),
            (Ongoing, 3, true, false, contradiction),
            (Ongoing, 3, true, true, Ok(Edge)),
        ] {
            let before = work.stats.contradictions();
            assert_eq!(
                classify_defense(
                    status,
                    Color::Black,
                    remaining,
                    main,
                    &mut work,
                    escapes,
                    |_, _| panic!("this reply needs no query")
                ),
                expected,
            );
            assert_eq!(
                work.stats.contradictions() - before,
                u64::from(expected == contradiction)
            );
        }

        for (answer, expected) in [
            (no_mate(), Ok(Edge)),
            (fake_mate(1), Ok(Shorter)),
            (fake_mate(2), Ok(Shorter)),
            (fake_mate(0), contradiction),
            (fake_mate(3), contradiction),
            (
                InternalAnswer::Unknown(MateReason::NoWitness),
                Ok(Defense::Undecided(MateUndecidedReason::NoWitness)),
            ),
            (
                InternalAnswer::Unknown(MateReason::Contradiction),
                contradiction,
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
            let before = work.stats.contradictions();
            assert_eq!(
                classify_defense(
                    Ongoing,
                    Color::Black,
                    4,
                    false,
                    &mut work,
                    true,
                    |limit, work| {
                        assert_eq!(limit, 2);
                        if matches!(answer, InternalAnswer::Unknown(MateReason::Contradiction)) {
                            work.contradiction();
                        }
                        answer
                    }
                ),
                expected,
            );
            assert_eq!(
                work.stats.contradictions() - before,
                u64::from(expected == contradiction)
            );
        }
    }

    #[test]
    fn article_8_4_defense_defers_non_escapes_on_either_side_of_the_escape() {
        let (mut referee, main) = three_ply();
        referee.play(main[0]).unwrap();
        for replies in [
            ["1a1b", "1a2a", "1a2b"],
            ["1a2a", "1a2b", "1a1b"],
            ["1a1b", "1a2b", "1a2a"],
        ] {
            let replies = replies.map(|text| usi::parse(referee.position(), text).unwrap());
            let stop = AtomicBool::new(false);
            let mut work = work(&stop, 64);
            let mut notes = Vec::new();
            let counts = expand_defense_replies(
                &mut referee,
                replies,
                2,
                main[1],
                &mut work,
                |_, _, _| panic!("the final reply does not need querying"),
                |_, mv, kind| notes.push((mv, kind)),
            )
            .unwrap();
            assert!(notes.is_empty(), "{notes:?}");
            assert_eq!(
                counts,
                DefenseCounts {
                    shorter: 0,
                    final_unescaping: 2
                }
            );
            assert_eq!(work.stats.visits(), 3);
            let non_escape_main = usi::parse(referee.position(), "1a1b").unwrap();
            assert_eq!(
                expand_defense_replies(
                    &mut referee,
                    replies,
                    2,
                    non_escape_main,
                    &mut work,
                    |_, _, _| panic!("the final reply does not need querying"),
                    |_, _, _| {}
                ),
                Err(MateReason::Contradiction)
            );
            assert_eq!(work.stats.contradictions(), 1);
        }
    }

    fn branching_line() -> (MateReferee, [Move; 5]) {
        let rules =
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none"
                .parse::<Rules>()
                .unwrap();
        let referee = diagram("11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1", rules);
        let main = ["3d3a", "1a1b", "3a3b", "1b1a", "5d1d"]
            .map(|text| usi::parse(referee.position(), text).unwrap());
        (referee, main)
    }

    #[test]
    fn article_21_final_defense_reports_an_escaping_alternative() {
        let (mut referee, main) = branching_line();
        for &mv in &main[..3] {
            referee.play(mv).unwrap();
        }
        let alternative = usi::parse(referee.position(), "1b1c").unwrap();
        let stop = AtomicBool::new(false);
        let mut notes = Vec::new();
        expand_defense(
            &mut referee,
            2,
            main[3],
            &mut work(&stop, 64),
            |_, _, _| panic!("final replies do not need a query"),
            |_, mv, kind| notes.push((mv, kind)),
        )
        .unwrap();
        assert_eq!(
            notes,
            [(
                alternative,
                MateNoteKind::FinalReplyVariation {
                    merge: MateMerge::Unknown,
                    escaping: true,
                    moves: vec![],
                }
            )]
        );
    }

    #[test]
    fn article_8_defense_preserves_unknown_reply_then_records_later_edge() {
        let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only".parse::<Rules>().unwrap();
        let mut referee = diagram("12/12/12/12/12/6k5/12/12/12/6R5/12/12 w - 1", rules);
        let replies =
            ["6f5e", "6f5f", "6f7e"].map(|text| usi::parse(referee.position(), text).unwrap());
        let stop = AtomicBool::new(false);
        let mut notes = Vec::new();
        let mut answers = [InternalAnswer::Unknown(MateReason::NoWitness), no_mate()].into_iter();
        let counts = expand_defense_replies(
            &mut referee,
            replies,
            4,
            replies[1],
            &mut work(&stop, 64),
            |_, limit, _| {
                assert_eq!(limit, 2);
                answers.next().unwrap()
            },
            |_, mv, kind| notes.push((mv, kind)),
        )
        .unwrap();
        assert_eq!(answers.len(), 0);
        assert_eq!(counts.shorter, 0);
        assert_eq!(
            notes,
            [
                (
                    replies[0],
                    MateNoteKind::Undecided {
                        scope: MateQueryScope::SameLength,
                        reason: MateUndecidedReason::NoWitness,
                    }
                ),
                (
                    replies[2],
                    MateNoteKind::Variation {
                        merge: MateMerge::Unknown,
                        moves: vec![]
                    }
                ),
            ]
        );
    }

    #[test]
    fn article_21_extension_skips_candidates_unresolved_at_the_shortest_length() {
        let (mut referee, main) = three_ply();
        let unresolved = usi::parse(referee.position(), "2d1d").unwrap();
        let (status, undo) = referee.play(unresolved).unwrap();
        assert_eq!(status, Status::Ongoing);
        let key = referee.path_keys()[1];
        referee.unplay(undo);

        let stop = AtomicBool::new(false);
        let mut extended = Vec::new();
        let (report, selected) = super::examine(
            &mut referee,
            &main,
            2,
            (5, 65536),
            &mut work(&stop, 256),
            |after, limit, _| {
                if after.ply() == 1 {
                    let child = after.path_keys()[1];
                    if limit == 2 && child == key {
                        return InternalAnswer::Unknown(MateReason::NoWitness);
                    }
                    if limit == 4 {
                        extended.push(child);
                    }
                }
                no_mate()
            },
        );
        assert_eq!(
            report.selection(),
            MateSelection::Provisional(MateExaminationReason::Undecided)
        );
        assert!(selected.is_none());
        assert_eq!(report.longer(), MateLonger::Complete);
        let unknown = report
            .notes()
            .iter()
            .find(|note| note.ply() == 0 && note.alternative() == unresolved)
            .unwrap();
        assert_eq!(
            unknown.kind(),
            &MateNoteKind::Undecided {
                scope: MateQueryScope::SameLength,
                reason: MateUndecidedReason::NoWitness,
            }
        );
        assert!(!extended.is_empty());
        assert!(!extended.contains(&key));
    }

    #[test]
    fn article_21_extension_skips_root_edges_despite_later_defender_notes() {
        use super::super::reference;
        let (mut referee, main) = branching_line();
        let root = referee.position().clone();
        let rules = referee.rules();
        let root_moves = reference::attack_candidates(&reference::Line::new(&root, rules));
        let oracle = reference::examine(&root, rules, 5, 0).unwrap();
        let chosen = &oracle.lines[oracle.principal].moves;
        assert_ne!(chosen, &main);
        let selected_keys = referee.with_undos(chosen.len(), |referee, undos| {
            for &mv in chosen {
                undos.push(referee.play(mv).unwrap().1);
            }
            referee.path_keys().to_vec()
        });
        let mut expected = Vec::new();
        for mv in root_moves {
            let (status, undo) = referee.play(mv).unwrap();
            if !oracle.lines.iter().any(|line| line.moves[0] == mv) && status == Status::Ongoing {
                expected.push(referee.path_keys()[1]);
            }
            referee.unplay(undo);
        }
        assert!(!expected.is_empty());
        let stop = AtomicBool::new(false);
        let mut extended = Vec::new();
        let mut deeper = 0;
        let (report, selected) = super::examine(
            &mut referee,
            &main,
            2,
            (7, 65536),
            &mut work(&stop, 4096),
            |after, limit, _| {
                let ply = after.ply();
                if ply % 2 == 1 && limit + ply == 7 {
                    assert_eq!(
                        &after.path_keys()[..ply as usize],
                        &selected_keys[..ply as usize]
                    );
                    if ply == 1 {
                        extended.push(after.path_keys()[1]);
                    } else {
                        deeper += 1;
                    }
                }
                oracle_query(after, limit)
            },
        );
        assert!(report.notes().iter().any(|note| note.ply() == 0
            && matches!(
                note.kind(),
                MateNoteKind::NonLimiting { explored: true, .. } | MateNoteKind::Cook { .. }
            )));
        assert!(report.notes().iter().any(|note| note.ply() > 0
            && matches!(
                note.kind(),
                MateNoteKind::FinalReplyVariation { .. } | MateNoteKind::Variation { .. }
            )));
        assert_eq!(report.longer(), MateLonger::Complete);
        assert_eq!(extended, expected);
        assert_eq!(selected.as_deref(), Some(chosen.as_slice()));
        assert!(deeper > 0);
    }

    fn oracle_query(after: &MateReferee, limit: u32) -> InternalAnswer {
        use super::super::reference::Line;
        Line::new(after.position(), after.rules())
            .shortest(Color::Black, limit)
            .map_or_else(no_mate, fake_mate)
    }

    #[test]
    fn article_24_1_optimal_graph_paths_merges_and_witnesses_match_reference() {
        use super::super::reference::{self, examination::NoteKind};
        use std::collections::HashSet;

        for (sfen, codes, n, main) in [
            (
                "12/12/12/12/12/12/12/12/12/p8O2/10pp/10pk b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["3j1j", "12j12k", "1j1l"][..],
            ),
            (
                "11k/9R2/12/12/8H1R1/12/12/12/12/12/12/K11 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["4e1b", "1a1b", "3b1b"],
            ),
            (
                "11k/9R2/12/12/8H1R1/12/12/12/12/12/12/K11 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["4e1b", "1a2a", "2e2a"],
            ),
            (
                "10k1/8+D3/12/8B3/12/12/12/12/12/12/12/K11 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["4b2b", "2a1a", "2b1a2b"],
            ),
            (
                "11k/12/10p1/9N2/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["3d2c1c", "1a1b", "1c1b"],
            ),
            (
                "11k/12/10p1/9N2/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["3d2c1c", "1a2a", "1c2a"],
            ),
            (
                "11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
                5,
                &["3d3a", "1a1b", "3a3b", "1b1a", "5d1d"],
            ),
            (
                "11k/12/9K2/12/8R3/9Q2/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                5,
                &["4e4a", "1a1b", "3f1d", "1b1c", "1d1c"],
            ),
            (
                "K11/12/12/12/12/12/12/9Q2/12/12/8m2L/10pk b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
                4,
                &["3h3j", "4k2k", "3j2k", "1l1k"],
            ),
            (
                "11k/9KI1/10R1/12/12/12/12/12/12/12/12/n2n8 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                &["2c1c", "12l11l12l", "1c1a"],
            ),
            (
                "12/12/12/12/12/12/12/12/10B1/10pK/11L/10pk b - 1",
                "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
                4,
                &["2i3j", "2j2k", "3j2k", "1l1k"],
            ),
        ] {
            let rules = codes.parse::<Rules>().unwrap();
            let mut referee = diagram(sfen, rules);
            let root = referee.position().clone();
            let main: Vec<_> = referee.with_undos(main.len(), |referee, undos| {
                main.iter()
                    .map(|text| {
                        let mv = usi::parse(referee.position(), text).unwrap();
                        undos.push(referee.play(mv).unwrap().1);
                        mv
                    })
                    .collect()
            });
            let oracle = reference::examine(&root, rules.into(), n, 0).unwrap();
            let stop = AtomicBool::new(false);
            let root_key = referee.path_keys()[0];
            let mut graph = graph::Graph::new(1 << 20);
            let mut scan = scan_graph(
                &mut referee,
                &main,
                &mut graph,
                &mut work(&stop, 8192),
                |after, limit, _| {
                    assert_eq!(after.path_keys().first(), Some(&root_key));
                    let defender_reply = after.position().side_to_move() == Color::Black;
                    assert_eq!(after.ply(), n - limit - u32::from(defender_reply));
                    oracle_query(after, limit)
                },
            );
            assert_eq!(scan.branches, Ok(()), "{sfen}");
            assert_eq!(
                annotate_graph(
                    &graph,
                    &scan.principal,
                    &main,
                    &mut scan.notes,
                    &graph.best_paths(Color::Black)
                ),
                (true, true),
                "{sfen}",
            );

            fn paths(
                graph: &graph::Graph,
                id: graph::Id,
                prefix: &mut Vec<Move>,
                all: &mut HashSet<Vec<Move>>,
            ) {
                if graph.remaining(id) == 0 {
                    assert!(all.insert(prefix.clone()));
                }
                for edge in graph.edges(id) {
                    prefix.push(edge.mv);
                    paths(graph, edge.to, prefix, all);
                    prefix.pop();
                }
            }
            let id = graph.intern(&root, n, true).unwrap();
            let mut actual_paths = HashSet::new();
            paths(&graph, id, &mut Vec::new(), &mut actual_paths);
            assert_eq!(
                actual_paths,
                oracle.lines.iter().map(|line| line.moves.clone()).collect(),
                "{sfen}"
            );

            let expected =
                reference::notes_for_line(&root, rules.into(), &oracle, &main, 0).unwrap();
            scan.notes
                .sort_unstable_by_key(|(order, note)| (note.ply, *order));
            assert_eq!(scan.notes.len(), expected.entries.len(), "{sfen}");
            for ((_, actual), expected) in scan.notes.iter().zip(expected.entries) {
                assert_eq!(
                    (actual.ply as usize, actual.alternative),
                    (expected.ply, expected.mv)
                );
                let suffix = match &actual.kind {
                    MateNoteKind::Cook { moves } => {
                        assert_eq!(expected.kind, NoteKind::Cook);
                        moves
                    }
                    MateNoteKind::NonLimiting {
                        merge,
                        explored: true,
                        moves,
                    } => {
                        assert_eq!(
                            expected.kind,
                            NoteKind::NonUnique {
                                merge: *merge as usize
                            }
                        );
                        moves
                    }
                    MateNoteKind::Variation { merge, moves } => {
                        let ply = merge_ply(*merge);
                        assert_eq!(expected.kind, NoteKind::Variation { merge: ply });
                        moves
                    }
                    MateNoteKind::FinalReplyVariation {
                        merge,
                        escaping,
                        moves,
                    } => {
                        let ply = merge_ply(*merge);
                        assert_eq!(
                            expected.kind,
                            NoteKind::PenultimateVariation {
                                merge: ply,
                                escapes: *escaping
                            }
                        );
                        moves
                    }
                    MateNoteKind::FinalMoveCook => {
                        assert_eq!(expected.kind, NoteKind::FinalCook);
                        continue;
                    }
                    kind => panic!("{sfen}: {kind:?}"),
                };
                assert_eq!(suffix, &expected.continuation[1..], "{sfen}");
                let mut actual = main[..expected.ply].to_vec();
                actual.push(expected.mv);
                actual.extend(suffix);
                assert!(actual_paths.contains(&actual), "{sfen}: {actual:?}");
            }
        }
    }

    fn merge_ply(merge: MateMerge) -> Option<usize> {
        match merge {
            MateMerge::Earliest(ply) => Some(ply as usize),
            MateMerge::None => None,
            other => panic!("unexplored branch: {other:?}"),
        }
    }

    #[test]
    fn article_24_1_jitto_merge_survives_budget_stop_on_principal_scan() {
        use super::super::reference;
        let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only".parse::<Rules>().unwrap();
        let mut referee = diagram("11k/9KI1/10R1/12/12/12/12/12/12/12/12/n2n8 b - 1", rules);
        let first = usi::parse(referee.position(), "2c1c").unwrap();
        let (_, undo) = referee.play(first).unwrap();
        let replies = referee.legal_moves().len() as u64;
        let main_reply = usi::parse(referee.position(), "12l11l12l").unwrap();
        let alternative = usi::parse(referee.position(), "9l8l9l").unwrap();
        let (_, second_undo) = referee.play(main_reply).unwrap();
        let final_turn =
            reference::attack_candidates(&reference::Line::new(referee.position(), rules.into()))
                .len() as u64;
        let final_move = usi::parse(referee.position(), "1c1a").unwrap();
        referee.unplay(second_undo);
        referee.unplay(undo);

        let stop = AtomicBool::new(false);
        let mut work = work(&stop, replies + final_turn);
        let report = examine(
            &mut referee,
            &[first, main_reply, final_move],
            0,
            (3, 65536),
            &mut work,
            |_, _, _| panic!("the covered suffix needs no query"),
        );
        assert_eq!(
            report.examined(),
            MateExaminedRange::Partial {
                from: 1,
                reason: MateReason::NodeBudget.into(),
            }
        );
        let note = report
            .notes()
            .iter()
            .find(|note| note.ply() == 1 && note.alternative() == alternative)
            .unwrap();
        assert_eq!(
            note.kind(),
            &MateNoteKind::FinalReplyVariation {
                merge: MateMerge::Earliest(2),
                escaping: false,
                moves: vec![final_move],
            }
        );
    }

    #[test]
    fn article_24_1_shared_off_line_jitto_position_is_expanded_once() {
        use super::super::reference;
        use minase_core::Game;
        let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only".parse::<Rules>().unwrap();
        let mut referee = diagram("11k/9KI1/10R1/12/12/12/12/12/12/12/12/n2n8 b - 1", rules);
        let root = referee.position().clone();
        let main = ["2c1c", "1a1b", "1c1b"].map(|text| usi::parse(&root, text).unwrap());
        let oracle = reference::examine(&root, rules.into(), 3, 0).unwrap();
        let mut expected = 0;
        for ply in 0..3 {
            let mut positions = Vec::new();
            for line in &oracle.lines {
                let position = &line.positions[ply];
                if positions.contains(&position) {
                    continue;
                }
                positions.push(position);
                expected += if ply % 2 == 0 {
                    reference::attack_candidates(&reference::Line::new(position, rules.into()))
                        .len()
                } else {
                    Game::from_position(rules, position.clone())
                        .legal_moves()
                        .len()
                };
            }
        }
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 8192);
        let report = examine(
            &mut referee,
            &main,
            0,
            (3, 65536),
            &mut work,
            |after, limit, _| oracle_query(after, limit),
        );
        assert!(report.graph_complete(), "{report:?}");
        assert_eq!(work.stats.visits(), expected as u64);
    }

    #[test]
    fn principal_node_limit_is_checked_before_querying_its_candidates() {
        let (mut referee, main) = three_ply();
        let stop = AtomicBool::new(false);
        let budget = 3 * (graph::NODE_BYTES + 3 * graph::PIECE_BYTES) + 2 * graph::EDGE_BYTES;
        let mut queries = 0;
        let report = examine(
            &mut referee,
            &main,
            0,
            (3, budget),
            &mut work(&stop, 64),
            |_, _, _| {
                queries += 1;
                no_mate()
            },
        );
        assert_eq!(
            report.examined(),
            MateExaminedRange::Partial {
                from: 1,
                reason: MateExaminationReason::GraphLimit
            }
        );
        assert_eq!(queries, 0);
    }

    #[test]
    fn off_line_graph_limit_preserves_principal_examination() {
        let (mut referee, main) = branching_line();
        let stop = AtomicBool::new(false);
        let mut examined_at = None;
        let mut progress = |p: super::super::MateProgress| {
            if p.stage() == Some((MateStage::Examined, 5)) {
                examined_at = Some(p.visits());
            }
        };
        let mut workbench = Work {
            on_progress: Some(&mut progress),
            ..work(&stop, 4096)
        };
        examine(
            &mut referee,
            &main,
            0,
            (5, 65536),
            &mut workbench,
            |after, limit, _| oracle_query(after, limit),
        );
        let visits = examined_at.unwrap();
        let mut graph = graph::Graph::new(65536);
        let (with_visit_limit, _) = examine_graph(
            &mut referee,
            &main,
            0,
            5,
            &mut graph,
            &mut work(&stop, visits),
            |after, limit, _| oracle_query(after, limit),
        );
        let mut space_limited = work(&stop, 4096);
        let (with_graph_limit, selected) = super::examine(
            &mut referee,
            &main,
            2,
            (7, graph.used_for_test(65536)),
            &mut space_limited,
            |after, limit, _| oracle_query(after, limit),
        );
        assert!(space_limited.stats.visits() > visits);
        assert!(selected.is_none());
        assert_eq!(with_graph_limit.examined(), MateExaminedRange::Complete);
        assert_eq!(
            with_graph_limit.selection(),
            MateSelection::Provisional(MateExaminationReason::GraphLimit)
        );
        assert_eq!(
            with_graph_limit
                .notes()
                .iter()
                .filter(|note| !matches!(note.kind(), MateNoteKind::LongerCook { .. }))
                .count(),
            with_visit_limit.notes().len()
        );
        assert!(!with_graph_limit.branches_complete());
        assert_eq!(with_graph_limit.longer(), MateLonger::Complete);
    }

    #[test]
    fn graph_limit_retains_the_completed_suffix_and_stops_before_allocating_a_new_node() {
        let (mut referee, main) = three_ply();
        let stop = AtomicBool::new(false);
        let budget = 2 * (graph::NODE_BYTES + 3 * graph::PIECE_BYTES) + graph::EDGE_BYTES;
        let report = examine(
            &mut referee,
            &main,
            1,
            (4, budget),
            &mut work(&stop, 64),
            |_, _, _| panic!("graph budget stops before reaching the root"),
        );
        assert_eq!(
            report.examined(),
            MateExaminedRange::Partial {
                from: 2,
                reason: MateExaminationReason::GraphLimit
            }
        );
        assert_eq!(
            report.selection(),
            MateSelection::Provisional(MateExaminationReason::GraphLimit)
        );
        assert_eq!(
            report.longer(),
            MateLonger::Skipped(MateExaminationReason::GraphLimit)
        );
        assert_eq!(report.not_same_length(), 8);
        assert_eq!(referee.ply(), 0);
    }

    #[test]
    fn off_line_budget_retains_the_main_line_and_unexplored_branch_witness() {
        use super::super::reference;
        let (mut referee, main) = branching_line();
        let oracle = reference::examine(referee.position(), referee.rules(), 5, 0).unwrap();
        let stop = AtomicBool::new(false);
        let mut examined_at = None;
        let mut progress = |p: super::super::MateProgress| {
            if p.stage() == Some((MateStage::Examined, 5)) {
                examined_at = Some(p.visits());
            }
        };
        let mut measuring = Work {
            on_progress: Some(&mut progress),
            ..work(&stop, 4096)
        };
        examine(
            &mut referee,
            &main,
            0,
            (5, 65536),
            &mut measuring,
            |after, limit, _| oracle_query(after, limit),
        );
        let mut work = work(&stop, examined_at.unwrap() + 1);
        let (report, selected) = super::examine(
            &mut referee,
            &main,
            0,
            (5, 65536),
            &mut work,
            |after, limit, _| {
                let mut answer = oracle_query(after, limit);
                if let InternalAnswer::Mate {
                    upper_bound_line, ..
                } = &mut answer
                    && let Some(path) = oracle
                        .lines
                        .iter()
                        .find(|path| path.positions[after.ply() as usize] == *after.position())
                {
                    upper_bound_line.extend_from_slice(&path.moves[after.ply() as usize..]);
                }
                answer
            },
        );
        assert_eq!(report.examined(), MateExaminedRange::Complete);
        assert!(selected.is_none());
        assert_eq!(
            report.selection(),
            MateSelection::Provisional(MateExaminationReason::Search(MateReason::NodeBudget))
        );
        assert!(!report.branches_complete());
        let expected =
            reference::notes_for_line(referee.position(), referee.rules(), &oracle, &main, 0)
                .unwrap();
        assert_eq!(
            report
                .notes()
                .iter()
                .map(|note| (note.ply() as usize, note.alternative()))
                .collect::<Vec<_>>(),
            expected
                .entries
                .iter()
                .map(|note| (note.ply, note.mv))
                .collect::<Vec<_>>(),
        );
        let alt = usi::parse(referee.position(), "3d3c").unwrap();
        let note = report
            .notes()
            .iter()
            .find(|note| note.ply() == 0 && note.alternative() == alt)
            .unwrap();
        let MateNoteKind::SameLengthAttack { moves } = note.kind() else {
            panic!("{note:?}")
        };
        assert!(
            oracle
                .lines
                .iter()
                .any(|path| path.moves[0] == alt && path.moves[1..] == *moves)
        );
        assert_eq!(referee.ply(), 0);
    }

    #[test]
    fn graph_keeps_only_noncontradictory_partial_expansions() {
        let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only".parse::<Rules>().unwrap();
        let stop = AtomicBool::new(false);
        let edges = [MateReason::NodeBudget, MateReason::Contradiction].map(|reason| {
            let mut referee = diagram("12/12/12/12/12/6k5/12/12/12/6R5/12/12 w - 1", rules);
            let mut graph = graph::Graph::new(8192);
            let id = graph.intern(referee.position(), 4, true).unwrap();
            let mut work = work(&stop, 64);
            let mut replies = [no_mate(), InternalAnswer::Unknown(reason)].into_iter();
            assert!(matches!(expand_graph_node(&mut graph, id, &mut referee, (Color::Black, None), &mut work,
                |_, _, _| replies.next().unwrap(), |_, _, _| {}),
                Err(MateExaminationReason::Search(actual)) if actual == reason
            ));
            assert!(!graph.scanned(id));
            assert_eq!(referee.ply(), 0);
            graph.edges(id).len()
        });
        assert_eq!(edges, [1, 0]);
    }

    #[test]
    fn article_22_defense_aborts_the_node_on_contradictory_child_bound() {
        let rules = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only".parse::<Rules>().unwrap();
        let mut referee = diagram("K11/12/12/12/12/12/12/9Q2/12/12/8m2L/10pk b - 1", rules);
        let check = usi::parse(referee.position(), "3h3j").unwrap();
        referee.play(check).unwrap();
        let main = usi::parse(referee.position(), "4k2k").unwrap();
        let alternative = usi::parse(referee.position(), "1l1k").unwrap();
        let subsequent = usi::parse(referee.position(), "1l2k").unwrap();
        let stop = AtomicBool::new(false);
        let mut work = work(&stop, 4);
        let mut queries = 0;
        let result = expand_defense_replies(
            &mut referee,
            [main, alternative, subsequent],
            3,
            main,
            &mut work,
            |_, _, _| {
                queries += 1;
                fake_mate(2)
            },
            |_, _, _| panic!("a contradiction is not a finding"),
        );
        assert_eq!(result, Err(MateReason::Contradiction));
        assert_eq!(queries, 1);
        assert_eq!(work.stats.visits(), 2);
        assert_eq!(work.stats.contradictions(), 1);
        assert_eq!(referee.ply(), 1);
    }

    #[test]
    fn articles_8_22_and_32_fixed_defender_rows_match_the_full_width_oracle() {
        use super::super::reference::{self, examination::NoteKind};

        for (sfen, codes, n, prefix) in [
            (
                "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                3,
                ["2c1c", "1a1b"],
            ),
            (
                "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
                3,
                ["2d1c", "1a2a"],
            ),
            (
                "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
                5,
                ["2d1c", "1a2a"],
            ),
            (
                "K11/12/12/12/12/12/12/12/9+RQ1/12/9p2/11k b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
                3,
                ["2i1j", "1l2l"],
            ),
            (
                "K11/12/12/12/12/12/12/12/12/9B2/10pL/10pk b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
                2,
                ["3j2k", "1l1k"],
            ),
            (
                "K11/12/12/12/12/12/12/9Q2/12/12/8m2L/10pk b - 1",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
                4,
                ["3h3j", "4k2k"],
            ),
            (
                "12/12/12/12/12/12/12/12/10B1/10pK/11L/10pk b - 1",
                "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
                4,
                ["2i3j", "2j2k"],
            ),
        ] {
            let rules = codes.parse::<Rules>().unwrap();
            let mut referee = diagram(sfen, rules);
            let root = referee.position().clone();
            let prefix = prefix.map(|text| usi::parse(&root, text).unwrap());
            let oracle = reference::examine(&root, rules.into(), n, 0).unwrap();
            let line = oracle
                .lines
                .iter()
                .find(|line| line.moves.starts_with(&prefix))
                .unwrap();
            let expected =
                reference::notes_for_line(&root, rules.into(), &oracle, &line.moves, 0).unwrap();
            let stop = AtomicBool::new(false);
            let mut work = work(&stop, 128);
            let mut notes = Vec::new();
            let mut counts = DefenseCounts::default();
            for (p, &mv) in line.moves.iter().enumerate() {
                if p % 2 == 1 {
                    let node = expand_defense(
                        &mut referee,
                        n - p as u32,
                        mv,
                        &mut work,
                        |after, limit, _| {
                            if reference::mates_within(
                                after.position(),
                                rules.into(),
                                Color::Black,
                                limit,
                            ) {
                                fake_mate(limit)
                            } else {
                                no_mate()
                            }
                        },
                        |_, reply, kind| {
                            let escapes = match kind {
                                MateNoteKind::Variation {
                                    merge: MateMerge::Unknown,
                                    moves,
                                } if moves.is_empty() => None,
                                MateNoteKind::FinalReplyVariation {
                                    merge: MateMerge::Unknown,
                                    escaping,
                                    moves,
                                } if moves.is_empty() => Some(escaping),
                                _ => panic!("{kind:?}"),
                            };
                            notes.push((p, reply, escapes));
                        },
                    )
                    .unwrap();
                    counts.shorter += node.shorter;
                    counts.final_unescaping += node.final_unescaping;
                }
                referee.play(mv).unwrap();
            }
            let expected_notes: Vec<_> = expected
                .entries
                .iter()
                .filter_map(|note| {
                    let escapes = match note.kind {
                        NoteKind::Variation { .. } => None,
                        NoteKind::PenultimateVariation { escapes, .. } => Some(escapes),
                        _ => return None,
                    };
                    Some((note.ply, note.mv, escapes))
                })
                .collect();
            assert_eq!(notes, expected_notes, "{sfen}");
            assert_eq!(counts.shorter, expected.short_variations, "{sfen}");
            assert_eq!(
                counts.final_unescaping, expected.ignored_final_replies,
                "{sfen}"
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
