//! 根の探索と探索窓を検査する。

use super::negamax::with_budgeted_root_searcher;
#[cfg(feature = "tuning")]
use super::pruning::isolated_tuning_test;
use super::*;
use crate::search::REPETITION_BAND_START;
use crate::search::alphabeta::root::{FailHighReduction, RootMoveStats, initial_aspiration_delta};
use crate::search::params;

fn set_root_move_averages(searcher: &mut Searcher<'_>, mv: Move, averages: Option<(i32, i64)>) {
    if let Some((_, stats)) = searcher
        .root_move_stats
        .iter_mut()
        .find(|(recorded, _)| *recorded == mv)
    {
        stats.averages = averages;
    } else {
        searcher.root_move_stats.push((
            mv,
            RootMoveStats {
                effort: 0,
                averages,
            },
        ));
    }
}

fn current_initial_delta(pawn: i32, signed_square_average: i64, worker_index: usize) -> i32 {
    initial_aspiration_delta(
        pawn,
        params::aspiration_delta(),
        params::aspiration_score_width(),
        signed_square_average,
        worker_index,
    )
}

/// 指定した根の値を置換表から返し、探索前のαを上回った2手目以降の回数を返す。
fn counted_root_improvements(scores: &[i32], alpha: i32, beta: i32) -> u64 {
    let position = Position::initial();
    let moves: Vec<_> = legal_moves(&position)
        .into_iter()
        .filter(|&mv| move_order_key(&position, mv).is_none() && !mv.promote)
        .take(scores.len())
        .collect();
    assert_eq!(moves.len(), scores.len());

    let mut changes = 0;
    with_root_searcher(&position, &[], |searcher| {
        let mut results = crate::search::alphabeta::root::RootResults::default();
        results.previous_best = Some(moves[0]);
        searcher.root_results = Some(results);
        let mut ordered = moves.clone();
        searcher.order_root_moves(&position, &mut ordered, None);
        assert_eq!(ordered[0], moves[0]);
        for (&mv, &score) in ordered.iter().zip(scores) {
            let mut child = position.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher.tt.store(
                search_key(&child),
                MAX_PLY,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }
        searcher
            .search_root(&position, &moves, 8, 8, alpha, beta, None)
            .unwrap();
        changes = searcher.shared.take_best_move_changes();
    });
    changes
}

#[test]
fn first_root_move_stats_update_uses_the_score_and_its_signed_square() {
    for (nodes, score, signed_square) in [(7, 3, 9), (7, -3, -9), (0, -2, -4)] {
        let mut stats = RootMoveStats::default();
        stats.update(nodes, score);
        assert_eq!(stats.effort, nodes);
        assert_eq!(stats.averages, Some((score, signed_square)));
    }
}

#[test]
fn subsequent_root_move_stats_accumulate_effort_without_overflow() {
    for (effort, nodes) in [(100, 1), (0, 0), (1 << 62, 1 << 63)] {
        let mut stats = RootMoveStats {
            effort,
            averages: Some((8, 64)),
        };
        stats.update(nodes, 32);
        assert_eq!(stats.effort, effort + nodes);
        let (average, signed_square) = stats.averages.unwrap();
        assert!((8..=32).contains(&average));
        assert!((64..=32 * 32).contains(&signed_square));
    }
}

#[test]
fn subsequent_root_move_averages_blend_old_and_new_scores() {
    let mut stats = RootMoveStats {
        effort: 100,
        averages: Some((0, 0)),
    };
    stats.update(100, 1_000);
    let (average, signed_square) = stats.averages.unwrap();
    assert!((1..1_000).contains(&average), "0 < {average} < 1000");
    assert!(
        (1..1_000_000).contains(&signed_square),
        "0 < {signed_square} < 1000000"
    );
}

#[test]
fn subsequent_root_move_averages_round_negative_fractions_down() {
    let mut stats = RootMoveStats {
        effort: 0,
        averages: Some((0, 0)),
    };
    stats.update(1, -1);
    assert_eq!(stats.averages, Some((-1, -1)));
}

#[test]
fn best_move_change_count_excludes_the_first_and_non_improving_root_moves() {
    assert_eq!(counted_root_improvements(&[20], 0, 100), 0);
    assert_eq!(counted_root_improvements(&[20, 10], 0, 100), 0);
    assert_eq!(counted_root_improvements(&[20, 10, 30], 0, 100), 1);
}

#[test]
fn best_move_change_count_includes_each_aspiration_retry_and_is_taken_once() {
    let position = Position::initial();
    let moves: Vec<_> = legal_moves(&position)
        .into_iter()
        .filter(|&mv| move_order_key(&position, mv).is_none() && !mv.promote)
        .take(2)
        .collect();
    assert_eq!(moves.len(), 2);

    with_root_searcher(&position, &[], |searcher| {
        let first = moves[0];
        let mut results = crate::search::alphabeta::root::RootResults::default();
        results.previous_best = Some(first);
        searcher.root_results = Some(results);
        let mut ordered = moves.clone();
        searcher.order_root_moves(&position, &mut ordered, None);
        assert_eq!(ordered[0], first);
        let delta = current_initial_delta(
            crate::eval::piece_values::pawn_value(),
            0,
            searcher.worker_index,
        );
        // 2手目は初回のβちょうどで打ち切り、広げた窓では再びαを上回る。
        let scores = [0, delta];
        for (&mv, score) in ordered.iter().zip(scores) {
            let mut child = position.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher.tt.store(
                search_key(&child),
                MAX_PLY,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }
        set_root_move_averages(searcher, first, Some((0, 0)));
        assert_eq!(
            searcher
                .search_iteration(
                    &position,
                    &moves,
                    8,
                    &previous_lines(Some((first, 0)), &searcher.pv[0]),
                    1
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap()
                .1,
            scores[1]
        );
        assert_eq!(searcher.shared.take_best_move_changes(), 2);
        assert_eq!(searcher.shared.take_best_move_changes(), 0);
    });
}

#[test]
fn iteration_sets_seek_mate_from_previous_score_before_window_research() {
    let position = bare_kings();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        assert!(!searcher.seek_mate);
        // 欠測でも通常の確定値でも、それまで立っていた印を解除する。
        for (previous_score, average, expected) in [
            (Some(MATE - 1), 0, true),
            (None, MATE - 1, false),
            (Some(MATE - 1), 0, true),
            (Some(DRAW_SCORE), MATE - 1, false),
        ] {
            set_root_move_averages(searcher, moves[0], Some((average, 0)));
            let previous = previous_score.map(|score| (moves[0], score));
            let (_, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    5,
                    &previous_lines(previous, &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            assert!(score.abs() < REPETITION_BAND_START);
            assert_eq!(searcher.seek_mate, expected, "prev={previous_score:?}");
        }
    });
}

// 部分木ノード数は完了反復だけを保存し、次の反復では先頭手を保って残りをノード数の降順に安定整列する。
// 判断の理由は docs/adr/order-root-moves-by-previous-subtree-nodes.md にある。
#[test]
fn completed_root_subtrees_order_the_next_iteration() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        assert!(searcher.completed_root_nodes.is_empty());
        assert!(searcher.current_root_nodes.is_empty());
        let mut prev = None;
        for depth in 1..=2 {
            let before = searcher.nodes;
            let (best, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    depth,
                    &previous_lines(prev, &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            prev = Some((best, score));
            assert!(searcher.current_root_nodes.is_empty());
            let counts = &searcher.completed_root_nodes;
            assert_eq!(counts.len(), moves.len());
            assert_eq!(
                counts.iter().map(|(_, nodes)| nodes).sum::<u64>(),
                searcher.nodes - before
            );
            for mv in &moves {
                assert_eq!(counts.iter().filter(|(m, _)| m == mv).count(), 1);
            }
            let count = |mv: Move| counts.iter().find(|(m, _)| *m == mv).unwrap().1;
            let mut baseline = moves.clone();
            searcher.order_moves(&position, &mut baseline, Some(best), 0);
            let mut ordered = moves.clone();
            searcher.order_root_moves(&position, &mut ordered, None);
            assert_eq!(ordered[0], best);
            assert_eq!(ordered.len(), baseline.len());
            for pair in ordered[1..].windows(2) {
                assert!(count(pair[0]) >= count(pair[1]));
                if count(pair[0]) == count(pair[1]) {
                    assert!(
                        baseline.iter().position(|&mv| mv == pair[0])
                            < baseline.iter().position(|&mv| mv == pair[1])
                    );
                }
            }
            if depth == 2 {
                assert!(counts.iter().any(|(_, nodes)| *nodes > 1));
                assert!(counts.iter().any(|(_, nodes)| *nodes != counts[0].1));
            }
        }
    });
}

// 同点と未記録の手は通常の整列順を保ち、previous_bestは置換表の手より優先する。
#[test]
fn root_node_order_preserves_ties_missing_moves_and_the_preferred_first_move() {
    let position = Position::initial();
    let moves = legal_moves(&position);
    for previous_best in [None, Some(moves[1])] {
        with_root_searcher(&position, &[], |searcher| {
            let tt_move = *moves.last().unwrap();
            searcher.tt.store(
                search_key(&position),
                1,
                0,
                None,
                Bound::Exact,
                Some(tt_move),
                0,
                false,
            );
            if let Some(previous) = previous_best {
                let mut results = crate::search::alphabeta::root::RootResults::default();
                results.previous_best = Some(previous);
                searcher.root_results = Some(results);
            }
            let mut baseline = moves.clone();
            searcher.order_root_moves(&position, &mut baseline, None);
            assert_eq!(baseline[0], previous_best.unwrap_or(tt_move));
            searcher.completed_root_nodes = vec![
                (baseline[0], 1),
                (baseline[2], 0),
                (baseline[3], 10),
                (baseline[4], 20),
                (baseline[5], 10),
            ];
            let mut expected = vec![baseline[0], baseline[4], baseline[3], baseline[5]];
            expected.extend([baseline[1], baseline[2]]);
            expected.extend_from_slice(&baseline[6..]);
            let mut actual = moves.clone();
            searcher.order_root_moves(&position, &mut actual, None);
            assert_eq!(actual, expected);
        });
    }
}

// 根も置換表の補正前の静的評価に、現在の補正を加えて保持する。
#[cfg(feature = "tuning")]
pub(super) fn root_uses_tt_static_evaluation_before_current_correction() {
    let position = bare_kings();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        let evaluated = evaluate(searcher.evaluation, &position);
        let tt_static_eval = if evaluated == 1_000 { -1_000 } else { 1_000 };
        let correction = position_correction(searcher, position.side_to_move(), 0);
        searcher.tt.store(
            search_key(&position),
            0,
            0,
            Some(tt_static_eval),
            Bound::Exact,
            None,
            0,
            false,
        );

        searcher
            .search_root(&position, &moves, 1, 1, -INFINITY, INFINITY, None)
            .unwrap();

        assert_eq!(searcher.static_evals[0], tt_static_eval + correction);
        #[cfg(feature = "search-stats")]
        {
            assert_eq!(searcher.stats.tt_static_eval_uses, 1);
            assert_eq!(searcher.stats.tt_static_eval_stores, 0);
        }
    });
}

