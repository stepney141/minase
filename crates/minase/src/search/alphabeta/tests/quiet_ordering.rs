//! 静かな手の並べ替えと、価値の低い駒による脅威の扱いを検査する。

use super::*;
use crate::search::alphabeta::ordering::{
    DirectCheckSquares, LesserPieceThreats, QuietOrderingCoefficients, QuietOrderingInput,
    continuation_index, lesser_threat_delta, qualifies_for_check_bonus, quiet_ordering_value,
};
use minase_core::Bitboard;

fn kind_before_move(position: &Position, mv: Move) -> PieceKind {
    position
        .piece_at(mv.from)
        .and_then(PieceCode::kind)
        .expect("test move origin must contain a piece")
}

fn kind_after_move(position: &Position, mv: Move) -> PieceKind {
    let kind = kind_before_move(position, mv);
    if mv.promote {
        kind.promoted()
            .expect("test promoting move must have a promotable piece")
    } else {
        kind
    }
}

/// 現在の占有のまま到達升へ着手後の駒を置いたとき、相手の唯一の王駒へ利くかを調べる。
fn direct_check_reference(position: &Position, mv: Move) -> bool {
    let mover = position.side_to_move();
    let royals = position.royal_pieces(mover.opposite());
    if royals.popcount() != 1 {
        return false;
    }
    let royal = royals.lsb().expect("one royal must have a square");
    Position::piece_control_with_occupancy(
        position.occupied(),
        mover,
        kind_after_move(position, mv),
        mv.to,
    )
    .contains(royal)
}

#[test]
fn lesser_piece_threats_group_equal_values_and_use_strictly_lower_groups() {
    use crate::eval::piece_state_of;
    let pawn = sq(3, 3);
    let copper = sq(8, 8);
    let rook = sq(5, 5);
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(1, 1), Color::Black, PieceKind::FreeKing),
            (pawn, Color::White, PieceKind::Pawn),
            (copper, Color::White, PieceKind::CopperGeneral),
            (rook, Color::White, PieceKind::Rook),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    // 異なる駒状態を同価値にする。順位0の相手駒は最高価値の自駒にも寄与しない。
    let mut ranks = CaptureRanks::new();
    ranks.values = vec![40, 20, 10];
    ranks.rank_of_state.fill(2);
    for (kind, rank) in [
        (PieceKind::King, 0),
        (PieceKind::FreeKing, 0),
        (PieceKind::Rook, 1),
    ] {
        ranks.rank_of_state[piece_state_of(PieceCode::new(Color::Black, kind).unwrap())] = rank;
    }
    let threats = LesserPieceThreats::new(&board, &ranks);
    let cheapest = board.piece_control(pawn) | board.piece_control(copper);
    assert_eq!(threats.below(2), Bitboard::EMPTY);
    assert_eq!(threats.below(1), cheapest);
    assert_eq!(threats.below(0), cheapest | board.piece_control(rook));
}

/// 実際の駒状態で照会し、昇順の整列と二分探索を使う参照処理と一致する。
#[test]
fn ranked_threats_match_reference_for_every_nonroyal_mover() {
    let ranks = CaptureRanks::new();
    for rules in minase_core::test_util::capture_test_rules() {
        for board in minase_core::test_util::capture_test_positions()
            .into_iter()
            .chain(minase_core::test_util::sampled_random_positions(rules))
        {
            let threats = LesserPieceThreats::new(&board, &ranks);
            let reference = ReferenceLesserPieceThreats::with_piece_values(&board, |piece| {
                crate::eval::piece_values::piece_value(piece)
            });
            for from in
                board.pieces_of(board.side_to_move()) & !board.royal_pieces(board.side_to_move())
            {
                let piece = board.piece_at(from).unwrap();
                assert_eq!(
                    threats.below(ranks.rank_of_state[crate::eval::piece_state_of(piece)]),
                    reference.below(crate::eval::piece_values::piece_value(piece)),
                    "rules={rules:?}, from={from:?}"
                );
            }
        }
    }
}

