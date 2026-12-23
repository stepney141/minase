use std::collections::{HashMap, hash_map::Entry};
use std::hash::{BuildHasherDefault, Hash, Hasher};

use minase_core::position::Undo;
use minase_core::rules::MoveRules;
use minase_core::{
    Bitboard, Color, Game, Move, MoveGenerator, Position, RepetitionRule, Rules, Square,
    repetition_key,
};

use super::tt::{FINITE_MAX, INF, Numbers, Record, Table, search_key};
use super::verifier::{Advice, Candidate, Claim, Research, Work};
use super::{MateReason, ReuseTable};
use crate::search::alphabeta::royal::captures_last_royal;

mod defense;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Dependencies {
    repetition: Option<usize>,
    cutoff: bool,
}

impl Dependencies {
    fn is_path_dependent(self) -> bool {
        self.repetition.is_some() || self.cutoff
    }
}

fn shallowest(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        _ => a.or(b),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    numbers: Numbers,
    height: Option<u32>,
    dependencies: Dependencies,
}

impl Value {
    const CUTOFF: Self = Self {
        numbers: Numbers::DISPROVED,
        height: Some(0),
        dependencies: Dependencies {
            repetition: None,
            cutoff: true,
        },
    };

    fn independent(record: Record) -> Self {
        Self::from_record(record, false)
    }

    fn from_record(record: Record, cutoff: bool) -> Self {
        Self {
            numbers: record.numbers,
            height: record.height,
            dependencies: Dependencies {
                repetition: None,
                cutoff,
            },
        }
    }

    fn repeated(target: Option<usize>) -> Self {
        Self {
            numbers: Numbers::DISPROVED,
            height: Some(0),
            dependencies: Dependencies {
                repetition: target,
                cutoff: false,
            },
        }
    }

    fn record(self) -> Record {
        Record {
            numbers: self.numbers,
            height: self.height,
        }
    }

    fn store(self, key: u64, table: &mut Table, work: &mut Work<'_, '_, '_>) {
        let record = if self.dependencies.is_path_dependent() {
            Record::UNEXPANDED
        } else {
            self.record()
        };
        work.stats.store_failures += u64::from(table.store(key, record));
    }
}

#[derive(Debug)]
pub(super) struct Report {
    value: Value,
    pub(super) first_move: Option<Move>,
}

impl Report {
    pub(super) fn claim(&self) -> Option<Claim> {
        self.value.numbers.claim()
    }

    pub(super) fn used_max_ply_cutoff(&self) -> bool {
        self.value.dependencies.cutoff
    }
}

struct Child {
    mv: Move,
    value: Value,
}

struct Frame {
    key: u64,
    attacking: bool,
    thresholds: Numbers,
    children: Vec<Child>,
    excluded_path_repetition: Option<usize>,
}

enum Step {
    Finished(Report),
    Descend(usize, Numbers),
}