// 根の照会ミスでも、補正前の静的評価をPVの探索値なし記録として保存する。
#[test]
fn root_stores_static_eval_only_on_a_tt_miss() {
    assert_root_static_eval_on_a_tt_miss(|_| {});
}

#[cfg(feature = "search-stats")]
#[test]
fn root_counts_static_eval_store_on_a_tt_miss() {
    assert_root_static_eval_on_a_tt_miss(|searcher| {
        assert_eq!(searcher.stats.tt_static_eval_stores, 1);
    });
}

fn assert_root_static_eval_on_a_tt_miss(assert_stats: impl FnOnce(&Searcher<'_>)) {
    let position = bare_kings();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        let raw = evaluate(searcher.evaluation, &position);
        searcher
            .shared
            .external_stop
            .store(true, AtomicOrdering::Relaxed);

        assert_eq!(
            searcher.search_root(&position, &moves, 1, 1, -INFINITY, INFINITY, None),
            None
        );
        let hit = searcher.tt.probe(search_key(&position), 0).unwrap();
        assert_eq!(hit.value, None);
        assert_eq!(hit.static_eval, Some(raw));
        assert_eq!(hit.best_move, None);
        assert!(hit.is_pv);
        assert_stats(searcher);
    });
}

// 読み直し中は前回完了表を参照し、同じ手へ各窓の探索量を加算する。
#[test]
fn root_research_keeps_completed_counts_and_accumulates_each_move() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    with_root_searcher(&position, &history, |searcher| {
        let mut baseline = moves.clone();
        searcher.order_root_moves(&position, &mut baseline, None);
        let promoted = *baseline.last().unwrap();
        let completed = vec![(promoted, 100)];
        searcher.completed_root_nodes.clone_from(&completed);
        // 全ての手が反復による引き分けとなり、各窓で正確に1ノードを使う。
        for expected_count in 1..=2 {
            assert_eq!(
                searcher
                    .search_root(&position, &moves, 5, 5, 0, 1, None)
                    .unwrap()
                    .1,
                DRAW_SCORE
            );
            assert_eq!(searcher.completed_root_nodes, completed);
            assert_eq!(searcher.current_root_nodes.len(), moves.len());
            assert!(
                searcher
                    .current_root_nodes
                    .iter()
                    .all(|(_, nodes)| *nodes == expected_count)
            );
            let mut ordered = moves.clone();
            searcher.order_root_moves(&position, &mut ordered, None);
            assert_eq!(ordered[0], baseline[0]);
            assert_eq!(ordered[1], promoted);
        }
    });
}

