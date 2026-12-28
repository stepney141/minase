//! correction historyは静的評価に加える（Stockfish src/search.cpp:832, 846-870）。
//! 詰み帯の外で境界と捕獲手の条件を満たすときに、補正後の評価との差で更新する。

use core::cmp::Ordering::{Equal, Greater, Less};

use super::*;
#[cfg(feature = "tuning")]
use crate::eval::nnue::EVALUATION_LIMIT;
#[cfg(feature = "tuning")]
use crate::search::alphabeta::pruning::corrected_static_eval;
use minase_core::Color;

fn shared<'a>(stop: &'a AtomicBool, clock: &'a dyn SearchClock) -> SharedSearch<'a> {
    SharedSearch {
        external_stop: stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock,
        hard_limit: None,
    }
}

fn with_history_worker_searcher<T>(
    histories: &mut crate::search::HistoryTables,
    worker: usize,
    board: &Position,
    test: impl FnOnce(&mut Searcher<'_>) -> T,
) -> T {
    let stop = AtomicBool::new(false);
    let clock = ManualClock::new(Duration::ZERO);
    let shared = shared(&stop, &clock);
    let table = small_tt();
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let repetition_history = RepetitionHistory::new(&[]);
    let mut searcher = new_searcher(
        test_network().into(),
        board,
        MoveRules::standard(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        worker,
        &repetition_history,
        &shared,
        &table,
        &mut butterfly_history,
        &mut capture_history,
        &histories.correction,
        &mut histories.continuation_correction[worker],
        &histories.continuation,
        &histories.pawn,
    );
    test(&mut searcher)
}

fn capture_board() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(5, 4), Color::White, PieceKind::Pawn),
            (sq(5, 3), Color::Black, PieceKind::Rook),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    )
}
fn attacked_board() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::Rook),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    )
}

#[cfg(feature = "tuning")]
pub(super) fn quiescence_stand_pat_beta_cutoff_uses_corrected_static_eval() {
    let board = bare_kings();
    let v = evaluate(test_network(), &board);
    with_root_searcher(&board, &[], |searcher| {
        zero_position_correction(searcher, &board);
        searcher.correction.store(
            board.side_to_move(),
            material_key(&board),
            CorrectionTableKind::Material,
            1024,
        );
        let correction = position_correction(searcher, board.side_to_move(), 0);
        assert_ne!(correction, 0);
        let expected = (v + correction).clamp(-EVALUATION_LIMIT, EVALUATION_LIMIT);

        assert_eq!(
            searcher.quiesce(&mut board.clone(), -INFINITY, expected, 0),
            Some(expected)
        );
    });
}

#[cfg(feature = "tuning")]
pub(super) fn quiescence_stand_pat_clamps_at_evaluation_limit() {
    let board = bare_kings();
    let mut parameters = crate::eval::nnue::test_util::layer_stack_parameters();
    // 上限直前の出力を明示し、特定の駒配置や学習済み重みに依存しない。
    parameters.output_weights.fill(0);
    parameters.unconditional_non_lion_weights[15 * parameters.width..].fill(0);
    parameters.output_bias = (EVALUATION_LIMIT - 1) * parameters.fv_scale;
    let network =
        Network::LayerStack(crate::eval::nnue::LayerStackNetwork::new(parameters).unwrap());
    let v = evaluate(&network, &board);
    with_network_root_searcher(&network, &board, &[], |searcher| {
        zero_position_correction(searcher, &board);
        store_position_correction(searcher, &board, 1024);
        let correction = position_correction(searcher, board.side_to_move(), 0);
        assert!(v < EVALUATION_LIMIT);
        assert!(v + correction > EVALUATION_LIMIT);

        assert_eq!(
            searcher.quiesce(&mut board.clone(), -INFINITY, EVALUATION_LIMIT, 0),
            Some(EVALUATION_LIMIT)
        );
    });
}

