use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::Hash;
use std::mem::size_of;
use std::rc::Rc;

use crate::graph::{
    Board, Branch, Landing, Ply, Role, Stage, Stop, Visits, key_bytes, table_bytes, travel,
};
use crate::hints::Hints;
use crate::profile::{Work, time};
use crate::resources::{Memory, hash_bytes};

#[derive(Clone, Copy)]
pub(crate) enum Claim {
    // Closure inside the branch. Line exits are obligations of the enclosing proof.
    Closed,
    Through(Ply),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Rejection {
    Stopped(Stop),
    AttackerWin { ply: Ply },
    MissingReply { ply: Ply },
    IllegalReply { ply: Ply },
}

impl From<Stop> for Rejection {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

#[derive(Default)]
pub(crate) struct CheckStats {
    pub(crate) vertices: usize,
    pub(crate) edges: u64,
    pub(crate) exits: u64,
    // The line ply selected at the exit, with the earliest arrival and number of edges.
    pub(crate) exit_targets: BTreeMap<Ply, (Ply, u64)>,
    pub(crate) shared_exits: u64,
    pub(crate) timed_shared_exits: u64,
    pub(crate) deadline_leaves: u64,
    pub(crate) deepest_ply: Ply,
    pub(crate) peak_bytes: usize,
    pub(crate) resources: CheckResources,
    pub(crate) temporary_hint_bytes: usize,
}

#[derive(Default)]
pub(crate) struct CheckResources {
    reply_bytes: usize,
    pending_capacity: usize,
    pending_bytes: usize,
    seen_len: usize,
    seen_capacity: usize,
    seen_bytes: usize,
    key_bytes: usize,
    pub(crate) peak_bytes: usize,
}

impl CheckResources {
    pub(crate) fn report(&self) -> serde_json::Value {
        serde_json::json!({
            "reply_bytes": self.reply_bytes,
            "pending_capacity": self.pending_capacity,
            "pending_bytes": self.pending_bytes,
            "seen_len": self.seen_len,
            "seen_capacity": self.seen_capacity,
            "seen_bytes": self.seen_bytes,
            "key_bytes": self.key_bytes,
            "counted_peak_bytes": self.peak_bytes,
        })
    }
}

pub(crate) struct Checked {
    pub(crate) result: Result<(), Rejection>,
    pub(crate) stats: CheckStats,
}

struct Pending<B: Board> {
    ply: Ply,
    key: Rc<B::Key>,
    grace: Option<Box<B::Cursor>>,
    last_move: B::Move,
}

struct Queue<B: Board> {
    pending: VecDeque<Pending<B>>,
    seen: HashMap<Rc<B::Key>, Ply>,
    grace_count: usize,
    claim: Claim,
    capacity: usize,
    memory: Memory,
    stats: CheckStats,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum Sharing {
    #[default]
    Off,
    Count,
    Exits,
}

#[derive(Clone, Copy)]
struct Witness {
    branch: Ply,
    earliest: Ply,
}

impl Witness {
    fn dominates(self, other: Self) -> bool {
        self.branch <= other.branch && self.earliest <= other.earliest
    }
}

#[derive(Default)]
enum Witnesses {
    #[default]
    Counted,
    One(Witness),
    Several(Vec<Witness>),
}

impl Witnesses {
    fn earliest(&self, branch: Ply) -> Option<Ply> {
        let candidates = match self {
            Self::Counted => return None,
            Self::One(witness) => return (witness.branch <= branch).then_some(witness.earliest),
            Self::Several(candidates) => candidates,
        };
        candidates
            .iter()
            .filter(|witness| witness.branch <= branch)
            .map(|witness| witness.earliest)
            .min()
    }

    fn extra_bytes(&self) -> usize {
        match self {
            Self::Several(candidates) => candidates.capacity() * size_of::<Witness>(),
            _ => 0,
        }
    }

    // Reserve before publishing any new witness from the branch. An allocation
    // error must not leave a partially registered certificate.
    fn prepare(&mut self, witness: Witness, memory: &mut Memory) -> Result<(), Stop> {
        match self {
            Self::One(old) if !old.dominates(witness) && !witness.dominates(*old) => {
                let mut candidates = Vec::new();
                memory.reserve_vec_exact(&mut candidates, 2)?;
                candidates.push(*old);
                *self = Self::Several(candidates);
            }
            Self::Several(candidates)
                if !candidates
                    .iter()
                    .any(|&old| old.dominates(witness) || witness.dominates(old)) =>
            {
                memory.reserve_vec(candidates, 1)?;
            }
            _ => {}
        }
        Ok(())
    }

