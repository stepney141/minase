//! Continuation、pawn、low ply historyの更新と、探索中のstatScoreの記録を検査する。

use super::*;
use crate::search::alphabeta::history::{
    CONTINUATION_HISTORY_LIMIT, LOW_PLY_HISTORY_INITIAL, LOW_PLY_HISTORY_LIMIT, PAWN_HISTORY_LIMIT,
};
use crate::search::alphabeta::ordering::{HistoryUpdateCoefficients, continuation_index};

fn record(
    color: Color,
    kind: PieceKind,
    from: Square,
    to: Square,
    captured: Option<PieceKind>,
) -> MoveRecord {
    MoveRecord {
        mv: Move {
            from,
            mid: None,
            to,
            promote: false,
        },
        piece: PieceCode::new(color, kind).unwrap(),
        captured,
    }
}

fn set_contexts(
    searcher: &mut Searcher<'_>,
    records: impl IntoIterator<Item = Option<MoveRecord>>,
) {
    searcher.path_moves = records
        .into_iter()
        .map(|record| PathMove {
            record,
            attacking: None,
        })
        .collect();
    searcher.path_keys = vec![0; searcher.path_moves.len() + 1];
}

fn rotated(square: Square) -> Square {
    Square::from_dense(BOARD_SQUARE_COUNT - 1 - square.dense_index()).unwrap()
}

#[test]
fn continuation_history_distinguishes_contexts_and_uses_the_pre_move_kind() {
    let context = record(Color::Black, PieceKind::Rook, sq(1, 1), sq(2, 3), None);
    let current_piece = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let current = Move {
        from: sq(4, 4),
        mid: None,
        to: sq(5, 6),
        promote: true,
    };
    let white_context = MoveRecord {
        mv: Move {
            from: rotated(context.mv.from),
            to: rotated(context.mv.to),
            ..context.mv
        },
        piece: PieceCode::new(Color::White, PieceKind::Rook).unwrap(),
        ..context
    };
    let white_current = Move {
        from: rotated(current.from),
        to: rotated(current.to),
        ..current
    };
    with_root_searcher(&bare_kings(), &[], |searcher| {
        set_contexts(searcher, [Some(context)]);
        let before = searcher.continuation_value(1, current_piece, current, 1);
        searcher.update_continuation(1, current_piece, current, 1024);
        let learned = searcher
            .continuation_value(1, current_piece, current, 1)
            .unwrap();
        assert!(Some(learned) > before);
        assert_eq!(
            searcher.continuation_value(
                1,
                current_piece,
                Move {
                    promote: false,
                    ..current
                },
                1
            ),
            Some(learned),
            "成りの有無で着手前の駒種は変わらない"
        );
        assert_eq!(
            searcher.continuation_value(
                1,
                PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap(),
                current,
                1,
            ),
            before
        );

        set_contexts(searcher, [Some(white_context)]);
        assert_eq!(
            searcher.continuation_value(
                1,
                PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                white_current,
                1,
            ),
            Some(learned),
            "後手の両方の到達升を180度回転する"
        );
        set_contexts(
            searcher,
            [Some(MoveRecord {
                mv: Move {
                    to: sq(3, 3),
                    ..context.mv
                },
                ..context
            })],
        );
        assert_eq!(
            searcher.continuation_value(1, current_piece, current, 1),
            before,
            "文脈の到達升"
        );
        set_contexts(searcher, [Some(context)]);
        let other_current = Move {
            to: sq(4, 6),
            ..current
        };
        assert_eq!(
            searcher.continuation_value(1, current_piece, other_current, 1),
            before,
            "現在の手の到達升"
        );
        set_contexts(searcher, [Some(context), None]);
        assert_eq!(
            searcher.continuation_value(2, current_piece, current, 2),
            before
        );
        assert_eq!(
            searcher.continuation_value(2, current_piece, current, 1),
            None
        );
        set_contexts(
            searcher,
            [Some(MoveRecord {
                captured: Some(PieceKind::Pawn),
                ..context
            })],
        );
        assert_eq!(
            searcher.continuation_value(1, current_piece, current, 1),
            before
        );
    });
}