#[cfg(feature = "tuning")]
pub(super) fn quiescence_max_ply_returns_uncorrected_static_eval() {
    let board = bare_kings();
    let v = evaluate(test_network(), &board);
    with_root_searcher(&board, &[], |searcher| {
        zero_position_correction(searcher, &board);
        searcher.correction.store(
            board.side_to_move(),
            material_key(&board),
            CorrectionTableKind::Material,
            1024,
        );
        assert_ne!(position_correction(searcher, board.side_to_move(), 0), 0);
        set_test_path_ply(searcher, MAX_PLY);

        assert_eq!(
            searcher.quiesce(&mut board.clone(), -INFINITY, INFINITY, MAX_PLY),
            Some(v)
        );
    });
}

#[cfg(feature = "tuning")]
pub(super) fn quiescence_tt_stores_uncorrected_static_eval() {
    let board = capture_board();
    let key = search_key(&board);
    let v = evaluate(test_network(), &board);
    with_root_searcher(&board, &[], |searcher| {
        zero_position_correction(searcher, &board);
        searcher.correction.store(
            board.side_to_move(),
            material_key(&board),
            CorrectionTableKind::Material,
            1024,
        );
        let correction = position_correction(searcher, board.side_to_move(), 0);
        assert_ne!(correction, 0);
        let s = (v + correction).clamp(-EVALUATION_LIMIT, EVALUATION_LIMIT);
        assert_ne!(s, v);

        let mut current = board.clone();
        assert!(
            searcher
                .quiesce(&mut current, -INFINITY, INFINITY, 0)
                .is_some()
        );
        assert_eq!(searcher.tt.probe(key, 0).unwrap().static_eval, Some(v));
    });
}

#[test]
fn correction_update_applies_one_observation_to_all_five_tables() {
    let board = position(
        Color::Black,
        &[
            (sq(11, 0), Color::Black, PieceKind::King),
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(2, 4), Color::Black, PieceKind::Pawn),
            (sq(6, 5), Color::Black, PieceKind::SilverGeneral),
        ],
    );
    with_root_searcher(&board, &[], |searcher| {
        let side = board.side_to_move();
        let entries = position_correction_entries(&board);
        let [
            _,
            (pawn_key, pawn),
            (minor_key, minor),
            (black_key, black),
            (white_key, white),
        ] = entries;
        let swapped = [
            (minor_key, pawn),
            (pawn_key, minor),
            (white_key, black),
            (black_key, white),
        ];
        assert_ne!(
            pawn_key % 65_536,
            minor_key % 65_536,
            "pawn and minor keys collide"
        );
        assert_ne!(black_key % 65_536, white_key % 65_536, "owner keys collide");
        let before = entries.map(|(key, table)| searcher.correction.read(side, key, table));
        let swapped_before = swapped.map(|(key, table)| searcher.correction.read(side, key, table));
        searcher.apply_correction_bonus(side, 0, 31);
        for ((key, table), before) in entries.into_iter().zip(before) {
            let after = searcher.correction.read(side, key, table);
            assert!(after > before, "{table:?}: {after} <= {before}");
        }
        assert_eq!(
            swapped.map(|(key, table)| searcher.correction.read(side, key, table)),
            swapped_before,
        );
    });
}

