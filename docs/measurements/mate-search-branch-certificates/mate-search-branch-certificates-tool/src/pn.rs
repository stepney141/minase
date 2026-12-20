use std::collections::{HashMap, VecDeque};
use std::mem::size_of;
use std::rc::Rc;

use crate::graph::{
    Board, Branch, Landing, Outcome, Ply, Role, Stage, State, Stop, Visits, key_bytes, table_bytes,
    travel,
};
use crate::hints::Hints;
use crate::probe::Probe;
use crate::profile::{Work, time};
use crate::generation_resources::GraphResources;
use crate::resources::{Memory, hash_bytes};
use crate::retro::{
    Generated, Options, PnNumbers, PnReplyOrder, PnStall, ReplyRank, SearchEnd, SearchStats,
};

// A zero count is reserved for a solved outcome. Saturate unresolved work below infinity.
const INF: u32 = 1 << 29;
const MATE_PENALTY: u32 = 8;
type Id = u32;
const NONE: Id = Id::MAX;
const OPEN: Id = Id::MAX - 1;
const SAFE: Id = Id::MAX - 2;
const LOST: Id = Id::MAX - 3;

#[derive(Clone, Copy)]
struct Numbers {
    proof: u32,
    disproof: u32,
}

impl Numbers {
    const UNKNOWN: Self = Self {
        proof: 1,
        disproof: 1,
    };
    const SAFE: Self = Self {
        proof: 0,
        disproof: INF,
    };
    const LOST: Self = Self {
        proof: INF,
        disproof: 0,
    };
    const LIMIT: Self = Self {
        proof: INF,
        disproof: INF,
    };
}

pub(crate) struct Exit {
    pub(crate) earliest: Ply,
    pub(crate) early_loses: bool,
}

#[derive(Clone, Copy)]
enum Timed {
    None,
    Held(Ply),
    Terminal(Ply),
}

impl Timed {
    fn is_leaf(self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Clone, Copy)]
enum Update {
    Lost(Id),
    Later(Id),
}

struct Node<B: Board> {
    key: Rc<B::Key>,
    grace: Option<Box<B::Cursor>>,
    last_move: B::Move,
    ply: Ply,
    timed: Timed,
    // Arrival strictly before this bound lets the attacker force an early terminal.
    not_before: Ply,
    first_edge: Id,
    edge_end: Id,
    deferred_first: Id,
    deferred_end: Id,
    first_parent: Id,
    losing_replies: Id,
    defers_replies: bool,
    numbers: Numbers,
    on_path: bool,
}

impl<B: Board> Node<B> {
    fn edges(&self) -> impl Iterator<Item = Id> + use<B> {
        (self.first_edge..self.edge_end).chain(self.deferred_first..self.deferred_end)
    }
}

struct Edge<M> {
    mv: M,
    target: Id,
    parent: Id,
    previous_parent: Id,
    short_mate: bool,
    last_descent: u64,
}

struct Frame<B: Board> {
    id: Id,
    limit: Numbers,
    cursor: Option<B::Cursor>,
    backup: bool,
}

impl<B: Board> Frame<B> {
    fn new(id: Id, limit: Numbers) -> Self {
        Self {
            id,
            limit,
            cursor: None,
            backup: false,
        }
    }
}

pub(crate) struct Guide<'a, K, M, Restrict> {
    pub(crate) only_reply: Restrict,
    pub(crate) hints: Option<&'a Hints<M>>,
    pub(crate) reply_candidates: Option<&'a HashMap<K, M>>,
}

struct Search<'a, B: Board, Exit, Restrict> {
    board: &'a B,
    exit: &'a Exit,
    guide: Guide<'a, B::Key, B::Move, Restrict>,
    ply: Ply,
    nodes: Vec<Node<B>>,
    edges: Vec<Edge<B::Move>>,
    index: HashMap<Rc<B::Key>, Id>,
    updates: VecDeque<Update>,
    optimistic: Vec<Id>,
    probe: Probe<B::Key>,
    options: Options,
    capacity: usize,
    held: usize,
    early_terminals: usize,
    revision: u64,
    grace_bytes: usize,
    memory: Memory,
    stats: SearchStats,
    #[cfg(feature = "arrival-diagnostics")]
    root_choices: HashMap<Id, [u64; 2]>,
    #[cfg(feature = "arrival-diagnostics")]
    repeated_descents: u64,
}

pub(crate) fn sizes<B: Board>() -> serde_json::Value {
    serde_json::json!({
        "vertex": size_of::<Node<B>>(),
        "edge": size_of::<Edge<B::Move>>(),
        "index_entry": size_of::<(Rc<B::Key>, Id)>(),
    })
}

