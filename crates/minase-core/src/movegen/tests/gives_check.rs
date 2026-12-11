//! `Position::gives_check`の契約テスト。

use super::{generated_with, mv, rule_variants};
use crate::Bitboard;
use crate::board::Square;
use crate::movegen::CheckContext;
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::Position;
use crate::test_util::{
    bench_positions, position, position_from_codes, reflect_ranks_and_swap_colors,
    sampled_random_positions, sq,
};

fn piece(color: Color, kind: PieceKind) -> PieceCode {
    PieceCode::new(color, kind).expect("fixture uses an unpromoted-capable kind")
}

fn promoted(color: Color, kind: PieceKind) -> PieceCode {
    PieceCode::new_promoted(color, kind).expect("fixture uses a promoted-only kind")
}

fn assert_generated_check(
    position: &Position,
    generator: &MoveGenerator,
    mv: Move,
    expected: bool,
) {
    assert_check_sequence(position, generator, [(mv, expected)]);
}

fn assert_check_sequence(
    position: &Position,
    generator: &MoveGenerator,
    candidates: impl IntoIterator<Item = (Move, bool)>,
) {
    let legal = generated_with(generator, position);
    let before = position.clone();
    let mut context = CheckContext::default();
    for (mv, expected) in candidates {
        assert!(legal.contains(&mv), "test move must be legal: {mv:?}");
        assert_eq!(
            context.gives_check(position, generator, mv),
            expected,
            "mv={mv:?}"
        );
        assert_eq!(position.gives_check(generator, mv), expected, "mv={mv:?}");
        assert_eq!(
            position, &before,
            "gives_check must not change the position"
        );
        let mut after = position.clone();
        after.make_move_unchecked(mv, generator.rules());
        assert_eq!(after.is_in_check(generator), expected, "mv={mv:?}");
    }
}

/// 着手後に全残存王駒を取れるかと、角鷹・飛鷲で王駒2枚を取れるかを返す。
fn gives_check_reference(position: &Position, generator: &MoveGenerator, mv: Move) -> (bool, bool) {
    let mover = position.side_to_move();
    let opponent = mover.opposite();
    let mut after = position.clone();
    after.make_move_unchecked(mv, generator.rules());
    let remaining_royals = after.royal_pieces(opponent);
    if remaining_royals.is_empty() {
        return (false, false);
    }

    let checking_position = after.clone_with_side_to_move(mover);
    let two_royals = remaining_royals.popcount() == 2;
    let mut gives_check = false;
    for candidate in generated_with(generator, &checking_position) {
        let captured = checking_position.captured_squares(candidate);
        if remaining_royals
            .into_iter()
            .all(|royal| captured.contains(&Some(royal)))
        {
            gives_check = true;
            if !two_royals {
                break;
            }
            if matches!(
                checking_position
                    .piece_at(candidate.from)
                    .and_then(PieceCode::kind),
                Some(PieceKind::HornedFalcon | PieceKind::SoaringEagle)
            ) {
                return (true, true);
            }
        }
    }
    (gives_check, false)
}

fn gives_check_edge_positions() -> [Position; 5] {
    use Color::{Black, White};
    use PieceKind::{CrownPrince, HornedFalcon, King, Kirin, Lion, Pawn, SoaringEagle};

    [
        // 居喰いと獅子の2枚取り。
        position(
            Black,
            &[
                (sq(0, 0), Black, King),
                (sq(5, 5), Black, Lion),
                (sq(5, 6), White, Pawn),
                (sq(6, 6), White, Pawn),
                (sq(11, 11), White, King),
            ],
        ),
        // 角鷹の2段階移動。
        position_from_codes(
            Black,
            &[
                (sq(0, 0), piece(Black, King)),
                (sq(5, 4), promoted(Black, HornedFalcon)),
                (sq(5, 5), piece(White, Pawn)),
                (sq(5, 6), piece(White, Pawn)),
                (sq(11, 11), piece(White, King)),
            ],
        ),
        // 飛鷲の2段階移動。
        position_from_codes(
            Black,
            &[
                (sq(0, 0), piece(Black, King)),
                (sq(5, 4), promoted(Black, SoaringEagle)),
                (sq(4, 5), piece(White, Pawn)),
                (sq(3, 6), piece(White, Pawn)),
                (sq(11, 11), piece(White, King)),
            ],
        ),
        // 捕獲と同時に成れる麒麟。
        position(
            Black,
            &[
                (sq(0, 0), Black, King),
                (sq(5, 7), Black, Kirin),
                (sq(5, 9), White, Pawn),
                (sq(11, 11), White, King),
            ],
        ),
        // 歩兵を取った角鷹が、次の2段階移動で王将と太子の両方を取れる。
        position_from_codes(
            Black,
            &[
                (sq(0, 0), piece(Black, King)),
                (sq(5, 4), promoted(Black, HornedFalcon)),
                (sq(4, 4), piece(White, Pawn)),
                (sq(4, 5), piece(White, King)),
                (sq(4, 6), promoted(White, CrownPrince)),
            ],
        ),
    ]
}

