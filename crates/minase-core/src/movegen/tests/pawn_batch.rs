//! 手の全件・捕獲・非捕獲生成の順序と、歩兵・仲人の境界を検査する。

use super::{
    MoveGenerator, TWO_STAGE_KINDS, generated_captures_with, generated_with, mv, rule_variants,
    search_captures::ordinary_targets_reference,
};
use crate::board::{Bitboard, Square};
use crate::movegen::CaptureCandidate;
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::{Position, PositionBuilder};
use crate::test_util::{
    bench_positions, position, position_from_codes, sampled_random_positions, sq,
};

fn generated_quiets(generator: &MoveGenerator, board: &Position) -> Vec<Move> {
    let mut quiets = Vec::new();
    generator.generate_quiets(board, &mut Vec::new(), &mut quiets);
    quiets
}

fn assert_ordinary_captures(
    generator: &MoveGenerator,
    board: &Position,
    reachable: Bitboard,
    expected: &[Move],
) {
    let allowed = board.pieces_of(board.side_to_move().opposite());
    let mut capturers = Vec::new();
    assert_eq!(
        generator.collect_ordinary_capturers(board, allowed, &mut capturers),
        reachable
    );
    let mut emitted = Vec::new();
    generator.emit_ordinary_captures(board, &capturers, allowed, &mut |c| emitted.push(c.mv));
    assert_eq!(emitted, expected);
}

fn assert_generation_subsequences(generator: &MoveGenerator, board: &Position) {
    let color = board.side_to_move();
    let enemy = board.pieces_of(color.opposite());
    let (captures, quiets): (Vec<_>, Vec<_>) = generated_with(generator, board)
        .into_iter()
        .partition(|m| m.mid.is_some() || enemy.contains(m.to));
    let public_captures = generated_captures_with(generator, board);
    assert_eq!(
        public_captures,
        captures,
        "{color:?} {:?}",
        generator.rules()
    );
    assert_eq!(
        generated_quiets(generator, board),
        quiets,
        "{color:?} {:?}",
        generator.rules()
    );

    let mut capturers = Vec::new();
    let mut emitted = Vec::new();
    for allowed in [
        enemy,
        Bitboard::from_squares(enemy.iter().step_by(2)),
        Bitboard::EMPTY,
    ] {
        capturers.clear();
        emitted.clear();
        assert_eq!(
            generator.collect_ordinary_capturers(board, allowed, &mut capturers),
            ordinary_targets_reference(board, allowed),
        );
        generator.emit_ordinary_captures(board, &capturers, allowed, &mut |c| emitted.push(c));
        let expected: Vec<_> = public_captures
            .iter()
            .filter(|m| allowed.contains(m.to))
            .filter_map(|&mv| {
                let piece = board.piece_at(mv.from).unwrap();
                (!TWO_STAGE_KINDS.contains(&piece.kind().unwrap())).then_some(CaptureCandidate {
                    mv,
                    piece,
                    captured: [None, Some(mv.to)],
                })
            })
            .collect();
        assert_eq!(
            emitted,
            expected,
            "{color:?} {:?} {allowed:?}",
            generator.rules()
        );
    }
}

#[test]
fn generation_subsequences_match_full_generation_for_all_rules_and_both_sides() {
    for rules in rule_variants() {
        let generator = MoveGenerator::new(rules);
        for board in bench_positions()
            .into_iter()
            .chain(sampled_random_positions(rules))
        {
            for color in Color::ALL {
                assert_generation_subsequences(&generator, &board.clone_with_side_to_move(color));
            }
        }
    }
}