impl Frame {
    fn step(&self) -> Step {
        // Work in OR coordinates to use exactly the same aggregation and thresholds
        // for both sides. In these coordinates proof is the minimized number.
        let mut best: Option<usize> = None;
        let mut best_pn = INF;
        let mut second_pn = INF;
        let mut dn = 0;
        let mut max_child_height = 0;
        let mut dependencies = Dependencies {
            repetition: self.excluded_path_repetition,
            cutoff: false,
        };
        for (index, child) in self.children.iter().enumerate() {
            let numbers = child.value.numbers.oriented(self.attacking);
            let flags = child.value.dependencies;
            if numbers.pn < best_pn
                || (numbers.pn == 0
                    && best.is_some_and(|i| {
                        let old = self.children[i].value;
                        (flags.is_path_dependent(), child.value.height)
                            < (old.dependencies.is_path_dependent(), old.height)
                    }))
            {
                second_pn = best_pn;
                best_pn = numbers.pn;
                best = Some(index);
            } else {
                second_pn = second_pn.min(numbers.pn);
            }
            dn = sum(dn, numbers.dn);
            if let Some(height) = child.value.height {
                max_child_height = max_child_height.max(height);
            }
            dependencies.repetition = shallowest(dependencies.repetition, flags.repetition);
            dependencies.cutoff |= flags.cutoff;
        }

        let numbers = Numbers { pn: best_pn, dn };
        let thresholds = self.thresholds.oriented(self.attacking);
        if best_pn == 0 || numbers.reaches(thresholds) {
            let mut first_move = None;
            let height = if best_pn == 0 {
                let witness = &self.children[best.expect("a zero minimum has a witness")];
                dependencies = witness.value.dependencies;
                first_move = Some(witness.mv);
                Some(next_height(
                    witness.value.height.expect("a solved witness has a height"),
                ))
            } else if dn == 0 {
                Some(if self.children.is_empty() {
                    0
                } else {
                    next_height(max_child_height)
                })
            } else {
                // Finite estimates guide later visits; only a proof or disproof carries a path.
                dependencies = Dependencies::default();
                None
            };
            return Step::Finished(Report {
                value: Value {
                    numbers: numbers.oriented(self.attacking),
                    height,
                    dependencies,
                },
                first_move,
            });
        }

        let best = best.expect("an unresolved minimum is below infinity");
        let child_dn = self.children[best]
            .value
            .numbers
            .oriented(self.attacking)
            .dn;
        let child_thresholds = Numbers {
            pn: thresholds.pn.min(
                second_pn
                    .saturating_add(1)
                    .saturating_add(best_pn / 10)
                    .min(INF),
            ),
            // A finite threshold above the sum implies that the sum did not saturate.
            dn: if thresholds.dn == INF {
                INF
            } else {
                thresholds.dn - (dn - child_dn)
            },
        };
        Step::Descend(best, child_thresholds.oriented(self.attacking))
    }
}

fn next_height(height: u32) -> u32 {
    height.saturating_add(1).min(FINITE_MAX)
}

fn sum(a: u32, b: u32) -> u32 {
    if a == INF || b == INF {
        INF
    } else {
        (a + b).min(FINITE_MAX)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RepetitionKey(u64);

impl Hash for RepetitionKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.0);
    }
}

// Repetition keys are already mixed Zobrist values.
#[derive(Default)]
struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("repetition keys hash through write_u64");
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repeat {
    Fixed,
    Path(usize),
}

impl Repeat {
    fn depth(self) -> Option<usize> {
        match self {
            Self::Fixed => None,
            Self::Path(depth) => Some(depth),
        }
    }
}

#[derive(Default)]
struct PathEntry {
    in_fixed_history: bool,
    path_count: u32,
    first_depth: usize,
}

#[derive(Default)]
struct PathTable {
    entries: HashMap<RepetitionKey, PathEntry, BuildHasherDefault<IdentityHasher>>,
    len: usize,
}

impl PathTable {
    fn reset(&mut self, fixed_history: &[u64], initial_path: &[u64]) {
        self.entries.clear();
        self.len = 0;
        for &key in fixed_history {
            let entry = self.entries.entry(RepetitionKey(key)).or_default();
            entry.in_fixed_history = true;
        }
        for &key in initial_path {
            self.push(key);
        }
    }

    fn push(&mut self, key: u64) {
        let entry = self.entries.entry(RepetitionKey(key)).or_default();
        if entry.path_count == 0 {
            entry.first_depth = self.len;
        }
        entry.path_count += 1;
        self.len += 1;
    }

    fn pop(&mut self, key: u64) {
        let Entry::Occupied(mut occupied) = self.entries.entry(RepetitionKey(key)) else {
            unreachable!("a popped repetition key must be registered");
        };
        let entry = occupied.get_mut();
        entry.path_count = entry
            .path_count
            .checked_sub(1)
            .expect("a popped repetition key must be on the path");
        self.len -= 1;
        if !entry.in_fixed_history && entry.path_count == 0 {
            occupied.remove();
        }
    }

