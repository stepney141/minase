use std::num::{NonZeroU64, NonZeroUsize};

use super::*;
use crate::{PositionBuilder, RepetitionRule, rng::XorShift64};

fn assert_undo_restores(mut game: Game, mv: Move) {
    let before = game.clone();
    let (_, undo) = game.play_with_undo(mv).unwrap();
    game.unplay(undo);
    assert!(game.same_state(&before));
}

fn kings(black: Square, white: Square, side: Color) -> Position {
    position(
        side,
        &[
            (black, piece(Color::Black, PieceKind::King)),
            (white, piece(Color::White, PieceKind::King)),
        ],
    )
}

fn quiet_game() -> Game {
    game_with_codes(kings(sq(0, 0), sq(11, 11), Color::Black), &[RuleCode::E2])
}

fn assert_ongoing_at(game: &Game, expected: &Position) {
    assert_eq!(game.position(), expected);
    assert_eq!(game.status(), GameStatus::Ongoing);
    assert_eq!(game.result(), None);
}

fn assert_corner_king_moves(game: &Game) {
    let legal = game.legal_moves();
    let expected = [
        step(sq(11, 11), sq(10, 10)),
        step(sq(11, 11), sq(10, 11)),
        step(sq(11, 11), sq(11, 10)),
    ];
    assert_eq!(legal.len(), expected.len(), "{legal:?}");
    for mv in expected {
        assert!(legal.contains(&mv), "missing {mv:?} from {legal:?}");
    }
}

#[test]
fn articles_6_9_king_step_moves_one_square_and_passes_the_turn() {
    let mut game = quiet_game();
    let (status, _) = game.play_with_undo(step(sq(0, 0), sq(1, 0))).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert_ongoing_at(&game, &kings(sq(1, 0), sq(11, 11), Color::White));
    assert_corner_king_moves(&game);
}

#[test]
fn articles_6_9_undo_restores_the_game_before_a_king_step() {
    assert_undo_restores(quiet_game(), step(sq(0, 0), sq(1, 0)));
}

fn lion_fixture() -> (Game, Move) {
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(4, 4), piece(Color::Black, PieceKind::Lion)),
            (sq(4, 5), piece(Color::White, PieceKind::Pawn)),
            (sq(5, 6), piece(Color::White, PieceKind::SilverGeneral)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    let mv = Move {
        mid: Some(sq(4, 5)),
        ..step(sq(4, 4), sq(5, 6))
    };
    (game_with_codes(start, &[RuleCode::E2]), mv)
}

#[test]
fn article_12_lion_captures_both_pieces_in_one_turn() {
    let (mut game, mv) = lion_fixture();
    let (status, _) = game.play_with_undo(mv).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    let expected = position(
        Color::White,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 6), piece(Color::Black, PieceKind::Lion)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    assert_ongoing_at(&game, &expected);
    assert_corner_king_moves(&game);
}

#[test]
fn article_12_undo_restores_both_pieces_captured_by_a_lion() {
    let (game, mv) = lion_fixture();
    assert_undo_restores(game, mv);
}

fn promotion_position(side: Color, silver: Square, white: Square, deferred: bool) -> Position {
    let mut builder = PositionBuilder::new(side);
    for (square, code) in [
        (sq(0, 0), piece(Color::Black, PieceKind::King)),
        (silver, piece(Color::Black, PieceKind::SilverGeneral)),
        (white, piece(Color::White, PieceKind::King)),
    ] {
        builder.put(square, code).unwrap();
    }
    if deferred {
        builder.mark_promotion_deferred(silver).unwrap();
    }
    builder.finish().unwrap()
}

