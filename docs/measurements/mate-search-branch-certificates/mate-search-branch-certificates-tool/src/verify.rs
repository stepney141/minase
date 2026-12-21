//! 種類0/1の共通検査。各辺を審判で裁定してから、継続した局面だけを
//! 幅優先で受け取る。攻めの全王手は4バイトの辞書順とする。受けの応手を
//! 要求する順がそのまま証明書の列順になる。探索中の辺や勝敗は受け取らない。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::hash::Hash;
use std::mem::size_of;
use std::num::NonZeroUsize;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::graph::{
    Board, Branch, Landing, Ply, Role, Stage, Stop, Visits, key_bytes, table_bytes, travel,
};
use crate::profile::{Work, time};
use crate::resources::{Memory, hash_bytes};

#[derive(Clone, Copy)]
pub enum Claim {
    Closed,
    Through(Ply),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rejection {
    Stopped(Stop),
    AttackerWin { ply: Ply },
    MissingReply { ply: Ply },
    IllegalReply { ply: Ply },
}

impl From<Stop> for Rejection {
    fn from(stop: Stop) -> Self { Self::Stopped(stop) }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stopped(stop) => f.write_str(stop.code()),
            Self::AttackerWin { ply } => write!(f, "attacker wins within claim at ply {ply}"),
            Self::MissingReply { ply } => write!(f, "missing defending reply at ply {ply}"),
            Self::IllegalReply { ply } => write!(f, "illegal defending reply at ply {ply}"),
        }
    }
}

impl std::error::Error for Rejection {}

#[derive(Default)]
pub struct CheckStats {
    pub vertices: usize,
    pub edges: u64,
    pub replies: u64,
    pub exits: u64,
    // The line ply selected at the exit, with the earliest arrival and number of edges.
    pub exit_targets: BTreeMap<Ply, (Ply, u64)>,
    pub shared_exits: u64,
    pub timed_shared_exits: u64,
    pub references: Vec<u64>,
    pub deadline_leaves: u64,
    pub deepest_ply: Ply,
    pub peak_bytes: usize,
    pub resources: CheckResources,
    pub temporary_hint_bytes: usize,
    referenced_reach: LineReach,
}

#[derive(Default)]
pub struct CheckResources {
    reply_bytes: usize,
    pending_capacity: usize,
    pending_bytes: usize,
    seen_len: usize,
    seen_capacity: usize,
    seen_bytes: usize,
    key_bytes: usize,
    pub peak_bytes: usize,
}

impl CheckResources {
    pub fn report(&self) -> serde_json::Value {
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

pub struct Checked {
    pub result: Result<(), Rejection>,
    pub stats: CheckStats,
}

pub struct Check<K, E> {
    pub result: Result<Walked<K>, E>,
    pub stats: CheckStats,
}

pub struct Walked<K> {
    seen: HashMap<Rc<K>, Ply>,
    // Present for a closed proof only. A timed dependency makes every vertex
    // conditional, even one on a route not using that particular exit.
    origin: Option<(Ply, bool)>,
    reach: LineReach,
    memory: Memory,
}

pub struct WalkOptions<'a> {
    pub claim: Claim,
    pub capacity: usize,
    // A sorted allowlist for a saved certificate. Live generation can use all
    // checked witnesses, then save just the ones actually selected.
    pub references: Option<&'a [u64]>,
    pub record_references: bool,
    pub reply_bytes: usize,
    pub extra_bytes: usize,
}

impl WalkOptions<'_> {
    pub fn new(claim: Claim, capacity: usize) -> Self {
        Self { claim, capacity, references: None, record_references: false, reply_bytes: 0, extra_bytes: 0 }
    }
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
    memory: Memory,
    stats: CheckStats,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum Sharing {
    #[default]
    Off,
    Count,
    Exits,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WitnessRule {
    // Old execution records without a rule and the default probe use Ply.
    #[default]
    Ply,
    LineReach,
}

impl WitnessRule {
    pub const OFFICIAL: Self = Self::LineReach;

    pub fn code(self) -> &'static str {
        match self { Self::Ply => "ply", Self::LineReach => "line-reach" }
    }
}

impl std::str::FromStr for WitnessRule {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "ply" => Ok(Self::Ply),
            "line-reach" => Ok(Self::LineReach),
            _ => Err("--witness-rule expects ply or line-reach"),
        }
    }
}

