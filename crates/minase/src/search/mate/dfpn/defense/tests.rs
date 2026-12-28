use std::num::{NonZeroU64, NonZeroUsize};

use minase_core::Color::{Black, White};
use minase_core::PieceKind::{Bishop, CrownPrince, GoldGeneral, King, Lion, Rook};
use minase_core::rng::XorShift64;
use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{
    DrawReason, ExhaustionRule, Game, GameResult, GameStatus, PieceCode, Rules, Square, WinReason,
    to_sfen,
};

use super::*;

const CAPTURE_RULES: Rules = Rules {
    royal_capture_only: true,
    exhaustion: ExhaustionRule::None,
    ..Rules::JCSA
};

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn compare_replies(game: &mut Game, scratch: &mut Vec<Move>) -> (Vec<Move>, Option<Move>) {
    let legal = game.legal_moves();
    let mover = game.position().side_to_move();
    let mut expected = None;
    for &mv in &legal {
        let (status, undo) = game.play_with_undo(mv).unwrap();
        if status
            == GameStatus::Finished(GameResult::Win {
                winner: mover,
                reason: WinReason::RoyalCapture,
            })
        {
            expected.get_or_insert(mv);
        }
        game.unplay(undo);
    }

    let generator = MoveGenerator::new(game.rules().moves);
    let actual = generate(game.position(), &generator, scratch);
    assert_eq!(actual, expected, "{}", to_sfen(game.position()));
    if expected.is_none() {
        assert_eq!(*scratch, legal, "{}", to_sfen(game.position()));
    }
    (legal, actual)
}

#[test]
fn article_8_a_legal_reply_leaving_the_king_in_check_is_retained() {
    let mut game = Game::from_position(
        CAPTURE_RULES,
        position(
            White,
            &[
                (sq(5, 7), White, King),
                (sq(8, 8), White, GoldGeneral),
                (sq(5, 4), Black, Rook),
            ],
        ),
    );
    let reply = step(sq(8, 8), sq(9, 8));
    let (legal, capture) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(capture, None);
    assert!(legal.contains(&reply));
    assert_eq!(game.play(reply), Ok(GameStatus::Ongoing));
    assert!(game.can_capture_last_royal());
}

#[test]
fn articles_12_and_14_a_lion_cannot_take_separated_royals_or_a_protected_distant_checker() {
    let (from, checker) = (sq(5, 4), sq(5, 6));
    let (king, prince) = (sq(4, 4), sq(7, 4));
    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let mut game = Game::from_position(
        CAPTURE_RULES,
        position_from_codes(
            White,
            &[
                (from, code(White, Lion)),
                (sq(6, 7), code(White, King)),
                (checker, code(Black, Lion)),
                (sq(5, 10), code(Black, Rook)),
                (king, code(Black, King)),
                (prince, PieceCode::new_promoted(Black, CrownPrince).unwrap()),
            ],
        ),
    );
    let generator = MoveGenerator::new(game.rules().moves);
    assert!(game.position().is_in_check(&generator));
    assert!(game.position().piece_control(from).contains(checker));
    // Both royals are within the lion's reach but are three squares apart.
    for royal in [king, prince] {
        assert!(
            game.position()
                .attackers_to_by(White, royal, game.position().occupied())
                .contains(from),
            "the lion must attack {royal:?}"
        );
    }
    let (legal, capture) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(capture, None);
    assert!(legal.contains(&step(from, king)));
    assert!(legal.contains(&step(from, prince)));
    assert!(!legal.contains(&step(from, checker)));
}

#[test]
fn no_opposing_royal_returns_all_legal_replies_even_with_a_capture_available() {
    let (rook, gold) = (sq(5, 7), sq(5, 5));
    let mut game = Game::from_position(
        CAPTURE_RULES,
        position(
            White,
            &[
                (sq(11, 11), White, King),
                (rook, White, Rook),
                (gold, Black, GoldGeneral),
            ],
        ),
    );

    assert!(game.position().royal_pieces(Black).is_empty());
    let (legal, capture) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(capture, None);
    assert!(legal.contains(&step(rook, gold)));
}