#[test]
fn continuation_correction_shares_rotated_contexts_and_uses_the_resulting_previous_piece() {
    let board = bare_kings();
    let at = |file, kind, promote| MoveRecord {
        mv: Move {
            promote,
            ..step(sq(file, 7), sq(file, 8))
        },
        piece: PieceCode::new(Color::Black, kind).unwrap(),
        captured: None,
    };
    let pawn = at(2, PieceKind::Pawn, true);
    let previous = at(4, PieceKind::Pawn, true);
    let gold = at(4, PieceKind::GoldGeneral, false);
    let far = at(6, PieceKind::Rook, false);
    let middle = at(8, PieceKind::SilverGeneral, false);
    let contexts = [
        Some(far),
        None,
        Some(middle),
        None,
        Some(pawn),
        Some(previous),
    ];
    let rotate = |mut record: MoveRecord| {
        let rotate_square =
            |sq: Square| Square::from_dense(BOARD_SQUARE_COUNT - 1 - sq.dense_index()).unwrap();
        record.mv.from = rotate_square(record.mv.from);
        record.mv.to = rotate_square(record.mv.to);
        record.piece = PieceCode::new(Color::White, record.piece.kind().unwrap()).unwrap();
        record
    };
    with_root_searcher(&board, &[], |searcher| {
        let path = |records: [Option<MoveRecord>; 6]| {
            records
                .into_iter()
                .map(|record| PathMove {
                    record,
                    attacking: None,
                })
                .collect()
        };
        searcher.path_moves = path(contexts);
        searcher.continuation_correction.values_mut().fill(0);
        searcher.apply_correction_bonus(Color::Black, 6, 128);
        let clear_position_tables = |searcher: &Searcher<'_>| {
            for side in Color::ALL {
                for (key, table) in position_correction_entries(&board) {
                    searcher.correction.store(side, key, table, 0);
                }
            }
        };
        clear_position_tables(searcher);
        let observe = |searcher: &Searcher<'_>, side| searcher.correction_weighted_sum_at(side, 6);
        let learned = observe(searcher, Color::Black);
        assert!(learned > 0);
        searcher.path_moves = path(contexts.map(|entry| entry.map(rotate)));
        assert_eq!(observe(searcher, Color::White), learned);

        let mut equivalent = contexts;
        equivalent[5] = Some(gold);
        equivalent[4] = Some(MoveRecord {
            mv: Move {
                promote: false,
                ..pawn.mv
            },
            ..pawn
        });
        searcher.path_moves = path(equivalent);
        assert_eq!(observe(searcher, Color::Black), learned);

        for alternative in [None, Some(at(2, PieceKind::GoldGeneral, false))] {
            let mut changed = contexts;
            changed[4] = alternative;
            searcher.path_moves = path(changed);
            assert!(observe(searcher, Color::Black) < learned);
        }
        let mut changed = contexts;
        changed[5] = Some(at(4, PieceKind::Pawn, false));
        searcher.path_moves = path(changed);
        assert_eq!(observe(searcher, Color::Black), 0);

        let at_other_destination = |record: MoveRecord, to| MoveRecord {
            mv: Move { to, ..record.mv },
            ..record
        };
        let mut changed_context = contexts;
        changed_context[4] = Some(at_other_destination(pawn, sq(3, 8)));
        searcher.path_moves = path(changed_context);
        let changed = observe(searcher, Color::Black);
        assert!(changed < learned, "文脈の到達升: {changed} >= {learned}");
        let mut changed_previous = contexts;
        changed_previous[5] = Some(at_other_destination(previous, sq(5, 8)));
        searcher.path_moves = path(changed_previous);
        assert_eq!(observe(searcher, Color::Black), 0, "直前の手の到達升");

        let mut no_context = contexts;
        no_context[4] = None;
        searcher.path_moves = path(no_context);
        let before = observe(searcher, Color::Black);
        searcher.apply_correction_bonus(Color::Black, 6, 128);
        clear_position_tables(searcher);
        let learned = observe(searcher, Color::Black);
        assert!(learned > before);
        searcher.path_moves = path(no_context.map(|entry| entry.map(rotate)));
        assert_eq!(observe(searcher, Color::White), learned);
    });
}