#[derive(Clone, Copy)]
struct Witness {
    number: u64,
    branch: Ply,
    earliest: Option<Ply>,
}

#[derive(Clone, Copy, Default)]
struct LineReach {
    max_ply: Ply,
    conditional: bool,
}

impl LineReach {
    fn include(&mut self, other: Self) {
        self.max_ply = self.max_ply.max(other.max_ply);
        self.conditional |= other.conditional;
    }
}

// Keep the first witness inline. Additional witnesses refer to the previous
// addition; choosing the lowest numbered one does not depend on table order.
#[derive(Default)]
struct Witnesses {
    first: Option<Witness>,
    tail: Option<NonZeroUsize>,
}

struct Additional {
    witness: Witness,
    previous: Option<NonZeroUsize>,
}

pub struct Verifier<K> {
    sharing: Sharing,
    accepted: HashMap<Rc<K>, Witnesses>,
    additional: Vec<Additional>,
    reusable: usize,
    number: u64,
    rule: WitnessRule,
    // The checker computes the transitive line reach in certificate order.
    // One entry per certificate number, including claims without witnesses.
    line_maxima: Option<Vec<LineReach>>,
}

impl<K: Eq + Hash> Default for Verifier<K> {
    fn default() -> Self { Self::new(Sharing::Off) }
}

pub fn sizes<B: Board>() -> serde_json::Value {
    serde_json::json!({
        "shared_entry": size_of::<(Rc<B::Key>, Witnesses)>(),
        "witness": size_of::<Witness>(),
        "line_reach_entry": size_of::<LineReach>(),
        "pending": size_of::<Pending<B>>(),
        "seen_entry": size_of::<(Rc<B::Key>, Ply)>(),
        "hint_entry": size_of::<((B::Move, B::Move), u64)>(),
    })
}

