use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use minase_core::movegen::CheckContext;
use minase_core::{
    Color, Game, GameResult, GameStatus, GameUndo, Move, MoveGenerator, Position, RepetitionRule,
    WinReason,
};

use super::lower_bound::{Guarantee, LowerBoundTable};
use super::packed::PackedPosition;
use super::reuse::{Lookup, ReuseTable};
use super::tt::search_key;
use super::{MateProgress, MateReason, MateStage, MateStats, SearchClock};
use crate::search::alphabeta::royal::captures_last_royal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Claim {
    Proof,
    Disproof,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VerifyClaim {
    UnboundedProof,
    BoundedProof,
    UnboundedDisproof,
    BoundedDisproof,
}

impl VerifyClaim {
    fn advice_claim(self) -> Claim {
        match self {
            Self::UnboundedProof | Self::BoundedProof => Claim::Proof,
            Self::UnboundedDisproof | Self::BoundedDisproof => Claim::Disproof,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct DisproofLine<'a> {
    pub(super) root_attacker_move: Option<Move>,
    pub(super) upper_bound_line: Option<&'a [Move]>,
}

pub(super) struct VerifyRequest<'a> {
    pub(super) game: &'a Game,
    pub(super) attacker: Color,
    pub(super) claim: VerifyClaim,
    pub(super) max_ply: u32,
    pub(super) used_max_ply_cutoff: bool,
    pub(super) root_history_len: usize,
    pub(super) prefer_escaping_reply: bool,
    pub(super) root_witness: Option<Move>,
    pub(super) disproof_line: Option<DisproofLine<'a>>,
}

// Both the verifier and df-pn charge visits to this ledger, including during re-search.
pub(super) struct Work<'a, 'progress, 'poll> {
    pub(super) limit: u64,
    pub(super) stats: MateStats,
    pub(super) stop: &'a AtomicBool,
    pub(super) clock: &'a dyn SearchClock,
    pub(super) on_poll: Option<&'a mut (dyn FnMut(u32) + 'poll)>,
    pub(super) on_progress: Option<&'a mut (dyn FnMut(MateProgress) + 'progress)>,
}

impl Work<'_, '_, '_> {
    pub(super) fn contradiction(&mut self) -> MateReason {
        self.stats.contradictions += 1;
        MateReason::Contradiction
    }

    pub(super) fn interruption(&self) -> Option<MateReason> {
        if self.stop.load(Ordering::Relaxed) {
            Some(MateReason::Stopped)
        } else if self.stats.visits >= self.limit {
            Some(MateReason::NodeBudget)
        } else {
            None
        }
    }

    // Accept a completed conclusion even when its final visit exhausted the budget.
    pub(super) fn accept(&mut self, ply: u32, stage: Option<MateStage>) -> bool {
        if let Some(poll) = &mut self.on_poll {
            poll(ply);
        }
        if self.stop.load(Ordering::Relaxed) {
            return false;
        }
        if let Some(stage) = stage {
            self.progress(Some((stage, ply)));
        }
        true
    }

    fn progress(&mut self, stage: Option<(MateStage, u32)>) {
        if let Some(progress) = &mut self.on_progress {
            progress(MateProgress {
                visits: self.stats.visits,
                expanded_nodes: self.stats.expanded_nodes,
                elapsed: self.clock.elapsed(),
                stage,
            });
        }
    }

    pub(super) fn visit(&mut self, ply: u32) -> Result<(), MateReason> {
        if let Some(reason) = self.interruption() {
            return Err(reason);
        }
        self.stats.visits += 1;
        if self.stats.visits.is_multiple_of(4_096)
            && let Some(poll) = &mut self.on_poll
        {
            poll(ply);
        }
        if self.stats.visits.is_multiple_of(65_536) {
            self.progress(None);
        }
        if self.stop.load(Ordering::Relaxed) {
            return Err(MateReason::Stopped);
        }
        Ok(())
    }
}

pub(super) struct Research<'a> {
    pub(super) game: &'a Game,
    pub(super) attacker: Color,
    pub(super) ply: u32,
    pub(super) max_ply: u32,
    // Length of the original history including its root; that last key starts the path.
    pub(super) root_history_len: usize,
    pub(super) expand_root: bool,
    pub(super) bounded: bool,
}

pub(super) trait Advice {
    // Missing and unresolved entries both return None and get the same treatment.
    // Restore the scratch position before returning so it can serve the next sibling.
    fn lookup(
        &mut self,
        position: &mut Position,
        mv: Move,
        remaining_after_move: u32,
    ) -> Option<(Claim, u32)>;

    fn lookup_candidates(
        &mut self,
        position: &mut Position,
        candidates: &mut [Candidate],
        remaining_after_move: u32,
        expected_claim: Claim,
        work: &Work<'_, '_, '_>,
    ) {
        for candidate in candidates {
            if work.interruption().is_some() {
                break;
            }
            candidate.height = self
                .lookup(position, candidate.mv, remaining_after_move)
                .filter(|&(claim, _)| claim == expected_claim)
                .map(|(_, height)| height);
        }
    }

    // Work::limit already includes the sub-budget. Charge visits through Work::visit, and
    // update the core counters normally. Return the claim, its witness, and whether the
    // claim depended on the ply cutoff, or None if no claim was established.
    fn research(
        &mut self,
        request: Research<'_>,
        work: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) reason: MateReason,
    pub(super) key: u64,
}