#[test]
fn continuation_history_skips_missing_contexts_and_null_moves_independently() {
    let current_piece = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let current = step(sq(4, 4), sq(4, 5));
    let recent = record(
        Color::White,
        PieceKind::CopperGeneral,
        sq(3, 3),
        sq(3, 4),
        None,
    );
    let older = record(
        Color::Black,
        PieceKind::Rook,
        sq(2, 2),
        sq(2, 3),
        Some(PieceKind::Pawn),
    );
    let absent = record(Color::White, PieceKind::Bishop, sq(7, 7), sq(7, 8), None);

    with_root_searcher(&bare_kings(), &[], |searcher| {
        let root_probe = continuation_index(recent, current_piece, current, 1);
        searcher.continuation_history.store(root_probe, 417);
        searcher.update_continuation(0, current_piece, current, 1000);
        assert_eq!(searcher.continuation_history.read(root_probe), 417);

        set_contexts(searcher, [Some(recent)]);
        let one = continuation_index(recent, current_piece, current, 1);
        let missing_two = continuation_index(absent, current_piece, current, 2);
        searcher.continuation_history.store(one, 0);
        searcher.continuation_history.store(missing_two, 283);
        searcher.update_continuation(1, current_piece, current, 1000);
        assert_ne!(searcher.continuation_history.read(one), 0);
        assert_eq!(searcher.continuation_history.read(missing_two), 283);

        set_contexts(searcher, [Some(older), None]);
        let null_one = continuation_index(absent, current_piece, current, 1);
        let present_two = continuation_index(older, current_piece, current, 2);
        searcher.continuation_history.store(null_one, 359);
        searcher.continuation_history.store(present_two, 0);
        searcher.update_continuation(2, current_piece, current, 1000);
        assert_eq!(searcher.continuation_history.read(null_one), 359);
        assert_ne!(searcher.continuation_history.read(present_two), 0);
    });
}