impl<K: Eq + Hash> Verifier<K> {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing, accepted: HashMap::new(), additional: Vec::new(), reusable: 0, number: 0,
            rule: WitnessRule::OFFICIAL, line_maxima: (sharing == Sharing::Exits).then(Vec::new) }
    }

    pub fn witness_rule(&self) -> WitnessRule { self.rule }

    pub(crate) fn use_witness_rule(&mut self, rule: WitnessRule) { self.rule = rule; }

    pub(crate) fn finish_probe_replay(&mut self, rule: WitnessRule) {
        // The prefix must be checked with the official rule. Once only Ply
        // will be used, no line-reach summaries are needed for the probe.
        self.use_witness_rule(rule);
        if rule == WitnessRule::Ply {
            self.line_maxima = None;
        }
    }

    fn line_reach(&self, number: u64) -> Option<LineReach> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        self.line_maxima.as_ref()?.get(index).copied()
    }

    // 共有の証人は、出所の分岐手数が現在の分岐手数以下で、
    // 到着手数の条件も満たせば使える。後の分岐の証人には
    // 次の条件を使う。手順の戦略を P_q から再開するとき、通算の
    // 手数が q 以上であることを保つ。第 i 手で分岐した後は通算
    // i 手以上なので、直接・間接の出口がすべて q < i の P_q なら
    // この条件を保って手順の前半に戻れる。途中の合流で到着手数の
    // 条件を破らないよう、証明書と参照先はすべて無条件とする。
    // 参照できるのは番号の小さい検査済みの閉じた証明書だけである。
    fn line_reach_limit(&self, witness: Witness) -> Option<Ply> {
        if witness.earliest.is_some() { return None; }
        self.line_reach(witness.number).filter(|reach| !reach.conditional).map(|reach| reach.max_ply)
    }

    fn eligible(&self, witness: Witness, branch: Ply) -> bool {
        witness.branch <= branch || (self.rule == WitnessRule::LineReach
            && self.line_reach_limit(witness).is_some_and(|limit| limit < branch))
    }

    fn iter_witnesses(&self, entry: Option<&Witnesses>) -> impl Iterator<Item = Witness> + '_ {
        let mut next = entry.and_then(|item| item.tail);
        entry.and_then(|item| item.first).into_iter().chain(std::iter::from_fn(move || {
            let item = &self.additional[next?.get() - 1];
            next = item.previous;
            Some(item.witness)
        }))
    }

    fn witnesses(&self, key: &K) -> impl Iterator<Item = Witness> + '_ {
        self.iter_witnesses(self.accepted.get(key))
    }

    // For each distinct key, a rule starts admitting it at the smallest
    // applicable threshold of any witness. Add it once, at that threshold.
    pub(crate) fn exit_counts(&self, plies: &[Ply]) -> Vec<[usize; 3]> {
        let mut counts = vec![[0; 3]; plies.len()];
        for entry in self.accepted.values() {
            let mut origin = Ply::MAX;
            let mut reach = None;
            for witness in self.iter_witnesses(Some(entry)) {
                origin = origin.min(witness.branch);
                if let Some(limit) = self.line_reach_limit(witness) {
                    reach = Some(reach.map_or(limit, |old: Ply| old.min(limit)));
                }
            }
            if entry.first.is_none() { continue; }
            let by_ply = plies.partition_point(|&ply| ply < origin);
            let by_reach = reach.map_or(plies.len(), |q| plies.partition_point(|&ply| ply <= q));
            for (rule, index) in [by_ply, by_ply.min(by_reach)].into_iter().enumerate() {
                if let Some(row) = counts.get_mut(index) { row[rule] += 1; }
            }
        }
        let mut totals = [0; 2];
        for row in &mut counts {
            for (total, value) in totals.iter_mut().zip(row.iter_mut()) {
                *total += *value;
                *value = *total;
            }
            row[2] = row[1] - row[0];
        }
        counts
    }

    // A zero threshold means a prior witness uses only unconditional exits.
    // The search may use this numerical threshold for ordering; the checker
    // below instead selects a single, identifiable witness.
    pub fn earliest_exit(&self, key: &K, branch: Ply) -> Option<Ply> {
        if self.sharing != Sharing::Exits { return None; }
        self.witnesses(key).filter(|&w| self.eligible(w, branch))
            .map(|w| w.earliest.unwrap_or(0)).min()
    }

    fn exit(&self, key: &K, branch: Ply, arrival: Ply, timed: bool, refs: Option<&[u64]>) -> Option<u64> {
        if self.sharing != Sharing::Exits || refs == Some(&[]) { return None; }
        let mut witnesses = self.witnesses(key).filter(|w| {
            w.earliest.is_some() == timed
                && self.eligible(*w, branch)
                && w.earliest.is_none_or(|earliest| earliest <= arrival)
                && refs.is_none_or(|ids| ids.binary_search(&w.number).is_ok())
        });
        let first = witnesses.next()?;
        // `witnesses` starts at the first origin, then gives newest to oldest.
        // If first was from the tail, the last eligible tail entry is older.
        Some(witnesses.fold(first.number, |min, w| min.min(w.number)))
    }

    pub fn distinct(&self) -> usize { self.accepted.len() }
    pub fn reusable(&self) -> usize { self.reusable }

    pub fn bytes(&self) -> usize {
        self.distinct() * key_bytes::<K>() + table_bytes::<Rc<K>, Witnesses>(self.accepted.capacity())
            + self.additional.capacity() * size_of::<Additional>()
            + self.line_maxima.as_ref().map_or(0, |table| table.capacity() * size_of::<LineReach>())
    }

    pub fn resource_bytes(&self) -> usize {
        self.distinct() * key_bytes::<K>() + hash_bytes::<Rc<K>, Witnesses>(self.accepted.capacity())
            + self.additional.capacity() * size_of::<Additional>()
            + self.line_maxima.as_ref().map_or(0, |table| table.capacity() * size_of::<LineReach>())
    }

    pub fn check<B: Board<Key = K>>(
        &mut self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&K) -> Option<Ply>>,
        reply: impl Fn(&K) -> Option<B::Move>,
        claim: Claim,
        capacity: usize,
        visits: &mut Visits,
    ) -> Checked {
        let Check { result, mut stats } = self.walk(
            board, branch, WalkOptions::new(claim, capacity), visits, |key| Ok(reply(key)), |_, _, _| Ok(()),
        );
        let result = result.and_then(|walk| {
            let (peak, result) = self.publish(walk, 0, |_| Ok(()));
            stats.resources.peak_bytes = peak;
            result.map_err(Rejection::from)
        });
        Checked { result, stats }
    }

    pub fn walk<B: Board<Key = K>, E: From<Rejection>>(
        &self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&K) -> Option<Ply>>,
        options: WalkOptions<'_>,
        visits: &mut Visits,
        replies: impl FnMut(&K) -> Result<Option<B::Move>, E>,
        observe: impl FnMut(B::Move, B::Move, &mut Memory) -> Result<(), Stop>,
    ) -> Check<K, E> {
        let mut queue = Queue {
            pending: VecDeque::new(), seen: HashMap::new(), grace_count: 0, stats: CheckStats::default(),
            memory: Memory::new(visits.memory_budget, options.reply_bytes + options.extra_bytes + self.resource_bytes()),
        };
        let result = queue.run(board, branch, &options, replies, observe, self, visits);
        queue.stats.resources = queue.resources(options.reply_bytes);
        let origin = matches!(options.claim, Claim::Closed).then(|| {
            let timed = queue.stats.timed_shared_exits != 0
                || queue.stats.exit_targets.range(branch.ply..).next().is_some();
            (branch.ply, timed)
        });
        let mut reach = LineReach::default();
        if let Some((_, timed)) = origin.filter(|_| self.line_maxima.is_some()) {
            reach.max_ply = queue.stats.exit_targets.last_key_value().map_or(0, |(&q, _)| q);
            reach.conditional = timed;
            reach.include(queue.stats.referenced_reach);
            // A saved certificate declares its reference set. Include even
            // redundant entries so that adding declarations cannot enlarge
            // the circumstances in which this certificate can be an exit.
            for &number in options.references.into_iter().flatten() {
                if let Some(dependency) = self.line_reach(number) { reach.include(dependency); }
            }
        }
        Check { result: result.map(|()| Walked { seen: queue.seen, origin, reach, memory: queue.memory }), stats: queue.stats }
    }

    // All budget checks precede changes to persistent tables. A merely
    // budget-stopped branch cannot change the next branch's available memory.
    // `prepare` reserves any generator-only hint table after the common check.
    pub fn publish(
        &mut self,
        mut walk: Walked<K>,
        extra_growth: usize,
        prepare: impl FnOnce(&mut Memory) -> Result<(), Stop>,
    ) -> (usize, Result<(), Stop>) {
        let result = (|| {
            let number = self.number.checked_add(1).ok_or(Stop::EdgeLimit)?;
            let mut new_keys = 0;
            let mut overflow = 0;
            if self.sharing != Sharing::Off {
                for key in walk.seen.keys() {
                    match self.accepted.get(key) {
                        None => new_keys += 1,
                        Some(entry) => overflow += usize::from(walk.origin.is_some() && entry.first.is_some()),
                    }
                }
            }
            let line_growth = self.line_maxima.as_ref().map_or(Ok(0), |table| Memory::vec_growth(table, 1))?;
            let growth = Memory::map_growth(&self.accepted, new_keys)?
                .checked_add(Memory::vec_growth(&self.additional, overflow)?)
                .and_then(|sum| sum.checked_add(line_growth))
                .and_then(|sum| sum.checked_add(extra_growth))
                .ok_or(Stop::Allocation)?;
            walk.memory.check(growth)?;
            prepare(&mut walk.memory)?;
            if let Some(maxima) = &mut self.line_maxima {
                walk.memory.reserve_vec(maxima, 1)?;
            }
            if self.sharing != Sharing::Off {
                walk.memory.reserve_map(&mut self.accepted, new_keys)?;
                walk.memory.reserve_vec(&mut self.additional, overflow)?;
                for (key, ply) in walk.seen {
                    let witness = walk.origin.map(|(branch, timed)| Witness { number, branch, earliest: timed.then_some(ply) });
                    self.store(key, witness);
                }
            }
            if let Some(maxima) = &mut self.line_maxima {
                maxima.push(walk.reach);
            }
            self.number = number;
            Ok(())
        })();
        (walk.memory.peak, result)
    }

    pub(crate) fn advance_without_witness(&mut self) -> Result<(), Stop> {
        let number = self.number.checked_add(1).ok_or(Stop::EdgeLimit)?;
        if let Some(maxima) = &mut self.line_maxima {
            maxima.try_reserve(1).map_err(|_| Stop::Allocation)?;
            maxima.push(LineReach::default());
        }
        self.number = number;
        Ok(())
    }

    fn store(&mut self, key: Rc<K>, witness: Option<Witness>) {
        let witnesses = self.accepted.entry(key).or_default();
        if let Some(witness) = witness {
            if witnesses.first.is_none() {
                witnesses.first = Some(witness);
                self.reusable += 1;
            } else {
                self.additional.push(Additional { witness, previous: witnesses.tail });
                witnesses.tail = NonZeroUsize::new(self.additional.len());
            }
        }
    }
}