    // Earlier departure and earlier arrival can belong to different proofs.
    // Keep the incomparable pairs, never combine their minima.
    fn insert(&mut self, witness: Witness) -> bool {
        match self {
            Self::Counted => {
                *self = Self::One(witness);
                return true;
            }
            Self::One(old) if witness.dominates(*old) => *old = witness,
            Self::One(_) => {}
            Self::Several(candidates) if !candidates.iter().any(|&old| old.dominates(witness)) => {
                candidates.retain(|&old| !witness.dominates(old));
                if candidates.is_empty() {
                    *self = Self::One(witness);
                } else {
                    candidates.push(witness);
                }
            }
            Self::Several(_) => {}
        }
        false
    }
}

pub(crate) struct Verifier<K> {
    sharing: Sharing,
    accepted: HashMap<Rc<K>, Witnesses>,
    reusable: usize,
    extra_bytes: usize,
}

impl<K: Eq + Hash> Default for Verifier<K> {
    fn default() -> Self {
        Self::new(Sharing::Off)
    }
}

pub(crate) fn sizes<B: Board>() -> serde_json::Value {
    serde_json::json!({
        "shared_entry": size_of::<(Rc<B::Key>, Witnesses)>(),
        "witness": size_of::<Witness>(),
        "pending": size_of::<Pending<B>>(),
        "seen_entry": size_of::<(Rc<B::Key>, Ply)>(),
        "hint_entry": size_of::<((B::Move, B::Move), u64)>(),
    })
}

impl<K: Eq + Hash> Verifier<K> {
    pub(crate) fn new(sharing: Sharing) -> Self {
        Self {
            sharing,
            accepted: HashMap::new(),
            reusable: 0,
            extra_bytes: 0,
        }
    }

    // A zero threshold means the prior witness uses only unconditional exits.
    pub(crate) fn earliest_exit(&self, key: &K, branch: Ply) -> Option<Ply> {
        if self.sharing != Sharing::Exits {
            return None;
        }
        self.accepted
            .get(key)
            .and_then(|witnesses| witnesses.earliest(branch))
    }

    pub(crate) fn distinct(&self) -> usize {
        self.accepted.len()
    }

    pub(crate) fn reusable(&self) -> usize {
        self.reusable
    }

    pub(crate) fn bytes(&self) -> usize {
        self.distinct() * key_bytes::<K>()
            + table_bytes::<Rc<K>, Witnesses>(self.accepted.capacity())
            + self.extra_bytes
    }

    pub(crate) fn resource_bytes(&self) -> usize {
        self.distinct() * key_bytes::<K>()
            + hash_bytes::<Rc<K>, Witnesses>(self.accepted.capacity())
            + self.extra_bytes
    }

    pub(crate) fn check<B: Board<Key = K>>(
        &mut self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&K) -> Option<Ply>>,
        reply: impl Fn(&K) -> Option<B::Move>,
        claim: Claim,
        capacity: usize,
        visits: &mut Visits,
    ) -> Checked {
        self.check_with_hints(board, branch, reply, claim, capacity, visits, None, 0)
    }

    // Trials check against the sweep's proofs without publishing witnesses or hints.
    pub(crate) fn check_trial<B: Board<Key = K>>(
        &self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&K) -> Option<Ply>>,
        replies: impl Fn(&K) -> Option<B::Move>,
        claim: Claim,
        capacity: usize,
        visits: &mut Visits,
        hints: &Hints<B::Move>,
        reply_bytes: usize,
    ) -> Checked {
        let memory = Memory::new(
            visits.memory_budget,
            reply_bytes + self.resource_bytes() + hints.resource_bytes(),
        );
        let mut queue = Queue::new(claim, capacity, memory);
        let result = queue.run(board, branch, replies, self, visits, None);
        queue.stats.resources = queue.resources(reply_bytes);
        Checked {
            result,
            stats: queue.stats,
        }
    }