#[test]
fn articles_21_3_d_and_22_8_a_bare_king_capture_to_draw_remains_a_reply() {
    let bishop = sq(1, 10);
    let white_king = sq(0, 11);
    let mut game = Game::from_position(
        Rules::JCSA,
        position(
            Black,
            &[
                (sq(11, 0), Black, King),
                (sq(2, 11), Black, Bishop),
                (white_king, White, King),
            ],
        ),
    );
    assert_eq!(game.play(step(sq(2, 11), bishop)), Ok(GameStatus::Ongoing));

    let draw = step(white_king, bishop);
    let (legal, capture) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(capture, None);
    assert!(legal.contains(&draw));
    assert_eq!(
        game.play(draw),
        Ok(GameStatus::Finished(GameResult::Draw {
            reason: DrawReason::PieceExhaustion,
        }))
    );
}

#[test]
fn articles_12_15_21_sente_lion_requires_jumping_over_the_intermediate_capture() {
    let (from, lion, royal, trigger) = (sq(5, 4), sq(5, 5), sq(5, 6), sq(11, 9));
    let jump = step(from, royal);
    let double_capture = Move {
        mid: Some(lion),
        ..jump
    };
    for (sente_lion, expected) in [(None, double_capture), (Some(trigger), jump)] {
        let mut board = position(
            White,
            &[
                (from, White, Lion),
                (sq(11, 11), White, King),
                (lion, Black, Lion),
                (royal, Black, King),
                (trigger, Black, Rook),
            ],
        );
        assert!(board.piece_control(from).contains(lion));
        board.set_lion_capture(sente_lion).unwrap();
        let mut game = Game::from_position(CAPTURE_RULES, board);
        let (legal, actual) = compare_replies(&mut game, &mut Vec::new());
        assert_eq!(actual, Some(expected));
        assert_eq!(legal.contains(&double_capture), sente_lion.is_none());
    }
}

fn two_royal_game(double_capture: bool) -> Game {
    let kind = if double_capture { Lion } else { Rook };
    let code = |color, kind| PieceCode::new(color, kind).unwrap();
    let mut pieces = vec![
        (sq(5, 4), code(White, kind)),
        (sq(11, 11), code(White, King)),
        (sq(5, 5), code(Black, King)),
        (
            sq(5, 6),
            PieceCode::new_promoted(Black, CrownPrince).unwrap(),
        ),
        (sq(11, 9), code(Black, Rook)),
    ];
    if !double_capture {
        pieces.push((sq(7, 6), code(White, Rook)));
    }
    Game::from_position(CAPTURE_RULES, position_from_codes(White, &pieces))
}

#[test]
fn articles_8_20_21_two_separate_captures_do_not_win_against_two_royals() {
    let mut game = two_royal_game(false);
    let (legal, actual) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(actual, None);
    assert!(legal.contains(&step(sq(5, 4), sq(5, 5))));
    assert!(legal.contains(&step(sq(7, 6), sq(5, 6))));
}

#[test]
fn articles_8_12_21_a_double_royal_capture_wins_even_while_in_check() {
    let mut game = two_royal_game(true);
    let generator = MoveGenerator::new(game.rules().moves);
    assert!(game.position().is_in_check(&generator));
    let (_, actual) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(
        actual,
        Some(Move {
            mid: Some(sq(5, 5)),
            ..step(sq(5, 4), sq(5, 6))
        })
    );
}

#[test]
fn articles_21_22_a_non_royal_reply_that_wins_by_exhaustion_is_retained() {
    let mut game = Game::from_position(
        Rules::JCSA,
        position(
            White,
            &[
                (sq(5, 7), White, King),
                (sq(8, 4), White, Rook),
                (sq(0, 0), Black, King),
                (sq(5, 4), Black, Rook),
            ],
        ),
    );
    let reply = step(sq(8, 4), sq(5, 4));
    let (legal, capture) = compare_replies(&mut game, &mut Vec::new());
    assert_eq!(capture, None);
    assert!(legal.contains(&reply));
    assert_eq!(
        game.play(reply),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: White,
            reason: WinReason::PieceExhaustion,
        }))
    );
}

#[test]
fn staged_replies_match_all_referee_replays_during_seeded_games() {
    let mut rng = XorShift64::new(NonZeroU64::new(0x2076_bafb_142b_98ca).unwrap());
    let mut scratch = Vec::new();
    for mut game in [Game::new(Rules::JCSA), two_royal_game(false)] {
        for _ in 0..24 {
            let (legal, _) = compare_replies(&mut game, &mut scratch);
            let count = NonZeroUsize::new(legal.len()).expect("ongoing game has a legal move");
            let status = game.play(legal[rng.index(count)]).unwrap();
            if status != GameStatus::Ongoing {
                break;
            }
        }
    }
}
