//! 秒読みつき時計の探索と固定時間だけの探索がhard limitで中断した場合の途中結果を検査する。
//! 直前の最善手を読み終えた窓から、開始時のαを上回る最大値と主変化を採用する。

use super::*;
use crate::search::alphabeta::deepening::main_worker_outcome;
use crate::search::alphabeta::root::{RootMoveStats, RootResults, initial_aspiration_delta};
use crate::search::alphabeta::time::uses_partial_results;
use crate::search::params;

/// 根の順序と途中結果の適用条件の境界を列挙する。予算の長短には依存しない。
fn clock_cases() -> Vec<(SearchLimits, bool)> {
    [
        (0, 1000, None, None, None, true),
        (1000, 1000, None, None, None, true),
        (1000, 0, None, None, None, false),
        (1000, 0, None, None, Some(1000), false),
        (0, 1000, Some(5), None, None, false),
        (0, 1000, None, Some(10000), None, false),
        (0, 1000, None, None, Some(1000), false),
    ]
    .into_iter()
    .map(|(remaining, byoyomi, depth, nodes, movetime, eligible)| {
        (
            SearchLimits::new(
                depth,
                nodes,
                movetime,
                Some(ClockLimits::new(remaining, 0, byoyomi, Some(remaining), 0).unwrap()),
            )
            .unwrap(),
            eligible,
        )
    })
    .chain([
        (depth_limits(5), false),
        (nodes_limits(10000), false),
        (movetime_limits(1000), true),
        (
            SearchLimits::new(Some(5), None, Some(1000), None).unwrap(),
            false,
        ),
        (
            SearchLimits::new(None, Some(10000), Some(1000), None).unwrap(),
            false,
        ),
        (infinite_limits(), false),
    ])
    .collect()
}

#[test]
fn partial_requires_previous_best_and_non_upper_maximum_in_the_current_window() {
    let moves = [
        step(sq(0, 0), sq(0, 1)),
        step(sq(1, 0), sq(1, 1)),
        step(sq(2, 0), sq(2, 1)),
        step(sq(3, 0), sq(3, 1)),
        step(sq(4, 0), sq(4, 1)),
    ];
    let mut results = RootResults::default();
    results.begin_window(0);
    results.record(moves[1], 10, 0, &[]);
    assert!(
        results
            .partial_result(Some(StopReason::HardLimit))
            .is_none()
    );
    results.previous_best = Some(moves[0]);
    assert!(
        results
            .partial_result(Some(StopReason::HardLimit))
            .is_none()
    );
    results.record(moves[0], -10, 0, &[]);
    assert_eq!(
        results
            .partial_result(Some(StopReason::HardLimit))
            .unwrap()
            .pv,
        [moves[1]]
    );

    // 最大値が窓の下限以下なら採用しない。等号も上界として除く。
    for score in [-1, 0] {
        results.begin_window(0);
        results.record(moves[0], score, 0, &[]);
        assert!(
            results
                .partial_result(Some(StopReason::HardLimit))
                .is_none()
        );
    }
    results.begin_window(-100);
    results.record(moves[0], -50, -100, &[]);
    // 数値が大きくても、その手を読んだ下限以下なら上界であり候補にしない。
    results.record(moves[1], 100, 100, &[]);
    results.record(moves[2], 10, -50, &[moves[3]]);
    results.record(moves[4], 10, 0, &[]);
    let partial = results.partial_result(Some(StopReason::HardLimit)).unwrap();
    assert_eq!(partial.score, 10);
    assert_eq!(partial.pv, [moves[2], moves[3]]); // 同値なら探索順を保つ。
    for reason in [
        None,
        Some(StopReason::ExternalStop),
        Some(StopReason::SoftLimit),
        Some(StopReason::NodeLimit),
        Some(StopReason::DepthCompleted),
    ] {
        assert!(results.partial_result(reason).is_none());
    }
    results.begin_window(-200);
    results.record(moves[3], 5, -200, &[]);
    assert!(
        results
            .partial_result(Some(StopReason::HardLimit))
            .is_none()
    );
    // 前回の最善手を読み終えても、前の窓のより高い候補は復活しない。
    results.record(moves[0], -200, -200, &[]);
    let partial = results.partial_result(Some(StopReason::HardLimit)).unwrap();
    assert_eq!(partial.score, 5);
    assert_eq!(partial.pv, [moves[3]]);
}

#[test]
fn partial_result_eligibility_matches_limit_matrix() {
    for (limits, expected) in clock_cases() {
        assert_eq!(uses_partial_results(&limits), expected, "{limits:?}");
    }
}

#[test]
fn partial_root_order_moves_only_previous_best_ahead_of_existing_order() {
    let position = bare_kings();
    let roots = legal_moves(&position);
    let tt_move = *roots.last().unwrap();
    with_root_searcher(&position, &[], |searcher| {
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
        let mut ordered = roots.clone();
        searcher.order_moves(&position, &mut ordered, Some(tt_move), 0);

        let mut actual = roots.clone();
        searcher.root_results = Some(RootResults::default());
        searcher.order_root_moves(&position, &mut actual, None);
        assert_eq!(actual, ordered);

        // 3番目を選ぶので、安定移動と先頭との交換を区別できる。
        let previous = ordered.remove(2);
        ordered.insert(0, previous);
        searcher.root_results.as_mut().unwrap().previous_best = Some(previous);
        searcher.order_root_moves(&position, &mut actual, None);
        assert_eq!(actual, ordered);
    });
}
#[test]
fn eligible_hard_interruption_preserves_public_pv_and_root_tt() {
    use crate::search::alphabeta::team::run_search_on_current_thread;
    use crate::search::{CurrentThreadSearchControl, HistoryTables};

    let position = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(2, 4), Color::Black, PieceKind::Rook),
            (sq(8, 8), Color::Black, PieceKind::Rook),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    let mut snapshot = snapshot_for(&position);
    // 各候補は反復で1ノードずつ完了する。時計検査が反復の境界ではなく、
    // 前回の最善手を読み終えた後の窓の途中に来る候補数を選ぶ。
    let count = (2..=snapshot.root_moves.len())
        .rev()
        .find(|&count| {
            let count = count as u64;
            let completed = STOP_CHECK_INTERVAL / count;
            (1..u64::from(MAX_PLY)).contains(&completed)
                && !STOP_CHECK_INTERVAL.is_multiple_of(count)
        })
        .expect("the fixture must reach a clock check inside a later iteration");
    snapshot.root_moves.truncate(count);
    snapshot.history_keys = repeated_root_children(&position, snapshot.root_moves());
    let clock = ManualClock::new(Duration::ZERO);
    let table = small_tt();
    let root_tt = || {
        let hit = table.probe(search_key(&position), 0).unwrap();
        let value = hit.value.unwrap();
        (value.depth, value.score, value.bound, hit.best_move)
    };
    let mut last = None;
    let has_completed_iteration = std::cell::Cell::new(false);
    let limits = movetime_limits(1_000);
    let hard = time_budget(&limits).unwrap().hard;
    let outcome = run_search_on_current_thread(
        test_network().into(),
        &snapshot,
        &limits,
        &table,
        &mut HistoryTables::new(DEFAULT_THREADS),
        &clock,
        &CurrentThreadSearchControl::new(false),
        Some(&mut |progress| {
            last = Some((progress.lines[0].clone(), root_tt()));
            has_completed_iteration.set(true);
        }),
        Some(&mut |_| {
            if has_completed_iteration.get() {
                clock.set(hard);
            }
        }),
    )
    .unwrap();
    assert!(
        last.is_some(),
        "an iteration must complete before the interruption"
    );
    let (completed, completed_tt) = last.unwrap();
    assert_eq!(outcome.stop_reason, StopReason::HardLimit);
    assert_eq!(outcome.result.depth, completed.depth);
    assert_eq!(Some(outcome.result.score), completed.score);
    assert_eq!(outcome.partial_score, Some(DRAW_SCORE));
    assert_eq!(root_tt(), completed_tt);
    let line = &outcome.lines[0];
    assert_eq!(line.moves.first(), Some(&outcome.result.best_move));
    assert_eq!(line.moves, completed.moves);
    assert_pv_is_legal(&position, &line.moves);
}