    // A match in the fixed prefix takes precedence over a match on the path.
    fn repeat(&self, key: u64) -> Option<Repeat> {
        let entry = self.entries.get(&RepetitionKey(key))?;
        if entry.in_fixed_history {
            Some(Repeat::Fixed)
        } else {
            Some(Repeat::Path(entry.first_depth))
        }
    }
}

// Reuse relies on pseudo-attacks agreeing with legal captures of the sole royal:
// lion capture restrictions do not apply to it. Do not extend this to non-royal targets.
#[derive(Clone, Copy)]
struct RoyalThreat {
    royal: Square,
    capturer: Square,
    blocking_or_capture: Bitboard,
}

impl RoyalThreat {
    fn new(position: &Position) -> Option<Self> {
        let defender = position.side_to_move();
        let mut royals = position.royal_pieces(defender);
        let royal = royals.pop_lsb()?;
        if !royals.is_empty() {
            return None;
        }
        let capturer = position
            .attackers_to_by(defender.opposite(), royal, position.occupied())
            .lsb()?;

        let file = royal.file() as i8 - capturer.file() as i8;
        let rank = royal.rank() as i8 - capturer.rank() as i8;
        let mut blocking_or_capture = Bitboard::from_square(capturer);
        if file == 0 || rank == 0 || file.abs() == rank.abs() {
            for distance in 1..file.abs().max(rank.abs()) {
                blocking_or_capture.set(
                    capturer
                        .offset(distance * file.signum(), distance * rank.signum())
                        .expect("the segment between two board squares is on the board"),
                );
            }
        }
        Some(Self {
            royal,
            capturer,
            blocking_or_capture,
        })
    }

    // A legal capture of the sole royal needs no intermediate capture (articles 8, 11, 12).
    // The reply can break the witness by removing its source, interposing, moving the
    // target, or adding another royal by promotion. An igui can remove the source at mid.
    fn survives(self, reply: Move) -> bool {
        reply.from != self.royal
            && !reply.promote
            && !self.blocking_or_capture.contains(reply.to)
            && reply.mid != Some(self.capturer)
    }
}

struct Tree<'a, const BOUNDED: bool> {
    attacker: Color,
    max_ply: u32,
    rules: Rules,
    generator: MoveGenerator,
    path: &'a mut PathTable,
    captures: &'a mut Vec<Move>,
    resolve_repetition: bool,
}

