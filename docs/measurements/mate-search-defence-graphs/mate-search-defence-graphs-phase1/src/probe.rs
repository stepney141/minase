use std::collections::HashMap;
use std::hash::Hash;

use crate::graph::{Board, Outcome, Role, Stage, Stop, Visits, table_bytes};
use crate::profile::{Work, time};

pub(crate) const MAX_DEPTH: u8 = 7;
const PROBE_ENTRIES: u8 = 32;
const CACHE_ENTRIES: usize = 65_536;

#[derive(Default)]
struct Bounds {
    mate_by: Option<u8>,
    holds_through: u8,
}

#[derive(Clone, Copy)]
enum Answer {
    Mate,
    Holds,
    Unknown,
}

struct Fuel<'a> {
    local: u8,
    visits: &'a mut Visits,
}

impl Fuel<'_> {
    fn charge(&mut self) -> Result<(), Stop> {
        self.visits.charge(Stage::Probe)
    }
}

pub(crate) struct Probe<K> {
    depth: u8,
    cache: HashMap<K, Bounds>,
    pub(crate) evasion_candidates: u64,
}

impl<K: Clone + Eq + Hash> Probe<K> {
    pub(crate) fn new(depth: u8) -> Self {
        Self {
            depth,
            cache: HashMap::new(),
            evasion_candidates: 0,
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.depth != 0
    }

    // The caller has advanced a fresh graph cursor by one move (or followed
    // one E0 grace move). R1 needs twelve reversible plies. Even the last
    // move's mate adjudication cannot see a repetition in this short window.
    pub(crate) fn losing<B: Board<Key = K>>(
        &mut self,
        board: &B,
        cursor: &mut B::Cursor,
        key: &K,
        merge: bool,
        visits: &mut Visits,
    ) -> Result<bool, Stop> {
        if !self.enabled() {
            return Ok(false);
        }
        let mut fuel = Fuel {
            local: PROBE_ENTRIES - 1,
            visits,
        };
        fuel.charge()?;
        Ok(matches!(
            self.search(board, cursor, key, merge, self.depth, &mut fuel)?,
            Answer::Mate
        ))
    }

    fn search<B: Board<Key = K>>(
        &mut self,
        board: &B,
        cursor: &mut B::Cursor,
        key: &K,
        merge: bool,
        depth: u8,
        fuel: &mut Fuel<'_>,
    ) -> Result<Answer, Stop> {
        if merge && let Some(bounds) = time(Work::Lookup, || self.cache.get(key)) {
            if bounds.mate_by.is_some_and(|mate| depth >= mate) {
                return Ok(Answer::Mate);
            }
            if depth <= bounds.holds_through {
                return Ok(Answer::Holds);
            }
        }
        if fuel.local == 0 {
            return Ok(Answer::Unknown);
        }
        let answer = self.expand(board, cursor, board.role(key), depth, fuel)?;
        if merge && !matches!(answer, Answer::Unknown) && self.cache.len() < CACHE_ENTRIES {
            self.cache.try_reserve(1).map_err(|_| Stop::Allocation)?;
            let bounds = self.cache.entry(key.clone()).or_default();
            match answer {
                Answer::Mate => {
                    bounds.mate_by = Some(bounds.mate_by.map_or(depth, |n| n.min(depth)))
                }
                Answer::Holds => bounds.holds_through = bounds.holds_through.max(depth),
                Answer::Unknown => unreachable!(),
            }
        }
        Ok(answer)
    }

    fn expand<B: Board<Key = K>>(
        &mut self,
        board: &B,
        cursor: &mut B::Cursor,
        role: Role,
        depth: u8,
        fuel: &mut Fuel<'_>,
    ) -> Result<Answer, Stop> {
        let attack = role == Role::Attack;
        if attack && let Some(mv) = board.royal_capture(cursor) {
            fuel.local -= 1;
            fuel.charge()?;
            return match board.visit(cursor, mv, fuel, Fuel::charge, |_, _| Ok(()))? {
                Outcome::AttackerWin => Ok(Answer::Mate),
                _ => Err(Stop::RefereeState),
            };
        }
        let moves = if attack {
            board.attacks(cursor)
        } else {
            let mut moves = board.replies(cursor);
            if moves.is_empty() {
                return Err(Stop::RefereeState);
            }
            self.evasion_candidates += moves.len() as u64;
            board.order_evasions(cursor, &mut moves);
            moves
        };
        let mut unknown = false;
        for mv in moves {
            if fuel.local == 0 {
                return Ok(Answer::Unknown);
            }
            fuel.local -= 1;
            fuel.charge()?;
            let answer = match board.visit(cursor, mv, fuel, Fuel::charge, |child, fuel| {
                if depth == 1 {
                    return Ok(Answer::Holds);
                }
                let key = board.key(child);
                let merge = !board.has_grace(child);
                self.search(board, child, &key, merge, depth - 1, fuel)
            })? {
                Outcome::AttackerWin => Answer::Mate,
                Outcome::SafeTerminal => Answer::Holds,
                Outcome::Ongoing(answer) => answer,
            };
            match (attack, answer) {
                (true, Answer::Mate) | (false, Answer::Holds) => return Ok(answer),
                (_, Answer::Unknown) => unknown = true,
                _ => {}
            }
        }
        Ok(if unknown {
            Answer::Unknown
        } else if attack {
            Answer::Holds
        } else {
            Answer::Mate
        })
    }

    pub(crate) fn bytes(&self) -> usize {
        table_bytes::<K, Bounds>(self.cache.capacity())
    }
}