pub(crate) fn generate<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Exit>>,
    mut observe_reply: impl FnMut(&B::Key, Ply, B::Move),
    guide: Guide<'_, B::Key, B::Move, impl Fn(&B::Key) -> Result<Option<B::Move>, Stop>>,
    options: Options,
    capacity: usize,
    visits: &mut Visits,
) -> Generated<B> {
    let mut search = Search {
        board,
        exit: &branch.exit,
        guide,
        ply: branch.ply,
        nodes: Vec::new(),
        edges: Vec::new(),
        index: HashMap::new(),
        updates: VecDeque::new(),
        optimistic: Vec::new(),
        probe: Probe::new(options.short_depth),
        options,
        capacity,
        held: 0,
        early_terminals: 0,
        revision: 1,
        grace_bytes: 0,
        memory: visits.generator_memory(),
        stats: SearchStats::default(),
        #[cfg(feature = "arrival-diagnostics")]
        root_choices: HashMap::new(),
        #[cfg(feature = "arrival-diagnostics")]
        repeated_descents: 0,
    };
    let mut replies = HashMap::new();
    let end = search
        .run(branch.before, branch.departure, visits, &mut replies)
        .unwrap_or_else(SearchEnd::Stopped);
    search.stats.pending =
        search.nodes.len() - search.stats.expanded - search.held - search.early_terminals;
    search.stats.pn_held_exits = search.held;
    search.stats.pn_early_terminals = search.early_terminals;
    search.stats.pending_wins = search
        .updates
        .iter()
        .filter(|update| matches!(update, Update::Lost(_)))
        .count();
    search.stats.evasion_candidates += search.probe.evasion_candidates;
    for edge in &search.edges {
        let parent = &search.nodes[edge.parent as usize];
        if edge.target != OPEN && board.role(&parent.key) == Role::Defend {
            observe_reply(&parent.key, parent.ply + 1, edge.mv);
        }
    }
    #[cfg(feature = "arrival-diagnostics")]
    {
        let mut diagnostics = search.arrival_diagnostics();
        diagnostics["certificate_entrance_reply"] = serde_json::json!(
            search
                .nodes
                .first()
                .and_then(|root| replies.get(&root.key))
                .map(|mv| format!("{mv:?}"))
        );
        if end == SearchEnd::Stopped(Stop::VisitLimit)
            && !search.nodes.is_empty()
            && search.held == 0
            && search.early_terminals == 0
        {
            let passes = search.stats.pn_closure_passes;
            let peak = search.stats.peak_bytes;
            diagnostics["closed_subset_at_visit_limit"] =
                match search.support(0, false, &mut Visits::new(u64::MAX)) {
                    Ok(result) => serde_json::json!(result.is_some()),
                    Err(stop) => serde_json::json!({ "stopped": stop.code() }),
                };
            search.stats.pn_closure_passes = passes;
            search.stats.peak_bytes = peak;
        }
        search.stats.arrival_diagnostics = Some(diagnostics);
    }
    search.stats.resources = GraphResources {
        vertices_len: search.nodes.len(),
        vertices_capacity: search.nodes.capacity(),
        timed_vertices_capacity: 0,
        edges_len: search.edges.len(),
        edges_capacity: search.edges.capacity(),
        stacked_edges: search.edges.len(),
        opened_edges: search.stats.resources.opened_edges,
        index_len: search.index.len(),
        index_capacity: search.index.capacity(),
        index_bytes: hash_bytes::<Rc<B::Key>, Id>(search.index.capacity()),
        vertex_key_bytes: search.nodes.len() * key_bytes::<B::Key>(),
        peak_bytes: search.memory.peak,
    };
    Generated {
        end,
        replies,
        stats: search.stats,
    }
}

impl<
    B: Board,
    Exits: Fn(&B::Key) -> Option<Exit>,
    Restrict: Fn(&B::Key) -> Result<Option<B::Move>, Stop>,