#[test]
fn article_8_gives_check_matches_post_move_legal_capture_reference() {
    let mut compared = 0_usize;
    let mut checks = 0_usize;
    let standard = MoveGenerator::standard().rules();
    let (mut igui, mut lion, mut falcon, mut eagle, mut promotion, mut two_royals) =
        (false, false, false, false, false, false);

    for rules in rule_variants() {
        let generator = MoveGenerator::new(rules);
        let positions = bench_positions()
            .into_iter()
            .chain(sampled_random_positions(rules))
            .chain(
                (rules == standard)
                    .then(gives_check_edge_positions)
                    .into_iter()
                    .flatten(),
            );
        for position in positions {
            let before = position.clone();
            let mut context = CheckContext::default();
            for mv in generated_with(&generator, &position) {
                let (expected, two_royal_check) = gives_check_reference(&position, &generator, mv);
                let actual = context.gives_check(&position, &generator, mv);
                assert_eq!(position.gives_check(&generator, mv), expected);
                assert_eq!(actual, expected, "rules={rules:?}, mv={mv:?}");
                assert_eq!(position, before, "gives_check must not change the position");
                if rules == standard && position.captured_squares(mv).iter().any(Option::is_some) {
                    let kind = position.piece_at(mv.from).and_then(PieceCode::kind);
                    igui |= mv.from == mv.to;
                    lion |= mv.mid.is_some() && kind == Some(PieceKind::Lion);
                    falcon |= mv.mid.is_some() && kind == Some(PieceKind::HornedFalcon);
                    eagle |= mv.mid.is_some() && kind == Some(PieceKind::SoaringEagle);
                    promotion |= mv.promote;
                    two_royals |= two_royal_check;
                }
                let mut after = position.clone();
                after.make_move_unchecked(mv, generator.rules());
                assert_eq!(after.is_in_check(&generator), expected);
                compared += 1;
                checks += usize::from(actual);
            }
        }
    }

    eprintln!("gives_check reference comparison: moves={compared}, checks={checks}");
    assert!(
        checks > 0,
        "the reference comparison must include checking moves"
    );
    assert!(igui, "居喰いを照合する");
    assert!(lion, "獅子の2段階捕獲を照合する");
    assert!(falcon, "角鷹の2段階捕獲を照合する");
    assert!(eagle, "飛鷲の2段階捕獲を照合する");
    assert!(promotion, "成る捕獲手を照合する");
    assert!(two_royals, "角鷹または飛鷲が王駒2枚を取れる王手を照合する");
}