impl<const BOUNDED: bool> Tree<'_, BOUNDED> {
    fn repeat(&self, position: &Position) -> Option<Repeat> {
        let key = repetition_key(self.rules.repetition, position);
        self.path.repeat(key)
    }

    fn lookup(&self, table: &Table, key: u64, ply: u32) -> Option<Value> {
        if BOUNDED {
            if ply == 0 {
                return None;
            }
            let (record, cutoff) = table.lookup_bounded(key, self.max_ply - ply)?;
            Some(Value::from_record(record, cutoff))
        } else {
            table.lookup(key).map(Value::independent)
        }
    }

    fn store(
        &self,
        table: &mut Table,
        work: &mut Work<'_, '_, '_>,
        key: u64,
        ply: u32,
        value: &mut Value,
    ) {
        if BOUNDED && ply == 0 {
            return;
        }
        // The current node is still on the live path. Depths start at the
        // original root, including when the query starts later on that path.
        if self.resolve_repetition
            && value.numbers.claim() == Some(Claim::Disproof)
            && value
                .dependencies
                .repetition
                .is_some_and(|target| target >= self.path.len - 1)
        {
            value.dependencies.repetition = None;
        }

        if BOUNDED {
            let record = if value.dependencies.repetition.is_some() {
                Record::UNEXPANDED
            } else {
                value.record()
            };
            work.stats.store_failures += u64::from(table.store_bounded(
                key,
                self.max_ply - ply,
                record,
                value.dependencies.cutoff,
            ));
        } else {
            value.store(key, table, work);
        }
    }

    fn can_capture_defending_royals(
        &mut self,
        position: &Position,
        reply: Move,
        threat: Option<RoyalThreat>,
    ) -> bool {
        if threat.is_some_and(|threat| threat.survives(reply)) {
            return true;
        }
        let royals = position.royal_pieces(self.attacker.opposite());
        match royals.popcount() {
            1 => royals.into_iter().any(|royal| {
                !position
                    .attackers_to_by(self.attacker, royal, position.occupied())
                    .is_empty()
            }),
            2 if BOUNDED => {
                let first = royals.lsb().expect("two royals");
                let second = royals.msb().expect("two royals");
                // Both captures in a single move must be on adjacent squares.
                if first.file().abs_diff(second.file()) > 1
                    || first.rank().abs_diff(second.rank()) > 1
                {
                    return false;
                }
                self.captures.clear();
                self.generator.generate_moves(position, self.captures);
                self.captures
                    .iter()
                    .any(|&mv| captures_last_royal(position, mv))
            }
            _ => false,
        }
    }

    fn expand(
        &mut self,
        position: &mut Position,
        moves: &mut Vec<Move>,
        table: &Table,
        ply: u32,
        thresholds: Numbers,
        key: u64,
    ) -> Result<Frame, Report> {
        let attacking = position.side_to_move() == self.attacker;
        let royal_capture = if attacking {
            moves.clear();
            self.generator
                .generate_checking_moves(position, self.captures, moves);
            moves
                .iter()
                .copied()
                .find(|&mv| captures_last_royal(position, mv))
        } else {
            defense::generate(position, &self.generator, moves)
        };
        if let Some(mv) = royal_capture {
            return Err(Report {
                value: Value::independent(Record::solved(
                    if attacking {
                        Claim::Proof
                    } else {
                        Claim::Disproof
                    },
                    1,
                )),
                first_move: Some(mv),
            });
        }

        let mut frame = Frame {
            key,
            attacking,
            thresholds,
            children: Vec::new(),
            excluded_path_repetition: None,
        };
        let mut all_non_escaping = true;
        let remaining = self.max_ply - ply;
        let threat = if attacking {
            None
        } else {
            RoyalThreat::new(position)
        };
        for &mv in moves.iter() {
            let undo = position.make_move_unchecked(mv, self.rules.moves);
            let repeat = self.repeat(position).filter(|repeat| {
                // In bounded R1 search an attack that returns along the path is
                // still an ordinary child.
                !(BOUNDED
                    && attacking
                    && self.rules.repetition == RepetitionRule::R1
                    && matches!(repeat, Repeat::Path(_)))
            });
            let value = if let Some(repeat) = repeat {
                if attacking || self.rules.repetition == RepetitionRule::R2 {
                    frame.excluded_path_repetition =
                        shallowest(frame.excluded_path_repetition, repeat.depth());
                    position.unmake_move(undo);
                    continue;
                }
                if BOUNDED {
                    all_non_escaping = false;
                }
                Value::repeated(repeat.depth())
            } else if !attacking && self.can_capture_defending_royals(position, mv, threat) {
                if remaining >= 2 {
                    Value::independent(Record::solved(Claim::Proof, 1))
                } else {
                    Value::CUTOFF
                }
            } else if BOUNDED {
                all_non_escaping = false;
                if !attacking && remaining <= 1 {
                    Value::CUTOFF
                } else {
                    self.lookup(table, search_key(position), ply + 1)
                        .unwrap_or_else(|| Value::independent(Record::UNEXPANDED))
                }
            } else {
                // The unbounded cutoff takes precedence over cached values.
                let record = if remaining > 1 {
                    table
                        .lookup(search_key(position))
                        .unwrap_or(Record::UNEXPANDED)
                } else {
                    Record::UNEXPANDED
                };
                Value::independent(record)
            };
            position.unmake_move(undo);
            frame.children.push(Child { mv, value });
        }
        if BOUNDED
            && !attacking
            && (frame.children.is_empty() || (!self.rules.e1 && ply > 0 && all_non_escaping))
        {
            return Err(Report {
                value: Value {
                    dependencies: Dependencies {
                        repetition: frame.excluded_path_repetition,
                        cutoff: false,
                    },
                    ..Value::independent(Record::solved(Claim::Proof, 0))
                },
                first_move: None,
            });
        }
        Ok(frame)
    }
}