#[test]
fn continuation_correction_updates_the_sentinel_for_each_missing_context() {
    let root = bare_kings();
    with_root_searcher(&root, &[], |searcher| {
        let mut board = root.clone();
        let mv = legal_moves(&board)[0];
        push_path_move(searcher, &mut board, Some(mv));
        let side = board.side_to_move();
        let previous = searcher.path_moves[0].record.unwrap();
        let sentinel = searcher.continuation_correction_indices(side, 1).unwrap()[0];
        searcher.path_moves.resize_with(6, || PathMove {
            record: None,
            attacking: None,
        });
        searcher.path_moves[0].record = None;
        searcher.path_moves[5].record = Some(previous);
        let mut sample = |present_context: Option<usize>| {
            for index in [4, 2, 0] {
                searcher.path_moves[index].record =
                    (Some(index) == present_context).then_some(previous);
            }
            searcher.continuation_correction.store(sentinel, 0);
            searcher.apply_correction_bonus(side, 6, 128);
            searcher.continuation_correction.read(sentinel)
        };
        let all_missing = sample(None);
        for context in [4, 2, 0] {
            assert!(
                all_missing > sample(Some(context)),
                "context index {context}"
            );
        }
    });
}

#[test]
fn continuation_correction_missing_previous_move_uses_constant_and_skips_update() {
    let root = bare_kings();
    with_root_searcher(&root, &[], |searcher| {
        let check_missing_previous = |searcher: &mut Searcher<'_>, board: &Position, ply, fill| {
            let side = board.side_to_move();
            zero_position_correction(searcher, board);
            searcher.continuation_correction.values_mut().fill(fill);
            // 補正ADRは、直前の手がないときは文脈表を引かず定数303を加えると定める。
            assert_eq!(
                searcher.correction_weighted_sum_at(side, ply),
                303,
                "ply={ply}"
            );
            let (key, table) = (material_key(board), CorrectionTableKind::Material);
            let before = searcher.correction.read(side, key, table);
            searcher.apply_correction_bonus(side, ply, 128);
            let after = searcher.correction.read(side, key, table);
            assert!(after > before, "ply={ply}: material {after} <= {before}");
            assert_eq!(
                searcher
                    .continuation_correction
                    .values()
                    .iter()
                    .position(|&value| value != fill),
                None,
                "ply={ply}: changed continuation entry",
            );
        };
        check_missing_previous(searcher, &root, 0, 200);

        let mut after_null = root.clone();
        push_path_move(searcher, &mut after_null, None);
        check_missing_previous(searcher, &after_null, 1, -200);

        let reply = legal_moves(&after_null)[0];
        push_path_move(searcher, &mut after_null, Some(reply));
        store_position_correction(searcher, &after_null, 0);
        searcher.continuation_correction.values_mut().fill(0);
        assert_eq!(
            searcher.correction_weighted_sum_at(after_null.side_to_move(), 2),
            0
        );
    });
}

#[test]
fn position_correction_is_shared_between_worker_searchers() {
    let board = bare_kings();
    let mut histories = crate::search::HistoryTables::new(worker_count(2));
    let side = board.side_to_move();
    let key = material_key(&board);
    let continuation_index = 17;
    let second_local_before = histories.continuation_correction[1].read(continuation_index);
    let learned = with_history_worker_searcher(&mut histories, 0, &board, |searcher| {
        let before = searcher
            .correction
            .read(side, key, CorrectionTableKind::Material);
        let local_before = searcher.continuation_correction.read(continuation_index);
        searcher
            .correction
            .update(side, key, CorrectionTableKind::Material, 128, 128);
        searcher
            .continuation_correction
            .update(continuation_index, 128, 128);
        let after = searcher
            .correction
            .read(side, key, CorrectionTableKind::Material);
        assert!(after > before);
        assert!(searcher.continuation_correction.read(continuation_index) > local_before);
        after
    });

    with_history_worker_searcher(&mut histories, 1, &board, |searcher| {
        assert_eq!(
            searcher
                .correction
                .read(side, key, CorrectionTableKind::Material),
            learned
        );
        assert_eq!(
            searcher.continuation_correction.read(continuation_index),
            second_local_before
        );
    });
}

