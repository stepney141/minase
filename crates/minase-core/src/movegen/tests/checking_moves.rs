use super::{generated_with, mv};
use crate::piece::{
    Color::{self, Black, White},
    PieceCode,
    PieceKind::{self, *},
};
use crate::test_util::{position, position_from_codes, sq};
use crate::{
    Game, Move, MoveGenerator, MoveRules, Position, Rules, Square,
    rng::{XorShift64, derive_seed},
};
use std::num::NonZeroUsize;

fn assert_matches_reference(
    generator: &MoveGenerator,
    board: &Position,
    legal: &[Move],
    scratch: &mut Vec<Move>,
    actual: &mut Vec<Move>,
) {
    let royals = board.royal_pieces(board.side_to_move().opposite());
    let expected: Vec<_> = legal
        .iter()
        .copied()
        .filter(|&candidate| {
            let captured = board.captured_squares(candidate);
            (!royals.is_empty()
                && royals
                    .into_iter()
                    .all(|royal| captured.contains(&Some(royal))))
                || board.gives_check(generator, candidate)
        })
        .collect();
    // Exercise appending without letting the existing prefix enter the filter.
    let prefix = mv(sq(0, 0), None, sq(0, 1), false);
    actual.clear();
    actual.push(prefix);
    generator.generate_checking_moves(board, scratch, actual);
    assert_eq!(actual[0], prefix);
    assert_eq!(&actual[1..], expected, "{board:?}");
}

fn assert_checking_moves(generator: &MoveGenerator, board: &Position, cases: &[(Move, bool)]) {
    let legal = generated_with(generator, board);
    let mut actual = Vec::new();
    assert_matches_reference(generator, board, &legal, &mut Vec::new(), &mut actual);
    for &(candidate, expected) in cases {
        assert_eq!(
            actual[1..].contains(&candidate),
            expected,
            "{candidate:?} in {board:?}"
        );
    }
}

#[test]
fn article_8_existing_check_keeps_unrelated_moves_and_last_royal_capture() {
    let generator = MoveGenerator::standard();
    let board = position(
        Black,
        &[
            (sq(0, 1), Black, Pawn),
            (sq(5, 2), Black, Rook),
            (sq(5, 8), White, King),
        ],
    );
    assert_checking_moves(
        &generator,
        &board,
        &[
            (mv(sq(0, 1), None, sq(0, 2), false), true),
            (mv(sq(5, 2), None, sq(5, 8), false), true),
            (mv(sq(5, 2), None, sq(6, 2), false), false),
        ],
    );
}

#[test]
fn articles_8_7_and_21_two_royals_require_a_double_capture_or_check() {
    let generator = MoveGenerator::standard();
    let king = sq(5, 8);
    let prince = sq(5, 9);
    let lion = sq(4, 8);
    let board = position_from_codes(
        Black,
        &[
            (sq(0, 1), PieceCode::new(Black, Pawn).unwrap()),
            (lion, PieceCode::new(Black, Lion).unwrap()),
            (king, PieceCode::new(White, King).unwrap()),
            (prince, PieceCode::new_promoted(White, CrownPrince).unwrap()),
        ],
    );
    assert_checking_moves(
        &generator,
        &board,
        &[
            (mv(sq(0, 1), None, sq(0, 2), false), true),
            (mv(lion, Some(king), prince, false), true),
            (mv(lion, None, sq(2, 8), false), false),
        ],
    );
}

#[test]
fn article_8_capturing_two_of_three_royals_can_leave_the_third_in_check() {
    let (from, mid, to) = (sq(4, 6), sq(4, 7), sq(5, 7));
    let board = position_from_codes(
        Black,
        &[
            (from, PieceCode::new(Black, Lion).unwrap()),
            (mid, PieceCode::new(White, King).unwrap()),
            (to, PieceCode::new(White, King).unwrap()),
            (
                sq(6, 8),
                PieceCode::new_promoted(White, CrownPrince).unwrap(),
            ),
        ],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(from, Some(mid), to, false), true),
            (mv(from, None, sq(3, 6), false), false),
        ],
    );
}