#[test]
fn royal_move_has_no_lesser_piece_threat_term() {
    let mv = step(sq(5, 5), sq(5, 6));
    let from_only = Bitboard::from_square(mv.from);
    let to_only = Bitboard::from_square(mv.to);
    for royal in [PieceKind::King, PieceKind::CrownPrince] {
        assert_eq!(lesser_threat_delta(royal, from_only, mv), 0);
        assert_eq!(lesser_threat_delta(royal, to_only, mv), 0);
    }
    assert_eq!(lesser_threat_delta(PieceKind::Rook, from_only, mv), 1);
    assert_eq!(lesser_threat_delta(PieceKind::Rook, to_only, mv), -1);
}

#[test]
fn direct_check_squares_match_forward_control_on_bench_and_random_quiets() {
    let mut compared = 0_usize;
    let mut checks = 0_usize;

    for rules in minase_core::test_util::capture_test_rules() {
        let generator = MoveGenerator::new(rules);
        let positions = minase_core::test_util::bench_positions()
            .into_iter()
            .chain(minase_core::test_util::sampled_random_positions(rules));
        for position in positions {
            let mut base_moves = Vec::new();
            let mut quiets = Vec::new();
            generator.generate_quiets(&position, &mut base_moves, &mut quiets);
            let mut direct_checks = DirectCheckSquares::new(&position);
            for mv in quiets {
                let expected = direct_check_reference(&position, mv);
                let actual = direct_checks.contains(kind_after_move(&position, mv), mv.to);
                assert_eq!(actual, expected, "rules={rules:?}, mv={mv:?}");
                compared += 1;
                checks += usize::from(actual);
            }
        }
    }

    assert!(compared > 0, "the comparison must examine quiet moves");
    assert!(checks > 0, "the comparison must include direct checks");
}

#[test]
fn direct_check_bonus_is_disabled_when_the_opponent_has_two_royals() {
    let generator = MoveGenerator::standard();
    let board = position_with_promoted_pieces(
        Color::Black,
        &[
            (sq(11, 11), Color::Black, PieceKind::King, false),
            (sq(4, 3), Color::Black, PieceKind::FreeKing, false),
            (sq(5, 0), Color::White, PieceKind::King, false),
            (sq(0, 4), Color::White, PieceKind::CrownPrince, true),
        ],
    );
    let mv = step(sq(4, 3), sq(5, 4));
    assert!(legal_moves(&board).contains(&mv));
    assert!(!direct_check_reference(&board, mv));
    assert!(!see_prunes(
        &board,
        engine_rules(),
        mv,
        -(crate::eval::piece_values::pawn_value() * 75 / 208),
    ));

    let mut direct_checks = DirectCheckSquares::new(&board);
    assert!(!qualifies_for_check_bonus(
        &board,
        &generator,
        &mut direct_checks,
        kind_before_move(&board, mv),
        mv,
    ));
}

#[test]
fn direct_check_bonus_uses_the_promoted_piece_kind() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 7), Color::Black, PieceKind::Kirin),
            (sq(7, 11), Color::White, PieceKind::King),
        ],
    );
    let unpromoted = step(sq(5, 7), sq(5, 9));
    let promoted = Move {
        promote: true,
        ..unpromoted
    };
    assert!(legal_moves(&board).contains(&unpromoted));
    assert!(legal_moves(&board).contains(&promoted));
    assert!(!direct_check_reference(&board, unpromoted));
    assert!(direct_check_reference(&board, promoted));

    let moving_kind = kind_before_move(&board, promoted);
    let mut direct_checks = DirectCheckSquares::new(&board);
    assert!(!qualifies_for_check_bonus(
        &board,
        &generator,
        &mut direct_checks,
        moving_kind,
        unpromoted,
    ));
    assert!(qualifies_for_check_bonus(
        &board,
        &generator,
        &mut direct_checks,
        moving_kind,
        promoted,
    ));
}

#[test]
fn discovered_check_alone_does_not_receive_the_direct_check_bonus() {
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
    let mv = step(sq(5, 4), sq(6, 4));
    assert!(legal_moves(&board).contains(&mv));
    assert!(board.gives_check(&generator, mv));
    assert!(!direct_check_reference(&board, mv));

    let mut direct_checks = DirectCheckSquares::new(&board);
    assert!(!qualifies_for_check_bonus(
        &board,
        &generator,
        &mut direct_checks,
        kind_before_move(&board, mv),
        mv,
    ));
}

