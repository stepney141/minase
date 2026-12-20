//! Choose a defending reply at each expanded node of a bounded proof. A
//! failed candidate rolls back its reply bytes *and* successful memo writes:
//! a later visit may only omit replies when the checker will have seen the
//! earlier proof in the emitted traversal. Failed horizons, in contrast, can
//! survive rollback because they never justify omitting a successful subtree.

use std::collections::HashMap;
use std::hash::Hash;
use std::mem::size_of;

use crate::bounded_check::{adjudicate, ordered_attacks, restore};
use crate::graph::{Board, Landing, Outcome, Ply, Role, Stage, Stop, Visits, travel};
use crate::resources::Memory;

#[derive(Default)]
struct Bounds {
    proved: Option<Ply>,
    failed: Option<Ply>,
}

struct Memo<K> {
    positions: HashMap<K, usize>,
    bounds: Vec<Bounds>,
    undo: Vec<(usize, Option<Ply>)>,
}

impl<K: Eq + Hash> Memo<K> {
    fn index(&mut self, key: K, memory: &mut Memory) -> Result<usize, Stop> {
        if let Some(&index) = self.positions.get(&key) {
            return Ok(index);
        }
        memory.reserve_map(&mut self.positions, 1)?;
        memory.reserve_vec(&mut self.bounds, 1)?;
        let index = self.bounds.len();
        self.bounds.push(Bounds::default());
        self.positions.insert(key, index);
        Ok(index)
    }

    fn finish(&mut self, index: usize, remaining: Ply, escaped: bool, memory: &mut Memory) -> Result<(), Stop> {
        let bounds = self.bounds.get_mut(index).ok_or(Stop::RefereeState)?;
        if escaped {
            if bounds.proved.is_none_or(|known| remaining > known) {
                memory.reserve_vec(&mut self.undo, 1)?;
                self.undo.push((index, bounds.proved));
                bounds.proved = Some(remaining);
            }
        } else {
            bounds.failed = Some(bounds.failed.map_or(remaining, |known| known.min(remaining)));
        }
        Ok(())
    }

    fn rollback(&mut self, checkpoint: usize) -> Result<(), Stop> {
        for (index, before) in self.undo.drain(checkpoint..).rev() {
            self.bounds.get_mut(index).ok_or(Stop::RefereeState)?.proved = before;
        }
        Ok(())
    }
}

struct Checkpoint {
    replies: usize,
    memo: usize,
}

struct Frame<B: Board> {
    cursor: B::Cursor,
    index: Option<usize>,
    remaining: Ply,
    defending: bool,
    moves: std::vec::IntoIter<B::Move>,
    move_bytes: usize,
    checkpoint: Option<Checkpoint>,
}

// The supplied referee already ruled on the departure. Every transition
// attempted below counts against the visit budget, including referee probes.
pub(crate) fn rebuild<B: Board>(
    board: &B,
    landing: Landing<B>,
    remaining: Ply,
    hint: impl Fn(&B::Key) -> Option<B::Move>,
    visits: &mut Visits,
    memory: &mut Memory,
) -> Result<Option<Vec<B::Move>>, Stop> {
    memory.check(0)?;
    let mut memo = Memo { positions: HashMap::new(), bounds: Vec::new(), undo: Vec::new() };
    let mut stack: Vec<Frame<B>> = Vec::new();
    let mut replies = Vec::new();
    let mut next = Some((landing, remaining));
    let mut returned = None;
    loop {
        if let Some((landing, left)) = next.take() {
            match adjudicate(landing, left) {
                Outcome::AttackerWin => returned = Some(false),
                Outcome::SafeTerminal => returned = Some(true),
                Outcome::Ongoing(state) => {
                    let known = state.grace.is_none().then(|| memo.positions.get(&state.key)).flatten()
                        .and_then(|&index| memo.bounds.get(index));
                    if let Some(bounds) = known {
                        if bounds.proved.is_some_and(|proved| left <= proved) {
                            returned = Some(true);
                            continue;
                        }
                        if bounds.failed.is_some_and(|failed| left >= failed) {
                            returned = Some(false);
                            continue;
                        }
                    }
                    let (cursor, key, grace) = restore(board, state);
                    let defending = board.role(&key) == Role::Defend;
                    let moves = if defending {
                        let mut moves = board.replies(&cursor);
                        board.order_evasions(&cursor, &mut moves);
                        if let Some(preferred) = hint(&key)
                            && let Some(index) = moves.iter().position(|&mv| mv == preferred)
                        {
                            moves[..=index].rotate_right(1);
                        }
                        moves
                    } else {
                        ordered_attacks(board, &cursor)
                    };
                    let move_bytes = moves.capacity() * size_of::<B::Move>();
                    memory.check(move_bytes)?;
                    memory.add(move_bytes);
                    let index = if grace { None } else { Some(memo.index(key, memory)?) };
                    memory.reserve_vec(&mut stack, 1)?;
                    stack.push(Frame { cursor, index, remaining: left, defending, moves: moves.into_iter(), move_bytes, checkpoint: None });
                }
            }
        }

        if let Some(escaped) = returned.take() {
            let Some(parent) = stack.last_mut() else { return Ok(escaped.then_some(replies)); };
            if escaped == parent.defending {
                returned = Some(finish(&mut stack, &mut memo, escaped, memory)?);
                continue;
            }
            if parent.defending {
                let checkpoint = parent.checkpoint.take().ok_or(Stop::RefereeState)?;
                replies.truncate(checkpoint.replies);
                memo.rollback(checkpoint.memo)?;
            }
        }

        let frame = stack.last_mut().ok_or(Stop::RefereeState)?;
        if let Some(mv) = frame.moves.next() {
            if frame.defending {
                frame.checkpoint = Some(Checkpoint { replies: replies.len(), memo: memo.undo.len() });
                memory.reserve_vec(&mut replies, 1)?;
                replies.push(mv);
            }
            let landing = travel(board, &mut frame.cursor, mv, visits, Stage::Search)?;
            next = Some((landing, frame.remaining - 1));
        } else {
            let escaped = !frame.defending;
            returned = Some(finish(&mut stack, &mut memo, escaped, memory)?);
        }
    }
}

fn finish<B: Board>(
    stack: &mut Vec<Frame<B>>,
    memo: &mut Memo<B::Key>,
    escaped: bool,
    memory: &mut Memory,
) -> Result<bool, Stop> {
    let Frame { index, remaining, moves, move_bytes, .. } = stack.pop().ok_or(Stop::RefereeState)?;
    drop(moves);
    memory.release(move_bytes);
    if let Some(index) = index {
        memo.finish(index, remaining, escaped, memory)?;
    }
    Ok(escaped)
}

#[cfg(test)]
mod tests;