// A direct-mapped recent-entry cache gives a lower bound on repeat visits without
// adding storage per TT slot or growing with the visit budget.
const RECENT_COUNT: usize = 256;

pub(super) struct Dfpn<'a> {
    table: &'a mut Table,
    attacker: Color,
    move_rules: MoveRules,
    bounded: bool,
    moves: Vec<Move>,
    captures: Vec<Move>,
    path: PathTable,
    recent: [(u64, Numbers); RECENT_COUNT],
}

impl<'a> Dfpn<'a> {
    pub(super) fn new(table: &'a mut Table, attacker: Color, move_rules: MoveRules) -> Self {
        Self {
            table,
            attacker,
            move_rules,
            bounded: false,
            moves: Vec::new(),
            captures: Vec::new(),
            path: PathTable::default(),
            recent: [(0, Numbers { pn: 0, dn: 0 }); RECENT_COUNT],
        }
    }

    pub(super) fn enter_bounded(&mut self) {
        if !self.bounded {
            self.table.advance();
            self.bounded = true;
        }
    }

    pub(super) fn enter_bounded_with_verified(
        &mut self,
        game: &Game,
        reuse: &ReuseTable,
        work: &mut Work<'_, '_, '_>,
    ) {
        debug_assert!(!self.bounded);
        self.enter_bounded();
        if game.rules().repetition == RepetitionRule::R1 && game.repetition_key_history().len() == 1
        {
            for (key, height) in reuse.verified_bounds() {
                let failed = self.table.store(key, Record::solved(Claim::Proof, height));
                work.stats.store_failures += u64::from(failed);
            }
        }
    }

    pub(super) fn search(
        &mut self,
        request: Research<'_>,
        work: &mut Work<'_, '_, '_>,
    ) -> Result<Report, MateReason> {
        debug_assert_eq!(request.bounded, self.bounded);
        if request.bounded {
            self.search_with::<true>(request, work)
        } else {
            self.search_with::<false>(request, work)
        }
    }

    fn search_with<const BOUNDED: bool>(
        &mut self,
        request: Research<'_>,
        work: &mut Work<'_, '_, '_>,
    ) -> Result<Report, MateReason> {
        let mut position = request.game.position().clone();
        let rules = request.game.rules();
        // The original root appears once, at the start of the inherited search path.
        let (fixed_history, initial_path) = request
            .game
            .repetition_key_history()
            .split_at(request.root_history_len - 1);
        self.path.reset(fixed_history, initial_path);
        let mut tree = Tree::<BOUNDED> {
            attacker: request.attacker,
            max_ply: request.max_ply,
            rules,
            generator: MoveGenerator::new(rules.moves),
            path: &mut self.path,
            captures: &mut self.captures,
            resolve_repetition: rules.repetition == RepetitionRule::R1 && fixed_history.is_empty(),
        };
        let mut stack: Vec<(Frame, Option<(usize, Undo)>)> = Vec::new();
        let mut thresholds = Numbers::UNBOUNDED;
        let mut descent = None;
        loop {
            let ply = request.ply + stack.len() as u32;
            work.visit(ply)?;
            let key = search_key(&position);
            let recent = &mut self.recent[key as usize & (RECENT_COUNT - 1)];
            let visit = (key, thresholds);
            work.stats.same_threshold_reentries += u64::from(*recent == visit);
            *recent = visit;

            let at_cutoff = if BOUNDED {
                ply >= tree.max_ply && position.side_to_move() == tree.attacker
            } else {
                ply == tree.max_ply
            };
            let mut completed = if at_cutoff {
                if !BOUNDED {
                    Value::CUTOFF.store(key, self.table, work);
                }
                Some((
                    Report {
                        value: Value::CUTOFF,
                        first_move: None,
                    },
                    descent,
                ))
            } else if let Some(value) = tree.lookup(self.table, key, ply)
                && (value.height.is_some() || value.numbers.reaches(thresholds))
                && !(ply == 0 && value.numbers.claim() == Some(Claim::Proof))
                && !(request.expand_root && stack.is_empty())
            {
                Some((
                    Report {
                        value,
                        first_move: None,
                    },
                    descent,
                ))
            } else {
                work.stats.expanded_nodes += 1;
                match tree.expand(
                    &mut position,
                    &mut self.moves,
                    self.table,
                    ply,
                    thresholds,
                    key,
                ) {
                    Ok(frame) => {
                        stack.push((frame, descent));
                        None
                    }
                    Err(mut report) => {
                        tree.store(self.table, work, key, ply, &mut report.value);
                        Some((report, descent))
                    }
                }
            };

            loop {
                if let Some((report, incoming)) = completed.take() {
                    let Some((index, undo)) = incoming else {
                        return Ok(report);
                    };
                    tree.path.pop(repetition_key(rules.repetition, &position));
                    position.unmake_move(undo);
                    // Keep the outcome locally even if it could not be stored in the table.
                    stack.last_mut().expect("a child has a parent").0.children[index].value =
                        report.value;
                }
                let frame = &stack.last().expect("an active frame remains").0;
                match frame.step() {
                    Step::Finished(mut report) => {
                        let (frame, incoming) = stack.pop().expect("the finished frame is active");
                        let ply = request.ply + stack.len() as u32;
                        tree.store(self.table, work, frame.key, ply, &mut report.value);
                        completed = Some((report, incoming));
                    }
                    Step::Descend(index, limits) => {
                        let undo =
                            position.make_move_unchecked(frame.children[index].mv, rules.moves);
                        tree.path.push(repetition_key(rules.repetition, &position));
                        thresholds = limits;
                        descent = Some((index, undo));
                        break;
                    }
                }
            }
        }
    }