#[test]
fn article_8_current_check_requires_capture_of_all_royals() {
    use Color::{Black, White};
    use PieceKind::{CrownPrince, King, Lion, Rook};
    for rules in [crate::Rules::JCSA, crate::Rules::LISHOGI] {
        let generator = MoveGenerator::new(rules.moves);
        for (pieces, expected) in [
            (vec![(sq(5, 5), Black, King), (sq(5, 2), White, Rook)], true),
            (
                vec![
                    (sq(5, 5), Black, King),
                    (sq(7, 5), Black, CrownPrince),
                    (sq(5, 2), White, Rook),
                ],
                false,
            ),
            (
                vec![
                    (sq(5, 5), Black, King),
                    (sq(6, 5), Black, CrownPrince),
                    (sq(5, 4), White, Lion),
                ],
                true,
            ),
            (
                vec![
                    (sq(5, 5), Black, King),
                    (sq(6, 5), Black, CrownPrince),
                    (sq(5, 2), White, Rook),
                    (sq(6, 2), White, Rook),
                ],
                false,
            ),
            (
                vec![(sq(5, 5), Black, Rook), (sq(5, 2), White, Rook)],
                false,
            ),
            (
                vec![
                    (sq(5, 5), Black, King),
                    (sq(6, 5), Black, CrownPrince),
                    (sq(7, 5), Black, King),
                    (sq(5, 4), White, Lion),
                ],
                false,
            ),
        ] {
            let codes = pieces
                .into_iter()
                .map(|(square, color, kind)| {
                    (
                        square,
                        if kind == CrownPrince {
                            promoted(color, kind)
                        } else {
                            piece(color, kind)
                        },
                    )
                })
                .collect::<Vec<_>>();
            let board = position_from_codes(Black, &codes);
            let before = board.clone();
            assert_eq!(
                board.is_in_check(&generator),
                expected,
                "rules={rules:?}, board={board:?}"
            );
            assert_eq!(board, before);
            assert_eq!(
                reflect_ranks_and_swap_colors(&board).is_in_check(&generator),
                expected
            );
        }
    }
}

#[test]
fn article_8_moved_piece_gives_direct_check() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(3, 4), Color::Black, PieceKind::Rook),
            (sq(5, 8), Color::White, PieceKind::King),
        ],
    );
    assert!(
        !board
            .clone_with_side_to_move(Color::White)
            .is_in_check(&generator)
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(3, 4), None, sq(5, 4), false),
        true,
    );
}

#[test]
fn article_8_moving_a_blocker_out_of_line_gives_discovered_check() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 2), Color::Black, PieceKind::Rook),
            (sq(5, 4), Color::Black, PieceKind::SideMover),
            (sq(5, 8), Color::White, PieceKind::King),
        ],
    );

    assert_check_sequence(
        &board,
        &generator,
        [
            (mv(sq(0, 0), None, sq(1, 0), false), false),
            (mv(sq(5, 4), None, sq(6, 4), false), true),
        ],
    );
}

#[test]
fn article_8_attacking_slider_can_move_along_the_same_line() {
    let generator = MoveGenerator::standard();
    for (from, to) in [(sq(5, 5), sq(5, 3)), (sq(5, 2), sq(5, 4))] {
        let board = position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (from, Color::Black, PieceKind::Rook),
                (sq(5, 8), Color::White, PieceKind::King),
            ],
        );
        assert_generated_check(&board, &generator, mv(from, None, to, false), true);
    }
}

#[test]
fn articles_8_and_9_promotion_uses_the_promoted_piece_control() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 7), Color::Black, PieceKind::Kirin),
            (sq(6, 9), Color::White, PieceKind::King),
        ],
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(5, 7), None, sq(5, 9), false),
        false,
    );
    assert_generated_check(&board, &generator, mv(sq(5, 7), None, sq(5, 9), true), true);
}

#[test]
fn article_8_king_and_crown_prince_can_give_check() {
    let generator = MoveGenerator::standard();
    for moving_piece in [
        piece(Color::Black, PieceKind::King),
        promoted(Color::Black, PieceKind::CrownPrince),
    ] {
        let board = position_from_codes(
            Color::Black,
            &[
                (sq(4, 4), moving_piece),
                (sq(6, 6), piece(Color::White, PieceKind::King)),
            ],
        );
        assert_generated_check(
            &board,
            &generator,
            mv(sq(4, 4), None, sq(5, 5), false),
            true,
        );
    }
}

