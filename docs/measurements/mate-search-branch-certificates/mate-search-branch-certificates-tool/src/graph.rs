use std::hash::Hash;
use std::mem::size_of;
use std::time::Instant;

use crate::resources::Memory;

pub type Ply = u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Attack,
    Defend,
}

pub trait Board: Sized {
    type Key: Clone + Eq + Hash;
    type Move: Copy + Eq + Hash + std::fmt::Debug;
    type Cursor: Clone;

    fn role(&self, key: &Self::Key) -> Role;
    fn key(&self, cursor: &Self::Cursor) -> Self::Key;
    fn resume(&self, key: &Self::Key, grace: Option<&Self::Cursor>) -> Self::Cursor;
    fn attacks(&self, cursor: &Self::Cursor) -> Vec<Self::Move>;
    fn replies(&self, cursor: &Self::Cursor) -> Vec<Self::Move>;
    fn can_capture_last_royal(&self, cursor: &Self::Cursor) -> bool;
    fn move_bytes(&self, mv: Self::Move) -> [u8; 4];

    fn order_evasions(&self, _: &Self::Cursor, moves: &mut [Self::Move]) -> usize {
        moves.len()
    }

    fn royal_capture(&self, _: &Self::Cursor) -> Option<Self::Move> {
        None
    }

    fn has_grace(&self, _: &Self::Cursor) -> bool {
        false
    }

    fn state(&self, cursor: &Self::Cursor) -> State<Self> {
        State {
            key: self.key(cursor),
            grace: self.has_grace(cursor).then(|| Box::new(cursor.clone())),
        }
    }

    // Observe a continuing child before restoring the parent's cursor.
    fn visit<T, C>(
        &self,
        cursor: &mut Self::Cursor,
        mv: Self::Move,
        context: &mut C,
        charge: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut Self::Cursor, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop>;

    fn play(
        &self,
        cursor: &mut Self::Cursor,
        mv: Self::Move,
        charge: &mut impl FnMut() -> Result<(), Stop>,
    ) -> Result<Landing<Self>, Stop> {
        self.visit(
            cursor,
            mv,
            charge,
            |charge| charge(),
            |child, _| Ok(self.state(child)),
        )
    }
}

pub struct State<B: Board> {
    pub key: B::Key,
    pub grace: Option<Box<B::Cursor>>,
}

pub type Landing<B> = Outcome<State<B>>;

pub enum Outcome<T> {
    Ongoing(T),
    AttackerWin,
    SafeTerminal,
}

pub struct Branch<'a, B: Board, Exit> {
    pub before: &'a State<B>,
    pub departure: B::Move,
    pub ply: Ply,
    // Return the ply of a matching line position, without deciding if the arrival is late enough.
    pub exit: Exit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    VisitLimit,
    TimeLimit,
    VertexLimit,
    EdgeLimit,
    MemoryBudget,
    Allocation,
    IllegalMove,
    RefereeState,
}

impl Stop {
    pub fn code(self) -> &'static str {
        match self {
            Self::VisitLimit => "visit_limit",
            Self::TimeLimit => "retry_time_limit",
            Self::VertexLimit => "vertex_limit",
            Self::EdgeLimit => "edge_limit",
            Self::MemoryBudget => "memory_budget",
            Self::Allocation => "allocation_failed",
            Self::IllegalMove => "illegal_move",
            Self::RefereeState => "inconsistent_referee_state",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Stage {
    Search,
    Probe,
    Propagation,
    Check,
}

pub struct Visits {
    left: u64,
    retry_until: Option<Instant>,
    pub memory_budget: Option<usize>,
    shared_bytes: usize,
    pub search: u64,
    pub probe: u64,
    pub propagation: u64,
    pub check: u64,
}

impl Visits {
    pub fn new(limit: u64) -> Self {
        Self {
            left: limit,
            retry_until: None,
            memory_budget: None,
            shared_bytes: 0,
            search: 0,
            probe: 0,
            propagation: 0,
            check: 0,
        }
    }

    pub fn with_retry_deadline(mut self, deadline: Option<Instant>) -> Self {
        self.retry_until = deadline;
        self
    }

    pub fn with_memory_budget(mut self, budget: Option<usize>, shared_bytes: usize) -> Self {
        self.memory_budget = budget;
        self.shared_bytes = shared_bytes;
        self
    }

    pub fn set_shared_bytes(&mut self, bytes: usize) {
        self.shared_bytes = bytes;
    }

    pub fn generator_memory(&self) -> Memory {
        Memory::new(self.memory_budget, self.shared_bytes)
    }

    pub fn charge(&mut self, stage: Stage) -> Result<(), Stop> {
        if self.left.is_multiple_of(1024) && self.retry_until.is_some_and(|end| crate::now() >= end)
        {
            return Err(Stop::TimeLimit);
        }
        if self.left == 0 {
            return Err(Stop::VisitLimit);
        }
        self.left -= 1;
        *match stage {
            Stage::Search => &mut self.search,
            Stage::Probe => &mut self.probe,
            Stage::Propagation => &mut self.propagation,
            Stage::Check => &mut self.check,
        } += 1;
        Ok(())
    }
}

pub fn travel<B: Board>(
    board: &B,
    cursor: &mut B::Cursor,
    mv: B::Move,
    visits: &mut Visits,
    stage: Stage,
) -> Result<Landing<B>, Stop> {
    let mut charge = || visits.charge(stage);
    charge()?;
    board.play(cursor, mv, &mut charge)
}

// The capacity of a standard hash table excludes its empty buckets. This
// estimate includes the control bytes but not the allocator's bookkeeping.
pub fn table_bytes<K, V>(capacity: usize) -> usize {
    capacity.div_ceil(7) * 8 * (size_of::<(K, V)>() + 1)
}

pub fn key_bytes<K>() -> usize {
    size_of::<K>() + 2 * size_of::<usize>()
}
