//! 種類2の応手列は深さ優先順とする。終局、残り0手、検査済み局面の順で
//! 打ち切り、展開した受けの局面だけ応手を1手消費する。局面数は、同じ
//! 局面でもより大きな残り手数で再展開したときは改めて数える。
//! 通常の辺は履歴を捨てて裁定する。猶予中の辺だけ審判の状態を引き継ぎ、
//! その局面は記憶しない。手順やほかの証明書への出口は使わない。

use std::collections::HashMap;
use std::mem::size_of;

use crate::graph::{Board, Landing, Outcome, Ply, Role, Stage, State, Stop, Visits, travel};
use crate::resources::Memory;
use crate::verify::Rejection;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryError {
    ExhaustionGrace,
    Stopped(Stop),
}

pub fn departure<B: Board>(
    board: &B,
    before: &State<B>,
    mv: B::Move,
    visits: &mut Visits,
    stage: Stage,
) -> Result<Landing<B>, EntryError> {
    if before.grace.is_some() {
        return Err(EntryError::ExhaustionGrace);
    }
    let mut game = board.resume(&before.key, None);
    let landing = travel(board, &mut game, mv, visits, stage).map_err(EntryError::Stopped)?;
    if matches!(&landing, Outcome::Ongoing(state) if state.grace.is_some()) {
        return Err(EntryError::ExhaustionGrace);
    }
    Ok(landing)
}

pub fn adjudicate<B: Board>(landing: Landing<B>, remaining: Ply) -> Landing<B> {
    match landing {
        Outcome::Ongoing(_) if remaining == 0 => Outcome::SafeTerminal,
        other => other,
    }
}

pub fn ordered_attacks<B: Board>(board: &B, cursor: &B::Cursor) -> Vec<B::Move> {
    let mut moves = board.attacks(cursor);
    moves.sort_unstable_by_key(|&mv| board.move_bytes(mv));
    moves
}

pub fn restore<B: Board>(board: &B, state: State<B>) -> (B::Cursor, B::Key, bool) {
    let State { key, grace } = state;
    match grace {
        Some(cursor) => (*cursor, key, true),
        None => (board.resume(&key, None), key, false),
    }
}

#[derive(Debug, Default)]
pub struct Checked {
    pub vertices: u64,
    pub replies: u64,
    pub peak_bytes: usize,
}

enum Edges<M> {
    Attack(std::vec::IntoIter<M>),
    Defend(Option<M>),
}

struct Frame<B: Board> {
    key: Option<B::Key>,
    cursor: B::Cursor,
    remaining: Ply,
    edges: Edges<B::Move>,
    move_bytes: usize,
}

pub fn verify<B: Board, E: From<Rejection>>(
    board: &B,
    landing: Landing<B>,
    departure: B::Move,
    ply: Ply,
    remaining: Ply,
    visits: &mut Visits,
    initial_bytes: usize,
    mut reply: impl FnMut(B::Move, &mut Memory) -> Result<Option<B::Move>, E>,
) -> Result<Checked, E> {
    let mut memory = Memory::new(visits.memory_budget, initial_bytes);
    memory.check(0).map_err(Rejection::from)?;
    let mut stack: Vec<Frame<B>> = Vec::new();
    let mut done = HashMap::<B::Key, Ply>::new();
    let mut checked = Checked::default();
    let mut next = Some((landing, departure, remaining));
    let absolute = |left| ply + (remaining - left);
    loop {
        if let Some((landing, previous, left)) = next.take() {
            let state = match adjudicate(landing, left) {
                Outcome::AttackerWin => return Err(Rejection::AttackerWin { ply: absolute(left) }.into()),
                Outcome::SafeTerminal => None,
                Outcome::Ongoing(state) => Some(state),
            };
            if let Some(state) = state
                && (state.grace.is_some() || done.get(&state.key).is_none_or(|&known| left > known))
            {
                let (cursor, key, grace) = restore(board, state);
                let (edges, move_bytes) = match board.role(&key) {
                    Role::Attack => {
                        let moves = ordered_attacks(board, &cursor);
                        let bytes = moves.capacity() * size_of::<B::Move>();
                        memory.check(bytes).map_err(Rejection::from)?;
                        memory.add(bytes);
                        (Edges::Attack(moves.into_iter()), bytes)
                    }
                    Role::Defend => {
                        let mv = reply(previous, &mut memory)?.ok_or(Rejection::MissingReply { ply: absolute(left) })?;
                        checked.replies += 1;
                        (Edges::Defend(Some(mv)), 0)
                    }
                };
                memory.reserve_vec(&mut stack, 1).map_err(Rejection::from)?;
                stack.push(Frame { key: (!grace).then_some(key), cursor, remaining: left, edges, move_bytes });
                checked.vertices += 1;
            }
        }
        let Some(frame) = stack.last_mut() else {
            checked.peak_bytes = memory.peak;
            return Ok(checked);
        };
        let (mv, defending) = match &mut frame.edges {
            Edges::Attack(moves) => (moves.next(), false),
            Edges::Defend(mv) => (mv.take(), true),
        };
        if let Some(mv) = mv {
            let child = travel(board, &mut frame.cursor, mv, visits, Stage::Check).map_err(|stop| {
                if defending && stop == Stop::IllegalMove { Rejection::IllegalReply { ply: absolute(frame.remaining) } }
                else { stop.into() }
            })?;
            next = Some((child, mv, frame.remaining - 1));
        } else if let Some(Frame { key, remaining, edges, move_bytes, .. }) = stack.pop() {
            drop(edges);
            memory.release(move_bytes);
            if let Some(key) = key {
                if let Some(known) = done.get_mut(&key) {
                    *known = (*known).max(remaining);
                } else {
                    memory.reserve_map(&mut done, 1).map_err(Rejection::from)?;
                    done.insert(key, remaining);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