// 窓の読み直しで順序と打ち切り位置が変わっても、探索量は手ごとに累積する。
#[test]
fn root_move_stats_accumulate_by_move_across_window_research() {
    let position = quiet_midgame();
    let moves = &legal_moves(&position)[..2];
    let [first, second] = [moves[0], moves[1]];
    let history = repeated_root_children(&position, moves);
    with_root_searcher(&position, &history, |searcher| {
        // 最初の窓では両手、次の窓では先頭へ移した2手目だけを読む。
        assert_eq!(
            searcher.search_root(&position, moves, 1, 1, -1, 1, Some(first)),
            Some((first, DRAW_SCORE))
        );
        assert_eq!(
            searcher.search_root(&position, moves, 1, 1, -1, 0, Some(second)),
            Some((second, DRAW_SCORE))
        );
        assert_eq!(searcher.current_root_nodes, [(first, 1), (second, 2)]);
        assert_eq!(
            searcher
                .root_move_stats
                .iter()
                .map(|&(mv, ref stats)| (mv, stats.effort, stats.averages))
                .collect::<Vec<_>>(),
            [
                (first, 1, Some((DRAW_SCORE, 0))),
                (second, 2, Some((DRAW_SCORE, 0)))
            ]
        );
    });
}

#[test]
fn interrupted_root_iteration_discards_only_current_counts() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    with_budgeted_root_searcher(
        &position,
        &history,
        Some(moves.len() as u64 + 2),
        |searcher| {
            let (best_move, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    2,
                    &previous_lines(None, &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            let completed = searcher.completed_root_nodes.clone();
            let delta = current_initial_delta(
                crate::eval::piece_values::pawn_value(),
                0,
                searcher.worker_index,
            );
            set_root_move_averages(searcher, best_move, Some((-delta, 0)));
            assert!(
                searcher
                    .search_iteration(
                        &position,
                        &moves,
                        5,
                        &previous_lines(Some((best_move, score)), &searcher.pv[0]),
                        1
                    )
                    .map(|lines| (lines[0].mv, lines[0].score))
                    .is_none()
            );
            assert_eq!(searcher.stop_reason, Some(StopReason::NodeLimit));
            assert_eq!(searcher.nodes, moves.len() as u64 + 2);
            assert_eq!(searcher.completed_root_nodes, completed);
            assert!(searcher.current_root_nodes.is_empty());
        },
    );
}

#[test]
fn initial_aspiration_delta_is_symmetric_for_signed_score() {
    assert_eq!(
        initial_aspiration_delta(100, 2, 204, 1_000_000, 0),
        initial_aspiration_delta(100, 2, 204, -1_000_000, 0),
    );
}

#[test]
fn initial_aspiration_delta_worker_term_repeats_every_eight_workers() {
    let base = initial_aspiration_delta(100, 2, 0, 0, 0);
    for (worker_index, expected_worker_term) in [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 1),
        (4, 1),
        (5, 2),
        (6, 2),
        (7, 3),
        (8, 0),
        (11, 1),
    ] {
        assert_eq!(
            initial_aspiration_delta(100, 2, 0, 0, worker_index) - base,
            expected_worker_term,
            "worker={worker_index}"
        );
    }
}

#[test]
fn initial_aspiration_delta_has_a_lower_bound_of_one() {
    // 10 × 2 / 100 + 204 × 0 / (10,000 × 10) + 0 = 0。
    assert_eq!(initial_aspiration_delta(10, 2, 204, 0, 0), 1);
}

#[test]
fn initial_aspiration_delta_uses_i64_for_largest_valid_products() {
    let without_score = initial_aspiration_delta(28_999, 200, 0, 900_060_001, 7);
    let with_score = initial_aspiration_delta(28_999, 200, 400, 900_060_001, 7);
    assert!(without_score > 0);
    assert!(with_score > without_score);
}