#[test]
fn hard_interruption_in_aspiration_retry_discards_the_previous_window() {
    let position = bare_kings();
    let roots = legal_moves(&position);
    let best_move = roots[0];
    let history = repeated_root_children(&position, &[best_move]);
    let hard = time_budget(&movetime_limits(1_000)).unwrap().hard;
    let clock = ManualClock::new(Duration::ZERO);
    let stop = AtomicBool::new(false);
    let hit_ns = AtomicU64::new(0);
    let shared = SharedSearch {
        total_nodes: AtomicU64::new(STOP_CHECK_INTERVAL - 1),
        hard_limit: Some(HardLimit {
            duration: hard,
            hit_ns: &hit_ns,
        }),
        ..idle_shared_search(&stop, &clock)
    };
    clock.set(hard + Duration::from_millis(1));

    with_shared_root_searcher(
        test_network(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &history,
        &shared,
        |searcher| {
            let mut results = RootResults::default();
            results.previous_best = Some(best_move);
            searcher.root_results = Some(results);

            // 最善手は1ノードで反復引き分けになる。初回のβをその値に置き、
            // その手で下界を得た直後、読み直しの着手前に時計を検査する。
            let delta = initial_aspiration_delta(
                crate::eval::piece_values::pawn_value(),
                params::aspiration_delta(),
                params::aspiration_score_width(),
                0,
                searcher.worker_index,
            );
            searcher.root_move_stats.push((
                best_move,
                RootMoveStats {
                    averages: Some((DRAW_SCORE - delta, 0)),
                    ..RootMoveStats::default()
                },
            ));
            searcher.nodes = STOP_CHECK_INTERVAL - 1;
            let previous = previous_lines(Some((best_move, DRAW_SCORE)), &[best_move]);
            assert!(
                searcher
                    .search_iteration(&position, &roots, 2, &previous, 1)
                    .is_none()
            );
            assert_eq!(searcher.stop_reason, Some(StopReason::HardLimit));
            assert_eq!(searcher.nodes, STOP_CHECK_INTERVAL);

            let hit = searcher.tt.probe(search_key(&position), 0).unwrap();
            let value = hit.value.unwrap();
            assert_eq!(value.bound, Bound::Lower);
            assert_eq!(value.score, DRAW_SCORE);
            assert_eq!(hit.best_move, Some(best_move));
            assert!(searcher.pv[0].is_empty(), "読み直しの窓では最善手が未完了");
            assert!(
                searcher
                    .root_results
                    .as_ref()
                    .unwrap()
                    .partial_result(searcher.stop_reason)
                    .is_none(),
                "失敗した窓の候補を途中結果に採用しない"
            );
        },
    );
}

#[test]
fn main_worker_outcome_preserves_completed_score_and_depth_when_adopting_partial() {
    let position = Position::initial();
    let roots = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        searcher.root_results = Some(RootResults::default());
        let results = searcher
            .root_results
            .as_mut()
            .expect("eligible searches must track partial results");
        results.previous_best = Some(roots[0]);
        results.begin_window(-INFINITY);
        results.record(roots[0], -2000, -INFINITY, &[]);
        results.record(roots[1], -1000, -2000, &[roots[2]]);
        searcher.stop_reason = Some(StopReason::HardLimit);
        let completed = SearchResult {
            #[cfg(feature = "search-stats")]
            stats: crate::search::SearchStats::default(),
            best_move: roots[0],
            score: 100,
            depth: 3,
            nodes: 0,
        };
        searcher.root_move_stats.push((
            roots[1],
            RootMoveStats {
                effort: 1,
                averages: Some((-750, -562_500)),
            },
        ));
        let outcome = main_worker_outcome(
            searcher,
            completed,
            previous_lines(Some((completed.best_move, completed.score)), &[roots[0]]),
            1000,
        );
        assert_eq!(outcome.result.best_move, roots[1]);
        assert_eq!(outcome.lines[0].pv, [roots[1], roots[2]]);
        assert_eq!(outcome.partial_score, Some(-1000));
        assert_eq!((outcome.result.score, outcome.result.depth), (100, 3));
        assert_eq!(outcome.returned_move_average, Some(-750));
    });
}

#[test]
fn partial_summary_preserves_completed_score_and_records_partial_score() {
    let position = Position::initial();
    let mv = legal_moves(&position)[1];
    let mut child = position.clone();
    child.make_move_unchecked(mv, engine_rules());
    let pv = [mv, legal_moves(&child)[0]];
    let mut main = worker_outcome(0, 3, 11, previous_lines(Some((mv, 100)), &pv));
    main.partial_score = Some(-1000);
    main.returned_move_average = Some(-750);
    let mut previous_search = PreviousSearch::default();

    let outcome = summarize_worker_outcomes(
        &mut [main],
        &mut previous_search,
        11,
        StopReason::HardLimit,
        &ManualClock::new(Duration::from_millis(25)),
    );

    assert_eq!(outcome.result.best_move, mv);
    assert_eq!(outcome.result.score, 100);
    assert_eq!(outcome.result.depth, 3);
    assert_eq!(outcome.partial_score, Some(-1000));
    assert_eq!(outcome.lines, previous_lines(Some((mv, 100)), &pv));
    assert_eq!(outcome.stop_reason, StopReason::HardLimit);
    assert_eq!(previous_search.score_and_average, Some((-1000, -750)));
}