impl<B: Board> Queue<B> {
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

    fn run<E: From<Rejection>>(
        &mut self,
        board: &B,
        branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
        options: &WalkOptions<'_>,
        mut replies: impl FnMut(&B::Key) -> Result<Option<B::Move>, E>,
        mut observe: impl FnMut(B::Move, B::Move, &mut Memory) -> Result<(), Stop>,
        verifier: &Verifier<B::Key>,
        visits: &mut Visits,
    ) -> Result<(), E> {
        self.memory.check(0).map_err(Rejection::from)?;
        let mut before = board.resume(&branch.before.key, branch.before.grace.as_deref());
        let landing = travel(board, &mut before, branch.departure, visits, Stage::Check).map_err(Rejection::from)?;
        self.receive(landing, branch.departure, branch.ply, branch, options, verifier)?;

        // For a position that can merge, the first arrival leaves the most plies to verify.
        while let Some(Pending { ply, key, grace, last_move }) = self.pending.pop_front() {
            let mut cursor = board.resume(&key, grace.as_deref());
            self.grace_count -= usize::from(grace.is_some());
            match board.role(&key) {
                Role::Attack => {
                    let mut attacks = board.attacks(&cursor);
                    attacks.sort_unstable_by_key(|&mv| board.move_bytes(mv));
                    for mv in attacks {
                        let landing = travel(board, &mut cursor, mv, visits, Stage::Check).map_err(Rejection::from)?;
                        self.stats.edges += 1;
                        self.receive(landing, mv, ply + 1, branch, options, verifier)?;
                    }
                }
                Role::Defend => {
                    let mv = time(Work::Lookup, || replies(&key))?.ok_or(Rejection::MissingReply { ply })?;
                    let landing = travel(board, &mut cursor, mv, visits, Stage::Check).map_err(|stop| match stop {
                        Stop::IllegalMove => Rejection::IllegalReply { ply },
                        other => other.into(),
                    })?;
                    self.stats.edges += 1;
                    self.stats.replies += 1;
                    observe(last_move, mv, &mut self.memory).map_err(Rejection::from)?;
                    self.receive(landing, mv, ply + 1, branch, options, verifier)?;
                }
            }
            if grace.is_some() {
                self.memory.release(key_bytes::<B::Key>());
            }
        }
        Ok(())
    }