#[cfg(feature = "tuning")]
#[test]
fn aspiration_growth_increases_small_deltas() {
    use crate::search::alphabeta::root::grow_aspiration_delta;

    if !isolated_tuning_test(
        module_path!(),
        stringify!(aspiration_growth_increases_small_deltas),
        &[("AspirationGrowth", 150)],
    ) {
        return;
    }
    for delta in [1, 3, 50] {
        assert!(grow_aspiration_delta(delta) > delta);
    }
}

#[test]
fn fail_high_reduction_decreases_each_retry_and_fail_low_resets_the_count() {
    let reduction = FailHighReduction::begin(0);
    let initial = reduction.window_depth(10, 0);
    let first_retry = reduction.after_fail_high();
    let second_retry = first_retry.after_fail_high();
    assert!(first_retry.window_depth(10, 0) < initial);
    assert!(second_retry.window_depth(10, 0) < first_retry.window_depth(10, 0));
    assert_eq!(second_retry.after_fail_low().window_depth(10, 0), initial);
}

#[test]
fn fail_high_recovery_decays_at_iteration_start_and_is_preserved_without_fail_high() {
    let previous = 10;
    let reduction = FailHighReduction::begin(previous);
    let carried = reduction.recovery_after_completion();
    assert!((1..previous).contains(&carried));
    let full = FailHighReduction::begin(0).window_depth(20, 0);
    assert_eq!(full - reduction.window_depth(20, 0), carried);
    assert_eq!(FailHighReduction::begin(1).recovery_after_completion(), 0);
}

#[test]
fn window_depth_combines_fail_high_recovery_and_increase_depth_reductions() {
    let reduction = FailHighReduction::begin(10)
        .after_fail_high()
        .after_fail_high();
    let without_recovery = FailHighReduction::begin(0)
        .after_fail_high()
        .after_fail_high();
    let both = reduction.window_depth(30, 4);
    assert!(both < without_recovery.window_depth(30, 4));
    assert!(both < reduction.window_depth(30, 0));
    assert_eq!(reduction.window_depth(1, 4), 1);
}

// 通常範囲の平均だけを狭い窓の中心に使う。
#[test]
fn aspiration_initial_window_uses_only_eligible_averages() {
    for (case, average, expected, expected_delta) in [
        ("no_average", None, (-INFINITY, INFINITY), None),
        (
            "mate_threshold",
            Some(MATE_THRESHOLD),
            (-INFINITY, INFINITY),
            None,
        ),
        (
            "negative_mate_threshold",
            Some(-MATE_THRESHOLD),
            (-INFINITY, INFINITY),
            None,
        ),
        (
            "repetition_band_start",
            Some(REPETITION_BAND_START),
            (-INFINITY, INFINITY),
            None,
        ),
        (
            "negative_repetition_band_start",
            Some(-REPETITION_BAND_START),
            (-INFINITY, INFINITY),
            None,
        ),
        (
            "just_below_repetition_band",
            Some(REPETITION_BAND_START - 1),
            (REPETITION_BAND_START - 51, INFINITY),
            Some(50),
        ),
        (
            "just_above_negative_repetition_band",
            Some(-REPETITION_BAND_START + 1),
            (-INFINITY, -REPETITION_BAND_START + 51),
            Some(50),
        ),
        ("ordinary", Some(100), (50, 150), Some(50)),
    ] {
        let window = AspirationWindow::initial(average.map(|score| (score, 50)));
        assert_eq!((window.alpha, window.beta), expected, "{case}");
        assert_eq!(window.delta, expected_delta, "{case}");
    }
}

