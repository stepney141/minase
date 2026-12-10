use std::num::NonZeroU32;

use minase_core::{Color, Game, GameResult, Move};

use super::{MateSolveError, validate_root};
use crate::search::alphabeta::royal::captures_last_royal;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reference {
    Proved(Vec<Move>),
    Disproved,
    Unknown,
}

// Counts the root and every replayed child, including moves examined and found not to give check.
pub(super) fn search(game: &Game, max_ply: NonZeroU32) -> Result<(Reference, u64), MateSolveError> {
    validate_root(game, max_ply)?;
    let mut visits = 1;
    let result = visit(
        game,
        game.position().side_to_move(),
        max_ply.get(),
        &mut visits,
    );
    Ok((result, visits))
}

fn visit(game: &Game, attacker: Color, remaining: u32, visits: &mut u64) -> Reference {
    match game.result() {
        Some(GameResult::Win { winner, .. }) if winner == attacker => {
            return Reference::Proved(Vec::new());
        }
        Some(_) => return Reference::Disproved,
        None => {}
    }
    if remaining == 0 || game.position().royal_pieces(attacker.opposite()).popcount() == 2 {
        return Reference::Unknown;
    }

    let attacking = game.position().side_to_move() == attacker;
    let mut first_reply = Vec::new();
    let mut unknown = false;
    let mut moves = game.legal_moves();
    if !attacking && moves.is_empty() {
        // An ongoing defender node without a move is still a win under Article 23.
        return Reference::Proved(Vec::new());
    }
    if attacking
        && game.can_capture_last_royal()
        && let Some(index) = moves
            .iter()
            .position(|&mv| captures_last_royal(game.position(), mv))
    {
        moves.swap(0, index);
    }
    for (index, mv) in moves.into_iter().enumerate() {
        let mut child = game.clone();
        *visits += 1;
        child
            .play(mv)
            .expect("the referee must accept its own legal move");
        let position = child.position();
        if attacking
            && position
                .royal_pieces(attacker.opposite())
                .into_iter()
                .any(|royal| {
                    position
                        .attackers_to_by(attacker, royal, position.occupied())
                        .is_empty()
                })
        {
            continue;
        }
        match visit(&child, attacker, remaining - 1, visits) {
            Reference::Proved(mut line) if attacking || index == 0 => {
                line.insert(0, mv);
                if attacking {
                    return Reference::Proved(line);
                }
                first_reply = line;
            }
            Reference::Proved(_) => {}
            Reference::Disproved if !attacking => return Reference::Disproved,
            Reference::Disproved => {}
            Reference::Unknown => unknown = true,
        }
    }

    if unknown {
        Reference::Unknown
    } else if attacking {
        Reference::Disproved
    } else {
        Reference::Proved(first_reply)
    }
}