    pub(crate) fn check_with_hints<B: Board<Key = K>>(
        &mut self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&K) -> Option<Ply>>,
        replies: impl Fn(&K) -> Option<B::Move>,
        claim: Claim,
        capacity: usize,
        visits: &mut Visits,
        mut hints: Option<(&mut Hints<B::Move>, bool)>,
        reply_bytes: usize,
    ) -> Checked {
        let memory = Memory::new(
            visits.memory_budget,
            reply_bytes
                + self.resource_bytes()
                + hints.as_ref().map_or(0, |(table, _)| table.resource_bytes()),
        );
        let mut queue = Queue::new(claim, capacity, memory);
        let collect = hints.as_ref().is_some_and(|(_, collect)| *collect);
        let mut from_branch = Hints::new();
        let result = (|| {
            let checked = queue.run(
                board,
                branch,
                replies,
                self,
                visits,
                collect.then_some(&mut from_branch),
            );
            queue.stats.resources = queue.resources(reply_bytes);
            checked?;
            // Either both tables receive information from a checked branch or
            // neither does. Reserve the hint table before publishing witnesses.
            if let Some((table, true)) = hints.as_mut() {
                table.prepare_extend(&from_branch, &mut queue.memory)?;
            }
            if self.sharing != Sharing::Off {
                let timed = queue.stats.timed_shared_exits != 0
                    || queue
                        .stats
                        .exit_targets
                        .range(branch.ply..)
                        .next()
                        .is_some();
                let reusable = matches!(claim, Claim::Closed).then_some((branch.ply, timed));
                self.register(std::mem::take(&mut queue.seen), reusable, &mut queue.memory)?;
            }
            Ok(())
        })();
        queue.stats.temporary_hint_bytes = from_branch.bytes();
        queue.stats.resources.peak_bytes = queue.memory.peak;
        if result.is_ok() && let Some((table, true)) = hints {
            table.extend(from_branch);
        }
        Checked {
            result,
            stats: queue.stats,
        }
    }

    fn register(
        &mut self,
        seen: HashMap<Rc<K>, Ply>,
        reusable: Option<(Ply, bool)>,
        memory: &mut Memory,
    ) -> Result<(), Stop> {
        let mut added = 0;
        let stamp = |(branch, timed), ply| Witness {
            branch,
            earliest: if timed { ply } else { 0 },
        };
        for (key, &ply) in &seen {
            if let Some(witnesses) = self.accepted.get_mut(key) {
                if let Some(origin) = reusable {
                    let before = witnesses.extra_bytes();
                    witnesses.prepare(stamp(origin, ply), memory)?;
                    self.extra_bytes += witnesses.extra_bytes() - before;
                }
            } else {
                added += 1;
            }
        }
        memory.reserve_map(&mut self.accepted, added)?;
        // The seen allocation remains live during the reserve. The keys it
        // transfers are already counted, and inserting them allocates no key.
        for (key, ply) in seen {
            let witnesses = self.accepted.entry(key).or_default();
            if let Some(origin) = reusable {
                let before = witnesses.extra_bytes();
                self.reusable += usize::from(witnesses.insert(stamp(origin, ply)));
                self.extra_bytes -= before - witnesses.extra_bytes();
            }
        }
        Ok(())
    }
}

impl<B: Board> Queue<B> {
    fn new(claim: Claim, capacity: usize, memory: Memory) -> Self {
        Self {
            pending: VecDeque::new(),
            seen: HashMap::new(),
            grace_count: 0,
            claim,
            capacity,
            memory,
            stats: CheckStats::default(),
        }
    }

    fn resources(&self, reply_bytes: usize) -> CheckResources {
        CheckResources {
            reply_bytes,
            pending_capacity: self.pending.capacity(),
            pending_bytes: self.pending.capacity() * size_of::<Pending<B>>(),
            seen_len: self.seen.len(),
            seen_capacity: self.seen.capacity(),
            seen_bytes: hash_bytes::<Rc<B::Key>, Ply>(self.seen.capacity()),
            key_bytes: (self.seen.len() + self.grace_count) * key_bytes::<B::Key>(),
            peak_bytes: self.memory.peak,
        }
    }