#[test]
fn iteration_uses_full_window_without_a_previous_best_average() {
    let position = bare_kings();
    let moves = legal_moves(&position);
    // 前回値や0を中心に置いた窓では、通常の半幅の最大値200より外になる。
    let score_from_children = -2_048;
    for previous_best in [None, Some(moves[0])] {
        with_root_searcher(&position, &[], |searcher| {
            for &mv in &moves {
                let mut child = position.clone();
                child.make_move_unchecked(mv, engine_rules());
                searcher.tt.store(
                    search_key(&child),
                    MAX_PLY,
                    -score_from_children,
                    None,
                    Bound::Exact,
                    None,
                    1,
                    false,
                );
            }
            let previous = previous_best.map(|best_move| {
                set_root_move_averages(searcher, best_move, None);
                (best_move, 1_000)
            });
            let depth = if previous.is_some() { 2 } else { 1 };
            let (_, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    depth,
                    &previous_lines(previous, &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            assert_eq!(score, score_from_children);
            assert_eq!(searcher.nodes, moves.len() as u64);
        });
    }
}

#[cfg(feature = "tuning")]
#[test]
fn iteration_uses_signed_square_average_to_set_initial_window_width() {
    if !isolated_tuning_test(
        module_path!(),
        stringify!(iteration_uses_signed_square_average_to_set_initial_window_width),
        &[],
    ) {
        return;
    }
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    let pawn = crate::eval::piece_values::pawn_value();
    let mut searched_nodes = [0; 3];
    for ((width, square), searched) in [(204, 0), (204, 1_000_000), (0, 1_000_000)]
        .into_iter()
        .zip(&mut searched_nodes)
    {
        params::set("AspirationScoreWidth", width).unwrap();
        with_root_searcher(&position, &history, |searcher| {
            let best_move = moves[0];
            // 値の大きさの項がなければ引き分け値は下端ちょうどとなる。
            let delta_without_score =
                initial_aspiration_delta(pawn, params::aspiration_delta(), 0, 0, 0);
            set_root_move_averages(
                searcher,
                best_move,
                Some((DRAW_SCORE + delta_without_score, square)),
            );
            let (_, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    2,
                    &previous_lines(Some((best_move, 10_000)), &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            assert_eq!(score, DRAW_SCORE);
            *searched = searcher.nodes;
        });
    }
    assert_eq!(searched_nodes[0], searched_nodes[2]);
    assert!(
        searched_nodes[1] < searched_nodes[0],
        "the wider window avoids a retry"
    );
}

#[test]
fn aspiration_window_endpoints_use_i64_before_normalization() {
    let window = AspirationWindow::initial(Some((1, i32::MAX)));
    assert_eq!((window.alpha, window.beta), (-INFINITY, INFINITY));

    let mut low = AspirationWindow::initial(Some((0, 1)));
    low.delta = Some(i32::MAX);
    low.widen_low(-1);
    assert_eq!((low.alpha, low.beta), (-INFINITY, -1));
    assert_eq!(low.delta, Some(i32::MAX));

    let mut high = AspirationWindow::initial(Some((0, 1)));
    high.delta = Some(i32::MAX);
    high.widen_high(1);
    assert_eq!((high.alpha, high.beta), (-1, INFINITY));
    assert_eq!(high.delta, Some(i32::MAX));
}

#[test]
fn aspiration_fail_low_moves_both_edges_from_the_failed_score() {
    let mut low = AspirationWindow::initial(Some((100, 50)));
    let original_alpha = low.alpha;
    let failed_score = original_alpha - 10;
    low.widen_low(failed_score);
    assert_eq!((low.alpha, low.beta), (failed_score - 50, original_alpha));
}

#[test]
fn aspiration_fail_high_keeps_the_larger_original_alpha() {
    for delta in [50, 200] {
        let mut window = AspirationWindow::initial(Some((100, 50)));
        window.delta = Some(delta);
        let (alpha, beta) = (window.alpha, window.beta);
        let failed_score = beta + 20;
        window.widen_high(failed_score);
        assert_eq!(window.alpha, alpha.max(beta - delta));
        assert_eq!(window.beta, failed_score + delta);
    }
}

#[cfg(feature = "tuning")]
#[test]
fn aspiration_alternating_edge_scores_eventually_fall_inside_the_window() {
    if !isolated_tuning_test(
        module_path!(),
        stringify!(aspiration_alternating_edge_scores_eventually_fall_inside_the_window),
        &[("AspirationGrowth", 150)],
    ) {
        return;
    }
    let mut window = AspirationWindow::initial(Some((1, 1)));
    while 0 <= window.alpha || 0 >= window.beta {
        let previous_delta = window.delta.unwrap();
        if 0 <= window.alpha {
            window.widen_low(0);
        } else {
            window.widen_high(0);
        }
        assert!(
            window.delta.unwrap() > previous_delta,
            "each retry must make progress"
        );
    }
    assert!(window.alpha < 0 && 0 < window.beta);
}

#[test]
fn aspiration_large_delta_reaches_full_window() {
    let mut window = AspirationWindow::initial(Some((0, 10)));
    window.delta = Some(REPETITION_BAND_START + window.alpha);
    window.widen_low(window.alpha);
    assert_eq!(
        window.alpha, -INFINITY,
        "the lower edge hit the repetition band"
    );
    while window.beta != INFINITY {
        let previous_delta = window.delta.unwrap();
        window.widen_high(window.beta);
        assert!(window.delta.unwrap() > previous_delta);
    }
    assert_eq!((window.alpha, window.beta), (-INFINITY, INFINITY));
}

// 引き分け値0を境界に置き、等号とβ打ち切りを検査する。
// 反復までに適用する着手は、全手探索なら合法手数、β打ち切りなら最初の1手となる。
#[test]
fn root_window_classifies_bounds_and_cuts_off_remaining_moves() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    assert!(moves.len() > 1);
    let history = repeated_root_children(&position, &moves);
    for (alpha, beta, bound, expected_nodes) in [
        (0, 1, Bound::Upper, moves.len() as u64),
        (-1, 0, Bound::Lower, 1),
        (-1, 1, Bound::Exact, moves.len() as u64),
    ] {
        with_root_searcher(&position, &history, |searcher| {
            let (best_move, score) = searcher
                .search_root(&position, &moves, 1, 1, alpha, beta, None)
                .unwrap();
            assert_eq!(score, DRAW_SCORE);
            assert_eq!(searcher.nodes, expected_nodes);
            let hit = searcher.tt.probe(search_key(&position), 0).unwrap();
            assert_eq!(hit.value.unwrap().bound, bound);
            assert_eq!(hit.value.unwrap().score, score);
            assert_eq!(hit.best_move, Some(best_move));
            assert_eq!(
                hit.static_eval,
                Some(evaluate(searcher.evaluation, &position))
            );
        });
    }
}

#[test]
fn root_keeps_iteration_depth_and_stores_window_depth() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    with_root_searcher(&position, &history, |searcher| {
        assert_eq!(searcher.fail_high_recovery, 0);
        searcher
            .search_root(&position, &moves, 5, 3, -INFINITY, INFINITY, None)
            .unwrap();

        assert_eq!(searcher.root_depth, 5);
        let value = searcher
            .tt
            .probe(search_key(&position), 0)
            .unwrap()
            .value
            .unwrap();
        assert_eq!(value.depth, 3);
        assert_eq!(value.bound, Bound::Exact);
    });
}

#[test]
fn iteration_applies_decayed_recovery_to_the_first_window_depth() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    let observe_window = |recovery| {
        let mut stored = None;
        with_root_searcher(&position, &history, |searcher| {
            searcher.fail_high_recovery = recovery;
            let lines = searcher
                .search_iteration(&position, &moves, 20, &[], 1)
                .unwrap();
            assert_eq!(lines[0].score, DRAW_SCORE);
            assert_eq!(searcher.root_depth, 20);
            let value = searcher
                .tt
                .probe(search_key(&position), 0)
                .unwrap()
                .value
                .unwrap();
            assert_eq!(value.bound, Bound::Exact);
            stored = Some((u32::from(value.depth), searcher.fail_high_recovery));
        });
        stored.unwrap()
    };
    let initial_recovery = 10;
    let (base_depth, zero_recovery) = observe_window(0);
    let (window_depth, decayed_recovery) = observe_window(initial_recovery);
    assert_eq!(zero_recovery, 0);
    assert!(
        (1..initial_recovery).contains(&decayed_recovery),
        "initial recovery={initial_recovery}, decayed recovery={decayed_recovery}"
    );
    assert_eq!(
        base_depth.checked_sub(window_depth),
        Some(decayed_recovery),
        "base depth={base_depth}, window depth={window_depth}"
    );
}

#[test]
fn completed_fail_high_keeps_iteration_depth_and_sets_recovery() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    with_root_searcher(&position, &history, |searcher| {
        let delta = current_initial_delta(
            crate::eval::piece_values::pawn_value(),
            0,
            searcher.worker_index,
        );
        let best_move = moves[0];
        set_root_move_averages(searcher, best_move, Some((-delta - 1, 0)));
        let (_, score) = searcher
            .search_iteration(
                &position,
                &moves,
                5,
                &previous_lines(Some((best_move, DRAW_SCORE)), &searcher.pv[0]),
                1,
            )
            .map(|lines| (lines[0].mv, lines[0].score))
            .unwrap();

        assert_eq!(score, DRAW_SCORE);
        assert_eq!(searcher.root_depth, 5);
        assert!(searcher.fail_high_recovery > 0);
        let value = searcher
            .tt
            .probe(search_key(&position), 0)
            .unwrap()
            .value
            .unwrap();
        assert_eq!((value.depth, value.bound), (5, Bound::Lower));
    });
}

