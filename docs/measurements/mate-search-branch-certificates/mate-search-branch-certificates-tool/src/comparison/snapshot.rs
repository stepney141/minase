use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, Write};

use crate::certificate::BranchId;
use crate::dump::{self, End, PositionRecord, Reply, State, Target};
use crate::graph::{Board, Branch, Outcome, Stop};
use crate::pn::Exit;
use crate::puzzle::decode_move;
use crate::retro::SearchEnd;

pub(crate) struct Sink<'a, K> {
    pub(crate) output: &'a mut dyn Write,
    pub(crate) encode: fn(&K, bool) -> PositionRecord,
    pub(crate) result: io::Result<()>,
}

pub(crate) struct Node<'a, B: Board> {
    pub(crate) key: Cow<'a, B::Key>,
    pub(crate) grace: Option<&'a B::Cursor>,
    pub(crate) state: State,
    pub(crate) earliest_exit: Option<crate::graph::Ply>,
    pub(crate) all_attacks_open: bool,
    pub(crate) opened_edges: u32,
}

#[derive(Clone, Copy)]
pub(crate) enum Next { Vertex(u32), Safe, Win }

pub(crate) struct Edge<M> {
    pub(crate) mv: M,
    pub(crate) reply: Reply,
    pub(crate) next: Next,
}

pub(crate) fn write<'a, B, C, E>(
    sink: &mut Sink<'_, B::Key>,
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Exit>>,
    end: SearchEnd,
    count: usize,
    children: impl Fn(u32) -> C,
    node: impl Fn(u32) -> Node<'a, B>,
    edges: impl Fn(u32) -> E,
) -> io::Result<()>
where
    B: Board + 'a,
    C: Iterator<Item = u32>,
    E: Iterator<Item = Edge<B::Move>>,
{
    let end = match end {
        SearchEnd::Stopped(stop) => End::Stopped(stop),
        SearchEnd::Closed => End::Closed,
        SearchEnd::AttackerWin => End::AttackerWin,
        SearchEnd::AttackerWinWithEarlyArrival => return Err(invalid("the replaced early-arrival search cannot be recorded")),
    };
    // Vertex order is allocation order, not necessarily shortest-path order.
    // Recompute distances through opened edges only, with a single index array
    // and a BFS queue; the positions and edges are streamed from the search.
    let distances = distances(count, children)?;
    let resolve_safe = |cursor: &mut B::Cursor, mv| {
        let landing = board.visit(cursor, mv, &mut (), |_| Ok(()), |child, _| {
            if board.has_grace(child) { return Err(Stop::RefereeState); }
            let key = board.key(child);
            let exit = (branch.exit)(&key).ok_or(Stop::RefereeState)?;
            if exit.earliest > branch.ply { return Err(Stop::RefereeState); }
            Ok(Target::Exit { earliest: exit.earliest, position: (sink.encode)(&key, false) })
        }).map_err(|stop| invalid(stop.code()))?;
        match landing {
            Outcome::Ongoing(exit) => Ok(exit),
            Outcome::SafeTerminal => Ok(Target::SafeTerminal),
            Outcome::AttackerWin => Err(invalid("a safe edge replays as an attacker win")),
        }
    };
    let root = if count != 0 {
        Some(Target::Vertex(0))
    } else {
        match end {
            End::Stopped(_) => None,
            End::AttackerWin => Some(Target::AttackerWin),
            End::Closed => Some(resolve_safe(&mut board.resume(&branch.before.key, branch.before.grace.as_deref()), branch.departure)?),
        }
    };
    let mv = |mv| decode_move(board.move_bytes(mv)).map_err(|error| invalid(&error.to_string()));
    dump::write_header(sink.output, &dump::Header {
        branch: BranchId::new(branch.ply, mv(branch.departure)?),
        before: (sink.encode)(&branch.before.key, branch.before.grace.is_some()),
        vertices: u32::try_from(count).map_err(|_| invalid("too many dump vertices"))?, root, end,
    })?;
    for (index, distance) in distances.into_iter().enumerate() {
        if distance == u32::MAX { return Err(invalid("opened vertex is disconnected from the entrance")); }
        let id = index as u32;
        let node = node(id);
        let vertex = dump::Vertex {
            position: (sink.encode)(&node.key, node.grace.is_some()),
            arrival: branch.ply + u64::from(distance), state: node.state,
            earliest_exit: node.earliest_exit, all_attacks_open: node.all_attacks_open,
            edges: node.opened_edges,
        };
        dump::write_vertex(sink.output, &vertex)?;
        let mut cursor = None;
        for edge in edges(id) {
            let target = match edge.next {
                Next::Vertex(id) => Target::Vertex(id),
                Next::Win => Target::AttackerWin,
                Next::Safe => resolve_safe(cursor.get_or_insert_with(|| board.resume(&node.key, node.grace)), edge.mv)?,
            };
            dump::write_edge(sink.output, &dump::Edge { mv: mv(edge.mv)?, reply: edge.reply, target })?;
        }
    }
    Ok(())
}

fn distances<C: Iterator<Item = u32>>(count: usize, children: impl Fn(u32) -> C) -> io::Result<Vec<u32>> {
    let mut distances = Vec::new();
    distances.try_reserve_exact(count).map_err(io::Error::other)?;
    distances.resize(count, u32::MAX);
    let Some(first) = distances.first_mut() else { return Ok(distances); };
    *first = 0;
    let mut queue = VecDeque::new();
    queue.push_back(0);
    while let Some(id) = queue.pop_front() {
        let next = distances[id as usize] + 1;
        for child in children(id) {
            let distance = &mut distances[child as usize];
            if *distance == u32::MAX {
                *distance = next;
                queue.try_reserve(1).map_err(io::Error::other)?;
                queue.push_back(child);
            }
        }
    }
    Ok(distances)
}

fn invalid(message: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }
