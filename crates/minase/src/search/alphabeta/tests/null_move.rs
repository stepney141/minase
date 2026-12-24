//! null move pruningの適用条件、打ち切り回数、および検証探索を検査する。

#[cfg(feature = "search-stats")]
use super::negamax::with_budgeted_root_searcher;
use super::*;
#[cfg(feature = "search-stats")]
use crate::search::alphabeta::pruning::NULL_MOVE_VERIFICATION_MIN_DEPTH;
use crate::search::alphabeta::pruning::{null_move_beta_minimum, razoring_margin};

fn quiet_position_with_material() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(5, 1), Color::Black, PieceKind::GoldGeneral),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    )
}

fn attacked_position_with_material() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(5, 1), Color::Black, PieceKind::GoldGeneral),
            (sq(4, 1), Color::Black, PieceKind::Rook),
            (sq(11, 6), Color::White, PieceKind::Rook),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    )
}

// ゼロ付近の窓と十分高い静的評価を組み合わせ、余裕値の調整と適用除外を分離する。
const SHALLOW_NULL_WINDOW: (i32, i32) = (-1, 0);

#[expect(
    clippy::too_many_arguments,
    reason = "各テストが探索窓・深さ・直前のヌルムーブの有無と禁止区間を独立に指定する"
)]
fn run_candidate(
    board: &Position,
    depth: u32,
    alpha: i32,
    beta: i32,
    ply: u32,
    cut_node: bool,
    nmp_min_ply: Option<u32>,
    previous_null: bool,
) -> (Option<i32>, u32, u64) {
    let mut result = None;
    with_root_searcher(board, &[], |searcher| {
        // ttPvを立ててreverse futilityを除外し、静的評価の余裕を十分に取る。
        assert!(searcher.tt.store_static_eval(
            search_key(board),
            crate::eval::nnue::EVALUATION_LIMIT,
            true,
        ));
        zero_position_correction(searcher, board);
        let mut after_null = board.clone();
        after_null.make_null_move();
        searcher.tt.store(
            search_key(&after_null),
            depth,
            -beta - 50,
            None,
            Bound::Exact,
            None,
            ply + 1,
            false,
        );
        searcher.follow_pv[ply as usize] = true;
        searcher.nmp_min_ply = nmp_min_ply;
        if previous_null {
            searcher.null_move_ply = Some(ply);
        }
        set_test_path_ply(searcher, ply);
        let score = searcher.negamax(&mut board.clone(), depth, alpha, beta, ply, cut_node);
        result = Some((
            score,
            searcher.prior_nmp_fail_high[ply as usize],
            searcher.nodes,
        ));
    });
    result.unwrap()
}

#[test]
fn null_move_requires_cut_node_and_unattacked_royal() {
    let board = quiet_position_with_material();
    assert!(!royal_under_attack(&board));
    let (alpha, beta) = SHALLOW_NULL_WINDOW;
    assert_eq!(
        run_candidate(&board, 1, alpha, beta, 0, false, None, false).1,
        0,
        "cutNodeでないノード"
    );
    let attacked = attacked_position_with_material();
    assert!(royal_under_attack(&attacked));
    assert_eq!(
        run_candidate(&attacked, 1, alpha, beta, 0, true, None, false).1,
        0,
        "王駒に疑似利きが届くノード"
    );
}