/// 公開生成順: 駒種、起点、獅子の段階、成り選択（第12条、第18条）。
#[test]
fn articles_11_12_and_18_full_generation_preserves_documented_order() {
    use Color::{Black, White};
    use PieceKind::{Lion, Pawn};
    let (lion, east, north) = (sq(0, 0), sq(1, 0), sq(0, 1));
    let (first_pawn, second_pawn) = (sq(6, 7), sq(7, 7));
    let board = position(
        Black,
        &[
            (lion, Black, Lion),
            (east, White, Pawn),
            (north, White, Pawn),
            (second_pawn, Black, Pawn),
            (first_pawn, Black, Pawn),
            (sq(7, 8), White, Pawn),
        ],
    );
    let mut expected = vec![
        mv(first_pawn, None, sq(6, 8), false),
        mv(first_pawn, None, sq(6, 8), true),
        mv(second_pawn, None, sq(7, 8), false),
        mv(second_pawn, None, sq(7, 8), true),
    ];
    for (mid, destinations) in [
        (None, &[east, north, sq(1, 1)][..]),
        (Some(east), &[lion, sq(2, 0), north, sq(1, 1), sq(2, 1)]),
        (Some(north), &[lion, east, sq(1, 1), sq(0, 2), sq(1, 2)]),
        (None, &[sq(2, 0), sq(2, 1), sq(0, 2), sq(1, 2), sq(2, 2)]),
        (None, &[lion]),
    ] {
        expected.extend(destinations.iter().map(|&to| mv(lion, mid, to, false)));
    }
    assert_eq!(generated_with(&MoveGenerator::standard(), &board), expected);

    // 角鷹・飛鷲の前方の動きは、停止、居喰い、直接の跳び、2段階捕獲の順。
    // 飛鷲は盤端に置き、一方の前斜めだけを盤内に残す。
    for (kind, one, two) in [
        (PieceKind::HornedFalcon, sq(0, 10), sq(0, 11)),
        (PieceKind::SoaringEagle, sq(1, 10), sq(2, 11)),
    ] {
        let from = sq(0, 9);
        let enemy = PieceCode::new(White, Pawn).unwrap();
        let special = PieceCode::new_promoted(Black, kind).unwrap();
        let board = position_from_codes(Black, &[(from, special), (one, enemy), (two, enemy)]);
        let moves: Vec<_> = generated_with(&MoveGenerator::standard(), &board)
            .into_iter()
            .filter(|m| [from, one, two].contains(&m.to))
            .collect();
        assert_eq!(
            moves,
            [
                mv(from, None, one, false),
                mv(from, Some(one), from, false),
                mv(from, None, two, false),
                mv(from, Some(one), two, false),
            ],
            "{kind:?}"
        );
    }
}

/// 第7条・第9条。前進・後退の盤端、空升、自駒、相手駒を調べる。
#[test]
fn articles_7_and_9_pawn_and_go_between_respect_edges_and_occupancy() {
    let generator = MoveGenerator::standard();
    for color in Color::ALL {
        let enemy = color.opposite();
        let forward = if color == Color::Black { 1 } else { -1 };
        // 第3条6号: 敵陣は相手側の最奥4段。
        let in_zone = |rank| {
            if color == Color::Black {
                rank >= 8
            } else {
                rank <= 3
            }
        };
        let last_rank = if color == Color::Black { 11 } else { 0 };
        let blockers = [None, Some(color), Some(enemy)];
        for kind in [PieceKind::Pawn, PieceKind::GoBetween] {
            let rear_blockers = if kind == PieceKind::Pawn {
                &blockers[..1]
            } else {
                &blockers[..]
            };
            for from in Square::all() {
                for front in blockers {
                    for &rear in rear_blockers {
                        let mut pieces = vec![(from, color, kind)];
                        let mut captures = Vec::new();
                        let mut quiets = Vec::new();
                        for delta in [-1, 1] {
                            let rank = i16::from(from.rank()) + delta;
                            if !(0..12).contains(&rank)
                                || (kind == PieceKind::Pawn && delta != forward)
                            {
                                continue;
                            }
                            let to = sq(from.file(), rank as u8);
                            let occupant = if delta == forward { front } else { rear };
                            if let Some(side) = occupant {
                                pieces.push((to, side, PieceKind::Pawn));
                            }
                            let output = match occupant {
                                None => &mut quiets,
                                Some(side) if side == enemy => &mut captures,
                                Some(_) => continue,
                            };
                            output.push(mv(from, None, to, false));
                            // 第18・19条: 入陣、敵陣内外にまたがる捕獲、歩兵の最奥段。
                            let from_rank = i16::from(from.rank());
                            if (!in_zone(from_rank) && in_zone(rank))
                                || (occupant == Some(enemy)
                                    && (in_zone(from_rank) || in_zone(rank)))
                                || (kind == PieceKind::Pawn && rank == last_rank)
                            {
                                output.push(mv(from, None, to, true));
                            }
                        }
                        let board = position(color, &pieces);
                        let own_moves = |moves: Vec<Move>| {
                            moves
                                .into_iter()
                                .filter(|m| m.from == from)
                                .collect::<Vec<_>>()
                        };
                        assert_eq!(
                            own_moves(generated_captures_with(&generator, &board)),
                            captures,
                            "{color:?} {kind:?} {from:?} {front:?} {rear:?}"
                        );
                        assert_eq!(
                            own_moves(generated_quiets(&generator, &board)),
                            quiets,
                            "{color:?} {kind:?} {from:?} {front:?} {rear:?}"
                        );
                        let reachable = Bitboard::from_squares(captures.iter().map(|m| m.to));
                        assert_ordinary_captures(&generator, &board, reachable, &captures);
                    }
                }
            }
        }
    }
}

