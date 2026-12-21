//! Greatest closed subset of the opened graph, with the earliest permissible
//! arrival at each vertex. This is a diagnostic, not a certificate check.

use std::collections::VecDeque;
use std::io;
use std::ops::Range;

use mate_search_branch_certificates_tool::dump::{State, Target};
use mate_search_branch_certificates_tool::graph::Ply;

pub(super) const NEVER: Ply = Ply::MAX;
const NIL: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub(super) enum To { Vertex(u32), Boundary(Ply) }
impl From<Target> for To {
    fn from(target: Target) -> Self {
        match target {
            Target::Vertex(id) => Self::Vertex(id),
            Target::SafeTerminal => Self::Boundary(0),
            Target::AttackerWin => Self::Boundary(NEVER),
            Target::Exit { earliest, .. } => Self::Boundary(earliest),
        }
    }
}

pub(super) struct Arc { pub to: To, pub public_reply: bool, pub losing_reply: bool }

pub(super) struct Vertex {
    pub attack: bool,
    pub all_attacks_open: bool,
    pub state: State,
    pub earliest_exit: Ply, // NEVER if the vertex cannot be used as an exit.
    pub end: u32,
}

impl Vertex {
    fn can_expand(&self) -> bool {
        self.state == State::Unresolved && (!self.attack || self.all_attacks_open)
    }
}

#[derive(Default)]
pub(super) struct Graph {
    pub vertices: Vec<Vertex>,
    pub edges: Vec<Arc>,
}