#[test]
fn articles_8_11_3_12_4_mid_capture_can_open_a_slider_check() {
    let generator = MoveGenerator::standard();

    let lion = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 1), piece(Color::Black, PieceKind::Rook)),
            (sq(4, 3), piece(Color::Black, PieceKind::Lion)),
            (sq(5, 4), piece(Color::White, PieceKind::Pawn)),
            (sq(5, 8), piece(Color::White, PieceKind::King)),
        ],
    );
    assert_check_sequence(
        &lion,
        &generator,
        [
            (mv(sq(0, 0), None, sq(1, 0), false), false),
            (mv(sq(4, 3), Some(sq(5, 4)), sq(4, 5), false), true),
        ],
    );

    let falcon = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(2, 2), piece(Color::Black, PieceKind::Bishop)),
            (sq(5, 4), promoted(Color::Black, PieceKind::HornedFalcon)),
            (sq(5, 5), piece(Color::White, PieceKind::Pawn)),
            (sq(8, 8), piece(Color::White, PieceKind::King)),
        ],
    );
    assert_check_sequence(
        &falcon,
        &generator,
        [
            (mv(sq(0, 0), None, sq(1, 0), false), false),
            (mv(sq(5, 4), Some(sq(5, 5)), sq(5, 6), false), true),
        ],
    );
}

#[test]
fn article_8_7_two_royal_check_requires_adjacent_royals() {
    let generator = MoveGenerator::standard();

    let nonadjacent = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(6, 5), piece(Color::Black, PieceKind::Lion)),
            (sq(5, 7), piece(Color::White, PieceKind::King)),
            (sq(7, 7), promoted(Color::White, PieceKind::CrownPrince)),
        ],
    );
    assert_generated_check(
        &nonadjacent,
        &generator,
        mv(sq(6, 5), None, sq(6, 6), false),
        false,
    );

    let adjacent = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 5), piece(Color::Black, PieceKind::Lion)),
            (sq(5, 7), piece(Color::White, PieceKind::King)),
            (sq(6, 7), promoted(Color::White, PieceKind::CrownPrince)),
        ],
    );
    assert_generated_check(
        &adjacent,
        &generator,
        mv(sq(5, 5), None, sq(5, 6), false),
        true,
    );
}

#[test]
fn article_8_capturing_one_royal_and_attacking_the_other_is_check() {
    let generator = MoveGenerator::standard();
    let board = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 2), piece(Color::Black, PieceKind::Rook)),
            (sq(5, 5), promoted(Color::White, PieceKind::CrownPrince)),
            (sq(5, 8), piece(Color::White, PieceKind::King)),
        ],
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(5, 2), None, sq(5, 5), false),
        true,
    );
}

#[test]
fn article_8_capturing_one_royal_without_attacking_the_other_is_not_check() {
    let generator = MoveGenerator::standard();
    let board = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 2), piece(Color::Black, PieceKind::Rook)),
            (sq(5, 5), promoted(Color::White, PieceKind::CrownPrince)),
            (sq(6, 8), piece(Color::White, PieceKind::King)),
        ],
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(5, 2), None, sq(5, 5), false),
        false,
    );
}

fn reflect_rank(square: Square) -> Square {
    sq(square.file(), 11 - square.rank())
}

fn reflect_move(mv: Move) -> Move {
    Move {
        from: reflect_rank(mv.from),
        mid: mv.mid.map(reflect_rank),
        to: reflect_rank(mv.to),
        promote: mv.promote,
    }
}

#[test]
fn article_8_directional_control_is_correct_for_both_colors() {
    let generator = MoveGenerator::standard();
    let black = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 4), Color::Black, PieceKind::Pawn),
            (sq(5, 6), Color::White, PieceKind::King),
        ],
    );
    let black_move = mv(sq(5, 4), None, sq(5, 5), false);
    assert_generated_check(&black, &generator, black_move, true);

    let white = reflect_ranks_and_swap_colors(&black);
    assert_generated_check(&white, &generator, reflect_move(black_move), true);
}

#[test]
fn articles_8_and_21_capturing_the_last_royal_is_not_check() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 2), Color::Black, PieceKind::Rook),
            (sq(5, 5), Color::White, PieceKind::King),
        ],
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(5, 2), None, sq(5, 5), false),
        false,
    );
}