#[test]
fn article_30_p2_nonpromotion_on_entry_defers_promotion() {
    let mut game = game_with_codes(
        promotion_position(Color::Black, sq(4, 7), sq(11, 11), false),
        &[RuleCode::P2, RuleCode::E2],
    );
    let (status, _) = game.play_with_undo(step(sq(4, 7), sq(4, 8))).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert_ongoing_at(
        &game,
        &promotion_position(Color::White, sq(4, 8), sq(11, 11), true),
    );
    assert_corner_king_moves(&game);
    game.play(step(sq(11, 11), sq(10, 11))).unwrap();
    let legal = game.legal_moves();
    assert!(legal.contains(&step(sq(4, 8), sq(4, 9))));
    assert!(!legal.contains(&promoting(sq(4, 8), sq(4, 9))));
}

#[test]
fn article_30_p2_undo_restores_the_game_before_deferral() {
    let game = game_with_codes(
        promotion_position(Color::Black, sq(4, 7), sq(11, 11), false),
        &[RuleCode::P2, RuleCode::E2],
    );
    assert_undo_restores(game, step(sq(4, 7), sq(4, 8)));
}

#[test]
fn article_30_p2_deferral_expires_after_one_own_turn() {
    let mut game = game_with_codes(
        promotion_position(Color::Black, sq(4, 8), sq(11, 11), true),
        &[RuleCode::P2, RuleCode::E2],
    );
    let (status, _) = game.play_with_undo(step(sq(4, 8), sq(4, 9))).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert_ongoing_at(
        &game,
        &promotion_position(Color::White, sq(4, 9), sq(11, 11), false),
    );
    assert_corner_king_moves(&game);
    game.play(step(sq(11, 11), sq(10, 11))).unwrap();
    let legal = game.legal_moves();
    assert!(legal.contains(&step(sq(4, 9), sq(4, 10))));
    assert!(legal.contains(&promoting(sq(4, 9), sq(4, 10))));
}

#[test]
fn article_30_p2_undo_restores_expired_deferral() {
    let game = game_with_codes(
        promotion_position(Color::Black, sq(4, 8), sq(11, 11), true),
        &[RuleCode::P2, RuleCode::E2],
    );
    assert_undo_restores(game, step(sq(4, 8), sq(4, 9)));
}

#[test]
fn article_22_5_to_8_grace_allows_a_reply_to_piece_exhaustion() {
    let (start, mv) = grace_predecessor();
    let mut game = game(start);
    let (status, _) = game.play_with_undo(mv).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    let expected = position(
        Color::White,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 6), piece(Color::Black, PieceKind::GoldGeneral)),
            (sq(4, 7), piece(Color::White, PieceKind::King)),
        ],
    );
    assert_ongoing_at(&game, &expected);
    let legal = game.legal_moves();
    let capture = step(sq(4, 7), sq(5, 6));
    let decline = step(sq(4, 7), sq(3, 7));
    assert!(legal.contains(&capture));
    assert!(legal.contains(&decline));
    assert_eq!(
        game.clone().play(capture),
        draw(DrawReason::PieceExhaustion)
    );
    assert_eq!(
        game.play(decline),
        win(Color::Black, WinReason::PieceExhaustion)
    );
}

#[test]
fn article_22_5_to_7_undo_restores_state_on_both_sides_of_grace() {
    let (start, mv) = grace_predecessor();
    let mut game = game(start);
    let before = game.clone();
    let (_, grant) = game.play_with_undo(mv).unwrap();
    let after_grant = game.clone();
    let (_, decline) = game.play_with_undo(step(sq(4, 7), sq(3, 7))).unwrap();
    game.unplay(decline);
    assert!(game.same_state(&after_grant));
    game.unplay(grant);
    assert!(game.same_state(&before));
}

#[test]
fn article_21_2_mate_finishes_the_game_without_a_reply() {
    let (start, mv) = mate_predecessor();
    let mut game = game(start);
    let (status, _) = game.play_with_undo(mv).unwrap();
    assert_eq!(Ok(status), win(Color::White, WinReason::Mate));
    assert_eq!(
        game.result(),
        Some(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Mate
        })
    );
    let expected = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(0, 11), piece(Color::White, PieceKind::Rook)),
            (sq(11, 0), piece(Color::White, PieceKind::Rook)),
            (sq(11, 11), piece(Color::White, PieceKind::Bishop)),
            (sq(10, 9), piece(Color::White, PieceKind::King)),
        ],
    );
    assert_eq!(game.position(), &expected);
    assert!(game.legal_moves().is_empty());
}