    fn receive(
        &mut self,
        landing: Landing<B>,
        last_move: B::Move,
        ply: Ply,
        branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
        options: &WalkOptions<'_>,
        verifier: &Verifier<B::Key>,
    ) -> Result<(), Rejection> {
        self.stats.deepest_ply = self.stats.deepest_ply.max(ply);
        let state = match landing {
            Landing::AttackerWin => return Err(Rejection::AttackerWin { ply }),
            Landing::SafeTerminal => return Ok(()),
            Landing::Ongoing(state) => state,
        };
        if matches!(options.claim, Claim::Through(deadline) if ply >= deadline) {
            self.stats.deadline_leaves += 1;
            return Ok(());
        }
        let merge = state.grace.is_none();
        if merge {
            if time(Work::Lookup, || self.seen.contains_key(&state.key)) { return Ok(()); }
            let line = time(Work::Lookup, || (branch.exit)(&state.key)).filter(|&q| q <= ply);
            if let Some(q) = line.filter(|&q| q < branch.ply) {
                self.line_exit(q, ply);
                return Ok(());
            }
            if let Some(number) = time(Work::Lookup, || verifier.exit(&state.key, branch.ply, ply, false, options.references)) {
                self.shared_exit(number, false, options.record_references, verifier)?;
                return Ok(());
            }
            if let Some(q) = line {
                self.line_exit(q, ply);
                return Ok(());
            }
            if let Some(number) = time(Work::Lookup, || verifier.exit(&state.key, branch.ply, ply, true, options.references)) {
                self.shared_exit(number, true, options.record_references, verifier)?;
                return Ok(());
            }
        }
        if self.stats.vertices == options.capacity { return Err(Stop::VertexLimit.into()); }
        self.memory.reserve_deque(&mut self.pending)?;
        if merge { self.memory.reserve_map(&mut self.seen, 1)?; }
        let bytes = key_bytes::<B::Key>();
        self.memory.check(bytes)?;
        let key = Rc::new(state.key);
        self.memory.add(bytes);
        if merge { self.seen.insert(Rc::clone(&key), ply); } else { self.grace_count += 1; }
        self.pending.push_back(Pending { ply, key, grace: state.grace, last_move });
        self.stats.vertices += 1;
        let bytes = (self.seen.len() + self.grace_count) * key_bytes::<B::Key>()
            + self.grace_count * size_of::<B::Cursor>()
            + self.pending.capacity() * size_of::<Pending<B>>()
            + table_bytes::<Rc<B::Key>, Ply>(self.seen.capacity());
        self.stats.peak_bytes = self.stats.peak_bytes.max(bytes);
        Ok(())
    }

    fn line_exit(&mut self, target: Ply, arrival: Ply) {
        self.stats.exits += 1;
        let (earliest, count) = self.stats.exit_targets.entry(target).or_insert((arrival, 0));
        *earliest = (*earliest).min(arrival);
        *count += 1;
    }

    fn shared_exit(&mut self, number: u64, timed: bool, record: bool, verifier: &Verifier<B::Key>) -> Result<(), Stop> {
        self.stats.shared_exits += 1;
        self.stats.timed_shared_exits += u64::from(timed);
        if let Some(reach) = verifier.line_reach(number) {
            self.stats.referenced_reach.include(reach);
        }
        if record && let Err(index) = self.stats.references.binary_search(&number) {
            self.memory.reserve_vec(&mut self.stats.references, 1)?;
            self.stats.references.insert(index, number);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