#[test]
fn continuation_and_quiet_history_updates_reach_the_target_tables() {
    let current_piece = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let current = step(sq(4, 4), sq(4, 5));
    let contexts = [
        record(Color::Black, PieceKind::Lance, sq(0, 0), sq(0, 1), None),
        record(
            Color::White,
            PieceKind::SilverGeneral,
            sq(1, 1),
            sq(1, 2),
            None,
        ),
        record(Color::Black, PieceKind::Bishop, sq(2, 2), sq(2, 3), None),
        record(
            Color::White,
            PieceKind::CopperGeneral,
            sq(3, 3),
            sq(3, 4),
            None,
        ),
        record(Color::Black, PieceKind::Rook, sq(5, 5), sq(5, 6), None),
        record(
            Color::White,
            PieceKind::GoldGeneral,
            sq(6, 6),
            sq(6, 7),
            None,
        ),
    ];

    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (current.from, Color::Black, PieceKind::Pawn),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    with_root_searcher(&board, &[], |searcher| {
        assert!(
            searcher
                .low_ply_history
                .iter()
                .flatten()
                .flatten()
                .all(|&value| value == LOW_PLY_HISTORY_INITIAL)
        );
        set_contexts(searcher, contexts.map(Some));
        let indices = [1, 2, 3, 4, 6].map(|distance| {
            continuation_index(contexts[6 - distance], current_piece, current, distance)
        });
        for (&index, value) in indices.iter().zip([1, -1, 2, -2, 3]) {
            searcher.continuation_history.store(index, value);
        }
        searcher.update_continuation(6, current_piece, current, 1000);
        for (&index, before) in indices.iter().zip([1, -1, 2, -2, 3]) {
            assert!(searcher.continuation_history.read(index) > before);
        }

        set_contexts(searcher, contexts[..4].iter().copied().map(Some));
        searcher.history[Color::Black.index()][current.from.dense_index()]
            [current.to.dense_index()] = 0;
        searcher.low_ply_history[4][current.from.dense_index()][current.to.dense_index()] = 0;
        let continuation = continuation_index(contexts[3], current_piece, current, 1);
        searcher.continuation_history.store(continuation, 0);
        searcher.pawn_keys[4] = 0x1234;
        searcher
            .pawn_history
            .store(searcher.pawn_keys[4], current_piece, current.to, 0);
        searcher.update_quiet_histories(4, current_piece, current, 1000);
        assert!(
            searcher.history[Color::Black.index()][current.from.dense_index()]
                [current.to.dense_index()]
                > 0
        );
        assert!(
            searcher.low_ply_history[4][current.from.dense_index()][current.to.dense_index()] > 0
        );
        assert!(searcher.continuation_history.read(continuation) > 0);
        assert!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[4], current_piece, current.to)
                > 0
        );

        let negative = step(sq(7, 7), sq(7, 8));
        searcher.history[Color::Black.index()][negative.from.dense_index()]
            [negative.to.dense_index()] = 0;
        searcher.low_ply_history[4][negative.from.dense_index()][negative.to.dense_index()] = 0;
        let negative_continuation = continuation_index(contexts[3], current_piece, negative, 1);
        searcher
            .continuation_history
            .store(negative_continuation, 0);
        searcher
            .pawn_history
            .store(searcher.pawn_keys[4], current_piece, negative.to, 0);
        searcher.update_quiet_histories(4, current_piece, negative, -1000);
        assert!(
            searcher.history[Color::Black.index()][negative.from.dense_index()]
                [negative.to.dense_index()]
                < 0
        );
        assert!(
            searcher.low_ply_history[4][negative.from.dense_index()][negative.to.dense_index()] < 0
        );
        assert!(searcher.continuation_history.read(negative_continuation) < 0);
        assert!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[4], current_piece, negative.to)
                < 0
        );

        set_contexts(searcher, contexts[..5].iter().copied().map(Some));
        let deep = step(sq(8, 8), sq(8, 9));
        searcher.low_ply_history[4][deep.from.dense_index()][deep.to.dense_index()] = 271;
        searcher.pawn_keys[5] = 0x5678;
        searcher.update_quiet_histories(5, current_piece, deep, 1000);
        assert_eq!(
            searcher.low_ply_history[4][deep.from.dense_index()][deep.to.dense_index()],
            271
        );

        set_contexts(searcher, [Some(contexts[3])]);
        searcher.history[Color::Black.index()][current.from.dense_index()]
            [current.to.dense_index()] = 0;
        searcher.low_ply_history[1][current.from.dense_index()][current.to.dense_index()] = 0;
        let cutoff_continuation = continuation_index(contexts[3], current_piece, current, 1);
        searcher.continuation_history.store(cutoff_continuation, 0);
        searcher.pawn_keys[1] = 0xabcd;
        searcher
            .pawn_history
            .store(searcher.pawn_keys[1], current_piece, current.to, 0);
        let updates = HistoryUpdateCoefficients {
            bonus_slope: 1024,
            bonus_base: 0,
            bonus_cap: 1024,
            malus_slope: 0,
            malus_base: 0,
            malus_cap: 0,
            malus_decay: 1024,
            tt_move_bonus: 0,
        }
        .updates(1, false, 0, false, 0);
        searcher.update_best_move_histories(&board, current, false, &[], &[], updates);
        assert!(
            searcher.history[Color::Black.index()][current.from.dense_index()]
                [current.to.dense_index()]
                > 0
        );
        assert!(
            searcher.low_ply_history[1][current.from.dense_index()][current.to.dense_index()] > 0
        );
        assert!(searcher.continuation_history.read(cutoff_continuation) > 0);
        assert!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[1], current_piece, current.to)
                > 0
        );
    });
}