#[test]
fn article_21_2_undo_restores_the_game_before_mate() {
    let (start, mv) = mate_predecessor();
    assert_undo_restores(game(start), mv);
}

fn repetition_start(repetition: RepetitionRule, prefix: usize) -> (Game, [Move; 4]) {
    let mut game = Game::from_position(
        Rules {
            repetition,
            ..Rules::JCSA
        },
        position(
            Color::Black,
            &[
                (sq(0, 0), piece(Color::Black, PieceKind::King)),
                (sq(3, 3), piece(Color::Black, PieceKind::Rook)),
                (sq(8, 8), piece(Color::White, PieceKind::Rook)),
                (sq(11, 11), piece(Color::White, PieceKind::King)),
            ],
        ),
    );
    let cycle = [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ];
    for mv in cycle.into_iter().cycle().take(prefix) {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    (game, cycle)
}

#[test]
fn article_31_r1_undo_allows_diverging_then_replaying_the_fourth_occurrence() {
    let (mut game, cycle) = repetition_start(RepetitionRule::R1, 11);
    let before = game.clone();
    let (status, undo) = game.play_with_undo(cycle[3]).unwrap();
    assert_eq!(Ok(status), draw(DrawReason::Repetition));
    game.unplay(undo);
    assert!(game.same_state(&before));

    let alternative = step(sq(8, 7), sq(8, 6));
    let (status, undo) = game.play_with_undo(alternative).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert!(game.position().piece_at(alternative.to).is_some());
    game.unplay(undo);
    let (status, _) = game.play_with_undo(cycle[3]).unwrap();
    assert_eq!(Ok(status), draw(DrawReason::Repetition));
}

#[test]
fn article_31_r1_undo_restores_continuous_check_before_repetition_after_an_entry() {
    let mut game = game(position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(4, 4), piece(Color::Black, PieceKind::FreeKing)),
            (sq(3, 10), piece(Color::White, PieceKind::King)),
            (sq(8, 9), piece(Color::White, PieceKind::GoldGeneral)),
        ],
    ));
    let check = step(sq(3, 3), sq(3, 4));
    let cycle = [
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
        check,
    ];
    // The repeated position first appears at ply 3. Black checks on every move
    // in the cycle, including the last move, which changes its attack count.
    for mv in [
        step(sq(0, 0), sq(1, 0)),
        step(sq(8, 9), sq(8, 8)),
        step(sq(4, 4), sq(3, 4)),
    ]
    .into_iter()
    .chain(cycle.into_iter().cycle().take(11))
    {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }

    let before = game.clone();
    let (status, undo) = game.play_with_undo(check).unwrap();
    assert_eq!(Ok(status), win(Color::White, WinReason::Repetition));
    game.unplay(undo);
    assert!(game.same_state(&before));

    let (status, _) = game.play_with_undo(check).unwrap();
    assert_eq!(Ok(status), win(Color::White, WinReason::Repetition));
}

fn assert_repetition_prohibition_after_undo(repetition: RepetitionRule, prefix: usize) {
    let (mut game, cycle) = repetition_start(repetition, prefix);
    let before = game.clone();
    let (status, accepted) = game.play_with_undo(cycle[2]).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    let assert_prohibited = |game: &mut Game| {
        let before = game.clone();
        assert!(!game.legal_moves().contains(&cycle[3]));
        assert!(matches!(
            game.play_with_undo(cycle[3]),
            Err(GameError::IllegalMove { mv, cause: IllegalMoveCause::Repetition }) if mv == cycle[3]
        ));
        assert!(game.same_state(&before));
    };
    assert_prohibited(&mut game);
    game.unplay(accepted);
    assert!(game.same_state(&before));

    let alternative = step(sq(3, 4), sq(3, 5));
    let (status, alternate) = game.play_with_undo(alternative).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert!(game.legal_moves().contains(&cycle[3]));
    game.unplay(alternate);
    let (status, _) = game.play_with_undo(cycle[2]).unwrap();
    assert_eq!(status, GameStatus::Ongoing);
    assert_prohibited(&mut game);
}