#[test]
fn vacating_the_origin_does_not_extend_direct_check_squares() {
    let generator = MoveGenerator::standard();
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(5, 8), Color::White, PieceKind::King),
        ],
    );
    let mv = step(sq(5, 5), sq(5, 3));
    assert!(legal_moves(&board).contains(&mv));
    assert!(board.gives_check(&generator, mv));
    assert!(!direct_check_reference(&board, mv));

    let mut direct_checks = DirectCheckSquares::new(&board);
    assert!(!qualifies_for_check_bonus(
        &board,
        &generator,
        &mut direct_checks,
        kind_before_move(&board, mv),
        mv,
    ));
}

#[test]
fn check_bonus_requires_a_check_whose_see_is_not_below_the_margin() {
    let generator = MoveGenerator::standard();
    let losing = position(
        Color::Black,
        &[
            (sq(11, 11), Color::Black, PieceKind::King),
            (sq(4, 4), Color::Black, PieceKind::Rook),
            (sq(5, 0), Color::White, PieceKind::King),
            (sq(5, 5), Color::White, PieceKind::Pawn),
        ],
    );
    let losing_check = step(sq(4, 4), sq(5, 4));
    assert!(legal_moves(&losing).contains(&losing_check));
    assert!(losing.gives_check(&generator, losing_check));
    // 飛車を歩兵でただ取りできる。王手であることだけでは加点しない。
    let mut direct_checks = DirectCheckSquares::new(&losing);
    assert!(!qualifies_for_check_bonus(
        &losing,
        &generator,
        &mut direct_checks,
        kind_before_move(&losing, losing_check),
        losing_check,
    ));

    let safe = position(
        Color::Black,
        &[
            (sq(11, 11), Color::Black, PieceKind::King),
            (sq(4, 4), Color::Black, PieceKind::Rook),
            (sq(5, 0), Color::White, PieceKind::King),
        ],
    );
    let safe_check = step(sq(4, 4), sq(5, 4));
    assert!(legal_moves(&safe).contains(&safe_check));
    assert!(safe.gives_check(&generator, safe_check));
    let mut direct_checks = DirectCheckSquares::new(&safe);
    assert!(qualifies_for_check_bonus(
        &safe,
        &generator,
        &mut direct_checks,
        kind_before_move(&safe, safe_check),
        safe_check,
    ));

    let unknown = position(
        Color::Black,
        &[
            (sq(11, 11), Color::Black, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Lion),
            (sq(5, 1), Color::White, PieceKind::King),
            (sq(5, 4), Color::White, PieceKind::Pawn),
        ],
    );
    let unknown_check = Move {
        from: sq(5, 5),
        mid: Some(sq(5, 4)),
        to: sq(5, 3),
        promote: false,
    };
    assert!(legal_moves(&unknown).contains(&unknown_check));
    assert!(unknown.gives_check(&generator, unknown_check));
    let mut direct_checks = DirectCheckSquares::new(&unknown);
    assert!(qualifies_for_check_bonus(
        &unknown,
        &generator,
        &mut direct_checks,
        kind_before_move(&unknown, unknown_check),
        unknown_check,
    ));
}