/// 子の置換表に既知の値を置き、親の更新契約だけを検査する。
#[test]
fn correction_negamax_update_conditions() {
    check_negamax_correction_updates(
        [
            (bare_kings(), 320, Bound::Exact, Greater, false, 2),
            (bare_kings(), -320, Bound::Exact, Equal, false, 2),
            (bare_kings(), -320, Bound::Upper, Less, false, 2),
            (bare_kings(), 320, Bound::Lower, Greater, false, 2),
            (bare_kings(), 320, Bound::Upper, Equal, false, 2),
            (bare_kings(), -320, Bound::Lower, Equal, false, 2),
            (capture_board(), 320, Bound::Exact, Equal, true, 2),
            (capture_board(), -320, Bound::Upper, Less, true, 2),
            (capture_board(), 320, Bound::Lower, Equal, true, 2),
            (attacked_board(), 320, Bound::Exact, Equal, false, 2),
            (bare_kings(), 320, Bound::Exact, Greater, false, 3),
        ],
        0,
        Equal,
    );
}

#[cfg(feature = "tuning")]
#[test]
fn correction_negamax_learns_from_corrected_eval_when_raw_eval_equals_score() {
    if !super::pruning::isolated_tuning_test(
        module_path!(),
        "correction_negamax_learns_from_corrected_eval_when_raw_eval_equals_score",
        &[("CorrectionMaterialWeight", 100), ("CorrectionBonus", 20)],
    ) {
        return;
    }
    check_negamax_correction_updates(
        [(bare_kings(), 0, Bound::Exact, Greater, false, 2)],
        -512,
        Less,
    );
}

fn check_negamax_correction_updates(
    cases: impl IntoIterator<Item = (Position, i32, Bound, core::cmp::Ordering, bool, u32)>,
    initial_cell: i16,
    expected_eval_change: core::cmp::Ordering,
) {
    let nnue = test_network();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let stop = AtomicBool::new(false);
    let clock = ManualClock::new(Duration::ZERO);
    let shared = shared(&stop, &clock);
    for (mut board, delta, bound, expected_change, capture, depth) in cases {
        let key = material_key(&board);
        let eval = evaluate(nnue, &board);
        let score = eval + delta;
        let (alpha, beta) = match bound {
            Bound::Exact => (-INFINITY, INFINITY),
            Bound::Upper => (score + 100, score + 200),
            Bound::Lower => (score - 200, score - 100),
        };
        let table = TranspositionTable::new(1).unwrap();
        let rules = MoveRules::standard();
        let mut moves = Vec::new();
        MoveGenerator::new(rules).generate_moves(&board, &mut moves);
        let first = *moves
            .iter()
            .find(|&&mv| board.captured_squares(mv).iter().any(Option::is_some) == capture)
            .unwrap();
        // 深さ3の対照では根に記録手がない場合も同じ更新条件を確かめる。
        if depth == 2 {
            table.store(
                search_key(&board),
                0,
                0,
                None,
                Bound::Upper,
                Some(first),
                0,
                false,
            );
        }
        for mv in moves {
            let undo = board.make_move_unchecked(mv, rules);
            table.store(
                search_key(&board),
                8,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            board.unmake_move(undo);
        }
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            rules,
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        // 深さ2ではfollowPVのPVノードとしてS1を除き、補正表の更新条件だけを検査する。
        if depth == 2 {
            assert!(beta - alpha > 1);
            searcher.follow_pv[0] = true;
        }
        store_position_correction(&searcher, &board, initial_cell);
        let before = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);
        assert_eq!(
            searcher.negamax(&mut board, depth, alpha, beta, 0, false),
            Some(score)
        );
        assert_eq!(searcher.static_evals[0].cmp(&eval), expected_eval_change);
        let hit = table.probe(search_key(&board), 0).unwrap();
        assert_eq!(hit.value.unwrap().bound, bound);
        assert_eq!(hit.value.unwrap().score, score);
        assert_eq!(
            board
                .captured_squares(hit.best_move.unwrap())
                .iter()
                .any(Option::is_some),
            capture
        );
        assert_eq!(royal_under_attack(&board), board == attacked_board());
        let after = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);
        assert_eq!(
            after.cmp(&before),
            expected_change,
            "delta={delta}, bound={bound:?}, capture={capture}, depth={depth}"
        );
    }
}

