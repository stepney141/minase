//! 探索の呼び出し、置換表の照会、βカット、および最善手の順位の加算条件を検査する。

use super::*;
use crate::search::SearchStats;

fn quiet_position() -> Position {
    position(
        Color::Black,
        &[
            (fs(6, 12), Color::Black, PieceKind::King),
            (fs(6, 10), Color::Black, PieceKind::GoldGeneral),
            (fs(6, 1), Color::White, PieceKind::King),
        ],
    )
}

fn ranks(stats: SearchStats) -> [u64; 4] {
    [
        stats.best_move_rank_1,
        stats.best_move_rank_2,
        stats.best_move_rank_3,
        stats.best_move_rank_4_plus,
    ]
}

fn assert_relations(stats: SearchStats) {
    assert!(stats.null_move_verification_failures <= stats.null_move_verifications);
    assert!(stats.first_move_beta_cutoffs <= stats.beta_cutoffs);
    assert!(stats.beta_cutoffs <= stats.normal_nodes);
    assert!(stats.tt_cutoffs <= stats.tt_hits);
    assert!(stats.tt_hits <= stats.tt_probes);
    assert!(stats.tt_probes <= stats.normal_nodes);
    assert!(stats.quiesce_tt_cutoffs <= stats.quiesce_tt_hits);
    assert!(stats.quiesce_tt_static_eval_uses <= stats.quiesce_tt_hits);
    assert!(stats.quiesce_tt_value_replacements <= stats.quiesce_tt_hits);
    assert!(stats.quiesce_tt_wide_window_cutoff_skips <= stats.quiesce_tt_hits);
    assert!(stats.quiesce_tt_hits <= stats.quiesce_tt_probes);
    assert!(stats.quiesce_tt_probes <= stats.quiesce_nodes);
    assert!(stats.quiesce_check_exemptions <= stats.quiesce_gives_check_calls);
    assert!(stats.quiesce_see_threshold_best_score_raises <= stats.quiesce_see_threshold_prunes);
    assert!(stats.quiesce_low_value_group_nodes <= stats.quiesce_nodes);
    assert!(ranks(stats).iter().sum::<u64>() <= stats.normal_nodes);
}

/// 深さ0の移行は静止探索だけに数える。
/// 捕獲なしとstand-patの出口では置換表を照会し、最大plyの出口だけは照会しない。
#[test]
fn depth_zero_and_quiesce_exits_count_calls_and_actual_probes() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        let mut current = position.clone();
        searcher
            .negamax(&mut current, 0, -INFINITY, INFINITY, 0, false)
            .unwrap();
        searcher
            .quiesce(&mut current, -INFINITY, -INFINITY + 1, 0)
            .unwrap();
        set_test_path_ply(searcher, MAX_PLY);
        searcher
            .quiesce(&mut current, -INFINITY, INFINITY, MAX_PLY)
            .unwrap();
        assert_eq!(
            searcher.stats,
            SearchStats {
                quiesce_nodes: 3,
                quiesce_tt_probes: 2,
                quiesce_tt_hits: 1,
                quiesce_tt_static_eval_uses: 1,
                ..SearchStats::default()
            }
        );
    });
}

/// 同じ表の2回目の通常探索は一致と打ち切りを各1回数える。
/// 置換表による打ち切りを着手のβカットや順位に混ぜない。
#[test]
fn normal_tt_repeat_counts_probe_hit_and_cutoff() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        let mut current = position.clone();
        let first = searcher
            .negamax(&mut current, 1, -INFINITY, INFINITY, 0, false)
            .unwrap();
        assert_eq!(searcher.stats.normal_nodes, 1);
        assert_eq!(searcher.stats.tt_probes, 1);
        assert_eq!(searcher.stats.tt_hits, 0);
        assert!(searcher.stats.quiesce_nodes > 0);
        assert_eq!(ranks(searcher.stats).iter().sum::<u64>(), 1);
        searcher.stats = SearchStats::default();
        assert_eq!(
            searcher.negamax(&mut current, 1, -INFINITY, INFINITY, 0, false),
            Some(first)
        );
        assert_eq!(
            searcher.stats,
            SearchStats {
                normal_nodes: 1,
                tt_probes: 1,
                tt_hits: 1,
                tt_cutoffs: 1,
                ..SearchStats::default()
            }
        );
    });
}

/// 深さ不足の一致は照会と一致だけに数える。
#[test]
fn insufficient_tt_depth_is_a_hit_without_a_cutoff() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        searcher.tt.store(
            search_key(&position),
            0,
            0,
            None,
            Bound::Exact,
            None,
            0,
            false,
        );
        searcher
            .negamax(&mut position.clone(), 1, -INFINITY, INFINITY, 0, false)
            .unwrap();
        assert_eq!(searcher.stats.tt_probes, 1);
        assert_eq!(searcher.stats.tt_hits, 1);
        assert_eq!(searcher.stats.tt_cutoffs, 0);
        assert_relations(searcher.stats);
    });
}