#[test]
fn negamax_and_root_use_each_parent_stat_score_in_child_history_updates() {
    let board = bare_kings();
    let parents = [sq(10, 0), sq(10, 1), sq(11, 1)].map(|to| step(sq(11, 0), to));
    let replies = [sq(0, 10), sq(1, 10), sq(1, 11)].map(|to| step(sq(0, 11), to));
    let rules = engine_rules();
    let legal_parents = legal_moves(&board);
    assert_eq!(legal_parents.len(), parents.len());
    assert_eq!(parents.map(|mv| legal_parents.contains(&mv)), [true; 3]);
    // 置換表で孫の値を与え、親の手ごとに履歴を変える前後で同じ応手と得点を比較する。
    // 子が選ぶ応手は互いに異なり、butterflyの別々の要素で結果を読める。
    let reply_score = 30;
    for root in [false, true] {
        let observe = |parent_history: [i32; 3]| {
            let mut observed = [0; 3];
            with_root_searcher(&board, &[], |searcher| {
                searcher.root_depth = 2;
                searcher.tt.store(
                    search_key(&board),
                    0,
                    0,
                    Some(0),
                    Bound::Upper,
                    Some(parents[0]),
                    0,
                    false,
                );
                let mut position = board.clone();
                for ((mv, preferred), history) in
                    parents.into_iter().zip(replies).zip(parent_history)
                {
                    searcher.history[Color::Black.index()][mv.from.dense_index()]
                        [mv.to.dense_index()] = history;
                    let parent_undo = position.make_move_unchecked(mv, rules);
                    let responses = legal_moves(&position);
                    assert!(
                        responses.contains(&preferred),
                        "parent={mv:?}, reply={preferred:?}"
                    );
                    searcher.tt.store(
                        search_key(&position),
                        0,
                        0,
                        Some(0),
                        Bound::Upper,
                        Some(preferred),
                        1,
                        false,
                    );
                    for reply in responses {
                        let reply_undo = position.make_move_unchecked(reply, rules);
                        let score = if reply == preferred {
                            -reply_score
                        } else {
                            reply_score
                        };
                        searcher.tt.store(
                            search_key(&position),
                            8,
                            score,
                            Some(score),
                            Bound::Exact,
                            None,
                            2,
                            false,
                        );
                        position.unmake_move(reply_undo);
                    }
                    position.unmake_move(parent_undo);
                }
                let result = if root {
                    searcher
                        .search_root(&board, &parents, 2, 2, -INFINITY, INFINITY, None)
                        .map(|(_, score)| score)
                } else {
                    searcher.negamax(&mut position, 2, -INFINITY, INFINITY, 0, false)
                };
                assert_eq!(result, Some(-reply_score), "root={root}");
                observed = replies.map(|mv| {
                    searcher.history[Color::White.index()][mv.from.dense_index()]
                        [mv.to.dense_index()]
                });
            });
            observed
        };
        let baseline = observe([0; 3]);
        for (parent, others) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
            let mut histories = [0; 3];
            histories[parent] = 4000;
            let learned = observe(histories);
            assert!(
                learned[parent] > baseline[parent],
                "root={root}, parent={parent}: {learned:?} vs {baseline:?}"
            );
            assert_eq!(
                others.map(|i| learned[i]),
                others.map(|i| baseline[i]),
                "root={root}, parent={parent}: unrelated replies",
            );
        }
    }
}

#[test]
fn continuation_pawn_and_low_ply_history_stay_within_limits() {
    let context = record(Color::White, PieceKind::Rook, sq(3, 3), sq(3, 4), None);
    let piece = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let positive = step(sq(4, 4), sq(4, 5));
    let negative = step(sq(5, 5), sq(5, 6));
    with_root_searcher(&bare_kings(), &[], |searcher| {
        set_contexts(searcher, [Some(context)]);
        searcher.pawn_keys[1] = 0x9876;
        for (first_sign, second_sign) in [(1, -1), (1, -1), (-1, 1), (-1, 1)] {
            for (mv, sign) in [(positive, first_sign), (negative, second_sign)] {
                searcher.update_quiet_histories(1, piece, mv, sign * 100_000);
                assert_eq!(
                    [
                        searcher
                            .continuation_history
                            .read(continuation_index(context, piece, mv, 1)),
                        searcher
                            .pawn_history
                            .read(searcher.pawn_keys[1], piece, mv.to),
                        i32::from(
                            searcher.low_ply_history[1][mv.from.dense_index()][mv.to.dense_index()]
                        ),
                    ],
                    [
                        CONTINUATION_HISTORY_LIMIT,
                        PAWN_HISTORY_LIMIT,
                        LOW_PLY_HISTORY_LIMIT
                    ]
                    .map(|limit| sign * limit),
                    "continuation, pawn, low ply: mv={mv:?}, sign={sign}",
                );
            }
        }
    });
}