> Search<'_, B, Exits, Restrict>
{
    fn run(
        &mut self,
        before: &State<B>,
        departure: B::Move,
        visits: &mut Visits,
        replies: &mut HashMap<Rc<B::Key>, B::Move>,
    ) -> Result<SearchEnd, Stop> {
        let mut cursor = self.board.resume(&before.key, before.grace.as_deref());
        let root = self.enter(
            travel(self.board, &mut cursor, departure, visits, Stage::Search)?,
            departure,
            self.ply,
        )?;
        match root {
            LOST => return Ok(SearchEnd::AttackerWin),
            SAFE => return Ok(SearchEnd::Closed),
            id if matches!(self.nodes[id as usize].timed, Timed::Terminal(q) if q > self.ply) => {
                return Ok(SearchEnd::AttackerWinWithEarlyArrival);
            }
            _ => {}
        }
        let mut frames = Vec::new();
        let mut frontier = 0;
        let mut next_stall_sweep = 1;
        loop {
            let progress = self.revision;
            let stalled = self.search(root, &mut frames, visits)?;
            if let Some(win) = self.root_loss(root) {
                return Ok(win);
            }
            let numbers = self.nodes[root as usize].numbers;
            let needs_progress = stalled || self.revision == progress;
            let before_check = self.revision;
            // Exact losses travel along reverse edges. That does not report a
            // new closed subset when a few opened edges finish a cyclic policy:
            // its path-local estimates may keep the root looking unresolved.
            if numbers.proof == 0
                || (needs_progress && self.revision >= next_stall_sweep)
                || (stalled && self.options.pn_stall == PnStall::Sweep)
            {
                next_stall_sweep = self.revision * 2;
                if let Some(support) = self.support(root, false, visits)?
                    && self.witness(root, &support, &mut frontier, visits, replies)?
                {
                    return Ok(SearchEnd::Closed);
                }
            }
            // Path-local escapes are estimates only. Reopened timed exits can
            // also invalidate them; unresolved frontiers still need real moves.
            for id in self.optimistic.drain(..) {
                let node = &mut self.nodes[id as usize];
                if node.numbers.proof == 0 {
                    node.numbers = Numbers::UNKNOWN;
                }
            }
            if needs_progress && self.revision == before_check {
                if self.expand_frontier(&mut frontier, visits)? {
                    continue;
                }
                if let Some(support) = self.support(root, false, visits)? {
                    if self.witness(root, &support, &mut frontier, visits, replies)? {
                        return Ok(SearchEnd::Closed);
                    }
                    if self.revision == before_check {
                        return Ok(SearchEnd::AttackerWinWithEarlyArrival);
                    }
                } else {
                    assert!(
                        self.support(root, true, visits)?.is_none(),
                        "different closure bounds require an unexamined continuation"
                    );
                    return Ok(SearchEnd::AttackerWin);
                }
            }
        }
    }

    fn root_loss(&self, root: Id) -> Option<SearchEnd> {
        let node = &self.nodes[root as usize];
        if node.numbers.disproof == 0 {
            Some(SearchEnd::AttackerWin)
        } else if node.not_before > self.ply {
            Some(SearchEnd::AttackerWinWithEarlyArrival)
        } else {
            None
        }
    }

    fn enter(&mut self, landing: Landing<B>, last_move: B::Move, ply: Ply) -> Result<Id, Stop> {
        self.stats.deepest_ply = self.stats.deepest_ply.max(ply);
        let state = match landing {
            Landing::AttackerWin => return Ok(LOST),
            Landing::SafeTerminal => return Ok(SAFE),
            Landing::Ongoing(state) => state,
        };
        let merge = state.grace.is_none();
        let earliest_exit = if merge {
            time(Work::Lookup, || (self.exit)(&state.key))
        } else {
            None
        };
        if merge {
            if earliest_exit
                .as_ref()
                .is_some_and(|exit| exit.earliest <= self.ply)
            {
                return Ok(SAFE);
            }
            if let Some(&id) = time(Work::Lookup, || self.index.get(&state.key)) {
                return Ok(id);
            }
        }
        if self.nodes.len() >= self.capacity || self.nodes.len() >= LOST as usize {
            return Err(Stop::VertexLimit);
        }
        let id = self.nodes.len() as Id;
        self.memory.reserve_vec(&mut self.nodes, 1)?;
        if merge {
            self.memory.reserve_map(&mut self.index, 1)?;
        }
        let bytes = key_bytes::<B::Key>();
        self.memory.check(bytes)?;
        let key = Rc::new(state.key);
        self.memory.add(bytes);
        if merge {
            self.index.insert(Rc::clone(&key), id);
        } else {
            self.grace_bytes += size_of::<B::Cursor>();
        }
        let timed = match earliest_exit {
            Some(exit) if exit.early_loses => Timed::Terminal(exit.earliest),
            Some(exit) if exit.earliest <= ply => Timed::Held(exit.earliest),
            _ => Timed::None,
        };
        let not_before = match timed {
            Timed::Terminal(q) => {
                self.early_terminals += 1;
                q
            }
            Timed::Held(_) => {
                self.held += 1;
                0
            }
            Timed::None => 0,
        };
        self.nodes.push(Node {
            key,
            grace: state.grace,
            last_move,
            ply,
            timed,
            not_before,
            first_edge: NONE,
            edge_end: NONE,
            deferred_first: NONE,
            deferred_end: NONE,
            first_parent: NONE,
            losing_replies: 0,
            defers_replies: false,
            numbers: Numbers::UNKNOWN,
            on_path: false,
        });
        self.stats.vertices = self.nodes.len();
        Ok(id)
    }

    fn search(
        &mut self,
        root: Id,
        frames: &mut Vec<Frame<B>>,
        visits: &mut Visits,
    ) -> Result<bool, Stop> {
        frames.try_reserve(1).map_err(|_| Stop::Allocation)?;
        frames.push(Frame::new(root, Numbers::LIMIT));
        self.nodes[root as usize].on_path = true;
        visits.charge(Stage::Search)?;
        let mut revision = self.revision;
        let mut repeated = 0;
        #[cfg(feature = "arrival-diagnostics")]
        let mut root_edge = NONE;
        while !frames.is_empty() {
            if self.root_loss(root).is_some() {
                frames.clear();
                return Ok(false);
            }
            let ply = self.ply + frames.len() as Ply - 1;
            let frame = frames.last_mut().expect("active search frame");
            let id = frame.id;
            if self.nodes[id as usize].numbers.disproof == 0 {
                self.nodes[id as usize].on_path = false;
                frames.pop();
                continue;
            }
            if self.nodes[id as usize].first_edge == NONE {
                self.list(frame, visits)?;
            }
            if frame.backup {
                visits.charge(Stage::Propagation)?;
                frame.backup = false;
            }
            let attack = self.board.role(&self.nodes[id as usize].key) == Role::Attack;
            let (numbers, best, next, other_cost) = self.numbers(id, attack, ply + 1);
            if numbers.disproof == 0 && self.nodes[id as usize].defers_replies {
                self.list(frame, visits)?;
                frame.backup = true;
                continue;
            }
            let old = self.nodes[id as usize].numbers;
            if old.disproof != 0 && numbers.disproof != 0 {
                if numbers.proof == 0 && old.proof != 0 {
                    self.optimistic
                        .try_reserve(1)
                        .map_err(|_| Stop::Allocation)?;
                    self.optimistic.push(id);
                }
                self.nodes[id as usize].numbers = numbers;
            }
            if numbers.proof == 0
                || numbers.disproof == 0
                || numbers.proof >= frame.limit.proof
                || numbers.disproof >= frame.limit.disproof
            {
                self.nodes[id as usize].on_path = false;
                frames.pop();
            } else {
                let child = self.edges[best as usize].target;
                frame.backup = true;
                #[cfg(feature = "arrival-diagnostics")]
                {
                    if id == root {
                        root_edge = best;
                        self.root_choices.entry(best).or_default()[0] += 1;
                    } else {
                        self.root_choices.entry(root_edge).or_default()[1] += 1;
                    }
                }
                if child == OPEN {
                    self.open(frame, best, visits)?;
                    self.observe(frames.capacity() * size_of::<Frame<B>>());
                    continue;
                }
                // A repeat can retune an estimate for a different path. Cap the
                // work spent on it before trying to open another frontier edge.
                if revision != self.revision {
                    revision = self.revision;
                    repeated = 0;
                }
                if self.edges[best as usize].last_descent == revision {
                    #[cfg(feature = "arrival-diagnostics")]
                    {
                        self.repeated_descents += 1;
                    }
                    repeated += 1;
                    if repeated >= self.nodes.len() {
                        for pending in frames.drain(..) {
                            self.nodes[pending.id as usize].on_path = false;
                        }
                        self.stats.pn_stalls += 1;
                        return Ok(true);
                    }
                }
                self.edges[best as usize].last_descent = self.revision;
                let edge = &self.edges[best as usize];
                let chosen = self.edge_numbers(edge, ply + 1);
                let mut limit = if attack {
                    Numbers {
                        proof: frame.limit.proof
                            - if self.options.pn_numbers == PnNumbers::Weak {
                                other_cost
                            } else {
                                numbers.proof - chosen.proof
                            },
                        disproof: frame.limit.disproof.min(next + 1),
                    }
                } else {
                    Numbers {
                        proof: frame.limit.proof.min(next + 1),
                        disproof: frame.limit.disproof
                            - if self.options.pn_numbers == PnNumbers::Weak {
                                other_cost
                            } else {
                                numbers.disproof - chosen.disproof
                            },
                    }
                };
                limit.proof = limit.proof.min(INF);
                limit.disproof = limit.disproof.min(INF);
                if edge.short_mate {
                    limit.proof -= chosen.proof - self.nodes[child as usize].numbers.proof;
                }
                visits.charge(Stage::Search)?;
                self.nodes[child as usize].on_path = true;
                frames.try_reserve(1).map_err(|_| Stop::Allocation)?;
                frames.push(Frame::new(child, limit));
                self.observe(frames.capacity() * size_of::<Frame<B>>());
            }
        }
        Ok(false)
    }

    fn numbers(&self, id: Id, attack: bool, child_ply: Ply) -> (Numbers, Id, u32, u32) {
        let node = &self.nodes[id as usize];
        let mut numbers = if attack { Numbers::SAFE } else { Numbers::LOST };
        let mut best = (INF, NONE);
        let mut runner = INF;
        let mut largest = 0;
        let mut active = 0u32;
        let deferred = if node.deferred_first != NONE
            && !self.edges[node.first_edge as usize..node.edge_end as usize]
                .iter()
                .any(|edge| self.edge_numbers(edge, child_ply).disproof != 0)
        {
            node.deferred_first..node.deferred_end
        } else {
            0..0
        };
        for i in (node.first_edge..node.edge_end).chain(deferred) {
            let child = self.edge_numbers(&self.edges[i as usize], child_ply);
            let (cost, add, total) = if attack {
                if child.disproof == 0 {
                    return (Numbers::LOST, i, INF, 0);
                }
                numbers.disproof = numbers.disproof.min(child.disproof);
                (child.disproof, child.proof, &mut numbers.proof)
            } else {
                if child.proof == 0 {
                    return (Numbers::SAFE, i, INF, 0);
                }
                numbers.proof = numbers.proof.min(child.proof);
                (child.proof, child.disproof, &mut numbers.disproof)
            };
            if self.options.pn_numbers == PnNumbers::Weak {
                largest = largest.max(add);
                active += u32::from(add != 0);
            } else {
                *total = (*total + add).min(INF - 1);
            }
            if cost < best.0 {
                runner = best.0;
                best = (cost, i);
            } else {
                runner = runner.min(cost);
            }
        }
        // Transpositions can make several open children share much of their work.
        // Count the largest estimate plus one unit per other unresolved child.
        let other_cost = active.saturating_sub(1).min(INF - 1);
        if self.options.pn_numbers == PnNumbers::Weak {
            let total = (largest + other_cost).min(INF - 1);
            if attack {
                numbers.proof = total;
            } else {
                numbers.disproof = total;
            }
        }
        if numbers.proof == 0 {
            numbers = Numbers::SAFE;
        } else if numbers.disproof == 0 {
            numbers = Numbers::LOST;
        }
        (numbers, best.1, runner, other_cost)
    }

    fn edge_numbers(&self, edge: &Edge<B::Move>, ply: Ply) -> Numbers {
        match edge.target {
            SAFE => Numbers::SAFE,
            LOST => Numbers::LOST,
            OPEN => Numbers::UNKNOWN,
            id => {
                let node = &self.nodes[id as usize];
                if node.numbers.disproof == 0 || ply < node.not_before {
                    return Numbers::LOST;
                }
                if node.on_path || node.timed.is_leaf() {
                    return Numbers::SAFE;
                }
                let mut numbers = node.numbers;
                if edge.short_mate && numbers.proof != 0 && numbers.disproof != 0 {
                    numbers.proof = (numbers.proof + MATE_PENALTY).min(INF - 1);
                }
                numbers
            }
        }
    }

    fn list(&mut self, frame: &mut Frame<B>, visits: &mut Visits) -> Result<(), Stop> {
        let id = frame.id;
        let node = &self.nodes[id as usize];
        let board = self.board;
        let cursor = frame
            .cursor
            .get_or_insert_with(|| board.resume(&node.key, node.grace.as_deref()));
        let attack = board.role(&node.key) == Role::Attack;
        let opening_deferred = node.defers_replies;
        let moves;
        let direct;
        let (list, defers_replies, target) = if attack && let Some(mv) = board.royal_capture(cursor)
        {
            if !matches!(
                travel(board, cursor, mv, visits, Stage::Search)?,
                Landing::AttackerWin
            ) {
                return Err(Stop::RefereeState);
            }
            self.stats.edges += 1;
            self.stats.resources.opened_edges += 1;
            direct = [mv];
            (direct.as_slice(), false, LOST)
        } else {
            let preferred;
            if attack {
                moves = board.attacks(cursor);
                preferred = moves.len();
            } else {
                let mut candidates = board.replies(cursor);
                if candidates.is_empty() {
                    return Err(Stop::RefereeState);
                }
                if let Some(reply) = (self.guide.only_reply)(&node.key)? {
                    if !candidates.contains(&reply) {
                        return Err(Stop::IllegalMove);
                    }
                    candidates.clear();
                    candidates.push(reply);
                }
                self.stats.evasion_candidates += candidates.len() as u64;
                let mut evasions = board.order_evasions(cursor, &mut candidates);
                let mut hinted = false;
                if candidates.len() > 1
                    && let Some(index) = self
                        .guide
                        .reply_candidates
                        .and_then(|replies| replies.get(node.key.as_ref()))
                        .and_then(|reply| candidates.iter().position(|mv| mv == reply))
                        .or_else(|| {
                            self.guide
                                .hints
                                .and_then(|hints| hints.first(node.last_move, &candidates))
                        })
                {
                    candidates[..=index].rotate_right(1);
                    evasions += usize::from(index >= evasions);
                    hinted = true;
                }
                preferred = if self.options.pn_reply_order == PnReplyOrder::Closing {
                    // Closing ranks all replies together, even those that do not evade check.
                    self.order_closing_replies(
                        cursor,
                        &mut candidates,
                        hinted,
                        node.ply + 1,
                        visits,
                    )?;
                    candidates.len()
                } else {
                    evasions
                };
                moves = candidates;
            }
            // Recreate the trailing replies only if the evasions all lose or
            // the frontier has stalled. A non-evasion can still end safely.
            if opening_deferred {
                (&moves[preferred..], false, OPEN)
            } else if preferred != 0 && preferred < moves.len() {
                (&moves[..preferred], true, OPEN)
            } else {
                (moves.as_slice(), false, OPEN)
            }
        };
        let first = self.edges.len();
        if list.len() >= LOST as usize - first {
            return Err(Stop::EdgeLimit);
        }
        self.memory.reserve_vec(&mut self.edges, list.len())?;
        self.edges.extend(list.iter().map(|&mv| Edge {
            mv,
            target,
            parent: id,
            previous_parent: NONE,
            short_mate: false,
            last_descent: 0,
        }));
        let node = &mut self.nodes[id as usize];
        if opening_deferred {
            node.deferred_first = first as Id;
            node.deferred_end = self.edges.len() as Id;
        } else {
            node.first_edge = first as Id;
            node.edge_end = self.edges.len() as Id;
            self.stats.expanded += 1;
        }
        node.defers_replies = defers_replies;
        self.revision += 1;
        if target == LOST {
            self.failed_edge(id, visits)?;
            self.propagate_updates(visits)?;
        }
        self.observe(0);
        Ok(())
    }

    fn order_closing_replies(
        &mut self,
        cursor: &mut B::Cursor,
        moves: &mut Vec<B::Move>,
        hinted: bool,
        ply: Ply,
        visits: &mut Visits,
    ) -> Result<(), Stop> {
        let mut ranked = Vec::new();
        self.memory.reserve_vec_exact(&mut ranked, moves.len())?;
        let before = visits.search;
        let result = (|| {
            for (index, &mv) in moves.iter().enumerate() {
                visits.charge(Stage::Search)?;
                let outcome = self.board.visit(
                    cursor,
                    mv,
                    visits,
                    |visits| visits.charge(Stage::Search),
                    |child, _| Ok(self.closing_rank(child, ply)),
                )?;
                let rank = ReplyRank::after_move(&outcome, |rank| Some(*rank))
                    .expect("every reply was ranked");
                ranked.push((rank, index, mv));
            }
            Ok(())
        })();
        self.stats.reply_order_visits += visits.search - before;
        self.memory
            .release(ranked.capacity() * size_of::<(ReplyRank, usize, B::Move)>());
        result?;

        // Use the original index as the tie-breaker; the hint remains first.
        ranked[usize::from(hinted)..].sort_unstable_by_key(|&(rank, index, _)| (rank, index));
        if ranked.iter().any(|&(rank, _, _)| rank != ReplyRank::Lost) {
            ranked.retain(|&(rank, index, _)| rank != ReplyRank::Lost || (hinted && index == 0));
        } else {
            // Keep one losing reply to propagate the loss through the normal edge-opening path.
            ranked.truncate(1);
        }
        moves.truncate(ranked.len());
        for (mv, (_, _, ranked_move)) in moves.iter_mut().zip(ranked) {
            *mv = ranked_move;
        }
        Ok(())
    }

    fn closing_rank(&self, child: &B::Cursor, ply: Ply) -> ReplyRank {
        let mut known = false;
        if !self.board.has_grace(child) {
            let key = self.board.key(child);
            let exit = time(Work::Lookup, || (self.exit)(&key));
            if exit.as_ref().is_some_and(|exit| exit.earliest <= self.ply) {
                return ReplyRank::ExitOrTerminal;
            }
            if let Some(&id) = time(Work::Lookup, || self.index.get(&key)) {
                let node = &self.nodes[id as usize];
                if node.numbers.disproof == 0 {
                    return ReplyRank::Lost;
                }
                // Failing the arrival bound is not a permanent loss of this reply.
                if ply >= node.not_before {
                    if matches!(node.timed, Timed::Held(q) | Timed::Terminal(q) if q <= ply) {
                        return ReplyRank::ExitOrTerminal;
                    }
                    known = true;
                }
            } else if exit.is_some_and(|exit| exit.earliest <= ply) {
                return ReplyRank::ExitOrTerminal;
            }
        }
        ReplyRank::continuation(self.board, child, known)
    }

    fn open(&mut self, frame: &mut Frame<B>, edge_id: Id, visits: &mut Visits) -> Result<(), Stop> {
        let parent = &self.nodes[frame.id as usize];
        let board = self.board;
        let cursor = frame
            .cursor
            .get_or_insert_with(|| board.resume(&parent.key, parent.grace.as_deref()));
        let defend = board.role(&parent.key) == Role::Defend;
        let ply = parent.ply + 1;
        let mv = self.edges[edge_id as usize].mv;
        visits.charge(Stage::Search)?;
        self.stats.edges += 1;
        self.stats.reply_probes += u64::from(defend);
        let outcome = board.visit(
            cursor,
            mv,
            visits,
            |visits| visits.charge(Stage::Search),
            |child, visits| {
                let state = board.state(child);
                let merge = state.grace.is_none();
                let short_mate = defend
                    && self.probe.enabled()
                    && !(merge
                        && time(Work::Lookup, || (self.exit)(&state.key)).is_some_and(|exit| {
                            self.options.close_mate_in_one
                                || exit.early_loses
                                || exit.earliest <= ply
                        }))
                    && self.probe.losing(board, child, &state.key, merge, visits)?;
                Ok((state, short_mate))
            },
        )?;
        self.stats.resources.opened_edges += 1;
        let (landing, short_mate) = match outcome {
            Outcome::Ongoing((state, short_mate)) => (Landing::Ongoing(state), short_mate),
            Outcome::AttackerWin => (Landing::AttackerWin, false),
            Outcome::SafeTerminal => (Landing::SafeTerminal, false),
        };
        self.stats.short_mate_hits += u64::from(short_mate);
        // A one-move proof ends at a genuine referee terminal. It is permanent
        // only if the position itself has no line or shared exit at any time.
        let target = if short_mate && self.options.close_mate_in_one {
            self.stats.deepest_ply = self.stats.deepest_ply.max(ply + 1);
            LOST
        } else {
            self.enter(landing, mv, ply)?
        };
        let edge = &mut self.edges[edge_id as usize];
        edge.target = target;
        edge.short_mate = short_mate && !self.options.close_mate_in_one;
        if target < LOST {
            let child = &mut self.nodes[target as usize];
            edge.previous_parent = child.first_parent;
            child.first_parent = edge_id;
        }
        self.revision += 1;
        if target == LOST || (target < LOST && self.nodes[target as usize].numbers.disproof == 0) {
            self.failed_edge(frame.id, visits)?;
            self.propagate_updates(visits)?;
        } else if target < LOST && self.nodes[target as usize].not_before != 0 {
            self.raise_bound(frame.id, visits)?;
            self.propagate_updates(visits)?;
        }
        Ok(())
    }

    fn failed_edge(&mut self, parent: Id, visits: &mut Visits) -> Result<(), Stop> {
        visits.charge(Stage::Propagation)?;
        let node = &mut self.nodes[parent as usize];
        if node.numbers.disproof != 0 {
            node.losing_replies += 1;
            let listed =
                (node.edge_end - node.first_edge) + (node.deferred_end - node.deferred_first);
            if self.board.role(&node.key) == Role::Attack
                || (!node.defers_replies && node.losing_replies == listed)
            {
                self.updates.try_reserve(1).map_err(|_| Stop::Allocation)?;
                node.numbers = Numbers::LOST;
                self.updates.push_back(Update::Lost(parent));
                self.stats.wins += 1;
            } else if self.early_terminals != 0 {
                self.update_bound(parent)?;
            }
        }
        Ok(())
    }

    fn raise_bound(&mut self, parent: Id, visits: &mut Visits) -> Result<(), Stop> {
        visits.charge(Stage::Propagation)?;
        self.update_bound(parent)
    }

    fn update_bound(&mut self, id: Id) -> Result<(), Stop> {
        let node = &self.nodes[id as usize];
        if node.numbers.disproof == 0 || node.defers_replies {
            return Ok(());
        }
        // Unopened moves may still provide a safe reply. Excluding an exact
        // loss from a minimum does not hide a possible escape.
        let bound = self.required_arrival(node, |target| match target {
            SAFE | OPEN => Some(0),
            LOST => None,
            id => {
                let child = &self.nodes[id as usize];
                (child.numbers.disproof != 0).then_some(child.not_before)
            }
        });
        if bound > node.not_before {
            self.updates.try_reserve(1).map_err(|_| Stop::Allocation)?;
            self.nodes[id as usize].not_before = bound;
            self.updates.push_back(Update::Later(id));
        }
        Ok(())
    }

    fn required_arrival(&self, node: &Node<B>, child_bound: impl Fn(Id) -> Option<Ply>) -> Ply {
        let options = node
            .edges()
            .filter_map(|edge| child_bound(self.edges[edge as usize].target));
        let required = match self.board.role(&node.key) {
            Role::Attack => options.max(),
            Role::Defend => options.min(),
        };
        required.unwrap_or(0).saturating_sub(1)
    }

    fn propagate_updates(&mut self, visits: &mut Visits) -> Result<(), Stop> {
        // The departure is interned first, so the entrance has id 0.
        while let Some(update) = self.updates.pop_front() {
            let (id, lost) = match update {
                Update::Lost(id) => (id, true),
                Update::Later(id) => (id, false),
            };
            let mut edge = self.nodes[id as usize].first_parent;
            while edge != NONE {
                if self.root_loss(0).is_some() {
                    return Ok(());
                }
                let reversed = &self.edges[edge as usize];
                let parent = reversed.parent;
                edge = reversed.previous_parent;
                if lost {
                    self.failed_edge(parent, visits)?;
                } else {
                    self.raise_bound(parent, visits)?;
                }
            }
        }
        Ok(())
    }

    fn expand_frontier(&mut self, next: &mut Id, visits: &mut Visits) -> Result<bool, Stop> {
        while let Some(node) = self.nodes.get(*next as usize) {
            if node.timed.is_leaf() || node.numbers.disproof == 0 {
                *next += 1;
                continue;
            }
            let mut frame = Frame::new(*next, Numbers::LIMIT);
            if node.first_edge == NONE {
                visits.charge(Stage::Search)?;
                self.list(&mut frame, visits)?;
                return Ok(true);
            }
            if let Some(edge) = node
                .edges()
                .find(|&edge| self.edges[edge as usize].target == OPEN)
            {
                self.open(&mut frame, edge, visits)?;
                return Ok(true);
            }
            if node.defers_replies {
                visits.charge(Stage::Search)?;
                self.list(&mut frame, visits)?;
                return Ok(true);
            }
            *next += 1;
        }
        Ok(false)
    }

    // The greatest closed subset has two bounds. Treating all unexplored
    // continuations as unsafe gives actual witnesses; treating them all as
    // safe proves an attacker win if even that cannot support the root.
    fn support(
        &mut self,
        root: Id,
        open_is_safe: bool,
        visits: &mut Visits,
    ) -> Result<Option<Vec<u32>>, Stop> {
        self.stats.pn_closure_passes += 1;
        let mut support = Vec::new();
        support
            .try_reserve_exact(self.nodes.len())
            .map_err(|_| Stop::Allocation)?;
        let mut invalid = VecDeque::new();
        for (id, node) in self.nodes.iter().enumerate() {
            visits.charge(Stage::Search)?;
            let count = if node.numbers.disproof == 0 {
                0
            } else if node.timed.is_leaf() {
                1
            } else if node.first_edge == NONE {
                u32::from(open_is_safe)
            } else {
                let admissible = |edge: Id| {
                    let target = self.edges[edge as usize].target;
                    target < LOST || target == SAFE || (open_is_safe && target == OPEN)
                };
                if self.board.role(&node.key) == Role::Attack {
                    u32::from(node.edges().all(admissible))
                } else {
                    node.edges().filter(|&edge| admissible(edge)).count() as u32
                        + u32::from(open_is_safe && node.defers_replies)
                }
            };
            if count == 0 {
                invalid.try_reserve(1).map_err(|_| Stop::Allocation)?;
                invalid.push_back(id as Id);
            }
            support.push(count);
        }
        let mut queue_capacity = invalid.capacity();
        while let Some(id) = invalid.pop_front() {
            if id == root {
                self.observe(
                    support.capacity() * size_of::<Id>() + queue_capacity * size_of::<Id>(),
                );
                return Ok(None);
            }
            let mut edge = self.nodes[id as usize].first_parent;
            while edge != NONE {
                visits.charge(Stage::Propagation)?;
                let reversed = &self.edges[edge as usize];
                let parent = reversed.parent;
                let remaining = &mut support[parent as usize];
                if *remaining != 0 {
                    *remaining -= 1;
                    if *remaining == 0 {
                        invalid.try_reserve(1).map_err(|_| Stop::Allocation)?;
                        invalid.push_back(parent);
                        queue_capacity = queue_capacity.max(invalid.capacity());
                    }
                }
                edge = reversed.previous_parent;
            }
        }
        self.observe(support.capacity() * size_of::<Id>() + queue_capacity * size_of::<Id>());
        Ok(Some(support))
    }

    fn closed_bounds(
        &mut self,
        root: Id,
        support: &[u32],
        visits: &mut Visits,
    ) -> Result<Option<Vec<Ply>>, Stop> {
        let mut bounds = Vec::new();
        if self.early_terminals == 0 {
            return Ok(Some(bounds));
        }
        bounds
            .try_reserve_exact(self.nodes.len())
            .map_err(|_| Stop::Allocation)?;
        let mut queue = VecDeque::new();
        for (id, node) in self.nodes.iter().enumerate() {
            visits.charge(Stage::Search)?;
            let bound = if let Timed::Terminal(q) = node.timed
                && support[id] != 0
            {
                queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
                queue.push_back(id as Id);
                q
            } else {
                0
            };
            bounds.push(bound);
        }

        // Solve the closed graph's arrival constraints, not the order in which
        // its edges were opened. A defender can pick any reply achieving the
        // minimum; an attacker can pick the child with the latest requirement.
        let mut queue_capacity = queue.capacity();
        while let Some(id) = queue.pop_front() {
            if bounds[root as usize] > self.ply {
                break;
            }
            let mut edge = self.nodes[id as usize].first_parent;
            while edge != NONE {
                visits.charge(Stage::Propagation)?;
                let reversed = &self.edges[edge as usize];
                edge = reversed.previous_parent;
                let parent = reversed.parent as usize;
                let node = &self.nodes[parent];
                if support[parent] == 0 || node.timed.is_leaf() {
                    continue;
                }
                let bound = self.required_arrival(node, |target| {
                    if target == SAFE {
                        Some(0)
                    } else if target < LOST && support[target as usize] != 0 {
                        Some(bounds[target as usize])
                    } else {
                        None
                    }
                });
                if bound > bounds[parent] {
                    queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    queue.push_back(parent as Id);
                    queue_capacity = queue_capacity.max(queue.capacity());
                    bounds[parent] = bound;
                }
            }
        }
        self.observe(
            std::mem::size_of_val(support)
                + bounds.capacity() * size_of::<Ply>()
                + queue_capacity * size_of::<Id>(),
        );
        Ok((bounds[root as usize] <= self.ply).then_some(bounds))
    }

    fn reply<'a>(
        edges: &'a [Edge<B::Move>],
        nodes: &[Node<B>],
        id: usize,
        support: &[u32],
        bounds: &[Ply],
    ) -> &'a Edge<B::Move> {
        nodes[id]
            .edges()
            .map(|edge| &edges[edge as usize])
            .find(|edge| {
                edge.target == SAFE
                    || (edge.target < LOST
                        && support[edge.target as usize] != 0
                        && (bounds.is_empty() || bounds[edge.target as usize] <= bounds[id] + 1))
            })
            .expect("closed defender has a supported reply")
    }

    fn witness(
        &mut self,
        root: Id,
        support: &[u32],
        frontier: &mut Id,
        visits: &mut Visits,
        replies: &mut HashMap<Rc<B::Key>, B::Move>,
    ) -> Result<bool, Stop> {
        let Some(bounds) = self.closed_bounds(root, support, visits)? else {
            return Ok(false);
        };
        if self.held == 0 && bounds.is_empty() {
            for (id, node) in self.nodes.iter().enumerate() {
                if support[id] != 0 && self.board.role(&node.key) == Role::Defend {
                    replies.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    replies
                        .entry(Rc::clone(&node.key))
                        .or_insert(Self::reply(&self.edges, &self.nodes, id, support, &bounds).mv);
                }
            }
            self.observe(
                std::mem::size_of_val(support)
                    + table_bytes::<Rc<B::Key>, B::Move>(replies.capacity()),
            );
            return Ok(true);
        }

        // A held exit is tentative until the shortest route through this
        // actual policy is known. A shorter route reopens the node once, even
        // if it was reached by an edge opened after its earlier expansion.
        let mut seen = Vec::new();
        seen.try_reserve_exact(self.nodes.len())
            .map_err(|_| Stop::Allocation)?;
        seen.resize(self.nodes.len(), false);
        let mut queue = VecDeque::new();
        queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
        queue.push_back((root, self.ply));
        seen[root as usize] = true;
        let mut queue_capacity = queue.capacity();
        let mut reopened = false;
        while let Some((id, ply)) = queue.pop_front() {
            visits.charge(Stage::Search)?;
            self.stats.repair_entries += 1;
            let node = &mut self.nodes[id as usize];
            if let Timed::Terminal(earliest) = node.timed {
                assert!(ply >= earliest, "candidate reaches a terminal too early");
                continue;
            }
            if let Timed::Held(earliest) = node.timed {
                if ply < earliest {
                    node.timed = Timed::None;
                    node.ply = ply;
                    node.numbers = Numbers::UNKNOWN;
                    *frontier = (*frontier).min(id);
                    self.held -= 1;
                    self.revision += 1;
                    self.stats.reopened_exits += 1;
                    reopened = true;
                }
                continue;
            }
            let node = &self.nodes[id as usize];
            let mut follow = |target: Id| -> Result<(), Stop> {
                visits.charge(Stage::Search)?;
                self.stats.repair_entries += 1;
                if target < LOST && !seen[target as usize] {
                    seen[target as usize] = true;
                    queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    queue.push_back((target, ply + 1));
                    queue_capacity = queue_capacity.max(queue.capacity());
                }
                Ok(())
            };
            match self.board.role(&node.key) {
                Role::Attack => {
                    for edge in node.edges() {
                        follow(self.edges[edge as usize].target)?;
                    }
                }
                Role::Defend => {
                    let reply =
                        Self::reply(&self.edges, &self.nodes, id as usize, support, &bounds);
                    replies.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    replies.entry(Rc::clone(&node.key)).or_insert(reply.mv);
                    follow(reply.target)?;
                }
            }
        }
        self.observe(
            std::mem::size_of_val(support)
                + bounds.capacity() * size_of::<Ply>()
                + seen.capacity()
                + queue_capacity * size_of::<(Id, Ply)>()
                + table_bytes::<Rc<B::Key>, B::Move>(replies.capacity()),
        );
        if reopened {
            replies.clear();
        }
        Ok(!reopened)
    }

    #[cfg(feature = "arrival-diagnostics")]
    fn arrival_diagnostics(&self) -> serde_json::Value {
        let mut earliest = vec![Ply::MAX; self.nodes.len()];
        let targets = |id: usize| {
            self.nodes[id]
                .edges()
                .map(|edge| self.edges[edge as usize].target)
                .filter(|&target| target < LOST)
                .map(|target| target as usize)
        };
        let mut queue = VecDeque::new();
        if let Some(entry) = earliest.first_mut() {
            *entry = self.ply;
            queue.push_back(0);
        }
        while let Some(id) = queue.pop_front() {
            let next = earliest[id] + 1;
            for target in targets(id) {
                if earliest[target] == Ply::MAX {
                    earliest[target] = next;
                    queue.push_back(target);
                }
            }
        }

        // Follow only materialized edges, including alternatives that were tried
        // and abandoned. With sharing off, the thresholds are exclusively line plies.
        let early: Vec<_> = self
            .nodes
            .iter()
            .zip(&earliest)
            .map(|(node, &ply)| {
                node.grace.is_none()
                    && (self.exit)(&node.key).is_some_and(|exit| ply < exit.earliest)
            })
            .collect();
        let early_vertices = early.iter().filter(|&&found| found).count();
        let mut descendants = vec![false; self.nodes.len()];
        for (id, &is_early) in early.iter().enumerate() {
            if is_early {
                for target in targets(id) {
                    if !std::mem::replace(&mut descendants[target], true) {
                        queue.push_back(target);
                    }
                }
            }
        }
        while let Some(id) = queue.pop_front() {
            for target in targets(id) {
                if !std::mem::replace(&mut descendants[target], true) {
                    queue.push_back(target);
                }
            }
        }
        let mut avoiding = vec![false; self.nodes.len()];
        if early.first() == Some(&false) && early_vertices != 0 {
            avoiding[0] = true;
            queue.push_back(0);
        }
        while let Some(id) = queue.pop_front() {
            for target in targets(id) {
                if !early[target] && !std::mem::replace(&mut avoiding[target], true) {
                    queue.push_back(target);
                }
            }
        }
        let mut without_losing_reply = vec![false; self.nodes.len()];
        if let Some(entry) = without_losing_reply.first_mut() {
            *entry = true;
            queue.push_back(0);
        }
        while let Some(id) = queue.pop_front() {
            let defend = self.board.role(&self.nodes[id].key) == Role::Defend;
            for target in targets(id) {
                if !(defend && self.nodes[target].numbers.disproof == 0)
                    && !std::mem::replace(&mut without_losing_reply[target], true)
                {
                    queue.push_back(target);
                }
            }
        }
        let expanded = |id: usize| self.nodes[id].first_edge != NONE;
        let after_early =
            (0..self.nodes.len()).filter(|&id| descendants[id] && !early[id] && expanded(id));
        let root_replies: Vec<_> = self
            .nodes
            .first()
            .into_iter()
            .filter(|node| self.board.role(&node.key) == Role::Defend)
            .flat_map(Node::edges)
            .map(|id| {
                let edge = &self.edges[id as usize];
                let [choices, descendant_choices] =
                    self.root_choices.get(&id).copied().unwrap_or_default();
                let target = self.nodes.get(edge.target as usize);
                let numbers = target.map_or_else(
                    || self.edge_numbers(edge, self.ply + 1),
                    |target| target.numbers,
                );
                serde_json::json!({
                    "move": format!("{:?}", edge.mv),
                    "state": match edge.target {
                        OPEN => "unopened",
                        LOST => "attacker_win",
                        SAFE => "safe_terminal",
                        _ if numbers.disproof == 0 => "attacker_win",
                        _ => "position",
                    },
                    "proof": numbers.proof,
                    "disproof": numbers.disproof,
                    "times_chosen": choices,
                    "descendant_choices": descendant_choices,
                })
            })
            .collect();
        serde_json::json!({
            "root_replies": root_replies,
            "repeated_descents_without_graph_change": self.repeated_descents,
            "early_vertices": early_vertices,
            "expanded_early_vertices": (0..self.nodes.len()).filter(|&id| early[id] && expanded(id)).count(),
            "expanded_beyond_early": after_early.clone().count(),
            "expanded_beyond_early_without_another_route": after_early.clone().filter(|&id| !avoiding[id]).count(),
            "deepest_minimum_ply_of_early_vertices": (0..self.nodes.len()).filter(|&id| early[id]).map(|id| earliest[id]).max(),
            "deepest_minimum_ply_beyond_early": after_early.map(|id| earliest[id]).max(),
            "deepest_minimum_ply": earliest.into_iter().filter(|&ply| ply != Ply::MAX).max(),
            "expanded_only_below_proven_losing_replies": (0..self.nodes.len())
                .filter(|&id| !without_losing_reply[id] && expanded(id))
                .count(),
        })
    }

    fn observe(&mut self, scratch: usize) {
        let bytes = scratch
            + self.grace_bytes
            + self.probe.bytes()
            + self.nodes.len() * key_bytes::<B::Key>()
            + self.nodes.capacity() * size_of::<Node<B>>()
            + self.edges.capacity() * size_of::<Edge<B::Move>>()
            + self.updates.capacity() * size_of::<Update>()
            + self.optimistic.capacity() * size_of::<Id>()
            + table_bytes::<Rc<B::Key>, Id>(self.index.capacity());
        self.stats.peak_bytes = self.stats.peak_bytes.max(bytes);
    }
}