/// 第15条。歩兵の疑似利きが届いても、先獅子で保護された獅子は取れない。
#[test]
fn article_15_sente_lion_blocks_pawn_capture_but_not_pseudo_control() {
    for color in Color::ALL {
        let delta = if color == Color::Black { 1 } else { -1 };
        let from = sq(5, 5);
        let to = from.offset(0, delta).unwrap();
        let mut board = position(
            color,
            &[
                (from, color, PieceKind::Pawn),
                (to, color.opposite(), PieceKind::Lion),
                (
                    to.offset(0, delta).unwrap(),
                    color.opposite(),
                    PieceKind::Rook,
                ),
            ],
        );
        let target = Bitboard::from_square(to);
        for rules in rule_variants() {
            let generator = MoveGenerator::new(rules);
            for trigger in [None, Some(sq(0, 0))] {
                board.set_lion_capture(trigger).unwrap();
                let expected = if trigger.is_none() {
                    vec![mv(from, None, to, false)]
                } else {
                    vec![]
                };
                assert_eq!(generated_captures_with(&generator, &board), expected);
                assert_eq!(board.piece_control(from), target);
                assert_ordinary_captures(&generator, &board, target, &expected);
            }
        }
    }
}

/// 第18・19条とdeferred-pawn-last-rank-only・forced-last-rank-promotion。保留した歩兵の最奥段での選択肢は規則と捕獲で変わる。
#[test]
fn articles_18_19_and_30_pawn_last_rank_promotion_options() {
    for (text, capture, promotes) in [
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
            false,
            &[false, true][..],
        ),
        (
            "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:standard",
            false,
            &[false],
        ),
        (
            "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:standard",
            true,
            &[true],
        ),
        (
            "lion-counter:protected+promotion:zone-with-entry-delay+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:fourfold-draw+exhaustion:standard",
            false,
            &[true],
        ),
    ] {
        let rules = text.parse::<crate::Rules>().unwrap().moves;
        let generator = MoveGenerator::new(rules);
        for color in Color::ALL {
            let (from, to) = if color == Color::Black {
                (sq(5, 10), sq(5, 11))
            } else {
                (sq(5, 1), sq(5, 0))
            };
            let mut builder = PositionBuilder::new(color);
            builder
                .put(from, PieceCode::new(color, PieceKind::Pawn).unwrap())
                .unwrap();
            builder.mark_promotion_deferred(from).unwrap();
            if capture {
                builder
                    .put(
                        to,
                        PieceCode::new(color.opposite(), PieceKind::Pawn).unwrap(),
                    )
                    .unwrap();
            }
            let board = builder.finish().unwrap();
            let expected: Vec<_> = promotes.iter().map(|&p| mv(from, None, to, p)).collect();
            let captures = generated_captures_with(&generator, &board);
            let quiets = generated_quiets(&generator, &board);
            let (reachable, ordinary) = if capture {
                (Bitboard::from_square(to), expected.as_slice())
            } else {
                (Bitboard::EMPTY, &[][..])
            };
            assert_ordinary_captures(&generator, &board, reachable, ordinary);
            if capture {
                assert_eq!(captures, expected, "{text} {color:?}");
                assert!(quiets.is_empty(), "{text} {color:?}");
            } else {
                assert_eq!(quiets, expected, "{text} {color:?}");
                assert!(captures.is_empty(), "{text} {color:?}");
            }
        }
    }
}