/// 捕獲を探索した後の再照会は静止探索の3項目に数える。
#[test]
fn quiesce_tt_repeat_counts_probe_hit_and_cutoff_separately() {
    let position = position(
        Color::Black,
        &[
            (fs(6, 12), Color::Black, PieceKind::King),
            (fs(3, 10), Color::Black, PieceKind::Rook),
            (fs(3, 4), Color::White, PieceKind::Pawn),
            (fs(6, 1), Color::White, PieceKind::King),
        ],
    );
    with_root_searcher(&position, &[], |searcher| {
        let mut current = position.clone();
        let first = searcher
            .quiesce(&mut current, -INFINITY, INFINITY, 0)
            .unwrap();
        assert!(searcher.stats.quiesce_nodes > 1);
        assert!(searcher.stats.quiesce_tt_probes > 0);
        assert_eq!(searcher.stats.normal_nodes, 0);
        assert_relations(searcher.stats);
        searcher.stats = SearchStats::default();
        assert_eq!(
            searcher.quiesce(&mut current, first, first + 1, 0),
            Some(first)
        );
        assert_eq!(
            searcher.stats,
            SearchStats {
                quiesce_nodes: 1,
                quiesce_tt_probes: 1,
                quiesce_tt_hits: 1,
                quiesce_tt_cutoffs: 1,
                ..SearchStats::default()
            }
        );
    });
}

/// 静止探索の置換表静的評価、stand-patの置き換え、および全窓で見送った打ち切りを別々に数える。
#[test]
fn quiesce_tt_static_eval_replacement_and_wide_window_skip_are_counted() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        zero_position_correction(searcher, &position);
        let stand_pat = evaluate(searcher.evaluation, &position);
        searcher.tt.store(
            search_key(&position),
            0,
            stand_pat + 10,
            Some(stand_pat),
            Bound::Exact,
            None,
            0,
            false,
        );

        assert_eq!(
            searcher.quiesce(&mut position.clone(), -INFINITY, INFINITY, 0),
            Some(stand_pat + 10)
        );
        assert_eq!(searcher.stats.quiesce_tt_static_eval_uses, 1);
        assert_eq!(searcher.stats.quiesce_tt_value_replacements, 1);
        assert_eq!(searcher.stats.quiesce_tt_wide_window_cutoff_skips, 1);
        assert_eq!(searcher.stats.quiesce_tt_cutoffs, 0);
        assert_relations(searcher.stats);
    });
}

/// stand-patで打ち切る照会ミスは静止探索用の探索値なし記録として数える。
#[test]
fn quiesce_static_eval_only_store_is_counted_separately() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        zero_position_correction(searcher, &position);
        let stand_pat = evaluate(searcher.evaluation, &position);
        assert_eq!(
            searcher.quiesce(&mut position.clone(), stand_pat - 2, stand_pat, 0),
            Some(stand_pat)
        );
        assert_eq!(searcher.stats.quiesce_static_eval_stores, 1);
        assert_eq!(searcher.stats.tt_static_eval_stores, 0);
        assert_relations(searcher.stats);
    });
}

/// ヌルムーブの呼び出しは数えるが、手のβカットに含めない。
#[test]
fn null_move_cutoff_counts_its_quiesce_call_without_a_move_cutoff() {
    let position = quiet_position();
    let mut after_null = position.clone();
    after_null.make_null_move();
    let expected = -evaluate(test_network(), &after_null);
    with_root_searcher(&position, &[], |searcher| {
        zero_position_correction(searcher, &after_null);
        assert_eq!(
            searcher.search_null_move(&mut position.clone(), 0, expected, 0),
            Some(expected)
        );
        assert_eq!(searcher.nodes, 0);
        assert_eq!(searcher.stats.normal_nodes, 0);
        assert_eq!(searcher.stats.quiesce_nodes, 1);
        assert_eq!(searcher.stats.beta_cutoffs, 0);
        assert_eq!(ranks(searcher.stats), [0; 4]);
    });
}

