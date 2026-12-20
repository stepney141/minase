use std::collections::{HashMap, VecDeque};
use std::mem::{size_of, take};
use std::rc::Rc;

use crate::graph::{
    Board, Branch, Landing, Outcome, Ply, Role, Stage, State, Stop, Visits, key_bytes, table_bytes,
    travel,
};

use crate::hints::HintMode;
use crate::probe::Probe;
use crate::profile::{Work, time};
use crate::generation_resources::{Array, GraphResources, Keys, store_packed_reply};
use crate::resources::{Memory, hash_bytes};

type Id = usize;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum ExitMode {
    #[default]
    Prefix,
    Timed,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum Frontier {
    #[default]
    Bfs,
    Dfs,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum ReplyOrder {
    #[default]
    Evasions,
    Closing,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum Strategy {
    #[default]
    Retro,
    ProofNumbers,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum PnStall {
    #[default]
    Graph,
    Sweep,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum PnNumbers {
    #[default]
    Sum,
    Weak,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum PnReplyOrder {
    #[default]
    Generation,
    Closing,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Options {
    pub(crate) strategy: Strategy,
    pub(crate) exit: ExitMode,
    pub(crate) frontier: Frontier,
    pub(crate) reply_order: ReplyOrder,
    pub(crate) pn_reply_order: PnReplyOrder,
    pub(crate) short_depth: u8,
    pub(crate) close_mate_in_one: bool,
    pub(crate) pn_stall: PnStall,
    pub(crate) pn_numbers: PnNumbers,
    pub(crate) reply_hints: HintMode,
    pub(crate) segmented: bool,
    pub(crate) packed_keys: bool,
    pub(crate) regenerate_replies: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SearchEnd {
    Closed,
    AttackerWin,
    AttackerWinWithEarlyArrival,
    Stopped(Stop),
}

#[derive(Default)]
pub(crate) struct SearchStats {
    pub(crate) vertices: usize,
    pub(crate) expanded: usize,
    pub(crate) edges: u64,
    pub(crate) reply_changes: u64,
    pub(crate) reply_probes: u64,
    pub(crate) reply_order_visits: u64,
    pub(crate) evasion_candidates: u64,
    pub(crate) short_mate_hits: u64,
    pub(crate) pn_closure_passes: u64,
    pub(crate) pn_stalls: u64,
    pub(crate) pn_held_exits: usize,
    pub(crate) pn_early_terminals: usize,
    pub(crate) repair_entries: u64,
    pub(crate) reopened_exits: usize,
    pub(crate) wins: usize,
    pub(crate) pending: usize,
    pub(crate) pending_wins: usize,
    pub(crate) deepest_ply: Ply,
    pub(crate) peak_bytes: usize,
    pub(crate) resources: GraphResources,
    #[cfg(feature = "arrival-diagnostics")]
    pub(crate) arrival_diagnostics: Option<serde_json::Value>,
}

pub(crate) struct Generated<B: Board> {
    pub(crate) end: SearchEnd,
    pub(crate) replies: HashMap<Rc<B::Key>, B::Move>,
    pub(crate) stats: SearchStats,
}

impl<B: Board> Generated<B> {
    pub(crate) fn reply_bytes(&self) -> usize {
        table_bytes::<Rc<B::Key>, B::Move>(self.replies.capacity())
            + self.replies.len() * key_bytes::<B::Key>()
    }

    pub(crate) fn reply_resource_bytes(&self) -> usize {
        hash_bytes::<Rc<B::Key>, B::Move>(self.replies.capacity())
            + self.replies.len() * key_bytes::<B::Key>()
    }
}

struct Reply<M> {
    selected: M,
    remaining: Vec<M>,
}

struct Node<B: Board> {
    arrival: Ply,
    key: Option<Rc<B::Key>>,
    grace: Option<Box<B::Cursor>>,
    parents: Array<Id, 8>,
    reply: Option<Reply<B::Move>>,
    won: bool,
}

struct TimedVertex {
    children: Array<Id, 8>,
    held_until: Option<Ply>,
}

struct Timed {
    vertices: Array<TimedVertex>,
    held: usize,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ReplyRank {
    ExitOrTerminal,
    Known,
    Checks(usize),
    ShortMate,
    LeavesCapture,
    Lost,
}

impl ReplyRank {
    pub(crate) fn continuation<B: Board>(board: &B, child: &B::Cursor, known: bool) -> Self {
        if board.can_capture_last_royal(child) {
            Self::LeavesCapture
        } else if known {
            Self::Known
        } else {
            Self::Checks(board.attacks(child).len())
        }
    }

    pub(crate) fn after_move<T>(
        outcome: &Outcome<T>,
        ongoing: impl FnOnce(&T) -> Option<Self>,
    ) -> Option<Self> {
        match outcome {
            Outcome::Ongoing(child) => ongoing(child),
            Outcome::AttackerWin => Some(Self::Lost),
            Outcome::SafeTerminal => Some(Self::ExitOrTerminal),
        }
    }
}

struct Search<'a, B: Board, Exit> {
    board: &'a B,
    exit: &'a Exit,
    branch_ply: Ply,
    deadline: Option<Ply>,
    options: Options,
    keys: Keys<B::Key>,
    nodes: Array<Node<B>>,
    frontier: VecDeque<Id>,
    wins: VecDeque<Id>,
    timed: Option<Timed>,
    probe: Probe<B::Key>,
    nested_bytes: usize,
    stacked_edges: usize,
    memory: Memory,
    capacity: usize,
    stats: SearchStats,
}

enum Target {
    Win,
    Safe,
    Node(Id),
}

pub(crate) fn sizes<B: Board>() -> serde_json::Value {
    serde_json::json!({
        "vertex": size_of::<Node<B>>(),
        "timed_vertex": size_of::<TimedVertex>(),
        "edge": size_of::<Id>(),
        "index_entry": size_of::<(Rc<B::Key>, Id)>(),
    })
}

pub(crate) fn generate<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    mut observe_reply: impl FnMut(&B::Key, Ply, B::Move),
    options: Options,
    deadline: Option<Ply>,
    capacity: usize,
    visits: &mut Visits,
) -> Generated<B> {
    let mut search = Search {
        board,
        exit: &branch.exit,
        branch_ply: branch.ply,
        deadline,
        options,
        keys: Keys::new(options.packed_keys),
        nodes: Array::new(options.segmented),
        frontier: VecDeque::new(),
        wins: VecDeque::new(),
        timed: (options.exit == ExitMode::Timed).then(|| Timed {
            vertices: Array::new(options.segmented),
            held: 0,
        }),
        probe: Probe::new(options.short_depth),
        nested_bytes: 0,
        stacked_edges: 0,
        memory: visits.generator_memory(),
        capacity,
        stats: SearchStats::default(),
    };
    let mut cursor = board.resume(&branch.before.key, branch.before.grace.as_deref());
    let mut end = search
        .run(&mut cursor, branch.departure, &mut observe_reply, visits)
        .unwrap_or_else(SearchEnd::Stopped);
    search.stats.pending = search.frontier.len();
    search.stats.pending_wins = search.wins.len();
    search.stats.evasion_candidates += search.probe.evasion_candidates;
    search.stats.resources = search.resources();

    let mut replies = HashMap::new();
    if !matches!(end, SearchEnd::Stopped(_)) && options.packed_keys {
        for (id, node) in search.nodes.iter().enumerate() {
            if let Some(reply) = &node.reply
                && let Err(stop) = store_packed_reply(
                    &mut replies, &mut search.memory, search.keys.read(id, &node.key), reply.selected,
                )
            {
                end = SearchEnd::Stopped(stop);
                replies.clear();
                break;
            }
        }
        search.stats.resources.peak_bytes = search.memory.peak;
    } else if !matches!(end, SearchEnd::Stopped(_)) {
        let count = search
            .nodes
            .iter()
            .filter(|node| node.reply.is_some())
            .count();
        if replies.try_reserve(count).is_err() {
            end = SearchEnd::Stopped(Stop::Allocation);
        } else {
            search.observe(table_bytes::<Rc<B::Key>, B::Move>(replies.capacity()));
            for (id, node) in search.nodes.iter().enumerate() {
                if let Some(reply) = &node.reply {
                    replies.entry(search.keys.owned(id, &node.key)).or_insert(reply.selected);
                }
            }
        }
    }
    Generated {
        end,
        replies,
        stats: search.stats,
    }
}

impl<B: Board, Exit: Fn(&B::Key) -> Option<Ply>> Search<'_, B, Exit> {
    fn run(
        &mut self,
        before: &mut B::Cursor,
        departure: B::Move,
        observe_reply: &mut impl FnMut(&B::Key, Ply, B::Move),
        visits: &mut Visits,
    ) -> Result<SearchEnd, Stop> {
        let entrance = travel(self.board, before, departure, visits, Stage::Search)?;
        let root = match self.enter(entrance, self.branch_ply)? {
            Target::Win => return Ok(SearchEnd::AttackerWin),
            Target::Safe => return Ok(SearchEnd::Closed),
            Target::Node(root) => root,
        };
        loop {
            if self.nodes[root].won {
                return Ok(SearchEnd::AttackerWin);
            }
            if let Some(winner) = self.wins.pop_front() {
                self.propagate(winner, observe_reply, visits)?;
                continue;
            }
            let next = match self.options.frontier {
                Frontier::Bfs => self.frontier.pop_front(),
                Frontier::Dfs => self.frontier.pop_back(),
            };
            if let Some(id) = next {
                self.expand(id, observe_reply, visits)?;
            } else if !self.repair_exits(root, visits)? {
                return Ok(SearchEnd::Closed);
            }
        }
    }

    fn enter(&mut self, landing: Landing<B>, ply: Ply) -> Result<Target, Stop> {
        self.stats.deepest_ply = self.stats.deepest_ply.max(ply);
        let state = match landing {
            Landing::AttackerWin => return Ok(Target::Win),
            Landing::SafeTerminal => return Ok(Target::Safe),
            Landing::Ongoing(state) => state,
        };
        // This cutoff only bounds candidate generation. A reply change can expose
        // an earlier route; the checker computes arrival times on the final policy.
        if self.deadline.is_some_and(|deadline| ply >= deadline) {
            return Ok(Target::Safe);
        }
        let merge = state.grace.is_none();
        let line_ply = self.line_ply(&state);
        if line_ply.is_some_and(|q| q < self.branch_ply) {
            return Ok(Target::Safe);
        }
        if merge && let Some(id) = time(Work::Lookup, || self.keys.find(&state.key)) {
            if self.timed.is_some() {
                self.update_arrival(id, ply)?;
            }
            return Ok(if self.nodes[id].won {
                Target::Win
            } else {
                Target::Node(id)
            });
        }
        let held_until = line_ply.filter(|&q| q <= ply);
        let id = self.nodes.len();
        if id == self.capacity {
            return Err(Stop::VertexLimit);
        }
        self.nodes.reserve(&mut self.memory, 1)?;
        if let Some(timed) = &mut self.timed {
            timed.vertices.reserve(&mut self.memory, 1)?;
        }
        if held_until.is_none() {
            self.enqueue(id)?;
        }
        let key = self.keys.insert(&mut self.memory, state.key, id, merge)?;
        if let Some(timed) = &mut self.timed {
            timed.vertices.push(TimedVertex {
                children: Array::new(self.options.segmented),
                held_until,
            });
            timed.held += usize::from(held_until.is_some());
        }
        if !merge {
            self.nested_bytes += size_of::<B::Cursor>();
        }
        self.nodes.push(Node {
            arrival: ply,
            key,
            grace: state.grace,
            parents: Array::new(self.options.segmented),
            reply: None,
            won: false,
        });
        self.stats.vertices += 1;
        self.observe(0);
        Ok(Target::Node(id))
    }

    fn enqueue(&mut self, id: Id) -> Result<(), Stop> {
        self.frontier.try_reserve(1).map_err(|_| Stop::Allocation)?;
        self.frontier.push_back(id);
        Ok(())
    }

    fn line_ply(&self, state: &State<B>) -> Option<Ply> {
        if state.grace.is_some() {
            return None;
        }
        time(Work::Lookup, || (self.exit)(&state.key))
            .filter(|&q| q < self.branch_ply || self.timed.is_some())
    }

    fn update_arrival(&mut self, id: Id, ply: Ply) -> Result<(), Stop> {
        self.nodes[id].arrival = self.nodes[id].arrival.min(ply);
        if let Some(timed) = &mut self.timed
            && timed.vertices[id].held_until.is_some_and(|q| ply < q)
        {
            timed.vertices[id].held_until = None;
            timed.held -= 1;
            self.stats.reopened_exits += 1;
            self.enqueue(id)?;
        }
        Ok(())
    }

    fn repair_exits(&mut self, root: Id, visits: &mut Visits) -> Result<bool, Stop> {
        if self.timed.as_ref().is_none_or(|timed| timed.held == 0) {
            return Ok(false);
        }

        // An arrival inferred while adding edges can miss a shortcut into a
        // previously expanded parent. Follow only the current selected edges.
        let mut seen = Vec::new();
        seen.try_reserve_exact(self.nodes.len())
            .map_err(|_| Stop::Allocation)?;
        seen.resize(self.nodes.len(), false);
        let mut queue = VecDeque::new();
        queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
        visits.charge(Stage::Search)?;
        self.stats.repair_entries += 1;
        seen[root] = true;
        queue.push_back((root, self.branch_ply));
        while let Some((id, ply)) = queue.pop_front() {
            self.update_arrival(id, ply)?;
            let timed = self.timed.as_ref().expect("timed repair has forward edges");
            for &child in timed.vertices[id].children.iter() {
                visits.charge(Stage::Search)?;
                self.stats.repair_entries += 1;
                if !seen[child] {
                    seen[child] = true;
                    queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    queue.push_back((child, ply + 1));
                }
            }
            self.observe(seen.capacity() + queue.capacity() * size_of::<(Id, Ply)>());
        }
        Ok(!self.frontier.is_empty())
    }

    fn expand(
        &mut self,
        id: Id,
        observe_reply: &mut impl FnMut(&B::Key, Ply, B::Move),
        visits: &mut Visits,
    ) -> Result<(), Stop> {
        self.stats.expanded += 1;
        let mut cursor = self.cursor(id);
        match self.board.role(&self.keys.read(id, &self.nodes[id].key)) {
            Role::Attack => {
                let checks = self.board.attacks(&cursor);
                self.stacked_edges += checks.len();
                self.observe(checks.capacity() * size_of::<B::Move>());
                let ply = self.nodes[id].arrival + 1;
                for &mv in &checks {
                    let landing = self.edge(&mut cursor, mv, visits)?;
                    if !self.nodes[id].won {
                        match self.enter(landing, ply)? {
                            Target::Win => self.mark_win(id)?,
                            Target::Node(child) => self.add_parent(child, id)?,
                            Target::Safe => {}
                        }
                    }
                }
            }
            Role::Defend => {
                let mut moves = self.board.replies(&cursor);
                self.stacked_edges += moves.len();
                if moves.is_empty() {
                    return Err(Stop::RefereeState);
                }
                if self.options.reply_order == ReplyOrder::Evasions {
                    self.stats.evasion_candidates += moves.len() as u64;
                    self.board.order_evasions(&cursor, &mut moves);
                    moves.reverse();
                }
                self.select(id, &mut cursor, moves, Vec::new(), false, observe_reply, visits)?;
            }
        }
        Ok(())
    }

    fn propagate(
        &mut self,
        winner: Id,
        observe_reply: &mut impl FnMut(&B::Key, Ply, B::Move),
        visits: &mut Visits,
    ) -> Result<(), Stop> {
        let parents = std::mem::replace(
            &mut self.nodes[winner].parents,
            Array::new(self.options.segmented),
        );
        let bytes = parents.bytes();
        let result = (|| {
            for &id in parents.iter() {
                visits.charge(Stage::Propagation)?;
                if self.nodes[id].won {
                    continue;
                }
                let Some(reply) = &mut self.nodes[id].reply else {
                    self.mark_win(id)?;
                    continue;
                };
                if reply.remaining.is_empty() {
                    self.mark_win(id)?;
                    continue;
                }
                let stored = take(&mut reply.remaining);
                self.nested_bytes -= stored.capacity() * size_of::<B::Move>();
                let mut cursor = self.cursor(id);
                let (remaining, tried) = if self.options.regenerate_replies {
                    // Regenerate the original legal array, remove only moves
                    // already opened, and keep the original tie order.
                    let mut moves = self.board.replies(&cursor);
                    if self.options.reply_order == ReplyOrder::Evasions {
                        self.board.order_evasions(&cursor, &mut moves);
                        moves.reverse();
                    }
                    moves.retain(|mv| !stored.contains(mv));
                    (moves, stored)
                } else {
                    (stored, Vec::new())
                };
                self.select(id, &mut cursor, remaining, tried, true, observe_reply, visits)?;
            }
            Ok(())
        })();
        self.memory.release(bytes);
        self.nested_bytes -= bytes;
        result
    }

    fn select(
        &mut self,
        id: Id,
        cursor: &mut B::Cursor,
        mut remaining: Vec<B::Move>,
        mut tried: Vec<B::Move>,
        mut replacing: bool,
        observe_reply: &mut impl FnMut(&B::Key, Ply, B::Move),
        visits: &mut Visits,
    ) -> Result<(), Stop> {
        self.nested_bytes += (remaining.capacity() + tried.capacity()) * size_of::<B::Move>();
        if let Some(timed) = &mut self.timed {
            timed.vertices[id].children.clear();
        }
        self.observe(0);
        let ply = self.nodes[id].arrival + 1;
        loop {
            self.stats.reply_changes += u64::from(replacing);
            let (mv, landing) = match self.options.reply_order {
                ReplyOrder::Evasions => {
                    let mv = remaining.pop().expect("select requires an untried reply");
                    (mv, self.edge(cursor, mv, visits)?)
                }
                ReplyOrder::Closing => {
                    let (choice, landing, rank) =
                        self.choose_closing(cursor, &remaining, ply, visits)?;
                    self.stats.edges += 1;
                    let selected = remaining.remove(choice);
                    if rank == ReplyRank::Lost {
                        // The least bad candidate was already proved losing, so all were.
                        remaining.clear();
                    }
                    (selected, landing)
                }
            };
            observe_reply(&self.keys.read(id, &self.nodes[id].key), ply, mv);
            let target = self.enter(landing, ply)?;
            if self.options.regenerate_replies && !remaining.is_empty() {
                let old = tried.capacity();
                self.memory.reserve_vec(&mut tried, 1)?;
                tried.push(mv);
                self.nested_bytes += (tried.capacity() - old) * size_of::<B::Move>();
            }
            if matches!(target, Target::Win) && !remaining.is_empty() {
                replacing = true;
                continue;
            }
            if remaining.is_empty() {
                let tried_bytes = tried.capacity() * size_of::<B::Move>();
                self.memory.release(tried_bytes);
                self.nested_bytes -= remaining.capacity() * size_of::<B::Move>() + tried_bytes;
                remaining = Vec::new();
            } else if self.options.regenerate_replies {
                self.nested_bytes -= remaining.capacity() * size_of::<B::Move>();
                remaining = tried;
            }
            self.nodes[id].reply = Some(Reply {
                selected: mv,
                remaining,
            });
            return match target {
                Target::Win => self.mark_win(id),
                Target::Node(child) => self.add_parent(child, id),
                Target::Safe => Ok(()),
            };
        }
    }

    fn choose_closing(
        &mut self,
        cursor: &mut B::Cursor,
        moves: &[B::Move],
        ply: Ply,
        visits: &mut Visits,
    ) -> Result<(usize, Landing<B>, ReplyRank), Stop> {
        let mut best = None;
        for (index, &mv) in moves.iter().enumerate() {
            let incumbent = best.as_ref().map(|&(rank, _, _)| rank);
            visits.charge(Stage::Search)?;
            self.stats.reply_probes += 1;
            let board = self.board;
            let outcome = board.visit(
                cursor,
                mv,
                visits,
                |visits| visits.charge(Stage::Search),
                |child, visits| {
                    let state = board.state(child);
                    let mut rank = self.rank_reply(child, &state, ply, incumbent);
                    if rank.is_some_and(|r| (ReplyRank::Known..ReplyRank::ShortMate).contains(&r))
                        && self.probe.losing(
                            board,
                            child,
                            &state.key,
                            state.grace.is_none(),
                            visits,
                        )?
                    {
                        self.stats.short_mate_hits += 1;
                        rank = Some(ReplyRank::ShortMate);
                    }
                    Ok((state, rank))
                },
            )?;
            let Some(rank) = ReplyRank::after_move(&outcome, |(_, rank)| *rank) else {
                continue;
            };
            let landing = match outcome {
                Outcome::AttackerWin => Landing::AttackerWin,
                Outcome::SafeTerminal => Landing::SafeTerminal,
                Outcome::Ongoing((state, _)) => Landing::Ongoing(state),
            };
            if incumbent.is_none_or(|current| rank < current) {
                best = Some((rank, index, landing));
            }
            if rank == ReplyRank::ExitOrTerminal {
                break;
            }
        }
        let (rank, chosen, landing) = best.expect("select requires an untried reply");
        Ok((chosen, landing, rank))
    }

    fn rank_reply(
        &self,
        child: &B::Cursor,
        state: &State<B>,
        ply: Ply,
        incumbent: Option<ReplyRank>,
    ) -> Option<ReplyRank> {
        let known = if state.grace.is_none() {
            time(Work::Lookup, || self.keys.find(&state.key))
        } else {
            None
        };
        let line_ply = self.line_ply(state);
        if self.deadline.is_some_and(|deadline| ply >= deadline)
            || line_ply.is_some_and(|q| {
                q < self.branch_ply
                    || (q <= ply && known.is_none_or(|id| self.nodes[id].arrival >= q))
            })
        {
            return Some(ReplyRank::ExitOrTerminal);
        }
        if let Some(id) = known {
            if self.nodes[id].won {
                return Some(ReplyRank::Lost);
            }
        } else if incumbent.is_some_and(|best| best <= ReplyRank::Known) {
            return None;
        }
        Some(ReplyRank::continuation(self.board, child, known.is_some()))
    }

    fn cursor(&self, id: Id) -> B::Cursor {
        let node = &self.nodes[id];
        self.board.resume(&self.keys.read(id, &node.key), node.grace.as_deref())
    }

    fn edge(
        &mut self,
        cursor: &mut B::Cursor,
        mv: B::Move,
        visits: &mut Visits,
    ) -> Result<Landing<B>, Stop> {
        let landing = travel(self.board, cursor, mv, visits, Stage::Search)?;
        self.stats.edges += 1;
        Ok(landing)
    }

    fn mark_win(&mut self, id: Id) -> Result<(), Stop> {
        if !self.nodes[id].won {
            self.wins.try_reserve(1).map_err(|_| Stop::Allocation)?;
            self.nodes[id].won = true;
            self.wins.push_back(id);
            self.stats.wins += 1;
            self.observe(0);
        }
        Ok(())
    }

    fn add_parent(&mut self, child: Id, parent: Id) -> Result<(), Stop> {
        let parents = &mut self.nodes[child].parents;
        let old = parents.bytes();
        parents.reserve(&mut self.memory, 1)?;
        parents.push(parent);
        self.nested_bytes += parents.bytes() - old;
        if let Some(timed) = &mut self.timed {
            let forward = &mut timed.vertices[parent].children;
            let old = forward.bytes();
            forward.reserve(&mut self.memory, 1)?;
            forward.push(child);
            self.nested_bytes += forward.bytes() - old;
        }
        self.observe(0);
        Ok(())
    }

    fn resources(&self) -> GraphResources {
        // Retro stores reverse edges per vertex and adds forward edges in timed
        // mode. Sum the lengths and capacities of those arrays, not scratch moves.
        let reverse = self.nodes.iter().map(|node| &node.parents);
        let forward = self
            .timed
            .iter()
            .flat_map(|timed| timed.vertices.iter())
            .map(|node| &node.children);
        let (edges_len, edges_capacity) =
            reverse.chain(forward).fold((0, 0), |(len, capacity), edges| {
                (len + edges.len(), capacity + edges.capacity())
            });
        let (index_len, index_capacity, index_bytes) = self.keys.index_resources();
        GraphResources {
            vertices_len: self.nodes.len(),
            vertices_capacity: self.nodes.capacity(),
            timed_vertices_capacity: self.timed.as_ref().map_or(0, |timed| timed.vertices.capacity()),
            edges_len,
            edges_capacity,
            stacked_edges: self.stacked_edges,
            opened_edges: self.stats.edges,
            index_len,
            index_capacity,
            index_bytes,
            vertex_key_bytes: self.keys.key_bytes(self.nodes.len()),
            peak_bytes: self.memory.peak,
        }
    }

    fn observe(&mut self, scratch: usize) {
        let bytes = self.nested_bytes
            + scratch
            + self.keys.key_bytes(self.nodes.len())
            + self.nodes.bytes()
            + (self.frontier.capacity() + self.wins.capacity()) * size_of::<Id>()
            + self.timed.as_ref().map_or(0, |timed| {
                timed.vertices.bytes()
            })
            + self.keys.index_resources().2
            + self.probe.bytes();
        self.stats.peak_bytes = self.stats.peak_bytes.max(bytes);
    }
}