#[test]
fn move_picker_reads_butterfly_pawn_and_all_available_continuations() {
    let first = step(sq(4, 4), sq(4, 5));
    let second = step(sq(6, 4), sq(6, 5));
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (first.from, Color::Black, PieceKind::Pawn),
            (second.from, Color::Black, PieceKind::Pawn),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    assert!(legal_moves(&board).contains(&first));
    assert!(legal_moves(&board).contains(&second));

    with_root_searcher(&board, &[], |searcher| {
        let contexts = [
            PieceKind::Pawn,
            PieceKind::Lance,
            PieceKind::ReverseChariot,
            PieceKind::Bishop,
            PieceKind::Rook,
            PieceKind::FreeKing,
        ];
        searcher.path_moves = contexts
            .into_iter()
            .enumerate()
            .map(|(index, kind)| PathMove {
                record: Some(MoveRecord {
                    mv: step(sq(index as u8, 1), sq(index as u8, 2)),
                    piece: PieceCode::new(Color::White, kind).unwrap(),
                    captured: None,
                }),
                attacking: None,
            })
            .collect();
        searcher.path_keys = vec![0; searcher.path_moves.len() + 1];
        let ply = 6;
        let piece = board.piece_at(first.from).unwrap();
        let second_piece = board.piece_at(second.from).unwrap();
        let pawn_key = 0x1234;
        searcher.pawn_keys[ply as usize] = pawn_key;
        searcher.pawn_history.store(pawn_key, piece, first.to, 0);
        searcher
            .pawn_history
            .store(pawn_key, second_piece, second.to, 0);
        for distance in 1..=6 {
            let context = searcher.path_moves[ply as usize - distance].record.unwrap();
            searcher
                .continuation_history
                .store(continuation_index(context, piece, first, distance), 0);
            searcher.continuation_history.store(
                continuation_index(context, second_piece, second, distance),
                0,
            );
        }
        let first_precedes_second = |searcher: &Searcher<'_>| {
            let mut context = searcher_move_picker_context(searcher, ply);
            context.coefficients = QuietOrderingCoefficients {
                check_bonus: 0,
                threat_weight: 0,
            };
            let mut picker = MovePicker::new(None, [None; KILLER_COUNT]);
            let cache = std::cell::OnceCell::new();
            let mut pair = std::iter::from_fn(|| {
                picker.next(
                    &board,
                    searcher.evaluation,
                    &searcher.generator,
                    context,
                    &cache,
                )
            })
            .map(|(mv, _)| mv)
            .filter(|&mv| mv == first || mv == second);
            match (pair.next(), pair.next()) {
                (Some(a), Some(b)) if a == first && b == second => true,
                (Some(a), Some(b)) if a == second && b == first => false,
                actual => panic!("unexpected ordering of the two quiets: {actual:?}"),
            }
        };

        let butterfly = |searcher: &mut Searcher<'_>, value: i16| {
            searcher.history[Color::Black.index()][first.from.dense_index()]
                [first.to.dense_index()] = i32::from(value);
        };
        let pawn = |searcher: &mut Searcher<'_>, value| {
            searcher
                .pawn_history
                .store(pawn_key, piece, first.to, value);
        };
        for (name, set) in [
            ("butterfly", &butterfly as &dyn Fn(&mut Searcher<'_>, i16)),
            ("pawn", &pawn),
        ] {
            set(searcher, 300);
            assert!(first_precedes_second(searcher), "{name}");
            set(searcher, -300);
            assert!(!first_precedes_second(searcher), "{name}");
            set(searcher, 0);
        }
        let baseline = first_precedes_second(searcher);
        for distance in 1..=6 {
            let context = searcher.path_moves[ply as usize - distance].record.unwrap();
            let index = continuation_index(context, piece, first, distance);
            for value in [300, -300] {
                searcher.continuation_history.store(index, value);
                assert_eq!(
                    first_precedes_second(searcher),
                    if distance == 5 { baseline } else { value > 0 },
                    "distance={distance}, value={value}"
                );
            }
            searcher.continuation_history.store(index, 0);
        }
    });
}

/// 相手の同価値の駒をまとめた、価値順の累積疑似利き。
struct ReferenceLesserPieceThreats {
    /// 各要素は駒価値と、その価値以下の相手駒の疑似利きの和集合である。
    groups: Vec<(i32, Bitboard)>,
}

impl ReferenceLesserPieceThreats {
    /// 相手の盤上の各駒を実際の駒コードで評価し、同価値の群ごとに累積疑似利きを作る。
    fn with_piece_values(
        position: &Position,
        mut piece_value: impl FnMut(PieceCode) -> i32,
    ) -> Self {
        let enemy = position.side_to_move().opposite();
        let mut controls: Vec<_> = position
            .pieces_of(enemy)
            .into_iter()
            .map(|square| {
                let piece = position
                    .piece_at(square)
                    .expect("enemy piece square must contain a piece");
                (piece_value(piece), position.piece_control(square))
            })
            .collect();
        controls.sort_unstable_by_key(|&(value, _)| value);

        let mut groups = Vec::with_capacity(controls.len());
        let mut cumulative = Bitboard::EMPTY;
        let mut index = 0;
        while index < controls.len() {
            let value = controls[index].0;
            while index < controls.len() && controls[index].0 == value {
                cumulative |= controls[index].1;
                index += 1;
            }
            groups.push((value, cumulative));
        }
        Self { groups }
    }

    /// `piece_value`より価値が厳密に小さい相手駒の疑似利きの和集合を返す。
    fn below(&self, piece_value: i32) -> Bitboard {
        let count = self
            .groups
            .partition_point(|&(value, _)| value < piece_value);
        if count == 0 {
            Bitboard::EMPTY
        } else {
            self.groups[count - 1].1
        }
    }
}