#[test]
fn tt_cutoff_history_updates_obey_move_and_parent_conditions() {
    let board = staged_picker_fixture();
    let quiet = legal_moves(&board)
        .into_iter()
        .find(|&mv| board.captured_squares(mv).iter().all(Option::is_none))
        .unwrap();
    let capture = legal_moves(&board)
        .into_iter()
        .find(|&mv| board.captured_squares(mv).iter().any(Option::is_some))
        .unwrap();
    let illegal = step(sq(1, 1), sq(1, 2));
    assert!(!legal_moves(&board).contains(&illegal));

    for (alpha, beta, bound, score) in
        [(99, 100, Bound::Lower, 150), (-100, 100, Bound::Exact, 150)]
    {
        with_root_searcher(&board, &[], |searcher| {
            searcher.tt.store(
                search_key(&board),
                4,
                score,
                None,
                bound,
                Some(quiet),
                0,
                false,
            );
            assert_eq!(
                searcher.negamax(&mut board.clone(), 3, alpha, beta, 0, alpha == 99),
                Some(score)
            );
            assert!(
                searcher.history[board.side_to_move().index()][quiet.from.dense_index()]
                    [quiet.to.dense_index()]
                    > 0
            );
        });
    }

    with_root_searcher(&board, &[], |searcher| {
        searcher.tt.store(
            search_key(&board),
            4,
            150,
            None,
            Bound::Lower,
            Some(illegal),
            0,
            false,
        );
        assert_eq!(
            searcher.negamax(&mut board.clone(), 3, 99, 100, 0, true),
            Some(150)
        );
        assert!(
            searcher
                .history
                .iter()
                .flatten()
                .flatten()
                .all(|&value| value == 0)
        );
    });

    let context = record(
        Color::Black,
        PieceKind::GoldGeneral,
        sq(2, 2),
        sq(2, 3),
        None,
    );
    let previous = record(
        Color::White,
        PieceKind::SilverGeneral,
        sq(3, 3),
        sq(3, 4),
        None,
    );
    for (score, bound, cut_node, move_count, changed) in [
        (150, Bound::Lower, true, 4, true),
        (99, Bound::Upper, false, 4, false),
        (150, Bound::Lower, true, 5, false),
    ] {
        with_root_searcher(&board, &[], |searcher| {
            set_contexts(searcher, [Some(context), Some(previous)]);
            searcher.evaluator.refresh_for_test(&board, 2);
            searcher.move_counts[1] = move_count;
            let continuation = continuation_index(context, previous.piece, previous.mv, 1);
            searcher.continuation_history.store(continuation, 0);
            searcher.tt.store(
                search_key(&board),
                if score >= 100 { 4 } else { 3 },
                score,
                None,
                bound,
                Some(capture),
                2,
                false,
            );
            assert_eq!(
                searcher.negamax(&mut board.clone(), 3, 99, 100, 2, cut_node),
                Some(score)
            );
            let actual = searcher.continuation_history.read(continuation);
            assert_eq!(
                actual < 0,
                changed,
                "score={score}, move_count={move_count}"
            );
        });
    }
}