    fn run(
        &mut self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
        replies: impl Fn(&B::Key) -> Option<B::Move>,
        verifier: &Verifier<B::Key>,
        visits: &mut Visits,
        mut hints: Option<&mut Hints<B::Move>>,
    ) -> Result<(), Rejection> {
        self.memory.check(0)?;
        let mut before = board.resume(&branch.before.key, branch.before.grace.as_deref());
        let landing = travel(board, &mut before, branch.departure, visits, Stage::Check)?;
        self.receive(landing, branch.departure, branch.ply, branch, verifier)?;

        // For a position that can merge, the first arrival leaves the most plies to verify.
        while let Some(Pending {
            ply,
            key,
            grace,
            last_move,
        }) = self.pending.pop_front()
        {
            let mut cursor = board.resume(&key, grace.as_deref());
            self.grace_count -= usize::from(grace.is_some());
            let result = (|| {
                match board.role(&key) {
                    Role::Attack => {
                        for mv in board.attacks(&cursor) {
                            let landing = travel(board, &mut cursor, mv, visits, Stage::Check)?;
                            self.stats.edges += 1;
                            self.receive(landing, mv, ply + 1, branch, verifier)?;
                        }
                    }
                    Role::Defend => {
                        let mv = time(Work::Lookup, || replies(&key))
                            .ok_or(Rejection::MissingReply { ply })?;
                        let landing = match travel(board, &mut cursor, mv, visits, Stage::Check) {
                            Err(Stop::IllegalMove) => return Err(Rejection::IllegalReply { ply }),
                            other => other?,
                        };
                        self.stats.edges += 1;
                        if let Some(table) = &mut hints {
                            table.add(last_move, mv)?;
                        }
                        self.receive(landing, mv, ply + 1, branch, verifier)?;
                    }
                }
                Ok(())
            })();
            if grace.is_some() {
                drop(key);
                self.memory.release(key_bytes::<B::Key>());
            }
            result?;
        }
        Ok(())
    }

    fn receive(
        &mut self,
        landing: Landing<B>,
        last_move: B::Move,
        ply: Ply,
        branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
        verifier: &Verifier<B::Key>,
    ) -> Result<(), Rejection> {
        self.stats.deepest_ply = self.stats.deepest_ply.max(ply);
        let state = match landing {
            Landing::AttackerWin => return Err(Rejection::AttackerWin { ply }),
            Landing::SafeTerminal => return Ok(()),
            Landing::Ongoing(state) => state,
        };
        if matches!(self.claim, Claim::Through(deadline) if ply >= deadline) {
            self.stats.deadline_leaves += 1;
            return Ok(());
        }
        let merge = state.grace.is_none();
        if merge {
            if time(Work::Lookup, || self.seen.contains_key(&state.key)) {
                return Ok(());
            }
            let line = time(Work::Lookup, || (branch.exit)(&state.key)).filter(|&q| q <= ply);
            let shared = if line.is_some_and(|q| q < branch.ply) {
                None
            } else {
                time(Work::Lookup, || {
                    verifier.earliest_exit(&state.key, branch.ply)
                })
                .filter(|&earliest| earliest <= ply)
            };
            if let Some(q) = line.filter(|_| shared != Some(0)) {
                self.stats.exits += 1;
                let (earliest, count) = self.stats.exit_targets.entry(q).or_insert((ply, 0));
                *earliest = (*earliest).min(ply);
                *count += 1;
                return Ok(());
            }
            if let Some(earliest) = shared {
                self.stats.shared_exits += 1;
                self.stats.timed_shared_exits += u64::from(earliest != 0);
                return Ok(());
            }
        }
        if self.stats.vertices == self.capacity {
            return Err(Stop::VertexLimit.into());
        }
        self.memory.reserve_deque(&mut self.pending)?;
        if merge {
            self.memory.reserve_map(&mut self.seen, 1)?;
        }
        let bytes = key_bytes::<B::Key>();
        self.memory.check(bytes)?;
        let key = Rc::new(state.key);
        self.memory.add(bytes);
        if merge {
            self.seen.insert(Rc::clone(&key), ply);
        } else {
            self.grace_count += 1;
        }
        self.pending.push_back(Pending {
            ply,
            key,
            grace: state.grace,
            last_move,
        });
        self.stats.vertices += 1;
        let bytes = (self.seen.len() + self.grace_count) * key_bytes::<B::Key>()
            + self.grace_count * size_of::<B::Cursor>()
            + self.pending.capacity() * size_of::<Pending<B>>()
            + table_bytes::<Rc<B::Key>, Ply>(self.seen.capacity());
        self.stats.peak_bytes = self.stats.peak_bytes.max(bytes);
        Ok(())
    }
}