#[test]
fn correction_negamax_score_boundaries_tt_cutoffs_and_interruption() {
    assert_eq!(
        crate::eval::piece_values::pawn_value(),
        100,
        "固定ネットの歩兵価値"
    );
    let nnue = test_network();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    for score in [
        MATE_THRESHOLD,
        -MATE_THRESHOLD,
        MATE - 1,
        -MATE + 1,
        29_486,
        -29_486,
    ] {
        let stop = AtomicBool::new(false);
        let clock = ManualClock::new(Duration::ZERO);
        let shared = shared(&stop, &clock);
        let mut board = bare_kings();
        let table = TranspositionTable::new(1).unwrap();
        let rules = MoveRules::standard();
        let mut moves = Vec::new();
        MoveGenerator::new(rules).generate_moves(&board, &mut moves);
        for mv in moves {
            let undo = board.make_move_unchecked(mv, rules);
            table.store(
                search_key(&board),
                2,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            board.unmake_move(undo);
        }
        let key = material_key(&board);
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            rules,
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        searcher
            .correction
            .update(Color::Black, key, CorrectionTableKind::Material, 5, 128);
        let before = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);
        assert_eq!(
            searcher.negamax(&mut board, 2, -INFINITY, INFINITY, 0, false),
            Some(score),
            "article_31_fourfold score={score}"
        );
        let after = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);
        if score == 29_486 {
            assert!(after > before);
        } else {
            assert_eq!(after, before);
        }
    }
    for interrupted in [false, true] {
        let stop = AtomicBool::new(interrupted);
        let clock = ManualClock::new(Duration::ZERO);
        let shared = shared(&stop, &clock);
        let mut board = bare_kings();
        let table = TranspositionTable::new(1).unwrap();
        if !interrupted {
            table.store(
                search_key(&board),
                2,
                320,
                None,
                Bound::Exact,
                None,
                0,
                false,
            );
        }
        let key = material_key(&board);
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            MoveRules::standard(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        searcher
            .correction
            .update(Color::Black, key, CorrectionTableKind::Material, 31, 128);
        let before = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);
        assert_eq!(
            searcher.negamax(&mut board, 2, -INFINITY, INFINITY, 0, false),
            if interrupted { None } else { Some(320) }
        );
        assert_eq!(
            searcher
                .correction
                .read(Color::Black, key, CorrectionTableKind::Material),
            before
        );
    }
}