/// 採点の高速化前の処理。移動元ごとの値を各手で引き直す。
fn reference_quiet_value(
    board: &Position,
    generator: &MoveGenerator,
    context: MovePickerContext<'_>,
    threats: &ReferenceLesserPieceThreats,
    direct: &mut DirectCheckSquares,
    mv: Move,
) -> i64 {
    let piece = board.piece_at(mv.from).unwrap();
    let kind = piece.kind().unwrap();
    let value = crate::eval::piece_values::piece_value(piece);
    let continuation = [1, 2, 3, 4, 6]
        .into_iter()
        .filter_map(|distance| {
            let ply = context.ply.checked_sub(distance as u32)? as usize;
            let record = context.path_moves[ply].record?;
            Some(
                context
                    .continuation_history
                    .read(continuation_index(record, piece, mv, distance)),
            )
        })
        .sum();
    quiet_ordering_value(
        QuietOrderingInput {
            butterfly: context.history[piece.color().unwrap().index()][mv.from.dense_index()]
                [mv.to.dense_index()],
            pawn: context.pawn_history.read(context.pawn_key, piece, mv.to),
            continuation,
            ply: context.ply,
            from: mv.from,
            to: mv.to,
            check: qualifies_for_check_bonus(board, generator, direct, kind, mv),
            threat_value: i64::from(value) * i64::from(context.coefficients.threat_weight)
                / i64::from(crate::eval::piece_values::pawn_value()),
            threat_delta: lesser_threat_delta(kind, threats.below(value), mv),
        },
        context.low_ply_history,
        context.coefficients,
    )
}

/// 5規則セットの乱数対局で、履歴と脅威を含む全採点の順序を従来処理と照合する。
#[test]
fn cached_quiet_scores_preserve_reference_order_with_all_history_terms() {
    with_root_searcher(&Position::initial(), &[], |searcher| {
        searcher.path_moves = (0..6)
            .map(|i| PathMove {
                record: (i != 3).then_some(MoveRecord {
                    mv: step(sq(i, 1), sq(i, 2)),
                    piece: PieceCode::new(Color::White, PieceKind::Rook).unwrap(),
                    captured: (i % 2 == 0).then_some(PieceKind::Pawn),
                }),
                attacking: None,
            })
            .collect();
        for rule_name in [
            "JCSA",
            "lishogi",
            "L1,L3,P0,P5,P6,R2,E1,E2",
            "L0,P1,R1,E0",
            "L1,L2,P2,P3,P4,R2,E0",
        ] {
            let rules = minase_core::rules::Rules::from_codes(
                &minase_core::rules::parse_rule_set(rule_name).unwrap(),
            )
            .unwrap();
            let generator = MoveGenerator::new(rules.moves);
            for board in minase_core::test_util::bench_positions().into_iter().chain(
                minase_core::test_util::sampled_random_positions(rules.moves),
            ) {
                let mut quiets = Vec::new();
                generator.generate_quiets(&board, &mut Vec::new(), &mut quiets);
                for (i, &mv) in quiets.iter().enumerate() {
                    let piece = board.piece_at(mv.from).unwrap();
                    searcher.history[board.side_to_move().index()][mv.from.dense_index()]
                        [mv.to.dense_index()] = i as i32 % 37 - 18;
                    searcher
                        .pawn_history
                        .store(0, piece, mv.to, i as i16 % 29 - 14);
                    for (j, path) in searcher.path_moves.iter().enumerate() {
                        if let Some(record) = path.record {
                            searcher.continuation_history.store(
                                continuation_index(record, piece, mv, 6 - j),
                                (i as i16 * 3 + j as i16) % 53 - 26,
                            );
                        }
                    }
                }
                for ply in [0, 4, 6] {
                    let mut context = searcher_move_picker_context(searcher, ply);
                    context.coefficients = QuietOrderingCoefficients {
                        check_bonus: 1003,
                        threat_weight: 97,
                    };
                    let threats = ReferenceLesserPieceThreats::with_piece_values(&board, |piece| {
                        crate::eval::piece_values::piece_value(piece)
                    });
                    let mut direct = DirectCheckSquares::new(&board);
                    let mut expected = quiets.clone();
                    expected.sort_by_cached_key(|&mv| {
                        (
                            Reverse(reference_quiet_value(
                                &board,
                                &generator,
                                context,
                                &threats,
                                &mut direct,
                                mv,
                            )),
                            Reverse(searcher.evaluation.quiet_move_delta(&board, mv)),
                        )
                    });
                    let mut picker = MovePicker::new(None, [None; KILLER_COUNT]);
                    let actual: Vec<_> = std::iter::from_fn(|| {
                        picker.next(
                            &board,
                            searcher.evaluation,
                            &generator,
                            context,
                            &std::cell::OnceCell::new(),
                        )
                    })
                    .filter_map(|(mv, capture)| (!capture).then_some(mv))
                    .collect();
                    assert_eq!(actual, expected, "rules={rule_name}, ply={ply}");
                }
            }
        }
    });
}