#[test]
fn article_31_r2_undo_preserves_second_occurrence_prohibition() {
    assert_repetition_prohibition_after_undo(RepetitionRule::R2, 2);
}

#[test]
fn article_31_r3_undo_preserves_fourth_occurrence_prohibition() {
    assert_repetition_prohibition_after_undo(RepetitionRule::R3, 10);
}

#[test]
fn article_26_undo_api_rejects_illegal_movement_without_changes() {
    let mut game = quiet_game();
    let before = game.clone();
    let illegal = step(sq(0, 0), sq(2, 0));
    assert!(matches!(
        game.play_with_undo(illegal),
        Err(GameError::IllegalMove { mv, cause: IllegalMoveCause::Movement }) if mv == illegal
    ));
    assert!(game.same_state(&before));
}

#[test]
fn article_26_12_undo_api_rejects_moves_after_game_end_without_changes() {
    let mut game = quiet_game();
    game.agree_draw().unwrap();
    let before = game.clone();
    assert!(matches!(
        game.play_with_undo(step(sq(0, 0), sq(1, 0))),
        Err(GameError::GameAlreadyOver)
    ));
    assert!(game.same_state(&before));
}

#[test]
#[should_panic(expected = "undo ply mismatch")]
fn out_of_order_undo_panics_on_ply_mismatch() {
    let mut game = quiet_game();
    let (_, first) = game.play_with_undo(step(sq(0, 0), sq(1, 0))).unwrap();
    game.play(step(sq(11, 11), sq(10, 11))).unwrap();
    game.unplay(first);
}

#[test]
#[should_panic(expected = "undo repetition key mismatch")]
fn wrong_game_undo_panics_on_key_mismatch_at_the_same_ply() {
    let mut first = quiet_game();
    let mut second = quiet_game();
    let (_, undo) = first.play_with_undo(step(sq(0, 0), sq(1, 0))).unwrap();
    second.play(step(sq(0, 0), sq(0, 1))).unwrap();

    assert_eq!(first.ply_count(), second.ply_count());
    assert_ne!(
        first.repetition_key_history().last(),
        second.repetition_key_history().last()
    );
    second.unplay(undo);
}

#[test]
fn undo_restores_each_state_in_seeded_legal_games() {
    for repetition in [RepetitionRule::R1, RepetitionRule::R2, RepetitionRule::R3] {
        let mut rng = XorShift64::new(NonZeroU64::new(0xcafe_f00d).unwrap());
        let mut game = Game::new(Rules {
            repetition,
            e1: true,
            ..Rules::JCSA
        });
        let mut history = Vec::new();
        for _ in 0..240 {
            // Keep both royals in play so the walk exercises hundreds of rollback steps.
            let position = game.position();
            let royals = position.royal_pieces(position.side_to_move().opposite());
            let mut legal = game.legal_moves();
            legal.retain(|&mv| {
                !position
                    .captured_squares(mv)
                    .into_iter()
                    .flatten()
                    .any(|sq| royals.contains(sq))
            });
            let len = NonZeroUsize::new(legal.len())
                .unwrap_or_else(|| panic!("{repetition:?} at ply {}", game.ply_count()));
            let mv = legal[rng.index(len)];
            let before = game.clone();
            let (status, undo) = game.play_with_undo(mv).unwrap();
            history.push((before, undo));
            if matches!(status, GameStatus::Finished(_)) {
                break;
            }
        }
        let plies = history.len();
        for (ply, (before, undo)) in history.into_iter().enumerate().rev() {
            game.unplay(undo);
            assert!(game.same_state(&before), "{repetition:?} at ply {ply}");
        }
        assert_eq!(plies, 240, "{repetition:?} did not exercise a long path");
    }
}