#[test]
fn article_8_a_move_cannot_check_three_royals_at_once() {
    let generator = MoveGenerator::standard();
    let board = position_from_codes(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 5), piece(Color::Black, PieceKind::Lion)),
            (sq(4, 7), piece(Color::White, PieceKind::King)),
            (sq(5, 7), piece(Color::White, PieceKind::King)),
            (sq(6, 7), promoted(Color::White, PieceKind::CrownPrince)),
        ],
    );

    assert_generated_check(
        &board,
        &generator,
        mv(sq(5, 5), None, sq(5, 6), false),
        false,
    );
}

/// 同じ局面で利きを共有しても、到達升が遮蔽する手には現在の占有の判定を流用しない。
#[test]
fn article_8_check_context_distinguishes_unrelated_moves_from_blockers() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 2), Color::Black, PieceKind::Rook),
            (sq(4, 4), Color::Black, PieceKind::SideMover),
            (sq(5, 8), Color::White, PieceKind::King),
        ],
    );
    let candidates = [(sq(3, 4), true), (sq(5, 4), false), (sq(2, 4), true)];
    assert_check_sequence(
        &board,
        &generator,
        candidates.map(|(to, expected)| (mv(sq(4, 4), None, to, false), expected)),
    );
}

/// 第12条の獅子の跳びには、8方向の線に載らない2升先も含まれる。
#[test]
fn article_12_check_context_tracks_lion_jumps_outside_the_rays() {
    let generator = MoveGenerator::standard();
    let royal = sq(5, 8);
    let inside = sq(4, 6);
    let outside = sq(3, 5);
    for (from, to, gives_check) in [(inside, outside, false), (outside, inside, true)] {
        let board = position(
            Color::Black,
            &[
                (from, Color::Black, PieceKind::Lion),
                (royal, Color::White, PieceKind::King),
            ],
        );
        assert_eq!(board.piece_control(from).contains(royal), !gives_check);
        assert_check_sequence(
            &board,
            &generator,
            [
                (mv(from, None, from, false), !gives_check),
                (mv(from, None, to, false), gives_check),
            ],
        );
    }
}

/// 逆引きの契約から、依存範囲外の占有を反転しても攻撃駒の集合は同じである。
#[test]
fn attackers_are_unchanged_outside_rays_and_lion_reach() {
    for board in bench_positions()
        .into_iter()
        .chain(sampled_random_positions(crate::rules::MoveRules::standard()))
    {
        for royal in Square::all() {
            let outside = Bitboard::from_squares(Square::all().filter(|square| {
                let df = square.file().abs_diff(royal.file());
                let dr = square.rank().abs_diff(royal.rank());
                df != 0 && dr != 0 && df != dr && df.max(dr) > 2
            }));
            for color in Color::ALL {
                let occupied = board.occupied();
                assert_eq!(
                    board.attackers_to_by(color, royal, occupied),
                    board.attackers_to_by(color, royal, occupied ^ outside)
                );
            }
        }
    }
}

#[test]
fn article_8_current_check_matches_every_move_of_random_games_in_both_rules() {
    use crate::{
        Game, Rules,
        rng::{XorShift64, derive_seed},
    };
    for rules in [Rules::JCSA, Rules::LISHOGI] {
        let generator = MoveGenerator::new(rules.moves);
        for seed in [41, 79] {
            let mut game = Game::new(rules);
            let mut rng = XorShift64::new(derive_seed(seed, 0));
            for _ in 0..64 {
                if game.result().is_some() {
                    break;
                }
                let moves = game.legal_moves();
                for &mv in &moves {
                    let expected = game.position().gives_check(&generator, mv);
                    let mut after = game.position().clone();
                    after.make_move_unchecked(mv, rules.moves);
                    assert_eq!(after.is_in_check(&generator), expected, "{rules:?} {mv:?}");
                }
                let index = rng.index(std::num::NonZeroUsize::new(moves.len()).unwrap());
                game.play(moves[index]).unwrap();
            }
        }
    }
}