#[test]
fn article_8_no_royal_yields_no_checking_moves() {
    let board = position(Black, &[(sq(4, 4), Black, Pawn), (sq(4, 5), White, Pawn)]);
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[(mv(sq(4, 4), None, sq(4, 5), false), false)],
    );
}

#[test]
fn article_8_discovered_check_can_end_outside_the_royals_dependencies() {
    let board = position(
        Black,
        &[
            (sq(5, 1), Black, Rook),
            (sq(5, 4), Black, SideMover),
            (sq(5, 8), White, King),
        ],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(sq(5, 4), None, sq(6, 4), false), true),
            (mv(sq(5, 4), None, sq(5, 5), false), false),
        ],
    );
}

#[test]
fn article_8_ordinary_slider_can_enter_the_royals_dependencies() {
    let board = position(Black, &[(sq(1, 3), Black, Rook), (sq(5, 8), White, King)]);
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[(mv(sq(1, 3), None, sq(1, 8), false), true)],
    );
}

fn assert_lance_promotion_check(mover: Color, from: Square, to: Square, royal: Square) {
    // The origin is outside both the royal's rays and its 5-by-5 neighborhood.
    // Only the lance's forward ray crosses those dependencies.
    let board = position(
        mover,
        &[(from, mover, Lance), (royal, mover.opposite(), King)],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(from, None, to, true), true),
            (mv(from, None, to, false), false),
        ],
    );
}

#[test]
fn articles_8_and_9_black_lance_can_enter_the_dependencies_by_promoting() {
    assert_lance_promotion_check(Black, sq(2, 7), sq(2, 8), sq(5, 11));
}

#[test]
fn articles_8_and_9_white_lance_can_enter_the_dependencies_by_promoting() {
    assert_lance_promotion_check(White, sq(2, 4), sq(2, 3), sq(5, 0));
}

#[test]
fn article_8_single_step_blockers_can_move_out_of_the_royals_dependencies() {
    let from = sq(5, 4);
    for (kind, backward_is_legal) in [(Pawn, false), (GoBetween, true)] {
        let board = position(
            Black,
            &[
                (sq(2, 4), Black, Rook),
                (from, Black, kind),
                (sq(10, 4), White, King),
            ],
        );
        assert_checking_moves(
            &MoveGenerator::standard(),
            &board,
            &[
                (mv(from, None, sq(5, 5), false), true),
                (mv(from, None, sq(5, 3), false), backward_is_legal),
            ],
        );
    }
}

fn assert_mid_only_igui(
    piece: PieceCode,
    slider: PieceKind,
    slider_square: Square,
    from: Square,
    mid: Square,
    royal: Square,
) {
    // Only the capture square is near or aligned with the royal. The mover does not relocate.
    let board = position_from_codes(
        Black,
        &[
            (from, piece),
            (slider_square, PieceCode::new(Black, slider).unwrap()),
            (mid, PieceCode::new(White, Pawn).unwrap()),
            (royal, PieceCode::new(White, King).unwrap()),
        ],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[(mv(from, Some(mid), from, false), true)],
    );
}

#[test]
fn article_12_8_igui_lion_checks_via_mid_only() {
    assert_mid_only_igui(
        PieceCode::new(Black, Lion).unwrap(),
        Rook,
        sq(5, 1),
        sq(4, 3),
        sq(5, 4),
        sq(5, 8),
    );
}

#[test]
fn article_11_5_igui_falcon_checks_via_mid_only() {
    assert_mid_only_igui(
        PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
        Bishop,
        sq(1, 1),
        sq(4, 3),
        sq(4, 4),
        sq(8, 8),
    );
}

#[test]
fn article_11_5_igui_eagle_checks_via_mid_only() {
    assert_mid_only_igui(
        PieceCode::new_promoted(Black, SoaringEagle).unwrap(),
        Rook,
        sq(5, 1),
        sq(4, 3),
        sq(5, 4),
        sq(5, 8),
    );
}