#[test]
fn fail_low_only_keeps_the_decayed_recovery() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    with_root_searcher(&position, &history, |searcher| {
        let recovery = 10;
        let depth = 20;
        let decayed = FailHighReduction::begin(0).window_depth(depth, 0)
            - FailHighReduction::begin(recovery).window_depth(depth, 0);
        assert!((1..recovery).contains(&decayed));
        searcher.fail_high_recovery = recovery;
        let delta = current_initial_delta(
            crate::eval::piece_values::pawn_value(),
            0,
            searcher.worker_index,
        );
        let best_move = moves[0];
        set_root_move_averages(searcher, best_move, Some((delta + 1, 0)));
        let (_, score) = searcher
            .search_iteration(
                &position,
                &moves,
                depth,
                &previous_lines(Some((best_move, DRAW_SCORE)), &searcher.pv[0]),
                1,
            )
            .map(|lines| (lines[0].mv, lines[0].score))
            .unwrap();

        assert_eq!(score, DRAW_SCORE);
        assert_eq!(searcher.root_depth, depth);
        assert_eq!(searcher.fail_high_recovery, decayed);
        let value = searcher
            .tt
            .probe(search_key(&position), 0)
            .unwrap()
            .value
            .unwrap();
        assert_eq!(u32::from(value.depth) + decayed, depth);
        assert_eq!(value.bound, Bound::Exact);
    });
}

// s == α、s == βのどちらも再探索を要する。
// 同じ引き分け値を全面窓で読む場合よりも探索が増える。
#[test]
fn aspiration_researches_scores_equal_to_either_edge() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let history = repeated_root_children(&position, &moves);
    let delta = current_initial_delta(crate::eval::piece_values::pawn_value(), 0, 0);
    let mut full_window_nodes = 0;
    for (depth, average) in [
        (2, None),
        (2, Some(delta)),
        (5, Some(delta)),
        (5, Some(-delta)),
    ] {
        with_root_searcher(&position, &history, |searcher| {
            let best_move = moves[0];
            set_root_move_averages(searcher, best_move, average.map(|score| (score, 0)));
            let (_, score) = searcher
                .search_iteration(
                    &position,
                    &moves,
                    depth,
                    &previous_lines(Some((best_move, 10_000)), &searcher.pv[0]),
                    1,
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .unwrap();
            assert_eq!(score, DRAW_SCORE);
            if average.is_none() {
                full_window_nodes = searcher.nodes;
                return;
            }
            assert!(
                searcher.nodes > full_window_nodes,
                "a score on the edge must be searched again"
            );
            assert!(searcher.current_root_nodes.is_empty());
            assert_eq!(searcher.completed_root_nodes.len(), moves.len());
            assert!(
                searcher
                    .completed_root_nodes
                    .iter()
                    .all(|&(_, nodes)| nodes > 0)
            );
            let value = searcher
                .tt
                .probe(search_key(&position), 0)
                .unwrap()
                .value
                .unwrap();
            assert_eq!(
                (value.depth, value.bound),
                (depth as u8, Bound::Lower),
                "浅い完了窓は先に保存した深い下界を上書きしない"
            );
        });
    }
}