/// 置換表から静的評価を再利用して累算器を更新しない局面でも、
/// 静かな手のPSQT同点破りが直前局面の古い区分ではなく現在局面の駒数区分を引くことを確かめる。
#[test]
fn tt_static_eval_reuse_uses_current_board_bucket_for_quiet_ordering() {
    use crate::eval::features::{FEATURE_COUNT, feature_index, mirror_feature};
    use crate::eval::nnue::{DenseParameters, LayerStackNetwork, LayerStackParameters};

    let mut pieces = vec![
        (sq(0, 0), Color::Black, PieceKind::King),
        (sq(11, 11), Color::White, PieceKind::King),
        (sq(4, 4), Color::Black, PieceKind::Pawn),
        (sq(8, 4), Color::Black, PieceKind::Pawn),
    ];
    // 計26枚（区分1）になるよう、他方と交差しない後方段に歩を並べる。
    for file in 1..=11 {
        pieces.push((sq(file, 0), Color::Black, PieceKind::Pawn));
    }
    for file in 0..=10 {
        pieces.push((sq(file, 11), Color::White, PieceKind::Pawn));
    }
    let board = position(Color::Black, &pieces);
    assert_eq!(board.occupied().popcount(), 26);
    let stale_board = bare_kings();
    assert!(stale_board.occupied().popcount() <= 25);

    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let move_a = step(sq(4, 4), sq(4, 5));
    let move_b = step(sq(8, 4), sq(8, 5));
    let mut psqt_weights = vec![0; FEATURE_COUNT * 4];
    for (square, values) in [(sq(4, 5), [-500, 500, 0, 0]), (sq(8, 5), [500, -500, 0, 0])] {
        let row = feature_index(Color::Black, pawn, square);
        for target in [row, mirror_feature(row)] {
            psqt_weights[target * 4..target * 4 + 4].copy_from_slice(&values);
        }
    }
    let dense = DenseParameters {
        l1_biases: vec![0; 16],
        l1_weights: vec![0; 32],
        l2_biases: vec![0; 32],
        l2_weights: vec![0; 32 * 30],
        output_bias: 0,
        output_weights: vec![0; 32],
    };
    let network = Network::LayerStack(
        LayerStackNetwork::new(LayerStackParameters {
            width: 2,
            fv_scale: 1,
            ft_biases: vec![0; 2],
            ft_weights: vec![0; FEATURE_COUNT * 2],
            psqt_biases: [0; 4],
            psqt_weights,
            dense: std::array::from_fn(|_| dense.clone()),
        })
        .unwrap(),
    );
    assert_eq!(network.quiet_move_delta(&board, move_a), 500);
    assert_eq!(network.quiet_move_delta(&board, move_b), -500);

    with_network_root_searcher(&network, &board, &[], |searcher| {
        // 先行局面のまま累算器0だけ区分0へ戻し、現在局面では静的評価をTTから再利用する。
        searcher.evaluator.refresh_for_test(&stale_board, 0);
        assert!(searcher.tt.store_static_eval(search_key(&board), 0, false));
        for mv in [move_a, move_b] {
            let mut child = board.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher.tt.store(
                search_key(&child),
                1,
                -20,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }

        let score = searcher
            .negamax(&mut board.clone(), 1, 0, 1, 0, false)
            .unwrap();
        assert_eq!(score, 20);
        let hit = searcher.tt.probe(search_key(&board), 0).unwrap();
        assert_eq!(hit.best_move, Some(move_a));
    });
}
