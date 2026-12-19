use std::collections::HashSet;

use super::*;
use crate::graph::{Branch, Landing, State, Visits};
use crate::verify::{Claim, Rejection, Verifier};

fn square(file: u8, rank: u8) -> Square {
    Square::new(file, rank).unwrap()
}

fn mv(from: (u8, u8), to: (u8, u8)) -> Move {
    Move {
        from: square(from.0, from.1),
        to: square(to.0, to.1),
        mid: None,
        promote: false,
    }
}

fn position(side: Color, pieces: &[(u8, u8, Color, PieceKind)]) -> Position {
    let mut builder = PositionBuilder::new(side);
    for &(file, rank, color, kind) in pieces {
        builder
            .put(square(file, rank), PieceCode::new(color, kind).unwrap())
            .unwrap();
    }
    builder.finish().unwrap()
}

#[test]
fn article_24_a_colliding_hash_does_not_merge_any_distinct_state() {
    let mut board = [
        (0, 0, Color::Black, PieceKind::King),
        (5, 8, Color::Black, PieceKind::Pawn),
    ];
    let start = position(Color::Black, &board);
    let original = Key::from_position(&start);
    let mut other = Key::from_position(&position(Color::White, &board));
    let mut lion = start.clone();
    lion.set_lion_capture(Some(square(3, 3))).unwrap();
    let mut deferred = PositionBuilder::new(Color::Black);
    for &(file, rank, color, kind) in &board {
        deferred
            .put(square(file, rank), PieceCode::new(color, kind).unwrap())
            .unwrap();
    }
    deferred.mark_promotion_deferred(square(5, 8)).unwrap();
    let deferred = deferred.finish().unwrap();
    board[1].0 = 6;
    let other_board = position(Color::Black, &board);
    let known = HashSet::from([original.clone()]);
    other.hash = original.hash;
    assert!(!known.contains(&other), "side to move");
    for (candidate, field) in [
        (&lion, "lion capture"),
        (&deferred, "deferred promotion"),
        (&other_board, "pieces"),
    ] {
        let mut key = Key::from_position(candidate);
        key.hash = original.hash;
        assert!(!known.contains(&key), "{field}");
        assert_eq!(
            key.position(),
            *candidate,
            "{field} survives reconstruction"
        );
    }
}

#[test]
fn article_8_last_royal_capture_is_an_attacking_move() {
    let board = Chu::new(Color::Black);
    let game = Chu::initial_game(position(
        Color::Black,
        &[
            (0, 0, Color::Black, PieceKind::King),
            (4, 4, Color::Black, PieceKind::Rook),
            (4, 6, Color::White, PieceKind::King),
        ],
    ));
    assert!(board.attacks(&game).contains(&mv((4, 4), (4, 6))));
}

#[test]
fn article_8_evasions_go_first_without_reordering_either_group() {
    let board = Chu::new(Color::Black);
    let game = Chu::initial_game(position(
        Color::White,
        &[
            (0, 0, Color::Black, PieceKind::King),
            (4, 5, Color::Black, PieceKind::Rook),
            (5, 5, Color::White, PieceKind::King),
            (7, 7, Color::White, PieceKind::Pawn),
        ],
    ));
    let pawn = mv((7, 7), (7, 6));
    let sideways = mv((5, 5), (6, 5));
    let dodge = mv((5, 5), (5, 6));
    let take_rook = mv((5, 5), (4, 5));
    let mut moves = [pawn, dodge, sideways, take_rook];
    board.order_evasions(&game, &mut moves);
    assert_eq!(moves, [dodge, take_rook, pawn, sideways]);
}

fn grace_setup() -> (Chu, Position, Move) {
    let initial = position(
        Color::Black,
        &[
            (0, 0, Color::Black, PieceKind::King),
            (4, 4, Color::Black, PieceKind::Rook),
            (5, 5, Color::White, PieceKind::King),
            (4, 5, Color::White, PieceKind::GoldGeneral),
            // The immobile pawn does not prevent exhaustion.
            (10, 0, Color::White, PieceKind::Pawn),
        ],
    );
    (Chu::new(Color::Black), initial, mv((4, 4), (4, 5)))
}

#[test]
fn article_22_grace_retains_the_adjudicated_position_for_the_reply() {
    let (board, initial, departure) = grace_setup();
    let mut parent = Chu::initial_game(initial);
    let Landing::Ongoing(state) = board.play(&mut parent, departure, &mut || Ok(())).unwrap()
    else {
        panic!("white must be allowed to capture the extra piece");
    };
    assert_eq!(parent.play(departure), Ok(GameStatus::Ongoing));
    let mut grace = board.resume(&state.key, state.grace.as_deref());
    assert!(grace.same_state(&parent));
    assert_eq!(
        grace.play(mv((5, 5), (6, 6))),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::PieceExhaustion,
        }))
    );
    let mut grace = board.resume(&state.key, state.grace.as_deref());
    assert_eq!(
        grace.play(mv((5, 5), (4, 5))),
        Ok(GameStatus::Finished(GameResult::Draw {
            reason: minase_core::DrawReason::PieceExhaustion,
        }))
    );
}

#[test]
fn article_22_checker_does_not_exit_from_a_grace_position() {
    let (board, initial, departure) = grace_setup();
    let mut parent = Chu::initial_game(initial);
    let before = State {
        key: Key::from_position(parent.position()),
        grace: None,
    };
    parent.play(departure).unwrap();
    let matching_key = Key::from_position(parent.position());
    let branch = Branch {
        before: &before,
        departure,
        ply: 3,
        exit: |key: &Key| (*key == matching_key).then_some(1),
    };
    assert_eq!(
        Verifier::default()
            .check(
                &board,
                &branch,
                |_| None,
                Claim::Closed,
                20,
                &mut Visits::new(100)
            )
            .result,
        Err(Rejection::MissingReply { ply: 3 })
    );
}