// fail-lowでもαの更新と独立に最善手を保存し、
// 読み直しではその記録手を先頭に使う。王駒捕獲は適用しないので0ノードとなる。
#[test]
fn root_fail_low_keeps_the_best_bound_move_for_research() {
    let position = position(
        Color::Black,
        &[
            (fs(6, 1), Color::White, PieceKind::King),
            (fs(6, 10), Color::Black, PieceKind::Rook),
            (fs(6, 12), Color::Black, PieceKind::King),
        ],
    );
    let moves = legal_moves(&position);
    let quiet = *moves
        .iter()
        .find(|&&mv| !captures_last_royal(&position, mv))
        .unwrap();
    let history = repeated_root_children(&position, &moves);
    with_root_searcher(&position, &history, |searcher| {
        let key = search_key(&position);
        searcher.tt.store(
            key,
            0,
            DRAW_SCORE,
            None,
            Bound::Exact,
            Some(quiet),
            0,
            false,
        );
        let (best_move, score) = searcher
            .search_root(&position, &moves, 1, 1, MATE, INFINITY, None)
            .unwrap();
        assert_eq!(score, MATE - 1);
        assert!(captures_last_royal(&position, best_move));
        let hit = searcher.tt.probe(key, 0).unwrap();
        assert_eq!(hit.value.unwrap().bound, Bound::Upper);
        assert_eq!(hit.best_move, Some(best_move));
        let before = searcher.nodes;
        assert_eq!(
            searcher.search_root(&position, &moves, 1, 1, -1, 0, None),
            Some((best_move, MATE - 1))
        );
        assert_eq!(searcher.nodes - before, 0);
        assert_eq!(
            searcher.tt.probe(key, 0).unwrap().value.unwrap().bound,
            Bound::Lower
        );
    });
}

// 全ルート手が反復引き分けとなる局面では、各深さで1手につき1ノードを使う。
// 深さ4の完了後に1手だけ読む固定予算で、次のaspiration反復を中断する。
#[test]
fn aspiration_interruption_preserves_the_last_completed_iteration() {
    let position = quiet_midgame();
    let moves = legal_moves(&position);
    let completed_depth = 4;
    let completed_nodes = u64::from(completed_depth) * moves.len() as u64;
    let node_limit = completed_nodes + 1;
    let snapshot = SearchSnapshot::from_parts(
        position.clone(),
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        repeated_root_children(&position, &moves),
        moves,
    )
    .unwrap();

    let handle = start(
        snapshot,
        nodes_limits(node_limit),
        85,
        worker_count(1),
        small_tt(),
    );
    let (progress, finished) = event_reports(drain_raw(&handle));
    handle.join().expect("search thread must not panic");
    assert_eq!(
        progress.iter().map(|entry| entry.0).collect::<Vec<_>>(),
        (1..=completed_depth).collect::<Vec<_>>()
    );
    assert_eq!(finished.depth, completed_depth);
    assert_eq!(finished.nodes, node_limit);
    assert_eq!(finished.stop_reason, StopReason::NodeLimit);
    let last = progress.last().unwrap();
    assert_eq!(finished.best_move, last.4[0]);
    assert_eq!(last.1, finished.score);
    assert_eq!(last.4, finished.pv);
    assert_eq!(last.2, completed_nodes);
    assert!(last.2 < finished.nodes);
}

#[test]
fn iteration_snapshots_previous_pv_before_window_research() {
    let position = bare_kings();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        let (best_move, score) = searcher
            .search_iteration(
                &position,
                &moves,
                1,
                &previous_lines(None, &searcher.pv[0]),
                1,
            )
            .map(|lines| (lines[0].mv, lines[0].score))
            .unwrap();
        assert!(searcher.previous_pv.is_empty());
        assert!(searcher.follow_pv[0]);
        let previous = searcher.pv[0].clone();
        assert!(!previous.is_empty());
        // 王将だけの局面では到達しない平均を与え、窓の読み直しを起こす。
        set_root_move_averages(searcher, best_move, Some((10_000, 0)));
        searcher
            .search_iteration(
                &position,
                &moves,
                5,
                &previous_lines(Some((best_move, score)), &searcher.pv[0]),
                1,
            )
            .map(|lines| (lines[0].mv, lines[0].score))
            .unwrap();
        assert_eq!(searcher.previous_pv, previous);
        assert!(searcher.follow_pv[0]);
    });
}

// 窓外れと再探索中断は、反復間の評価変動に頼らず反復引き分けで作る。
#[test]
fn aspiration_retry_interruption_keeps_fail_high_bound() {
    let board = quiet_midgame();
    let moves = legal_moves(&board);
    let history = repeated_root_children(&board, &moves);
    with_budgeted_root_searcher(&board, &history, Some(1), |searcher| {
        let delta = current_initial_delta(
            crate::eval::piece_values::pawn_value(),
            0,
            searcher.worker_index,
        );
        let best_move = moves[0];
        set_root_move_averages(searcher, best_move, Some((-delta - 1, 0)));
        assert!(
            searcher
                .search_iteration(
                    &board,
                    &moves,
                    5,
                    &previous_lines(Some((best_move, DRAW_SCORE)), &searcher.pv[0]),
                    1
                )
                .map(|lines| (lines[0].mv, lines[0].score))
                .is_none()
        );
        assert_eq!(searcher.nodes, 1);
        assert_eq!(searcher.stop_reason, Some(StopReason::NodeLimit));
        let hit = searcher.tt.probe(search_key(&board), 0).unwrap();
        assert_eq!(hit.value.unwrap().bound, Bound::Lower);
        assert_eq!(hit.value.unwrap().score, DRAW_SCORE);
    });
}

