use minase_core::movegen::CheckContext;
use minase_core::position::Undo;
use minase_core::rules::MoveRules;
use minase_core::{Color, Move, MoveGenerator, Position, RepetitionRule, Rules, repetition_key};

use super::MateReason;
use super::tt::{FINITE_MAX, INF, Numbers, Table, search_key};
use super::verifier::{Advice, Claim, Research, Work};
use crate::search::alphabeta::royal::captures_last_royal;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Dependencies {
    repetition: bool,
    cutoff: bool,
}

impl Dependencies {
    fn is_path_dependent(self) -> bool {
        self.repetition || self.cutoff
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    numbers: Numbers,
    dependencies: Dependencies,
}

impl Value {
    const CUTOFF: Self = Self {
        numbers: Numbers::DISPROVED,
        dependencies: Dependencies {
            repetition: false,
            cutoff: true,
        },
    };

    fn independent(numbers: Numbers) -> Self {
        Self {
            numbers,
            dependencies: Dependencies::default(),
        }
    }

    fn store(self, key: u64, table: &mut Table, work: &mut Work<'_, '_, '_>) {
        let numbers = if self.numbers.claim().is_some() && self.dependencies.is_path_dependent() {
            Numbers::UNEXPANDED
        } else {
            self.numbers
        };
        work.stats.store_failures += u64::from(table.store(key, numbers));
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
    excluded_path_repetition: bool,
}

enum Step {
    Finished(Report),
    Descend(usize, Numbers),
}

impl Frame {
    fn step(&self) -> Step {
        // Work in OR coordinates to use exactly the same aggregation and thresholds
        // for both sides. In these coordinates proof is the minimized number.
        let mut best = None;
        let mut best_pn = INF;
        let mut second_pn = INF;
        let mut dn = 0;
        let mut dependencies = Dependencies {
            repetition: self.excluded_path_repetition,
            cutoff: false,
        };
        for (index, child) in self.children.iter().enumerate() {
            let numbers = child.value.numbers.oriented(self.attacking);
            let flags = child.value.dependencies;
            if numbers.pn < best_pn
                || (numbers.pn == 0
                    && !flags.is_path_dependent()
                    && best.is_some_and(|i: usize| {
                        self.children[i].value.dependencies.is_path_dependent()
                    }))
            {
                second_pn = best_pn;
                best_pn = numbers.pn;
                best = Some(index);
            } else {
                second_pn = second_pn.min(numbers.pn);
            }
            dn = sum(dn, numbers.dn);
            dependencies.repetition |= flags.repetition;
            dependencies.cutoff |= flags.cutoff;
        }

        let numbers = Numbers { pn: best_pn, dn };
        let thresholds = self.thresholds.oriented(self.attacking);
        if best_pn == 0 || numbers.reaches(thresholds) {
            let mut first_move = None;
            if best_pn == 0 {
                let witness = &self.children[best.expect("a zero minimum has a witness")];
                dependencies = witness.value.dependencies;
                if self.attacking {
                    first_move = Some(witness.mv);
                }
            } else if dn != 0 {
                // Finite estimates guide later visits; only a proof or disproof carries a path.
                dependencies = Dependencies::default();
            }
            return Step::Finished(Report {
                value: Value {
                    numbers: numbers.oriented(self.attacking),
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
            pn: thresholds.pn.min(second_pn.saturating_add(1).min(INF)),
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

fn sum(a: u32, b: u32) -> u32 {
    if a == INF || b == INF {
        INF
    } else {
        (a + b).min(FINITE_MAX)
    }
}

struct Tree<'a> {
    attacker: Color,
    max_ply: u32,
    rules: Rules,
    generator: MoveGenerator,
    fixed_history: &'a [u64],
    initial_path: &'a [u64],
    path: Vec<u64>,
}

impl Tree<'_> {
    // A match in the fixed prefix is sufficient even if the key is also on the path.
    fn repeat(&self, position: &Position) -> Option<bool> {
        let key = repetition_key(self.rules.repetition, position);
        if self.fixed_history.contains(&key) {
            Some(false)
        } else if self.path.contains(&key) || self.initial_path.contains(&key) {
            Some(true)
        } else {
            None
        }
    }

    fn expand(
        &self,
        position: &mut Position,
        moves: &mut Vec<Move>,
        table: &Table,
        ply: u32,
        thresholds: Numbers,
        key: u64,
    ) -> Result<Frame, Report> {
        let attacking = position.side_to_move() == self.attacker;
        moves.clear();
        self.generator.generate_moves(position, moves);
        if let Some(mv) = moves
            .iter()
            .copied()
            .find(|&mv| captures_last_royal(position, mv))
        {
            return Err(Report {
                value: Value::independent(if attacking {
                    Numbers::PROVED
                } else {
                    Numbers::DISPROVED
                }),
                first_move: attacking.then_some(mv),
            });
        }

        let mut frame = Frame {
            key,
            attacking,
            thresholds,
            children: Vec::new(),
            excluded_path_repetition: false,
        };
        let mut checks = CheckContext::default();
        let defender = self.attacker.opposite();
        for &mv in moves.iter() {
            if attacking && !checks.gives_check(position, &self.generator, mv) {
                continue;
            }
            let undo = position.make_move_unchecked(mv, self.rules.moves);
            let royals = position.royal_pieces(defender);
            let value = if !attacking && royals.popcount() == 2 {
                // A second defending royal is outside the approximation's search domain.
                Value::independent(Numbers::DISPROVED)
            } else if let Some(on_path) = self.repeat(position) {
                if attacking || self.rules.repetition == RepetitionRule::R2 {
                    frame.excluded_path_repetition |= on_path;
                    position.unmake_move(undo);
                    continue;
                }
                Value {
                    numbers: Numbers::DISPROVED,
                    dependencies: Dependencies {
                        repetition: on_path,
                        cutoff: false,
                    },
                }
            } else if !attacking
                && royals.into_iter().any(|royal| {
                    !position
                        .attackers_to_by(self.attacker, royal, position.occupied())
                        .is_empty()
                })
            {
                if ply + 1 == self.max_ply {
                    Value::CUTOFF
                } else {
                    Value::independent(Numbers::PROVED)
                }
            } else {
                // A normal child at the limit must enter the cutoff before seeing the table.
                let numbers = if ply + 1 == self.max_ply {
                    Numbers::UNEXPANDED
                } else {
                    table
                        .lookup(search_key(position))
                        .unwrap_or(Numbers::UNEXPANDED)
                };
                Value::independent(numbers)
            };
            position.unmake_move(undo);
            frame.children.push(Child { mv, value });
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
    moves: Vec<Move>,
    recent: [(u64, Numbers); RECENT_COUNT],
}

impl<'a> Dfpn<'a> {
    pub(super) fn new(table: &'a mut Table, attacker: Color, move_rules: MoveRules) -> Self {
        Self {
            table,
            attacker,
            move_rules,
            moves: Vec::new(),
            recent: [(0, Numbers { pn: 0, dn: 0 }); RECENT_COUNT],
        }
    }

    pub(super) fn search(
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
        let mut tree = Tree {
            attacker: request.attacker,
            max_ply: request.max_ply,
            rules,
            generator: MoveGenerator::new(rules.moves),
            fixed_history,
            initial_path,
            path: Vec::new(),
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

            let mut completed = if ply == tree.max_ply {
                Value::CUTOFF.store(key, self.table, work);
                Some((
                    Report {
                        value: Value::CUTOFF,
                        first_move: None,
                    },
                    descent,
                ))
            } else if let Some(numbers) = self.table.lookup(key)
                && (numbers.claim().is_some() || numbers.reaches(thresholds))
                && !(ply == 0 && numbers.claim() == Some(Claim::Proof))
            {
                Some((
                    Report {
                        value: Value::independent(numbers),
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
                    Err(report) => {
                        report.value.store(key, self.table, work);
                        Some((report, descent))
                    }
                }
            };

            loop {
                if let Some((report, incoming)) = completed.take() {
                    let Some((index, undo)) = incoming else {
                        return Ok(report);
                    };
                    position.unmake_move(undo);
                    tree.path.pop();
                    // Keep the outcome locally even if it could not be stored in the table.
                    stack.last_mut().expect("a child has a parent").0.children[index].value =
                        report.value;
                }
                let frame = &stack.last().expect("an active frame remains").0;
                match frame.step() {
                    Step::Finished(report) => {
                        let (frame, incoming) = stack.pop().expect("the finished frame is active");
                        report.value.store(frame.key, self.table, work);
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
}

impl Advice for Dfpn<'_> {
    fn lookup(&mut self, position: &Position, mv: Move) -> Option<Claim> {
        let defending = position.side_to_move() != self.attacker;
        if defending && captures_last_royal(position, mv) {
            return Some(Claim::Disproof);
        }
        let mut child = position.clone();
        child.make_move_unchecked(mv, self.move_rules);
        self.table.lookup(search_key(&child))?.claim()
    }

    fn research(&mut self, request: Research<'_>, work: &mut Work<'_, '_, '_>) -> Option<Claim> {
        self.search(request, work).ok()?.claim()
    }
}

#[cfg(test)]
mod tests;