fn assert_jump_and_double_capture(
    piece: PieceCode,
    from: Square,
    mid: Square,
    to: Square,
    royal: Square,
) {
    let board = position_from_codes(
        Black,
        &[
            (from, piece),
            (mid, PieceCode::new(White, Pawn).unwrap()),
            (to, PieceCode::new(White, Pawn).unwrap()),
            (royal, PieceCode::new(White, King).unwrap()),
        ],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(from, None, to, false), true),
            (mv(from, Some(mid), to, false), true),
        ],
    );
}

#[test]
fn article_12_jump_and_double_capture_lion_checks_via_destination() {
    assert_jump_and_double_capture(
        PieceCode::new(Black, Lion).unwrap(),
        sq(2, 6),
        sq(3, 5),
        sq(4, 6),
        sq(5, 8),
    );
}

#[test]
fn article_11_jump_and_double_capture_falcon_checks_via_destination() {
    assert_jump_and_double_capture(
        PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
        sq(4, 4),
        sq(4, 5),
        sq(4, 6),
        sq(6, 8),
    );
}

#[test]
fn article_11_jump_and_double_capture_eagle_checks_via_destination() {
    assert_jump_and_double_capture(
        PieceCode::new_promoted(Black, SoaringEagle).unwrap(),
        sq(2, 4),
        sq(3, 5),
        sq(4, 6),
        sq(4, 9),
    );
}

#[test]
fn articles_11_and_12_first_steps_can_enter_the_dependencies() {
    let generator = MoveGenerator::standard();
    for (piece, from, to, royal) in [
        (
            PieceCode::new(Black, Lion).unwrap(),
            sq(3, 5),
            sq(4, 6),
            sq(5, 8),
        ),
        (
            PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
            sq(4, 5),
            sq(4, 6),
            sq(6, 8),
        ),
        (
            PieceCode::new_promoted(Black, SoaringEagle).unwrap(),
            sq(3, 5),
            sq(4, 6),
            sq(4, 9),
        ),
    ] {
        let board = position_from_codes(
            Black,
            &[(from, piece), (royal, PieceCode::new(White, King).unwrap())],
        );
        assert_checking_moves(&generator, &board, &[(mv(from, None, to, false), true)]);
    }
}

#[test]
fn articles_8_11_6_and_12_9_jitto_preserves_check_but_does_not_create_it() {
    let generator = MoveGenerator::standard();
    let lion = PieceCode::new(Black, Lion).unwrap();
    let falcon = PieceCode::new_promoted(Black, HornedFalcon).unwrap();
    let eagle = PieceCode::new_promoted(Black, SoaringEagle).unwrap();
    let royal = sq(5, 8);
    for (piece, from, expected) in [
        (lion, sq(0, 2), true),
        (falcon, sq(0, 2), true),
        (eagle, sq(0, 2), true),
        (lion, sq(5, 4), false),
    ] {
        let board = position_from_codes(
            Black,
            &[
                (from, piece),
                (sq(5, 2), PieceCode::new(Black, Rook).unwrap()),
                (royal, PieceCode::new(White, King).unwrap()),
            ],
        );
        assert_checking_moves(
            &generator,
            &board,
            &[(mv(from, None, from, false), expected)],
        );
    }
}

#[test]
fn articles_9_and_18_only_the_promoted_pawn_checks_sideways() {
    let (from, to) = (sq(4, 7), sq(4, 8));
    let board = position(Black, &[(from, Black, Pawn), (sq(5, 8), White, King)]);
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(from, None, to, false), false),
            (mv(from, None, to, true), true),
        ],
    );
}

#[test]
fn articles_9_and_18_only_the_unpromoted_phoenix_checks_through_a_blocker() {
    let (from, to) = (sq(4, 7), sq(4, 8));
    let board = position(
        Black,
        &[
            (from, Black, Phoenix),
            (sq(5, 9), White, Pawn),
            (sq(6, 10), White, King),
        ],
    );
    assert_checking_moves(
        &MoveGenerator::standard(),
        &board,
        &[
            (mv(from, None, to, false), true),
            (mv(from, None, to, true), false),
        ],
    );
}

