use std::collections::HashSet;

use super::*;
use minase_core::PieceKind;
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
fn articles_8_and_21_checker_generates_the_winning_alternative_check() {
    let board = Chu::new(Color::Black);
    let initial = Chu::initial_game(position(
        Color::Black,
        &[
            (11, 0, Color::Black, PieceKind::King),
            (1, 9, Color::Black, PieceKind::Rook),
            (3, 1, Color::Black, PieceKind::Pawn),
            (0, 11, Color::White, PieceKind::King),
            (9, 11, Color::White, PieceKind::Pawn),
        ],
    ));
    let branch = Branch { before: &board.state(&initial), departure: mv((1, 9), (0, 9)), ply: 1,
        // Even a matching exit on ply 3 must not hide the royal capture there.
        exit: |_: &Key| Some(3) };
    let mut game = initial;
    assert_eq!(game.play(branch.departure), Ok(GameStatus::Ongoing));
    let ignored = mv((9, 11), (9, 10));
    assert_eq!(game.play(ignored), Ok(GameStatus::Ongoing));
    let checked = Verifier::default().check(&board, &branch, |_| Some(ignored), Claim::Through(3), 30, &mut Visits::new(100));
    assert!(matches!(checked.result, Err(Rejection::AttackerWin { ply: 3 })));
}

#[test]
fn articles_8_and_21_two_rook_checks_consume_defences_in_byte_order() {
    use crate::puzzle::parse_position;
    use crate::verify::{Check, WalkOptions};
    use minase_core::notation::usi;

    let board = Chu::new(Color::Black);
    let mut game = Chu::initial_game(parse_position(
        "11k/12/10R1/12/12/12/12/12/12/p11/12/K11 w",
    ).unwrap());
    let prepare = usi::parse(game.position(), "12j12k").unwrap();
    let before = board.state(&game);
    assert_eq!(game.play(prepare), Ok(GameStatus::Ongoing));

    // The two checks after the pawn move are R2c-1c and R2c-2a. K1a-2a
    // evades the file check and K1a-1b evades the rank check. Playing
    // K1a-1b against R1c instead leaves a royal capture at ply 4.
    let file_reply = usi::parse(game.position(), "1a2a").unwrap();
    let rank_reply = usi::parse(game.position(), "1a1b").unwrap();
    let branch = Branch { before: &before, departure: prepare, ply: 1, exit: |_: &Key| None };
    let mut replies = [file_reply, rank_reply].into_iter();
    let Check { result, stats } = Verifier::default().walk(
        &board, &branch, WalkOptions::new(Claim::Through(4), 100),
        &mut Visits::new(300), |_| Ok::<_, Rejection>(replies.next()), |_, _, _| Ok(()),
    );
    assert_eq!(result.map(|_| ()), Ok(()));
    assert_eq!(stats.replies, 2);
    assert_eq!(replies.next(), None);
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
    assert!(board.has_grace(&parent));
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
    assert!(!board.has_grace(&grace));
}

#[test]
fn article_22_bounded_departure_rejects_grace_at_either_end() {
    use crate::bounded_check::{EntryError, departure as bounded_departure};
    use crate::graph::Stage;

    let (board, initial, departure) = grace_setup();
    let mut root = Chu::initial_game(initial);
    let mut visits = Visits::new(20);
    assert!(matches!(bounded_departure(&board, &board.state(&root), departure, &mut visits, Stage::Check),
        Err(EntryError::ExhaustionGrace)));
    assert_eq!(root.play(departure), Ok(GameStatus::Ongoing));
    let capture = mv((5, 5), (4, 5));
    assert!(matches!(bounded_departure(&board, &board.state(&root), capture, &mut visits, Stage::Check),
        Err(EntryError::ExhaustionGrace)));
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