    fn lookup_child(
        &self,
        position: &mut Position,
        mv: Move,
        remaining_after_move: u32,
    ) -> Option<(Claim, u32)> {
        let undo = position.make_move_unchecked(mv, self.move_rules);
        let key = search_key(position);
        position.unmake_move(undo);
        let record = if self.bounded {
            self.table.lookup_bounded(key, remaining_after_move)?.0
        } else {
            self.table.lookup(key)?
        };
        record.numbers.claim().zip(record.height)
    }
}

impl Advice for Dfpn<'_> {
    fn lookup(
        &mut self,
        position: &mut Position,
        mv: Move,
        remaining_after_move: u32,
    ) -> Option<(Claim, u32)> {
        if position.side_to_move() != self.attacker && captures_last_royal(position, mv) {
            return Some((Claim::Disproof, 0));
        }
        self.lookup_child(position, mv, remaining_after_move)
    }

    fn lookup_candidates(
        &mut self,
        position: &mut Position,
        candidates: &mut [Candidate],
        remaining_after_move: u32,
        expected_claim: Claim,
        work: &Work<'_, '_, '_>,
    ) {
        let defending = position.side_to_move() != self.attacker;
        let threat = if defending && expected_claim == Claim::Disproof {
            RoyalThreat::new(position)
        } else {
            None
        };
        for candidate in candidates {
            if work.interruption().is_some() {
                break;
            }
            let mv = candidate.mv;
            let solved = if defending && captures_last_royal(position, mv) {
                Some((Claim::Disproof, 0))
            } else if threat.is_some_and(|threat| threat.survives(mv)) {
                // Defender expansion closes these children locally without storing them.
                // A search starting there either cuts off without storing a solved value
                // or proves the immediate capture. Seeding writes only proofs.
                None
            } else {
                self.lookup_child(position, mv, remaining_after_move)
            };
            candidate.height = solved
                .filter(|&(claim, _)| claim == expected_claim)
                .map(|(_, height)| height);
        }
    }

    fn research(
        &mut self,
        request: Research<'_>,
        work: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        let report = self.search(request, work).ok()?;
        Some((
            report.claim()?,
            report.first_move,
            report.used_max_ply_cutoff(),
        ))
    }
}

#[cfg(test)]
mod tests;