#[test]
fn article_30_p5_deferred_pawn_cannot_promote_to_give_check_on_capture() {
    let (from, to) = (sq(5, 8), sq(5, 9));
    for p5 in [false, true] {
        let rules = MoveRules {
            p5,
            ..MoveRules::standard()
        };
        let mut board = position(
            Black,
            &[
                (sq(5, 7), Black, Pawn),
                (to, White, Pawn),
                (sq(6, 10), White, King),
            ],
        );
        board.make_move_unchecked(mv(sq(5, 7), None, from, false), rules);
        board.make_move_unchecked(mv(sq(6, 10), None, sq(6, 9), false), rules);
        assert_checking_moves(
            &MoveGenerator::new(rules),
            &board,
            &[
                (mv(from, None, to, false), false),
                (mv(from, None, to, true), !p5),
            ],
        );
    }
}

#[test]
fn article_14_1_adjacent_lion_may_capture_a_footed_lion_to_check() {
    let to = sq(4, 7);
    for (from, expected) in [(sq(3, 5), false), (sq(3, 6), true)] {
        let board = position(
            Black,
            &[
                (from, Black, Lion),
                (to, White, Lion),
                (sq(4, 8), White, Pawn),
                (sq(5, 9), White, King),
            ],
        );
        assert_checking_moves(
            &MoveGenerator::standard(),
            &board,
            &[(mv(from, None, to, false), expected)],
        );
    }
}

#[test]
fn article_16_only_a_valuable_first_capture_allows_tsukegui_to_check() {
    let (from, mid, to) = (sq(3, 5), sq(3, 6), sq(4, 7));
    for (first, expected) in [(Pawn, false), (GoldGeneral, true)] {
        let board = position(
            Black,
            &[
                (from, Black, Lion),
                (mid, White, first),
                (to, White, Lion),
                (sq(4, 8), White, Pawn),
                (sq(5, 9), White, King),
            ],
        );
        assert_checking_moves(
            &MoveGenerator::standard(),
            &board,
            &[(mv(from, Some(mid), to, false), expected)],
        );
    }
}

#[test]
fn article_15_prior_lion_capture_protects_only_the_footed_lion_from_checking_capture() {
    let (from, to) = (sq(3, 6), sq(4, 7));
    let generator = MoveGenerator::standard();
    for footed in [false, true] {
        let mut pieces = vec![
            (from, Black, Lion),
            (to, White, Lion),
            (sq(5, 9), White, King),
            (sq(9, 1), White, Rook),
            (sq(9, 4), Black, Lion),
        ];
        if footed {
            pieces.push((sq(4, 8), White, Pawn));
        }
        let mut board = position(White, &pieces);
        board.make_move_unchecked(mv(sq(9, 1), None, sq(9, 4), false), generator.rules());
        assert_checking_moves(&generator, &board, &[(mv(from, None, to, false), !footed)]);
    }
}

#[test]
fn checking_move_sequence_matches_the_reference_at_every_random_game_ply() {
    let mut scratch = Vec::new();
    let mut actual = Vec::new();
    let mut nonempty_restricted_positions = 0;
    for rules in [Rules::JCSA, Rules::LISHOGI] {
        let generator = MoveGenerator::new(rules.moves);
        for seed in [41, 79] {
            let mut game = Game::new(rules);
            let mut rng = XorShift64::new(derive_seed(seed, 0));
            for _ in 0..128 {
                let board = game.position();
                assert_matches_reference(
                    &generator,
                    board,
                    &generated_with(&generator, board),
                    &mut scratch,
                    &mut actual,
                );
                let mover = board.side_to_move();
                let royals = board.royal_pieces(mover.opposite());
                if !actual[1..].is_empty()
                    && royals.popcount() == 1
                    && board
                        .attackers_to_by(mover, royals.lsb().unwrap(), board.occupied())
                        .is_empty()
                {
                    nonempty_restricted_positions += 1;
                }
                if game.result().is_some() {
                    break;
                }
                let legal = game.legal_moves();
                let index = rng.index(NonZeroUsize::new(legal.len()).unwrap());
                game.play(legal[index]).unwrap();
            }
        }
    }
    assert!(
        nonempty_restricted_positions > 0,
        "no new checks tested in single-royal positions"
    );
}