impl Graph {
    pub fn end(&self) -> io::Result<u32> {
        // The largest edge id must be strictly below the reverse-list sentinel.
        u32::try_from(self.edges.len()).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "too many opened edges"))
    }

    fn range(&self, id: usize) -> Range<usize> {
        let start = if id == 0 { 0 } else { self.vertices[id - 1].end };
        start as usize..self.vertices[id].end as usize
    }

    pub fn behind_losing_replies(&self, root: Option<To>) -> usize {
        let Some(To::Vertex(root)) = root else { return 0; };
        let root = root as usize;
        let mut live = vec![false; self.vertices.len()];
        live[root] = true;
        let mut pending = vec![root];
        let mut count = 0;
        while let Some(id) = pending.pop() {
            count += 1;
            for arc in &self.edges[self.range(id)] {
                if !arc.losing_reply && let To::Vertex(child) = arc.to {
                    let child = child as usize;
                    if !std::mem::replace(&mut live[child], true) { pending.push(child); }
                }
            }
        }
        // Every stored vertex was reached from the entrance in the dump.
        // Count only those that require passing at least one losing reply.
        self.vertices.len() - count
    }

    pub fn contains(&self, root: Option<To>, arrival: Ply) -> [bool; 2] {
        let id = match root {
            Some(To::Vertex(id)) => id as usize,
            Some(To::Boundary(ply)) => return [ply != NEVER && ply <= arrival; 2],
            None => return [false; 2],
        };
        let mut heads = vec![NIL; self.vertices.len()];
        let mut incoming = vec![(NIL, NIL); self.edges.len()];
        for parent in 0..self.vertices.len() {
            for edge in self.range(parent) {
                if let To::Vertex(child) = self.edges[edge].to {
                    incoming[edge] = (parent as u32, std::mem::replace(&mut heads[child as usize], edge as u32));
                }
            }
        }
        let arbitrary = self.closes(id, arrival, &heads, &incoming, false);
        let published = arbitrary && self.closes(id, arrival, &heads, &incoming, true);
        [published, arbitrary]
    }

    fn closes(&self, root: usize, arrival: Ply, heads: &[u32], incoming: &[(u32, u32)], public: bool) -> bool {
        // Begin with every fully expanded attack vertex and every defender
        // potentially safe. Propagate upward constraints to a fixed point:
        // every attack must meet its child's bound; one defence is sufficient.
        // A child is reached one ply later. An unlisted attack or impossible
        // child cannot support expansion. Cycles remain in the greatest subset
        // unless a necessary continuation rules them out. An unexpandable
        // vertex can still serve as an exit, starting at its own bound.
        let mut bounds: Vec<_> = self.vertices.iter()
            .map(|node| if node.can_expand() { 0 } else { node.earliest_exit }).collect();
        let mut queued = vec![false; bounds.len()];
        let mut pending = VecDeque::new();
        let update = |id, bounds: &mut [Ply], queued: &mut [bool], pending: &mut VecDeque<usize>| {
            let bound = self.bound(id, bounds, public);
            if bound > bounds[id] {
                bounds[id] = bound;
                if !std::mem::replace(&mut queued[id], true) { pending.push_back(id); }
            }
        };
        for id in 0..bounds.len() { update(id, &mut bounds, &mut queued, &mut pending); }
        while let Some(id) = pending.pop_front() {
            if bounds[root] == NEVER || bounds[root] > arrival { return false; }
            queued[id] = false;
            let mut edge = heads[id];
            while let Some(&(parent, next)) = incoming.get(edge as usize) {
                update(parent as usize, &mut bounds, &mut queued, &mut pending);
                edge = next;
            }
        }
        bounds[root] != NEVER && bounds[root] <= arrival
    }

    fn bound(&self, id: usize, bounds: &[Ply], public: bool) -> Ply {
        let node = &self.vertices[id];
        let lower = bounds[id];
        if !node.can_expand() || lower == NEVER { return lower; }
        let continuations = self.edges[self.range(id)].iter().filter(|arc| !public || node.attack || arc.public_reply);
        let next = continuations.map(|arc| {
            let bound = match arc.to { To::Vertex(id) => bounds[id as usize], To::Boundary(ply) => ply };
            if bound == NEVER { NEVER } else { bound.saturating_sub(1) }
        });
        let expanded = if node.attack { next.max().unwrap_or(0) } else { next.min().unwrap_or(NEVER) };
        expanded.min(node.earliest_exit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(attack: bool, end: u32) -> Vertex {
        Vertex { attack, all_attacks_open: attack, state: State::Unresolved, earliest_exit: NEVER, end }
    }

    fn arc(to: To) -> Arc { Arc { to, public_reply: false, losing_reply: false } }

    #[test]
    fn only_losing_routes_are_counted_even_when_they_join_the_live_graph_or_return_to_root() {
        // D0->A1->D3 remains reachable without the losing reply D0->A2.
        // A2 can return to D0 or join D3; neither makes D0, A1, or D3
        // work performed exclusively because of the losing reply.
        let graph = Graph {
            vertices: vec![vertex(false, 2), vertex(true, 3), vertex(true, 5), vertex(false, 6)],
            edges: vec![
                arc(To::Vertex(1)),
                Arc { losing_reply: true, ..arc(To::Vertex(2)) },
                arc(To::Vertex(3)),
                arc(To::Vertex(0)),
                arc(To::Vertex(3)),
                arc(To::Boundary(0)),
            ],
        };
        assert_eq!(graph.behind_losing_replies(Some(To::Vertex(0))), 1);
    }

    #[test]
    fn a_later_route_can_use_an_exit_expanded_on_an_earlier_route() {
        // D0 at ply 3: the public reply reaches D4 through A1 at ply 5.
        // The other reply reaches D4 through A2, D3, and A5 at ply 7.
        // D4 is open, but its only opened reply loses. It is independently
        // an exit starting at ply 7.
        let mut graph = Graph {
            vertices: vec![vertex(false, 2), vertex(true, 3), vertex(true, 4), vertex(false, 5),
                Vertex { earliest_exit: 7, ..vertex(false, 6) }, vertex(true, 7)],
            edges: vec![
                Arc { public_reply: true, ..arc(To::Vertex(1)) },
                arc(To::Vertex(2)),
                arc(To::Vertex(4)),
                arc(To::Vertex(3)),
                arc(To::Vertex(5)),
                Arc { public_reply: true, ..arc(To::Boundary(NEVER)) },
                arc(To::Vertex(4)),
            ],
        };
        let root = Some(To::Vertex(0));
        assert_eq!(graph.contains(root, 2), [false, false]);
        assert_eq!(graph.contains(root, 3), [false, true]);
        assert_eq!(graph.contains(root, 5), [true, true]);
        // When the opened continuation is safe earlier, do not force the exit.
        graph.edges[5].to = To::Boundary(0);
        assert_eq!(graph.contains(root, 3), [true, true]);
    }

    #[test]
    fn open_cycle_and_timed_boundary_are_checked_for_each_policy() {
        // D0's public reply enters A1. A1 can check back to D0 or enter a
        // boundary at absolute ply 9. Another opened reply to a safe terminal
        // is allowed only under arbitrary choice. A1's second check cannot be
        // ignored to justify the public policy when entering D0 at ply 6.
        let mut graph = Graph {
            vertices: vec![
                vertex(false, 2), vertex(true, 4),
            ],
            edges: vec![
                Arc { to: To::Vertex(1), public_reply: true, losing_reply: false },
                Arc { to: To::Boundary(0), public_reply: false, losing_reply: false },
                Arc { to: To::Vertex(0), public_reply: false, losing_reply: false },
                Arc { to: To::Boundary(9), public_reply: false, losing_reply: false },
            ],
        };
        assert_eq!(graph.contains(Some(To::Vertex(0)), 6), [false, true]);
        assert_eq!(graph.contains(Some(To::Vertex(0)), 7), [true, true]);
        // The same opened cycle is not enough if an attack is still unopened.
        graph.vertices[1].all_attacks_open = false;
        graph.edges[1].to = To::Boundary(NEVER);
        assert_eq!(graph.contains(Some(To::Vertex(0)), 7), [false, false]);
    }
}