impl Failure {
    fn new(reason: MateReason, position: &Position) -> Self {
        Self {
            reason,
            key: position.zobrist() ^ position.rights_zobrist(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Verified {
    pub(super) disproof_line: Vec<Move>,
    pub(super) height: u32,
    pub(super) upper_bound_line: Vec<Move>,
    pub(super) root_move: Option<Move>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verification {
    Passed(Verified),
    Rejected(Failure),
    Incomplete(Failure),
}

#[derive(Clone, Copy)]
enum Outcome {
    Passed,
    Rejected { failure: Failure, counted: bool },
    Incomplete(Failure),
}

impl Outcome {
    fn reject(position: &Position, approximation: Option<MateReason>) -> Self {
        Self::Rejected {
            failure: Failure::new(approximation.unwrap_or(MateReason::Contradiction), position),
            counted: false,
        }
    }

    fn incomplete(position: &Position, reason: MateReason) -> Self {
        Self::Incomplete(Failure::new(reason, position))
    }

    fn record(&mut self, asserted: bool, work: &mut Work<'_, '_, '_>) {
        if let Self::Rejected { failure, counted } = self
            && failure.reason == MateReason::Contradiction
            && asserted
            && !*counted
        {
            work.stats.contradictions += 1;
            *counted = true;
        }
    }
}

pub(super) fn priority(reason: MateReason) -> u8 {
    match reason {
        MateReason::Contradiction => 5,
        MateReason::ApproxImmediateWin | MateReason::Stopped => 4,
        MateReason::ApproxImmediateDraw | MateReason::NodeBudget => 3,
        MateReason::ApproxRepetition | MateReason::MaxPly => 2,
        MateReason::ApproxMaxPly => 1,
        MateReason::NoWitness => 0,
    }
}

fn note(approximation: &mut Option<MateReason>, reason: MateReason) {
    if approximation.is_none_or(|old| priority(reason) > priority(old)) {
        *approximation = Some(reason);
    }
}

fn is_repeat(game: &Game) -> bool {
    game.repetition_key_history()
        .split_last()
        .is_some_and(|(key, earlier)| earlier.contains(key))
}

fn reuse_enabled(game: &Game) -> bool {
    if game.rules().repetition != RepetitionRule::R1 {
        return false;
    }
    let history = game.repetition_key_history();
    if history.len() < 3 {
        return true;
    }
    let mut counts = HashMap::new();
    for &key in history {
        let count = counts.entry(key).or_insert(0);
        *count += 1;
        if *count == 3 {
            return false;
        }
    }
    true
}

fn back_edge_enabled(game: &Game, claim: Claim) -> bool {
    game.rules().repetition == RepetitionRule::R1
        && claim == Claim::Disproof
        && game.repetition_key_history().len() == 1
}

fn proof_back_edge_enabled(game: &Game, claim: VerifyClaim) -> bool {
    claim == VerifyClaim::UnboundedProof
        && game.rules().repetition == RepetitionRule::R1
        && game.repetition_key_history().len() == 1
}

#[derive(Clone, Copy)]
struct Pass {
    remaining_plies: u32,
    min_return_depth: Option<u32>,
}

impl Pass {
    fn closed(remaining_plies: u32) -> Self {
        Self {
            remaining_plies,
            min_return_depth: None,
        }
    }
}

// The replayed prefix is built from the leaf up. Any suffix skipped by reuse
// is recovered only for the selected line, after the root passes.
#[derive(Default)]
struct UpperBound {
    height: u32,
    reversed_prefix: Vec<Move>,
}

impl UpperBound {
    fn checked_line(
        mut self,
        replay: &mut Game,
        attacker: Color,
        table: &ReuseTable,
    ) -> Option<Vec<Move>> {
        let line = &mut self.reversed_prefix;
        line.reverse();
        for ply in 0..self.height {
            let last = ply + 1 == self.height;
            let mv = if let Some(&mv) = line.get(ply as usize) {
                mv
            } else {
                let position = replay.position();
                let mv = match table.lookup(search_key(position), position) {
                    Lookup::Match {
                        remaining_plies,
                        next_move: Some(mv),
                    } if remaining_plies == self.height - ply => mv,
                    Lookup::Miss | Lookup::KeyCollision
                        if last && position.side_to_move() == attacker =>
                    {
                        replay
                            .legal_moves()
                            .into_iter()
                            .find(|&mv| captures_last_royal(position, mv))?
                    }
                    _ => return None,
                };
                line.push(mv);
                mv
            };
            match replay.play(mv).ok()? {
                GameStatus::Ongoing if !last => {}
                GameStatus::Finished(GameResult::Win { winner, .. })
                    if last && winner == attacker => {}
                _ => return None,
            }
        }
        if line.len() != self.height as usize
            || !matches!(replay.result(), Some(GameResult::Win { winner, .. }) if winner == attacker)
        {
            return None;
        }
        Some(self.reversed_prefix)
    }
}

#[derive(Clone, Copy)]
struct BoundedPass {
    guarantee: Guarantee,
    min_return_depth: Option<u32>,
    unrecordable: bool,
}

impl BoundedPass {
    fn new(guarantee: Guarantee) -> Self {
        Self {
            guarantee,
            min_return_depth: None,
            unrecordable: false,
        }
    }

    fn include(&mut self, child: Self) {
        self.guarantee = self.guarantee.min(child.guarantee);
        if let Some(target) = child.min_return_depth {
            self.min_return_depth =
                Some(self.min_return_depth.map_or(target, |old| old.min(target)));
        }
        self.unrecordable |= child.unrecordable;
    }

    fn register(self, table: &mut LowerBoundTable, depth: u32, key: u64, position: &Position) {
        if depth > 0
            && !self.unrecordable
            && self.min_return_depth.is_none_or(|target| target >= depth)
        {
            table.insert(key, position, self.guarantee);
        }
    }
}

struct Completion {
    outcome: Outcome,
    record: Option<Pass>,
    bounded_pass: Option<BoundedPass>,
    upper_bound: UpperBound,
    // This frame's own passing move, not a capture farther down its line.
    won_by_capture: bool,
}

impl Completion {
    fn new(outcome: Outcome, record: Option<Pass>) -> Self {
        Self {
            outcome,
            record,
            bounded_pass: None,
            upper_bound: UpperBound::default(),
            won_by_capture: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Capture,
    Known,
    Research,
    Direct,
}

pub(super) struct Candidate {
    pub(super) mv: Move,
    capture: bool,
    pub(super) height: Option<u32>,
}

impl Candidate {
    pub(super) fn new(mv: Move, capture: bool) -> Self {
        Self {
            mv,
            capture,
            height: None,
        }
    }
}

struct Frame {
    position: PackedPosition,
    undo: Option<GameUndo>,
    approximation: Option<MateReason>,
    asserted: bool,
    used_max_ply_cutoff: bool,
    one_suffices: bool,
    line_prefix: Option<usize>,
    selected_line_move: Option<Move>,
    has_repeat_on_stack: bool,
    has_key_overlap_on_stack: bool,
    passing_children: Option<Pass>,
    bounded_children: BoundedPass,
    // The table's witness follows recorded heights, not the current replay.
    record_move: Option<Move>,
    record_escaped: bool,
    upper_bound: UpperBound,
    upper_bound_escaped: bool,
    candidates: Vec<Candidate>,
    stage: Stage,
    cursor: usize,
    deferred: bool,
    rejection: Option<(Failure, bool)>,
    incomplete: Option<Failure>,
}

impl Frame {
    fn select_disproof_line_move(
        &mut self,
        position: &Position,
        disproof_line: Option<DisproofLine<'_>>,
        line: &[Move],
        max_ply: u32,
        advice: &mut dyn Advice,
    ) {
        if let Some(request) = disproof_line
            && let Some(depth) = self.line_prefix
            && !self.one_suffices
        {
            if depth == 0 {
                self.selected_line_move = request.root_attacker_move;
                return;
            }
            let remaining = max_ply - depth as u32;
            if remaining < 3 {
                return;
            }

            // Capture priority preserves the generation order among non-captures.
            // A royal capture refutes the bounded disproof, so no line is returned from that branch.
            let mut position = position.clone();
            self.selected_line_move = self
                .candidates
                .iter()
                .filter_map(|candidate| {
                    let (claim, height) = advice.lookup(&mut position, candidate.mv, remaining)?;
                    (claim == Claim::Proof).then_some((candidate.mv, height))
                })
                .min_by_key(|&(_, height)| height)
                .map(|(mv, _)| mv)
                .or_else(|| {
                    let upper_bound = request.upper_bound_line?;
                    let &mv = upper_bound.get(depth)?;
                    (line == &upper_bound[..depth]).then_some(mv)
                });
        }
    }

    fn pass_record(
        &self,
        position: &Position,
        table: &mut ReuseTable,
        depth: u32,
        back_edge_enabled: bool,
        won_by_capture: bool,
    ) -> Option<Pass> {
        if depth == 0 {
            return None;
        }
        if !self.one_suffices && self.candidates.is_empty() {
            return (!self.has_repeat_on_stack).then_some(Pass::closed(1));
        }
        let pass = self.passing_children.map(|children| Pass {
            remaining_plies: children.remaining_plies + 1,
            min_return_depth: children.min_return_depth,
        });
        // An immediate capture can be replayed without a saved witness.
        if won_by_capture && pass.is_some_and(|pass| pass.remaining_plies == 1) {
            return (!self.has_repeat_on_stack).then_some(Pass::closed(1));
        }
        let returns_above = pass
            .and_then(|pass| pass.min_return_depth)
            .is_some_and(|target| target < depth);
        if !self.has_repeat_on_stack
            && !returns_above
            && let Some(pass) = pass
        {
            table.insert(
                self.position.key,
                position,
                pass.remaining_plies,
                self.record_move,
            );
        }
        if back_edge_enabled && self.has_repeat_on_stack {
            return None;
        }
        // An existing record may use a different witness. It needs no ancestor.
        if let Some(plies) = table.lookup(self.position.key, position).remaining_plies() {
            return Some(Pass::closed(plies));
        }
        // Defer recording to the ancestor that closes the cycle. A full table
        // or a collision at insertion does not supply reusable evidence.
        if returns_above { pass } else { None }
    }

    fn observe_bounded_child(&mut self, child: BoundedPass) {
        if self.one_suffices {
            self.bounded_children = child;
        } else {
            self.bounded_children.include(child);
        }
    }

    fn bounded_pass(
        &self,
        position: &Position,
        table: &mut LowerBoundTable,
        depth: u32,
    ) -> BoundedPass {
        let mut pass = self.bounded_children;
        pass.guarantee = pass.guarantee.plus_one();
        pass.unrecordable |= self.has_repeat_on_stack;
        pass.register(table, depth, self.position.key, position);
        pass
    }

    fn reusable_child(&self, lookup: Lookup, room: u32, back_edge_enabled: bool) -> Option<u32> {
        lookup.remaining_plies().filter(|&plies| {
            !self.has_repeat_on_stack
                && (back_edge_enabled || !self.has_key_overlap_on_stack)
                && plies <= room
        })
    }

    fn inherit_path(
        &mut self,
        parent: &Self,
        lookup: Lookup,
        repeat: bool,
        bounded_child: Option<BoundedChild>,
    ) {
        self.has_repeat_on_stack = parent.has_repeat_on_stack
            || repeat
            || bounded_child.is_some_and(BoundedChild::repeated_path);
        self.has_key_overlap_on_stack = parent.has_key_overlap_on_stack || lookup != Lookup::Miss;
    }

    fn observe_passed_child(&mut self, child: Option<Pass>) {
        self.passing_children = if self.one_suffices {
            child
        } else {
            self.passing_children.zip(child).map(|(mut pass, child)| {
                pass.remaining_plies = pass.remaining_plies.max(child.remaining_plies);
                if let Some(target) = child.min_return_depth {
                    pass.min_return_depth =
                        Some(pass.min_return_depth.map_or(target, |old| old.min(target)));
                }
                pass
            })
        };
    }

    fn next(
        &mut self,
        game: &Game,
        tree: &Tree,
        advice: &mut dyn Advice,
        work: &mut Work<'_, '_, '_>,
        ply: u32,
        root_witness: Option<Move>,
    ) -> (Move, Stage, bool) {
        loop {
            match self.stage {
                Stage::Capture if !self.candidates[self.cursor].capture => {
                    let rest = &mut self.candidates[self.cursor..];
                    advice.lookup_candidates(
                        &mut game.position().clone(),
                        rest,
                        tree.max_ply - (ply + 1),
                        tree.claim.advice_claim(),
                        work,
                    );
                    self.stage = if rest.iter().any(|c| c.height.is_some()) {
                        rest.sort_by_key(|c| (c.height.is_none(), c.height));
                        Stage::Known
                    } else {
                        Stage::Research
                    };
                }
                Stage::Known if self.candidates[self.cursor].height.is_none() => {
                    self.stage = Stage::Research;
                }
                Stage::Research => {
                    self.stage = Stage::Direct;
                    let witness = if ply == 0 {
                        root_witness.map(|mv| (mv, false))
                    } else {
                        tree.research(game, ply, advice, work)
                    };
                    if let Some((mv, used_max_ply_cutoff)) = witness
                        && let Some(index) = self.candidates[self.cursor..]
                            .iter()
                            .position(|c| c.mv == mv)
                    {
                        self.candidates[self.cursor..=self.cursor + index].rotate_right(1);
                        self.cursor += 1;
                        return (mv, Stage::Research, used_max_ply_cutoff);
                    }
                }
                stage => {
                    self.cursor += 1;
                    return (self.candidates[self.cursor - 1].mv, stage, false);
                }
            }
        }
    }

    fn observe(&mut self, outcome: Outcome) -> Option<Outcome> {
        match outcome {
            Outcome::Passed if self.one_suffices => return Some(outcome),
            Outcome::Passed => {}
            Outcome::Rejected { failure, .. }
                if !self.one_suffices && failure.reason == MateReason::Contradiction =>
            {
                // No other rejection can outrank a contradiction.
                return Some(outcome);
            }
            Outcome::Rejected { failure, counted } => {
                // An unexplained failure of an unasserted alternative does not compete with
                // an actual contradiction or evidence explaining the failed existential claim.
                let rank = |failure: Failure, counted: bool| {
                    if self.one_suffices && failure.reason == MateReason::Contradiction && !counted
                    {
                        0
                    } else {
                        priority(failure.reason)
                    }
                };
                if self.rejection.is_none_or(|(old, old_counted)| {
                    rank(failure, counted) > rank(old, old_counted)
                }) {
                    self.rejection = Some((failure, counted));
                }
            }
            Outcome::Incomplete(failure) => {
                if self
                    .incomplete
                    .is_none_or(|old| priority(failure.reason) > priority(old.reason))
                {
                    self.incomplete = Some(failure);
                }
            }
        }
        None
    }

    fn finish(&self, position: &Position, work: &Work<'_, '_, '_>) -> Outcome {
        if self.one_suffices && (self.incomplete.is_some() || self.deferred) {
            let mut failure = self
                .incomplete
                .unwrap_or_else(|| Failure::new(MateReason::NoWitness, position));
            if let Some(reason) = work.interruption()
                && priority(reason) > priority(failure.reason)
            {
                failure = Failure::new(reason, position);
            }
            return Outcome::Incomplete(failure);
        }
        if let Some((failure, counted)) = self.rejection {
            return Outcome::Rejected { failure, counted };
        }
        if let Some(failure) = self.incomplete {
            return Outcome::Incomplete(failure);
        }
        if self.one_suffices {
            Outcome::reject(position, self.approximation)
        } else {
            Outcome::Passed
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ancestor {
    New,
    Return(u32),
    Collision,
}

// The referee counts repetitions by key; a collision is not a return.
fn ancestor(stack: &[Frame], position: &Position, key: u64) -> Ancestor {
    let mut target = Ancestor::New;
    for (depth, frame) in stack
        .iter()
        .enumerate()
        .filter(|(_, frame)| frame.position.key == key)
    {
        if !frame.position.matches(position) {
            return Ancestor::Collision;
        }
        if target == Ancestor::New {
            target = Ancestor::Return(depth as u32);
        }
    }
    target
}

fn return_pass(stack: &[Frame], child: &Game, max_ply: u32) -> Option<Pass> {
    if child.status() != GameStatus::Ongoing || stack.len() as u32 >= max_ply {
        return None;
    }
    let position = child.position();
    let Ancestor::Return(depth) = ancestor(stack, position, search_key(position)) else {
        return None;
    };
    Some(Pass {
        remaining_plies: 1,
        min_return_depth: Some(depth),
    })
}

#[derive(Clone, Copy)]
struct BoundedChild {
    key: u64,
    ancestor: Ancestor,
    below_repeat: bool,
}

impl BoundedChild {
    fn new(stack: &[Frame], position: &Position, repeat: bool) -> Self {
        let key = search_key(position);
        // The referee counts the entire history; ancestor only checks this stack.
        let ancestor = if repeat {
            match ancestor(stack, position, key) {
                // A revisit before the verification root cannot close a cycle here.
                Ancestor::New => Ancestor::Collision,
                found => found,
            }
        } else {
            Ancestor::New
        };
        let below_repeat = stack.last().is_some_and(|frame| frame.has_repeat_on_stack);
        Self {
            key,
            ancestor,
            below_repeat,
        }
    }

    fn repeated_path(self) -> bool {
        self.below_repeat || self.ancestor != Ancestor::New
    }

    // Called only for ongoing children before the cutoff.
    fn early_pass(
        self,
        table: &LowerBoundTable,
        position: &Position,
        room: u32,
        recording_line: bool,
    ) -> Option<BoundedPass> {
        if let Ancestor::Return(depth) = self.ancestor {
            return Some(BoundedPass {
                min_return_depth: Some(depth),
                unrecordable: self.below_repeat,
                ..BoundedPass::new(Guarantee::Unbounded)
            });
        }
        if !self.repeated_path()
            && !recording_line
            && let Some(guarantee) = table.lookup(self.key, position)
            && guarantee >= Guarantee::Finite(room as u16)
        {
            return Some(BoundedPass::new(guarantee));
        }
        None
    }

    fn leaf_pass(
        self,
        table: &mut LowerBoundTable,
        game: &Game,
        ply: u32,
        max_ply: u32,
    ) -> BoundedPass {
        let ongoing = game.status() == GameStatus::Ongoing;
        let cutoff = ongoing && ply == max_ply;
        let pass = BoundedPass {
            unrecordable: self.repeated_path(),
            ..BoundedPass::new(if cutoff {
                Guarantee::Finite(0)
            } else {
                Guarantee::Unbounded
            })
        };
        // Only ongoing leaves with no attacks can be looked up by another query.
        if ongoing && !cutoff {
            pass.register(table, ply, self.key, game.position());
        }
        pass
    }
}

fn skip_known_return(
    enabled: bool,
    stage: Stage,
    repeat: bool,
    stack: &[Frame],
    child: &Game,
    max_ply: u32,
) -> bool {
    enabled
        && stage == Stage::Known
        && repeat
        && stack.last().is_some_and(|frame| frame.one_suffices)
        && return_pass(stack, child, max_ply).is_some()
}

struct Tree {
    generator: MoveGenerator,
    attacker: Color,
    claim: VerifyClaim,
    max_ply: u32,
    root_history_len: usize,
}

impl Tree {
    fn frame(
        &self,
        game: &Game,
        mut approximation: Option<MateReason>,
        asserted: bool,
        used_max_ply_cutoff: bool,
        line_prefix: Option<usize>,
    ) -> Frame {
        let position = game.position();
        let attacking = position.side_to_move() == self.attacker;
        let one_suffices = attacking == (self.claim.advice_claim() == Claim::Proof);
        let legal = game.legal_moves();
        let candidates = if one_suffices
            && attacking
            && let Some(mv) = legal
                .iter()
                .copied()
                .find(|&mv| captures_last_royal(position, mv))
        {
            // The first legal full capture wins on replay, so neither the remaining
            // candidates nor repetition approximations can affect the verdict.
            vec![Candidate::new(mv, true)]
        } else {
            let mut context = CheckContext::default();
            let mut classify = |mv| {
                let capture = attacking && captures_last_royal(position, mv);
                (!attacking || capture || context.gives_check(position, &self.generator, mv))
                    .then_some(capture)
            };
            if game.rules().repetition != RepetitionRule::R1 && (attacking || one_suffices) {
                let mut board_moves = Vec::new();
                self.generator.generate_moves(position, &mut board_moves);
                if board_moves.len() != legal.len()
                    && board_moves
                        .into_iter()
                        .any(|mv| !legal.contains(&mv) && classify(mv).is_some())
                {
                    note(&mut approximation, MateReason::ApproxRepetition);
                }
            }

            let mut candidates: Vec<_> = legal
                .into_iter()
                .filter_map(|mv| Some(Candidate::new(mv, classify(mv)?)))
                .collect();
            if candidates.iter().any(|candidate| candidate.capture) {
                candidates.sort_by_key(|candidate| !candidate.capture);
            }
            candidates
        };
        Frame {
            position: PackedPosition::new(position),
            undo: None,
            approximation,
            asserted,
            used_max_ply_cutoff,
            one_suffices,
            line_prefix,
            selected_line_move: None,
            candidates,
            stage: if one_suffices {
                Stage::Capture
            } else {
                Stage::Direct
            },
            cursor: 0,
            deferred: false,
            rejection: None,
            incomplete: None,
            has_repeat_on_stack: false,
            has_key_overlap_on_stack: false,
            passing_children: Some(Pass::closed(0)),
            bounded_children: BoundedPass::new(Guarantee::Unbounded),
            record_move: None,
            record_escaped: false,
            upper_bound: UpperBound::default(),
            upper_bound_escaped: false,
        }
    }

    fn research(
        &self,
        game: &Game,
        ply: u32,
        advice: &mut dyn Advice,
        work: &mut Work<'_, '_, '_>,
    ) -> Option<(Move, bool)> {
        let sub_budget = (work.limit - work.stats.visits) / 2;
        if sub_budget == 0 || work.interruption().is_some() {
            return None;
        }
        let limit = work.limit;
        work.limit = work.stats.visits + sub_budget;
        work.stats.researches += 1;
        let started = work.clock.elapsed();
        let expanded = work.stats.expanded_nodes;
        let result = advice.research(
            Research {
                game,
                attacker: self.attacker,
                ply,
                max_ply: self.max_ply,
                root_history_len: self.root_history_len,
                expand_root: true,
                bounded: matches!(
                    self.claim,
                    VerifyClaim::BoundedProof | VerifyClaim::BoundedDisproof
                ),
            },
            work,
        );
        work.stats.research_duration += work.clock.elapsed().saturating_sub(started);
        work.stats.research_nodes += work.stats.expanded_nodes - expanded;
        work.limit = limit;
        let (claim, witness, used_max_ply_cutoff) = result?;
        witness
            .filter(|_| claim == self.claim.advice_claim())
            .map(|mv| (mv, used_max_ply_cutoff))
    }

    fn has_attack(&self, game: &Game) -> bool {
        let position = game.position();
        let mut context = CheckContext::default();
        game.legal_moves().into_iter().any(|mv| {
            captures_last_royal(position, mv) || context.gives_check(position, &self.generator, mv)
        })
    }

    fn leaf(
        &self,
        game: &Game,
        ply: u32,
        repeat: bool,
        mut approximation: Option<MateReason>,
        used_max_ply_cutoff: bool,
    ) -> (Option<Outcome>, Option<MateReason>) {
        let position = game.position();
        let status = game.status();
        // The core detects the attacker's direct capture in the parent, before the ply cutoff.
        let direct_win = self.claim == VerifyClaim::UnboundedDisproof
            && matches!(status, GameStatus::Finished(GameResult::Win {
                winner, reason: WinReason::RoyalCapture,
            }) if winner == self.attacker);
        let bounded = matches!(
            self.claim,
            VerifyClaim::BoundedProof | VerifyClaim::BoundedDisproof
        );
        if !bounded && ply == self.max_ply && !direct_win {
            note(&mut approximation, MateReason::ApproxMaxPly);
        }
        if repeat {
            note(&mut approximation, MateReason::ApproxRepetition);
        }
        let outcome = match status {
            GameStatus::Finished(result) => {
                let won =
                    matches!(result, GameResult::Win { winner, .. } if winner == self.attacker);
                if won == (self.claim.advice_claim() == Claim::Proof) {
                    Some(Outcome::Passed)
                } else {
                    match result {
                        GameResult::Win {
                            reason:
                                WinReason::Repetition | WinReason::PieceExhaustion | WinReason::BareKing,
                            ..
                        } => {
                            note(&mut approximation, MateReason::ApproxImmediateWin);
                        }
                        GameResult::Draw { .. } => {
                            note(&mut approximation, MateReason::ApproxImmediateDraw)
                        }
                        GameResult::Win {
                            reason: WinReason::Mate,
                            ..
                        } => {
                            if self.claim == VerifyClaim::UnboundedDisproof
                                && used_max_ply_cutoff
                                && ply + 2 > self.max_ply
                            {
                                note(&mut approximation, MateReason::ApproxMaxPly);
                            }
                            self.inspect_mate_replies(game, &mut approximation);
                        }
                        GameResult::Win {
                            reason: WinReason::Stalemate,
                            ..
                        } if game.rules().repetition != RepetitionRule::R1 => {
                            let mut board_moves = Vec::new();
                            self.generator.generate_moves(position, &mut board_moves);
                            if !board_moves.is_empty() {
                                note(&mut approximation, MateReason::ApproxRepetition);
                            }
                        }
                        GameResult::Win { .. } => {}
                    }
                    Some(Outcome::reject(position, approximation))
                }
            }
            GameStatus::Ongoing if ply == self.max_ply => Some(match self.claim {
                VerifyClaim::BoundedDisproof => Outcome::Passed,
                VerifyClaim::BoundedProof => Outcome::reject(position, approximation),
                VerifyClaim::UnboundedProof | VerifyClaim::UnboundedDisproof => {
                    Outcome::incomplete(position, MateReason::MaxPly)
                }
            }),
            GameStatus::Ongoing => None,
        };
        (outcome, approximation)
    }

    fn can_capture_last_royal(&self, position: &Position, captures: &mut Vec<Move>) -> bool {
        let mover = position.side_to_move();
        let royals = position.royal_pieces(mover.opposite());
        match royals.popcount() {
            1 => royals.into_iter().any(|royal| {
                !position
                    .attackers_to_by(mover, royal, position.occupied())
                    .is_empty()
            }),
            2 => {
                captures.clear();
                self.generator.generate_moves(position, captures);
                captures.iter().any(|&mv| captures_last_royal(position, mv))
            }
            _ => false,
        }
    }

    fn inspect_mate_replies(&self, game: &Game, approximation: &mut Option<MateReason>) {
        // Article 21.3: a reply that avoids capture in one move may still lose immediately
        // under the referee's rules. The core omits some of those losses.
        let mut position = game.position().clone();
        let mut replies = Vec::new();
        self.generator.generate_moves(&position, &mut replies);
        let mut captures = Vec::new();
        let rules = game.rules();
        let history = game.repetition_key_history();
        for reply in replies {
            let undo = position.make_move_unchecked(reply, rules.moves);
            let key = minase_core::repetition_key(rules.repetition, &position);
            let forbidden = match rules.repetition {
                RepetitionRule::R1 => false,
                RepetitionRule::R2 => history.contains(&key),
                RepetitionRule::R3 => history.iter().filter(|&&seen| seen == key).nth(2).is_some(),
            };
            if forbidden {
                note(approximation, MateReason::ApproxRepetition);
            } else {
                if !self.can_capture_last_royal(&position, &mut captures) {
                    note(approximation, MateReason::ApproxImmediateWin);
                    return;
                }
                if rules.repetition != RepetitionRule::R2 && history.contains(&key) {
                    note(approximation, MateReason::ApproxRepetition);
                }
            }
            position.unmake_move(undo);
        }
    }
}

pub(super) struct VerifyTables<'a> {
    pub(super) reuse: &'a mut ReuseTable,
    pub(super) lower_bound: Option<&'a mut LowerBoundTable>,
}

impl VerifyTables<'_> {
    pub(super) fn reborrow(&mut self) -> VerifyTables<'_> {
        VerifyTables {
            reuse: self.reuse,
            lower_bound: self.lower_bound.as_deref_mut(),
        }
    }
}

impl<'a> From<&'a mut ReuseTable> for VerifyTables<'a> {
    fn from(reuse: &'a mut ReuseTable) -> Self {
        Self {
            reuse,
            lower_bound: None,
        }
    }
}

pub(super) fn verify<'a>(
    tables: impl Into<VerifyTables<'a>>,
    request: VerifyRequest<'_>,
    work: &mut Work<'_, '_, '_>,
    advice: &mut dyn Advice,
) -> Verification {
    if let Some(reason) = work.interruption() {
        return Verification::Incomplete(Failure::new(reason, request.game.position()));
    }
    let started = work.clock.elapsed();
    let tables = tables.into();
    let reuse_enabled = request.claim != VerifyClaim::BoundedDisproof
        && tables.reuse.can_record()
        && reuse_enabled(request.game);
    if reuse_enabled {
        tables.reuse.clear();
    }
    let prior_research = work.stats.research_duration;
    let result = verify_tree(tables, reuse_enabled, request, work, advice);
    let research_duration = work.stats.research_duration - prior_research;
    work.stats.verify_duration += work
        .clock
        .elapsed()
        .saturating_sub(started)
        .saturating_sub(research_duration);
    result
}

// Traverses the proof or disproof using the records belonging to this verification.
fn verify_tree(
    VerifyTables { reuse, lower_bound }: VerifyTables<'_>,
    reuse_enabled: bool,
    request: VerifyRequest<'_>,
    work: &mut Work<'_, '_, '_>,
    advice: &mut dyn Advice,
) -> Verification {
    let VerifyRequest {
        game: root_game,
        attacker,
        claim,
        max_ply,
        used_max_ply_cutoff,
        root_history_len,
        prefer_escaping_reply,
        root_witness,
        disproof_line,
    } = request;
    let proof = claim.advice_claim() == Claim::Proof;
    let bounded_disproof = claim == VerifyClaim::BoundedDisproof;
    let disproof_line = disproof_line.filter(|_| bounded_disproof);
    let root_disproof = back_edge_enabled(root_game, claim.advice_claim());
    let back_edge_enabled = !bounded_disproof && root_disproof;
    let mut lower_bound = lower_bound.filter(|_| {
        bounded_disproof
            && root_history_len == 1
            && root_game.rules().repetition == RepetitionRule::R1
            && {
                // A replayed subtree and a hypothetical reply must not supply
                // the fourth occurrence of a key already duplicated in the prefix.
                let history = root_game.repetition_key_history();
                history.len() == 1 || {
                    let mut seen = HashSet::with_capacity(history.len());
                    history.iter().all(|key| seen.insert(*key))
                }
            }
    });
    let proof_back_edge_enabled = proof_back_edge_enabled(root_game, claim);
    let tree = Tree {
        generator: MoveGenerator::new(root_game.rules().moves),
        attacker,
        claim,
        max_ply,
        root_history_len,
    };
    let mut game = root_game.clone();
    let mut disproof_moves = Vec::new();
    let mut root = tree.frame(
        &game,
        None,
        true,
        used_max_ply_cutoff,
        disproof_line.is_some().then_some(0),
    );
    root.select_disproof_line_move(
        game.position(),
        disproof_line,
        &disproof_moves,
        max_ply,
        advice,
    );
    if prefer_escaping_reply
        && bounded_disproof
        && max_ply == 1
        && game.position().side_to_move() != attacker
    {
        let mut position = game.position().clone();
        let mut captures = Vec::new();
        root.candidates.sort_by_cached_key(|candidate| {
            let undo = position.make_move_unchecked(candidate.mv, game.rules().moves);
            let non_escaping = tree.can_capture_last_royal(&position, &mut captures);
            position.unmake_move(undo);
            non_escaping
        });
        // Each reply reaches the cutoff. Advice must not reorder these terminal checks.
        root.stage = Stage::Direct;
    }
    root.has_repeat_on_stack = reuse_enabled && is_repeat(&game);
    // Child positions are charged when their incoming move is played. A root with
    // no candidates has no such move, so charge its confirmation here.
    let (mut stack, mut completed) = if root.candidates.is_empty() {
        let verdict = match work.visit(0) {
            Ok(()) => {
                work.stats.verifier_positions += 1;
                let mut verdict = root.finish(game.position(), work);
                verdict.record(root.asserted, work);
                verdict
            }
            Err(reason) => Outcome::incomplete(game.position(), reason),
        };
        (Vec::new(), Some(Completion::new(verdict, None)))
    } else {
        (vec![root], None)
    };
    let mut root_move = None;
    // A move that completes without pushing a frame is undone before its parent resumes.
    let mut pending_undo = None;
    let completion = loop {
        if let Some(undo) = pending_undo.take() {
            game.unplay(undo);
        }
        let ply = stack.len() as u32;
        let Some(frame) = stack.last_mut() else {
            break completed.expect("the root frame produced a verdict before it was removed");
        };
        let mut won_by_capture = false;
        let observed = completed.take().and_then(|child| {
            if matches!(child.outcome, Outcome::Passed) {
                let candidate = frame
                    .candidates
                    .get(..frame.cursor)
                    .and_then(|tried| tried.last())
                    .expect("the child completed after trying a candidate");
                let mv = candidate.mv;
                won_by_capture = proof && frame.one_suffices && candidate.capture;
                let escaped = proof && !frame.one_suffices && !child.won_by_capture;
                if reuse_enabled {
                    if proof
                        && let Some(record) = child.record
                        && (frame.record_move.is_none()
                            || frame.passing_children.is_some_and(|old| {
                                (record.remaining_plies, escaped)
                                    > (old.remaining_plies, frame.record_escaped)
                            }))
                    {
                        frame.record_move = Some(mv);
                        frame.record_escaped = escaped;
                    }
                    frame.observe_passed_child(child.record);
                }
                if let Some(pass) = child.bounded_pass {
                    frame.observe_bounded_child(pass);
                }
                if proof {
                    let height = child.upper_bound.height + 1;
                    if (height, escaped) > (frame.upper_bound.height, frame.upper_bound_escaped) {
                        frame.upper_bound = child.upper_bound;
                        frame.upper_bound.height = height;
                        frame.upper_bound_escaped = escaped;
                        frame.upper_bound.reversed_prefix.push(mv);
                    }
                }
                if ply == 1 && frame.one_suffices {
                    root_move = Some(mv);
                }
            }
            frame.observe(child.outcome)
        });
        if let Some(mut verdict) = observed.or_else(|| {
            (frame.cursor == frame.candidates.len()).then(|| frame.finish(game.position(), work))
        }) {
            verdict.record(frame.asserted, work);
            let pass = if reuse_enabled && matches!(verdict, Outcome::Passed) {
                frame.pass_record(
                    game.position(),
                    reuse,
                    ply - 1,
                    back_edge_enabled,
                    won_by_capture,
                )
            } else {
                None
            };
            let bounded_pass = if matches!(verdict, Outcome::Passed) {
                lower_bound
                    .as_deref_mut()
                    .map(|table| frame.bounded_pass(game.position(), table, ply - 1))
            } else {
                None
            };
            completed = Some(Completion {
                outcome: verdict,
                record: pass,
                bounded_pass,
                upper_bound: std::mem::take(&mut frame.upper_bound),
                won_by_capture,
            });
            if let Some(undo) = frame.undo.take() {
                game.unplay(undo);
            }
            stack.pop();
            continue;
        }
        if let Some(reason) = work.interruption() {
            frame.observe(Outcome::incomplete(game.position(), reason));
            frame.cursor = frame.candidates.len();
            continue;
        }
        let (mv, stage, research_cutoff) =
            frame.next(&game, &tree, advice, work, ply - 1, root_witness);
        if let Err(reason) = work.visit(ply) {
            frame.observe(Outcome::incomplete(game.position(), reason));
            frame.cursor = frame.candidates.len();
            continue;
        }
        work.stats.verifier_positions += 1;
        let used_max_ply_cutoff = frame.used_max_ply_cutoff || research_cutoff;
        pending_undo = game.play_with_undo(mv).ok().map(|(_, undo)| undo);
        let played = pending_undo.is_some();
        let child = &game;
        let repeat = played && child.rules().repetition != RepetitionRule::R2 && is_repeat(child);
        if back_edge_enabled
            && repeat
            && let Some(pass) = return_pass(&stack, child, tree.max_ply)
        {
            completed = Some(Completion::new(Outcome::Passed, Some(pass)));
            continue;
        }
        let skip_return = skip_known_return(
            proof_back_edge_enabled,
            stage,
            repeat,
            &stack,
            child,
            tree.max_ply,
        );
        let bounded_child = lower_bound
            .as_ref()
            .filter(|_| played)
            .map(|_| BoundedChild::new(&stack, child.position(), repeat));
        let frame = stack
            .last_mut()
            .expect("the parent frame is still on the stack");
        if skip_return {
            // A return supplies no evidence for or against the claim.
            frame.deferred = true;
            continue;
        }
        let (mut leaf, approximation) = if played {
            tree.leaf(child, ply, repeat, frame.approximation, used_max_ply_cutoff)
        } else {
            // The referee rejected a move from its own legal set, not an approximation.
            (Some(Outcome::reject(child.position(), None)), None)
        };
        let asserted = (!frame.one_suffices && frame.asserted)
            || matches!(stage, Stage::Capture | Stage::Known | Stage::Research);
        let prefix = frame
            .line_prefix
            .filter(|_| frame.one_suffices || frame.selected_line_move == Some(mv));
        let mut bounded_pass = None;
        // The referee's result and the cutoff take precedence over closing or reusing a child.
        if leaf.is_none()
            && let Some((path, table)) = bounded_child.zip(lower_bound.as_deref())
            && let Some(pass) =
                path.early_pass(table, child.position(), max_ply - ply, prefix.is_some())
        {
            work.stats.reuses += u64::from(pass.min_return_depth.is_none());
            bounded_pass = Some(pass);
            leaf = Some(Outcome::Passed);
        }
        if leaf.is_none() && frame.one_suffices && stage == Stage::Direct {
            if !proof && !tree.has_attack(child) {
                leaf = Some(Outcome::Passed);
            } else {
                frame.deferred = true;
                continue;
            }
        }
        if let Some(prefix) = prefix {
            disproof_moves.truncate(prefix);
            disproof_moves.push(mv);
        }
        if let Some(mut verdict) = leaf {
            if matches!(verdict, Outcome::Incomplete(_)) && work.stop.load(Ordering::Relaxed) {
                verdict = Outcome::incomplete(child.position(), MateReason::Stopped);
            }
            verdict.record(asserted, work);
            let pass = (reuse_enabled && matches!(verdict, Outcome::Passed) && !repeat)
                .then(|| Pass::closed(u32::from(child.status() == GameStatus::Ongoing)));
            let mut completion = Completion::new(verdict, pass);
            if matches!(verdict, Outcome::Passed) {
                completion.bounded_pass = bounded_pass.or_else(|| {
                    let (path, table) = bounded_child.zip(lower_bound.as_deref_mut())?;
                    Some(path.leaf_pass(table, child, ply, max_ply))
                });
            }
            completed = Some(completion);
        } else {
            let lookup = if reuse_enabled && !(back_edge_enabled && repeat) {
                reuse.lookup(search_key(child.position()), child.position())
            } else {
                Lookup::Miss
            };
            if let Lookup::Match { next_move, .. } = lookup
                && let Some(remaining_plies) =
                    frame.reusable_child(lookup, tree.max_ply - ply, back_edge_enabled)
            {
                work.stats.reuses += 1;
                let mut completion =
                    Completion::new(Outcome::Passed, Some(Pass::closed(remaining_plies)));
                if proof {
                    completion.upper_bound.height = remaining_plies;
                }
                if proof && !frame.one_suffices {
                    completion.won_by_capture =
                        next_move.is_some_and(|mv| captures_last_royal(child.position(), mv));
                }
                completed = Some(completion);
                continue;
            }
            let mut next = tree.frame(
                child,
                approximation,
                asserted,
                used_max_ply_cutoff,
                prefix.map(|prefix| prefix + 1),
            );
            next.select_disproof_line_move(
                child.position(),
                disproof_line,
                &disproof_moves,
                max_ply,
                advice,
            );
            next.inherit_path(frame, lookup, reuse_enabled && repeat, bounded_child);
            next.undo = pending_undo.take();
            stack.push(next);
        }
    };

    match completion.outcome {
        Outcome::Passed => {
            let height = completion.upper_bound.height;
            let upper_bound_line = if proof {
                completion
                    .upper_bound
                    .checked_line(&mut game, attacker, reuse)
            } else {
                Some(Vec::new())
            };
            match upper_bound_line {
                Some(upper_bound_line) => Verification::Passed(Verified {
                    disproof_line: disproof_moves,
                    height,
                    upper_bound_line,
                    root_move,
                }),
                None => {
                    work.stats.contradictions += 1;
                    Verification::Rejected(Failure::new(
                        MateReason::Contradiction,
                        root_game.position(),
                    ))
                }
            }
        }
        Outcome::Rejected { failure, .. } => Verification::Rejected(failure),
        Outcome::Incomplete(failure) => Verification::Incomplete(failure),
    }
}

#[cfg(test)]
mod tests;