#[cfg(feature = "tuning")]
pub(super) fn fail_low_and_eval_difference_update_recorded_histories() {
    let board = bare_kings();
    let context = record(Color::Black, PieceKind::Rook, sq(2, 2), sq(2, 3), None);
    let quiet = record(
        Color::White,
        PieceKind::GoldGeneral,
        sq(3, 3),
        sq(3, 4),
        None,
    );
    with_root_searcher(&board, &[], |searcher| {
        set_contexts(searcher, [Some(context), Some(quiet)]);
        let pawn = crate::eval::piece_values::pawn_value();
        searcher.static_evals[1] = -pawn;
        searcher.stat_scores[1] = 0;
        searcher.move_counts[1] = 10;
        searcher.pawn_keys[2] = 0x1234;
        let continuation = continuation_index(context, quiet.piece, quiet.mv, 1);
        searcher.continuation_history.store(continuation, 0);
        searcher.history[Color::White.index()][quiet.mv.from.dense_index()]
            [quiet.mv.to.dense_index()] = 0;
        searcher
            .pawn_history
            .store(searcher.pawn_keys[2], quiet.piece, quiet.mv.to, 0);

        searcher.update_fail_low_histories(2, 4, 0, pawn);
        assert!(searcher.continuation_history.read(continuation) > 0);
        assert!(
            searcher.history[Color::White.index()][quiet.mv.from.dense_index()]
                [quiet.mv.to.dense_index()]
                > 0
        );
        assert!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[2], quiet.piece, quiet.mv.to)
                > 0
        );

        let eval_quiet = record(
            Color::White,
            PieceKind::CopperGeneral,
            sq(4, 4),
            sq(4, 5),
            None,
        );
        set_contexts(searcher, [Some(context), Some(eval_quiet)]);
        searcher.static_evals[1] = -pawn;
        searcher.pawn_keys[2] = 0x5678;
        searcher.history[Color::White.index()][eval_quiet.mv.from.dense_index()]
            [eval_quiet.mv.to.dense_index()] = 0;
        searcher
            .pawn_history
            .store(searcher.pawn_keys[2], eval_quiet.piece, eval_quiet.mv.to, 0);
        searcher.update_eval_difference_histories(2, 0, false);
        assert!(
            searcher.history[Color::White.index()][eval_quiet.mv.from.dense_index()]
                [eval_quiet.mv.to.dense_index()]
                > 0
        );
        assert!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[2], eval_quiet.piece, eval_quiet.mv.to)
                > 0
        );

        let tt_hit = record(
            Color::White,
            PieceKind::CopperGeneral,
            sq(5, 5),
            sq(5, 6),
            None,
        );
        set_contexts(searcher, [Some(context), Some(tt_hit)]);
        searcher.static_evals[1] = -pawn;
        searcher.pawn_keys[2] = 0x9abc;
        searcher
            .pawn_history
            .store(searcher.pawn_keys[2], tt_hit.piece, tt_hit.mv.to, 0);
        searcher.update_eval_difference_histories(2, 0, true);
        assert_eq!(
            searcher
                .pawn_history
                .read(searcher.pawn_keys[2], tt_hit.piece, tt_hit.mv.to),
            0
        );
    });
}

#[test]
fn fail_low_updates_recorded_capture_history() {
    let context = record(Color::Black, PieceKind::Rook, sq(2, 2), sq(2, 3), None);
    let capture_board = staged_picker_fixture();
    let capture = step(fs(6, 8), fs(6, 5));
    assert!(legal_moves(&capture_board).contains(&capture));
    let mover = PieceCode::new(Color::Black, PieceKind::Rook).unwrap();
    let victim = PieceKind::Pawn;
    let mut after_capture = capture_board.clone();
    let undo = after_capture.make_move_unchecked(capture, engine_rules());
    let captured = MoveRecord::from_undo(&undo);
    with_root_searcher(&capture_board, &[], |searcher| {
        set_contexts(searcher, [Some(context), Some(captured)]);
        let before = searcher.capture_history.read(&capture_board, capture);
        let source_before = searcher
            .capture_history
            .read_parts(mover, capture.from, victim);
        assert_eq!(
            searcher
                .capture_history
                .read_parts(mover, capture.to, victim),
            before
        );
        searcher.update_fail_low_histories(2, 4, 0, 0);
        let after = searcher
            .capture_history
            .read_parts(mover, capture.to, victim);
        assert!(after > before, "recorded capture: {after} <= {before}");
        assert_eq!(
            searcher.capture_history.read(&capture_board, capture),
            after
        );
        assert_eq!(
            searcher
                .capture_history
                .read_parts(mover, capture.from, victim),
            source_before
        );
    });
}