#[cfg(feature = "tuning")]
#[test]
fn null_move_skips_a_window_that_touches_the_repetition_band() {
    if !super::pruning::isolated_tuning_test(
        module_path!(),
        stringify!(null_move_skips_a_window_that_touches_the_repetition_band),
        &[("NullMoveEvalMargin", -1000), ("NullMoveEvalDepth", 0)],
    ) {
        return;
    }

    let board = quiet_position_with_material();
    assert!(!royal_under_attack(&board));
    let mut after_null = board.clone();
    after_null.make_null_move();
    for (beta, expected_cutoffs) in [(REPETITION_BAND_START - 1, 1), (REPETITION_BAND_START, 0)] {
        with_root_searcher(&board, &[], |searcher| {
            zero_position_correction(searcher, &board);
            assert!(searcher.tt.store_static_eval(
                search_key(&board),
                crate::eval::nnue::EVALUATION_LIMIT,
                true,
            ));
            // 反復専用帯の値と違い、詰み値は静止探索の置換表打ち切りに使える。
            searcher.tt.store(
                search_key(&after_null),
                0,
                -MATE + 1,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            searcher
                .negamax(&mut board.clone(), 1, beta - 1, beta, 0, true)
                .unwrap();
            assert_eq!(
                searcher.prior_nmp_fail_high[0], expected_cutoffs,
                "β={beta}"
            );
        });
    }
}

#[test]
fn null_move_requires_beta_floor_material_and_non_null_predecessor() {
    let board = quiet_position_with_material();
    let minimum = null_move_beta_minimum(crate::eval::piece_values::pawn_value());
    assert_eq!(
        run_candidate(&board, 1, minimum - 1, minimum, 0, true, None, false).1,
        1,
        "βが下限に等しいノード"
    );
    assert_eq!(
        run_candidate(&board, 1, minimum - 2, minimum - 1, 0, true, None, false,).1,
        0,
        "βが下限より小さいノード"
    );

    let (alpha, beta) = SHALLOW_NULL_WINDOW;
    for (previous_null, fail_highs) in [(false, 1), (true, 0)] {
        assert_eq!(
            run_candidate(&board, 1, alpha, beta, 1, true, None, previous_null).1,
            fail_highs,
            "previous_null={previous_null}"
        );
    }

    let kings = bare_kings();
    assert_eq!(
        run_candidate(&kings, 1, alpha, beta, 0, true, None, false).1,
        0,
        "王駒以外の自駒がないノード"
    );
}

#[test]
fn null_move_respects_verification_minimum_ply() {
    let board = quiet_position_with_material();
    let (alpha, beta) = SHALLOW_NULL_WINDOW;
    assert_eq!(
        run_candidate(&board, 1, alpha, beta, 2, true, Some(3), false).1,
        0,
        "plyがnmpMinPlyより浅い"
    );
    assert_eq!(
        run_candidate(&board, 1, alpha, beta, 2, true, Some(2), false).1,
        1,
        "plyがnmpMinPlyに達した"
    );
}

#[test]
fn prior_nmp_fail_high_accumulates_and_child_slot_resets_on_node_entry() {
    let board = quiet_position_with_material();
    let (alpha, beta) = SHALLOW_NULL_WINDOW;
    with_root_searcher(&board, &[], |searcher| {
        assert!(searcher.nmp_min_ply.is_none());
        assert!(searcher.prior_nmp_fail_high.iter().all(|&count| count == 0));
        zero_position_correction(searcher, &board);
        assert!(searcher.tt.store_static_eval(
            search_key(&board),
            crate::eval::nnue::EVALUATION_LIMIT,
            true,
        ));
        store_null_fail_high(searcher, &board, 1, beta);
        searcher.prior_nmp_fail_high[1] = 9;
        for expected in [1, 2] {
            assert!(
                searcher
                    .negamax(&mut board.clone(), 1, alpha, beta, 0, true)
                    .is_some()
            );
            assert_eq!(searcher.prior_nmp_fail_high[0], expected);
            assert_eq!(
                searcher.prior_nmp_fail_high[1], 0,
                "子の回数は親ノードの各開始時に初期化する"
            );
            searcher.prior_nmp_fail_high[1] = 9;
        }
    });
}

#[test]
fn root_resets_child_nmp_count_on_every_window_search() {
    let board = bare_kings();
    let moves = legal_moves(&board);
    with_root_searcher(&board, &[], |searcher| {
        for count in [7, 9] {
            searcher.prior_nmp_fail_high[1] = count;
            assert!(
                searcher
                    .search_root(&board, &moves, 1, 1, -INFINITY, INFINITY, None)
                    .is_some()
            );
            assert_eq!(searcher.prior_nmp_fail_high[1], 0);
        }
    });
}

#[cfg(feature = "invariants")]
#[test]
#[should_panic(expected = "null move verification state must not reach the root")]
fn root_rejects_active_null_move_verification_state() {
    let board = bare_kings();
    let moves = legal_moves(&board);
    with_root_searcher(&board, &[], |searcher| {
        searcher.nmp_min_ply = Some(1);
        searcher.search_root(&board, &moves, 1, 1, -INFINITY, INFINITY, None);
    });
}

#[test]
fn verification_restores_same_ply_state_after_completed_failure() {
    assert_completed_verification(|_| {});
}

#[cfg(feature = "search-stats")]
#[test]
fn counts_completed_failed_null_move_verification() {
    assert_completed_verification(|searcher| {
        assert_eq!(searcher.stats.null_move_verifications, 1);
        assert_eq!(searcher.stats.null_move_verification_failures, 1);
    });
}

fn assert_completed_verification(assert_stats: impl FnOnce(&Searcher<'_>)) {
    let board = quiet_position_with_material();
    with_root_searcher(&board, &[], |searcher| {
        let saved_static_eval = 12_345;
        let saved_stat_score = 23_456;
        let saved_move_count = 34_567;
        searcher.static_evals[0] = saved_static_eval;
        searcher.tt_pv[0] = true;
        searcher.stat_scores[0] = saved_stat_score;
        searcher.move_counts[0] = saved_move_count;
        searcher.tt_hits[0] = true;
        searcher.nmp_min_ply = Some(77);
        searcher.pv[0].push(legal_moves(&board)[0]);
        let beta = evaluate(searcher.evaluation, &board)
            + razoring_margin(crate::eval::piece_values::pawn_value(), 4)
            + 2;
        let score = searcher
            .search_null_move_verification(&mut board.clone(), 4, beta, 0)
            .unwrap();
        assert!(score < beta);
        assert_eq!(searcher.nmp_min_ply, Some(77));
        assert_eq!(searcher.static_evals[0], saved_static_eval);
        assert!(searcher.tt_pv[0]);
        assert_eq!(searcher.stat_scores[0], saved_stat_score);
        assert_eq!(searcher.move_counts[0], saved_move_count);
        assert!(searcher.tt_hits[0]);
        assert!(searcher.pv[0].is_empty());
        assert_stats(searcher);
    });
}

#[test]
fn verification_restores_same_ply_state_before_propagating_interruption() {
    assert_interrupted_verification(|_| {});
}

#[cfg(feature = "search-stats")]
#[test]
fn does_not_count_interrupted_null_move_verification() {
    assert_interrupted_verification(|searcher| {
        assert_eq!(searcher.stats.null_move_verifications, 0);
        assert_eq!(searcher.stats.null_move_verification_failures, 0);
    });
}

fn assert_interrupted_verification(assert_stats: impl FnOnce(&Searcher<'_>)) {
    let board = quiet_position_with_material();
    with_root_searcher(&board, &[], |searcher| {
        let saved_static_eval = -12_345;
        let saved_stat_score = -23_456;
        let saved_move_count = 45_678;
        searcher.static_evals[0] = saved_static_eval;
        searcher.tt_pv[0] = true;
        searcher.stat_scores[0] = saved_stat_score;
        searcher.move_counts[0] = saved_move_count;
        searcher.tt_hits[0] = true;
        searcher.pv[0].push(legal_moves(&board)[0]);
        searcher
            .shared
            .external_stop
            .store(true, AtomicOrdering::Relaxed);
        let beta = evaluate(searcher.evaluation, &board) + 1;
        assert_eq!(
            searcher.search_null_move_verification(&mut board.clone(), 4, beta, 0),
            None
        );
        assert_eq!(searcher.nmp_min_ply, None);
        assert_eq!(searcher.static_evals[0], saved_static_eval);
        assert!(searcher.tt_pv[0]);
        assert_eq!(searcher.stat_scores[0], saved_stat_score);
        assert_eq!(searcher.move_counts[0], saved_move_count);
        assert!(searcher.tt_hits[0]);
        assert!(searcher.pv[0].is_empty());
        assert_stats(searcher);
    });
}

/// null moveの子と同じ局面の置換表値を用意し、実着手を読まずにfail-highを固定する。
fn store_null_fail_high(searcher: &Searcher<'_>, board: &Position, depth: u32, beta: i32) {
    let mut after_null = board.clone();
    after_null.make_null_move();
    searcher.tt.store(
        search_key(&after_null),
        depth,
        -beta - 50,
        None,
        Bound::Upper,
        None,
        1,
        false,
    );
}

#[cfg(all(feature = "search-stats", feature = "tuning"))]
pub(super) fn verification_starts_at_depth_threshold_and_returns_original_null_score() {
    let threshold = NULL_MOVE_VERIFICATION_MIN_DEPTH;
    let board = quiet_position_with_material();
    for (depth, expected_verifications) in [(threshold - 1, 0), (threshold, 1)] {
        with_root_searcher(&board, &[], |searcher| {
            zero_position_correction(searcher, &board);
            let static_eval = evaluate(searcher.evaluation, &board);
            let beta = static_eval - 200;
            assert!(beta >= null_move_beta_minimum(crate::eval::piece_values::pawn_value()));
            searcher.follow_pv[0] = true;
            searcher.tt.store(
                search_key(&board),
                depth - 1,
                beta,
                None,
                Bound::Lower,
                None,
                0,
                true,
            );
            store_null_fail_high(searcher, &board, depth, beta);
            assert_eq!(
                searcher.negamax(&mut board.clone(), depth, beta - 1, beta, 0, true),
                Some(beta + 50),
                "検証値ではなく元のnull moveの値を返す"
            );
            assert_eq!(searcher.prior_nmp_fail_high[0], 1);
            assert_eq!(
                searcher.stats.null_move_verifications,
                expected_verifications
            );
            assert_eq!(searcher.stats.null_move_verification_failures, 0);
            assert_eq!(searcher.nmp_min_ply, None);
            assert_eq!(searcher.static_evals[0], static_eval);
            assert!(searcher.tt_pv[0]);
            assert!(searcher.pv[0].is_empty());
        });
    }
}

#[cfg(feature = "search-stats")]
#[test]
fn failed_verification_continues_outer_search_after_restoring_state() {
    let board = quiet_position_with_material();
    with_budgeted_root_searcher(&board, &[], Some(1), |searcher| {
        zero_position_correction(searcher, &board);
        let static_eval = crate::eval::nnue::EVALUATION_LIMIT;
        let (alpha, beta) = SHALLOW_NULL_WINDOW;
        let depth = 20;
        searcher.follow_pv[0] = true;
        searcher.tt.store(
            search_key(&board),
            depth - 1,
            alpha,
            Some(static_eval),
            Bound::Upper,
            None,
            0,
            true,
        );
        store_null_fail_high(searcher, &board, depth, beta);
        // 別ワーカーが予算を使い切った状態。実着手をしない検証は完了する。
        searcher
            .shared
            .total_nodes
            .store(1, AtomicOrdering::Relaxed);
        assert_eq!(
            searcher.negamax(&mut board.clone(), depth, alpha, beta, 0, true),
            None,
            "検証がβ未満なら外側の最初の実着手で中断する"
        );
        assert_eq!(searcher.stats.null_move_verifications, 1);
        assert_eq!(searcher.stats.null_move_verification_failures, 1);
        assert_eq!(searcher.prior_nmp_fail_high[0], 0);
        assert_eq!(searcher.nmp_min_ply, None);
        assert_eq!(searcher.static_evals[0], static_eval);
        assert!(searcher.tt_pv[0]);
        assert!(searcher.pv[0].is_empty());
        assert_eq!(searcher.nodes, 0);
        assert_eq!(searcher.stop_reason, Some(StopReason::NodeLimit));
    });
}