#[test]
fn correction_root_updates_only_after_completed_search() {
    let nnue = test_network();
    // 補正の換算倍率に頼らず、通常範囲の子の値と根の静的評価に残差を作る。
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let board = bare_kings();
    let score = evaluate(nnue, &board) + 320;
    let rules = MoveRules::standard();
    let moves = legal_moves(&board);

    for interrupted in [false, true] {
        let stop = AtomicBool::new(interrupted);
        let clock = ManualClock::new(Duration::ZERO);
        let shared = shared(&stop, &clock);
        let table = TranspositionTable::new(1).unwrap();
        let mut child = board.clone();
        for &mv in &moves {
            let undo = child.make_move_unchecked(mv, rules);
            table.store(
                search_key(&child),
                8,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            child.unmake_move(undo);
        }
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            rules,
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        let key = material_key(&board);
        searcher
            .correction
            .store(Color::Black, key, CorrectionTableKind::Material, -128);
        let initial = searcher
            .correction
            .read(Color::Black, key, CorrectionTableKind::Material);

        let result = searcher.search_root(&board, &moves, 2, 2, -INFINITY, INFINITY, None);
        if interrupted {
            assert_eq!(result, None);
            assert_eq!(
                searcher
                    .correction
                    .read(Color::Black, key, CorrectionTableKind::Material),
                initial
            );
        } else {
            assert_eq!(result.map(|(_, value)| value), Some(score));
            assert!(
                searcher
                    .correction
                    .read(Color::Black, key, CorrectionTableKind::Material)
                    > initial
            );
        }
    }
}

#[cfg(feature = "tuning")]
pub(super) fn correction_changes_futility_estimate() {
    let nnue = test_network();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let stop = AtomicBool::new(false);
    let clock = ManualClock::new(Duration::ZERO);
    let shared = shared(&stop, &clock);
    let board = bare_kings();
    let quiets = legal_moves(&board);
    let history = repeated_root_children(&board, &quiets);
    let raw = evaluate(nnue, &board);
    let alpha = raw + 10 * crate::eval::piece_values::pawn_value();
    let mut corrections = Vec::new();
    let mut scores = Vec::new();
    let mut nodes = Vec::new();
    // 更新量ではなく表の値を固定し、重みが変わっても同じ2状態を比較する。
    for table_value in [-512, 512] {
        let mut board = board.clone();
        let table = TranspositionTable::new(1).unwrap();
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&history);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            MoveRules::standard(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            -1000,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        table.store(
            search_key(&board),
            0,
            0,
            None,
            Bound::Upper,
            Some(quiets[0]),
            0,
            true,
        );
        zero_position_correction(&mut searcher, &board);
        store_position_correction(&searcher, &board, table_value);
        let correction = position_correction(&searcher, Color::Black, 0);
        let score = searcher
            .negamax(&mut board, 1, alpha, alpha + 2, 0, false)
            .unwrap();
        assert!(score < alpha);
        assert!(score.abs() < MATE_THRESHOLD);
        assert_eq!(
            searcher.static_evals[0],
            corrected_static_eval(raw, correction)
        );
        corrections.push(correction);
        scores.push(score);
        nodes.push(searcher.nodes);
    }
    assert_eq!(nodes, [1, 1]);
    assert!(corrections[1] > corrections[0]);
    assert_eq!(scores[1] - scores[0], corrections[1] - corrections[0]);
}

#[test]
fn correction_search_move_and_null_move_propagate_position_keys() {
    let nnue = test_network();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let stop = AtomicBool::new(false);
    let clock = ManualClock::new(Duration::ZERO);
    let shared = shared(&stop, &clock);
    let rules = MoveRules::standard();
    let table = TranspositionTable::new(1).unwrap();
    let mut changed = 0;
    for mut board in minase_core::test_util::bench_positions() {
        let root_material = material_key(&board);
        let root_placement = correction_piece_keys(&board);
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &board,
            rules,
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        assert_eq!(searcher.material_keys[0], root_material);
        assert_eq!(searcher.minor_keys[0], root_placement.minor);
        assert_eq!(searcher.non_pawn_keys[0], root_placement.non_pawn);
        let mut moves = Vec::new();
        MoveGenerator::new(rules).generate_moves(&board, &mut moves);
        for mv in moves {
            if captures_last_royal(&board, mv) {
                continue;
            }
            let undo = board.make_move_unchecked(mv, rules);
            let expected_material = material_key(&board);
            let expected_placement = correction_piece_keys(&board);
            board.unmake_move(undo);
            searcher.material_keys[1] = !expected_material;
            searcher.minor_keys[1] = !expected_placement.minor;
            searcher.non_pawn_keys[1] = expected_placement.non_pawn.map(|key| !key);
            assert!(
                searcher
                    .search_move(&mut board, mv, 1, 10_000, 10_001, 0, true, 0, None, false)
                    .is_some()
            );
            assert_eq!(searcher.material_keys[1], expected_material);
            assert_eq!(searcher.minor_keys[1], expected_placement.minor);
            assert_eq!(searcher.non_pawn_keys[1], expected_placement.non_pawn);
            assert_eq!(searcher.material_keys[0], root_material);
            assert_eq!(searcher.minor_keys[0], root_placement.minor);
            assert_eq!(searcher.non_pawn_keys[0], root_placement.non_pawn);
            assert_eq!(material_key(&board), root_material);
            assert_eq!(correction_piece_keys(&board), root_placement);
            changed += usize::from(
                expected_material != root_material || expected_placement != root_placement,
            );
        }
    }
    assert!(changed > 0);
    let mut board = capture_board();
    let root_material = material_key(&board);
    let root_placement = correction_piece_keys(&board);
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let correction_values = new_correction_values();
    let repetition_history = RepetitionHistory::new(&[]);
    let mut searcher = new_searcher(
        nnue.into(),
        &board,
        rules,
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        0,
        &repetition_history,
        &shared,
        &table,
        &mut butterfly_history,
        &mut capture_history,
        &correction_values,
        &mut shared_histories.continuation_correction[0],
        &shared_histories.continuation,
        &shared_histories.pawn,
    );
    searcher.material_keys[1] = !root_material;
    searcher.minor_keys[1] = !root_placement.minor;
    searcher.non_pawn_keys[1] = root_placement.non_pawn.map(|key| !key);
    assert!(
        searcher
            .search_null_move(&mut board, 0, INFINITY, 0)
            .is_some()
    );
    assert_eq!(searcher.material_keys[1], root_material);
    assert_eq!(searcher.minor_keys[1], root_placement.minor);
    assert_eq!(searcher.non_pawn_keys[1], root_placement.non_pawn);
    assert_eq!(material_key(&board), root_material);
    assert_eq!(correction_piece_keys(&board), root_placement);
}

#[test]
fn correction_histories_survive_the_next_search_team_start() {
    let threads = DEFAULT_THREADS;
    let snapshot = snapshot_for(&quiet_midgame());
    let table = small_tt();
    let mut histories = crate::search::HistoryTables::new(threads);
    let first = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        &snapshot.root_moves,
        NonZeroUsize::MIN,
        &snapshot.history_keys,
        &depth_limits(3),
        &AtomicBool::new(false),
        threads,
        &table,
        &mut histories,
        None,
        &ManualClock::new(Duration::ZERO),
        &AtomicU64::new(0),
        false,
    );
    assert_eq!(first.stop_reason, StopReason::DepthCompleted);
    let (position_index, position_value) = histories
        .correction
        .values()
        .iter()
        .enumerate()
        .find_map(|(index, value)| {
            let value = value.load(AtomicOrdering::Relaxed);
            (value != -5).then_some((index, value))
        })
        .expect("the first search must update position correction history");
    let (continuation_index, continuation_value) = histories.continuation_correction[0]
        .values()
        .iter()
        .copied()
        .enumerate()
        .find(|&(_, value)| value != 5)
        .expect("the first search must update continuation correction history");
    let second = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        &snapshot.root_moves,
        NonZeroUsize::MIN,
        &snapshot.history_keys,
        &depth_limits(3),
        &AtomicBool::new(true),
        threads,
        &table,
        &mut histories,
        None,
        &ManualClock::new(Duration::ZERO),
        &AtomicU64::new(0),
        false,
    );
    assert_eq!(second.stop_reason, StopReason::ExternalStop);
    assert_eq!(second.result.nodes, 0);
    assert_eq!(
        histories.correction.values()[position_index].load(AtomicOrdering::Relaxed),
        position_value
    );
    assert_eq!(
        histories.continuation_correction[0].read(continuation_index),
        i32::from(continuation_value)
    );
}