#[test]
fn previous_quiet_updates_skip_root_null_and_capture() {
    let board = staged_picker_fixture();
    let tt_capture = legal_moves(&board)
        .into_iter()
        .find(|&mv| board.captured_squares(mv).iter().any(Option::is_some))
        .unwrap();
    let older = record(Color::Black, PieceKind::Rook, sq(2, 2), sq(2, 3), None);
    let quiet = record(
        Color::White,
        PieceKind::GoldGeneral,
        sq(3, 3),
        sq(3, 4),
        None,
    );
    let captured = MoveRecord {
        captured: Some(PieceKind::Pawn),
        ..quiet
    };

    for (records, probe, ply) in [
        (vec![], quiet, 0),
        (vec![Some(older), Some(quiet), None], quiet, 3),
        (vec![Some(older), Some(captured)], captured, 2),
    ] {
        with_root_searcher(&board, &[], |searcher| {
            set_contexts(searcher, records);
            let context = continuation_index(older, probe.piece, probe.mv, 1);
            searcher.continuation_history.store(context, 0);
            searcher.history[Color::White.index()][probe.mv.from.dense_index()]
                [probe.mv.to.dense_index()] = 0;
            searcher.pawn_keys[ply as usize] = 0x2468;
            searcher.pawn_history.store(
                searcher.pawn_keys[ply as usize],
                probe.piece,
                probe.mv.to,
                0,
            );
            if ply > 0 {
                searcher.move_counts[(ply - 1) as usize] = 1;
                searcher.tt_hits[(ply - 1) as usize] = false;
                searcher.static_evals[(ply - 1) as usize] = 0;
            }

            searcher.update_tt_cutoff_histories(&board, ply, 3, tt_capture, Some(true));
            searcher.update_eval_difference_histories(ply, 0, false);
            searcher.update_refutation_history(ply, 1000);
            searcher.update_fail_low_histories(ply, 4, 0, 0);

            assert_eq!(searcher.continuation_history.read(context), 0);
            assert_eq!(
                searcher.history[Color::White.index()][probe.mv.from.dense_index()]
                    [probe.mv.to.dense_index()],
                0
            );
            assert_eq!(
                searcher.pawn_history.read(
                    searcher.pawn_keys[ply as usize],
                    probe.piece,
                    probe.mv.to
                ),
                0
            );
        });
    }
}

#[test]
fn pv_alpha_improvement_updates_history_without_killer() {
    let board = bare_kings();
    let moves = legal_moves(&board);
    let best = moves[0];
    with_root_searcher(&board, &[], |searcher| {
        searcher.tt.store(
            search_key(&board),
            0,
            0,
            None,
            Bound::Upper,
            Some(best),
            0,
            false,
        );
        for &mv in &moves {
            let mut child = board.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher
                .tt
                .store(search_key(&child), 4, 0, None, Bound::Exact, None, 1, false);
        }
        assert_eq!(
            searcher.negamax(&mut board.clone(), 2, -10, 10, 0, false),
            Some(0)
        );
        assert!(
            searcher.history[Color::Black.index()][best.from.dense_index()][best.to.dense_index()]
                > 0
        );
        assert_eq!(searcher.killers[0], [None, None]);
    });
}

#[test]
fn post_lmr_continuation_bonus_requires_alpha_improvement() {
    let root = bare_kings();
    let context_move = legal_moves(&root)[0];
    for (value, changed) in [(1, true), (0, false)] {
        with_root_searcher(&root, &[], |searcher| {
            let mut current = root.clone();
            push_path_move(searcher, &mut current, Some(context_move));
            let context = searcher.path_moves[0].record.unwrap();
            let mv = legal_moves(&current)[0];
            let piece = current.piece_at(mv.from).unwrap();
            let continuation = continuation_index(context, piece, mv, 1);
            searcher.continuation_history.store(continuation, 0);

            let mut child = current.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher.tt.store(
                search_key(&child),
                6,
                -value,
                None,
                Bound::Exact,
                None,
                2,
                false,
            );
            // 減深した初回は静止探索で値を読み、αを超えた場合は通常探索で読み直す。
            // 再探索はallNodeなので、子のfail-lowは深さによる種別の免除を必要としない。
            assert_eq!(
                searcher.search_move(&mut current, mv, 4, 0, 10, 1, false, 0, Some(0), true),
                Some(value)
            );
            let actual = searcher.continuation_history.read(continuation);
            if changed {
                assert!(actual > 0, "value={value}");
            } else {
                assert_eq!(actual, 0, "value={value}");
            }
        });
    }
}