/// 捕獲のない子に既知の静的評価を与え、4番目だけが順位を上げるように並べる。
fn with_ranked_quiets(test: impl FnOnce(&mut Searcher<'_>, &Position, usize)) {
    let position = quiet_position();
    let moves = legal_moves(&position);
    with_root_searcher(&position, &[], |searcher| {
        zero_depth_one_corrections(searcher, &position, &moves);
        for (index, &mv) in moves.iter().enumerate() {
            let mut child = position.clone();
            child.make_move_unchecked(mv, engine_rules());
            let child_score = if index == 3 { -100 } else { 0 };
            assert!(
                searcher
                    .tt
                    .store_static_eval(search_key(&child), child_score, false)
            );
            searcher.history[position.side_to_move().index()][mv.from.dense_index()]
                [mv.to.dense_index()] = (moves.len() - index) as i32;
        }
        test(searcher, &position, moves.len());
    });
}

#[test]
fn alpha_improvement_records_the_late_searched_move_rank() {
    with_ranked_quiets(|searcher, position, moves| {
        assert_eq!(
            searcher.negamax(&mut position.clone(), 1, -INFINITY, INFINITY, 0, false),
            Some(100)
        );
        assert_eq!(ranks(searcher.stats), [0, 0, 0, 1]);
        assert_eq!(searcher.stats.beta_cutoffs, 0);
        assert!(
            searcher.stats.quiesce_nodes > moves as u64,
            "the late move must be re-searched"
        );
        assert_relations(searcher.stats);
    });
}

#[test]
fn beta_cutoff_does_not_record_a_best_move_rank() {
    with_ranked_quiets(|searcher, position, _| {
        assert_eq!(
            searcher.negamax(&mut position.clone(), 1, -INFINITY, 100, 0, false),
            Some(100)
        );
        assert_eq!(searcher.stats.beta_cutoffs, 1);
        assert_eq!(searcher.stats.first_move_beta_cutoffs, 0);
        assert_eq!(ranks(searcher.stats), [0; 4]);
        assert_relations(searcher.stats);
    });
}

/// 下限更新なしや中断した走査は順位に含めない。
#[test]
fn fail_low_and_interrupted_nodes_do_not_enter_rank_histogram() {
    let position = quiet_position();
    with_root_searcher(&position, &[], |searcher| {
        searcher
            .negamax(&mut position.clone(), 1, INFINITY - 1, INFINITY, 0, false)
            .unwrap();
        assert_eq!(ranks(searcher.stats), [0; 4]);
    });
    with_root_searcher(&position, &[], |searcher| {
        searcher
            .shared
            .external_stop
            .store(true, AtomicOrdering::Relaxed);
        assert_eq!(
            searcher.negamax(&mut position.clone(), 1, -INFINITY, INFINITY, 0, false),
            None
        );
        assert_eq!(ranks(searcher.stats), [0; 4]);
    });
}

/// Threads=2の実探索で全ワーカー終了後の値を合算する。
/// AddAssignを期待値の計算に使わず、各項目を独立に足して照合する。
#[test]
fn two_worker_search_stats_equal_the_sum_of_worker_counts() {
    let snapshot = snapshot_for(&Position::initial());
    let outcome = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        &snapshot.root_moves,
        NonZeroUsize::MIN,
        &snapshot.history_keys,
        &depth_limits(5),
        &AtomicBool::new(false),
        worker_count(2),
        &small_tt(),
        &mut crate::search::HistoryTables::new(worker_count(2)),
        None,
        &ManualClock::new(Duration::ZERO),
        &AtomicU64::new(0),
        false,
    );
    assert_eq!(outcome.worker_stats.len(), 2);
    let counts = |stats: SearchStats| -> Vec<(String, u64)> {
        stats
            .to_string()
            .split_whitespace()
            .skip(1)
            .map(|item| {
                let (name, count) = item.split_once('=').unwrap();
                (name.to_owned(), count.parse().unwrap())
            })
            .collect()
    };
    let first = counts(outcome.worker_stats[0]);
    let second = counts(outcome.worker_stats[1]);
    let combined = counts(outcome.result.stats);
    for ((a, b), total) in first.iter().zip(&second).zip(&combined) {
        assert_eq!(a.0, total.0);
        assert_eq!(b.0, total.0);
        assert_eq!(a.1 + b.1, total.1, "{}", total.0);
    }
    assert!(outcome.result.stats.normal_nodes > 0);
    assert!(outcome.result.stats.quiesce_nodes > 0);
    assert_relations(outcome.result.stats);
}

/// Threads=1の同じ固定深さ探索で全項目が一致する。
#[test]
fn single_worker_fixed_depth_stats_are_reproducible() {
    let snapshot = snapshot_for(&Position::initial());
    let run = || {
        crate::search::search(
            test_network(),
            &snapshot,
            &depth_limits(4),
            DEFAULT_THREADS,
            &mut small_tt(),
            &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        )
        .unwrap()
        .stats
    };
    let first = run();
    assert_eq!(first, run());
    assert!(first.normal_nodes > 0);
    assert!(first.quiesce_nodes > 0);
    assert!(first.beta_cutoffs > 0);
    assert_relations(first);
}