/// 固定したhistory係数で、根の最善手と探索済みの手の更新を検査する。
/// 調整係数の変更を他のテストへ漏らさないよう、`tuning`の子プロセスから呼ぶ。
#[cfg(feature = "tuning")]
pub(super) fn root_history_updates_best_and_only_searched_non_improving_quiets() {
    let board = Position::initial();
    let moves: Vec<_> = legal_moves(&board)
        .into_iter()
        .filter(|&mv| move_order_key(&board, mv).is_none())
        .take(4)
        .collect();
    assert_eq!(moves.len(), 4);

    with_root_searcher(&board, &[], |searcher| {
        let first = moves[0];
        let mut root_results = crate::search::alphabeta::root::RootResults::default();
        root_results.previous_best = Some(first);
        searcher.root_results = Some(root_results);

        let mut ordered = moves.clone();
        searcher.order_root_moves(&board, &mut ordered, None);
        assert_eq!(ordered[0], first);
        let scores = [0, 10, 20, -5];
        for (&mv, score) in ordered.iter().zip(scores) {
            let mut child = board.clone();
            child.make_move_unchecked(mv, engine_rules());
            searcher.tt.store(
                search_key(&child),
                MAX_PLY,
                -score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }
        for (&mv, score) in ordered.iter().zip(scores) {
            let mut child = board.clone();
            child.make_move_unchecked(mv, engine_rules());
            let hit = searcher.tt.probe(search_key(&child), 1).unwrap();
            assert_eq!(hit.value.unwrap().score, -score, "child entry for {mv:?}");
        }

        assert_eq!(
            searcher.search_root(&board, &moves, 8, 8, -10, 100, None),
            Some((ordered[2], scores[2]))
        );
        let history = |mv: Move| {
            searcher.history[Color::Black.index()][mv.from.dense_index()][mv.to.dense_index()]
        };
        assert!(history(ordered[2]) > 0, "根の静かな最善手を加点する");
        assert!(
            history(ordered[3]) < 0,
            "αを上回らなかった探索済みの手を減点する"
        );
        assert_eq!(history(ordered[0]), 0, "αを上回った先頭手は減点しない");
        assert_eq!(
            history(ordered[1]),
            0,
            "後で最善手でなくなってもαを上回った手は減点しない"
        );
    });
}

#[test]
fn interrupted_root_search_does_not_record_the_interrupted_move_or_update_history() {
    let board = bare_kings();
    let moves = legal_moves(&board);
    let history = repeated_root_children(&board, &moves);
    with_budgeted_root_searcher(&board, &history, Some(1), |searcher| {
        assert!(
            searcher
                .search_root(&board, &moves, 1, 1, -1, 1, None)
                .is_none()
        );
        assert_eq!(searcher.nodes, 1);
        assert_eq!(searcher.stop_reason, Some(StopReason::NodeLimit));
        assert_eq!(searcher.shared.take_best_move_changes(), 0);
        let interrupted = searcher
            .current_root_nodes
            .iter()
            .find(|(_, nodes)| *nodes == 0)
            .unwrap()
            .0;
        assert_eq!(searcher.root_move_stats.len(), 1);
        assert!(
            searcher
                .root_move_stats
                .iter()
                .all(|(mv, _)| *mv != interrupted)
        );
        assert!(
            searcher
                .history
                .iter()
                .flatten()
                .flatten()
                .all(|&value| value == 0),
            "中断した根の局所的な探索済み列は更新に使わない"
        );
    });
}

/// 固定したLMR係数で、根の後順手の減深と再探索を検査する。
/// 調整係数の変更を他のテストへ漏らさないよう、`tuning`の子プロセスから呼ぶ。
#[cfg(feature = "tuning")]
pub(super) fn root_lmr_research_records_only_the_final_score() {
    let board = Position::initial();
    let moves: Vec<_> = legal_moves(&board)
        .into_iter()
        .filter(|&mv| move_order_key(&board, mv).is_none() && !mv.promote)
        .take(11)
        .collect();
    assert_eq!(moves.len(), 11);
    let first = moves[0];

    let mut ordered = Vec::new();
    with_root_searcher(&board, &[], |searcher| {
        let mut root_results = crate::search::alphabeta::root::RootResults::default();
        root_results.previous_best = Some(first);
        searcher.root_results = Some(root_results);
        ordered.clone_from(&moves);
        searcher.order_root_moves(&board, &mut ordered, None);
    });
    assert_eq!(ordered[0], first);
    let target = ordered[10];
    let mut target_child = board.clone();
    target_child.make_move_unchecked(target, engine_rules());
    let mut history: Vec<_> = legal_moves(&target_child)
        .into_iter()
        .map(|reply| {
            let mut grandchild = target_child.clone();
            grandchild.make_move_unchecked(reply, engine_rules());
            search_key(&grandchild)
        })
        .collect();
    history.extend([search_key(&board); 2]);
    // 減深探索の値に続いて、反復による引き分けも窓内に入るようにする。
    // 後者を得た手は全幅で読み直し、確定値を根に記録する。
    let reduced_depth = 6;
    let preliminary_score = 100;
    let other_score = DRAW_SCORE - 10;

    with_root_searcher(&board, &history, |searcher| {
        let mut root_results = crate::search::alphabeta::root::RootResults::default();
        root_results.previous_best = Some(first);
        searcher.root_results = Some(root_results);
        for &mv in &ordered {
            let mut child = board.clone();
            child.make_move_unchecked(mv, engine_rules());
            let (depth, root_score) = if mv == target {
                (reduced_depth, preliminary_score)
            } else {
                (MAX_PLY, other_score)
            };
            searcher.tt.store(
                search_key(&child),
                depth,
                -root_score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }
        let initial_hit = searcher.tt.probe(search_key(&target_child), 1).unwrap();
        assert_eq!(u32::from(initial_hit.value.unwrap().depth), reduced_depth);

        assert_eq!(
            searcher.search_root(&board, &moves, 8, 8, other_score - 1, 200, None),
            Some((target, DRAW_SCORE))
        );
        let target_nodes = searcher
            .current_root_nodes
            .iter()
            .find(|(mv, _)| *mv == target)
            .unwrap()
            .1;
        assert!(target_nodes > 2, "全幅の再探索も探索量に数える");
        let saved = searcher
            .tt
            .probe(search_key(&target_child), 1)
            .unwrap()
            .value
            .unwrap();
        assert!(u32::from(saved.depth) > reduced_depth);
        assert_eq!(saved.bound, Bound::Exact, "全幅の再探索で値を確定する");
        assert_eq!(saved.score, -DRAW_SCORE);

        let partial = searcher
            .root_results
            .as_ref()
            .unwrap()
            .partial_result(Some(StopReason::HardLimit))
            .unwrap();
        assert_eq!(partial.score, DRAW_SCORE);
        assert_eq!(partial.pv.first(), Some(&target));
    });
}
