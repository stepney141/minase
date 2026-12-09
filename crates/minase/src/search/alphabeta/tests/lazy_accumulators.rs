//! 評価を読む時点まで累算を保留し、実着手とnull moveの復元を保つ契約。

use super::super::searcher::{AccumulatorUpdate, PendingAccumulator};
use super::*;

#[test]
fn lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs() {
    let net = fixed_network();
    let root = Position::initial();
    let mv = legal_moves(&root)[0];
    let mut child = root.clone();
    child.make_move_unchecked(mv, engine_rules());
    for depth in [0, 1] {
        with_network_root_searcher(&net, &root, &[], |searcher| {
            searcher.tt.store(
                search_key(&child),
                8,
                1234,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            net.take_accumulator_stats();
            let mut current = root.clone();
            assert_eq!(
                searcher.search_move(&mut current, mv, 2, 0, 1, 0, true, depth, None, false),
                Some(-1234)
            );
            assert_eq!(net.take_accumulator_stats().updates(), 0);
            assert_eq!(current, root);
            assert!(searcher.pending_accumulators.iter().all(Option::is_none));
        });
    }
}

#[test]
fn lazy_accumulator_skips_tt_static_eval_when_stand_pat_cuts_off() {
    let net = fixed_network();
    let root = Position::initial();
    let mv = legal_moves(&root)[0];
    let mut child = root.clone();
    child.make_move_unchecked(mv, engine_rules());
    // 同じ局面と窓で、子のTT静的評価だけを変える。
    let scores = [1024, 2048].map(|static_eval| {
        let mut score = None;
        with_network_root_searcher(&net, &root, &[], |searcher| {
            zero_depth_one_corrections(searcher, &root, &[mv]);
            assert!(
                searcher
                    .tt
                    .store_static_eval(search_key(&child), static_eval, false)
            );
            net.take_accumulator_stats();
            let mut current = root.clone();
            score = searcher.search_move(&mut current, mv, 1, 0, 1, 0, true, 0, None, false);
            assert_eq!(net.take_accumulator_stats().updates(), 0);
            assert_eq!(searcher.nodes, 1);
            assert_eq!(current, root);
            assert!(searcher.pending_accumulators.iter().all(Option::is_none));
        });
        let score = score.unwrap();
        assert!((-static_eval..=0).contains(&score));
        score
    });
    assert!(scores[0] > scores[1], "子の高い静的評価は親で低い値になる");
}

#[test]
fn lazy_accumulator_computes_tt_static_eval_parent_before_descending() {
    let net = fixed_network();
    let root = Position::initial();
    let mv = legal_moves(&root)[0];
    let mut child = root.clone();
    child.make_move_unchecked(mv, engine_rules());
    let expected = net.evaluate(&child).unwrap();
    with_network_root_searcher(&net, &root, &[], |searcher| {
        assert!(
            searcher
                .tt
                .store_static_eval(search_key(&child), expected, false)
        );
        net.take_accumulator_stats();
        let mut current = root.clone();
        assert!(
            searcher
                .search_move(
                    &mut current,
                    mv,
                    2,
                    -INFINITY,
                    INFINITY,
                    0,
                    true,
                    1,
                    None,
                    false
                )
                .is_some()
        );
        assert!(searcher.nodes > 1);
        assert!(net.take_accumulator_stats().incremental_updates > 0);
        assert_eq!(
            searcher.evaluator.evaluate(1, child.side_to_move()),
            expected
        );
        searcher.evaluator.assert_accumulator(&child, 1);
        assert_eq!(current, root);
        assert!(searcher.pending_accumulators.iter().all(Option::is_none));
    });
}

#[test]
fn lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read() {
    let net = fixed_network();
    let mut root = position(
        Color::Black,
        &[
            (sq(0, 11), Color::Black, PieceKind::King),
            (sq(11, 0), Color::White, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(5, 3), Color::White, PieceKind::Lion),
        ],
    );
    root.make_move_unchecked(step(sq(5, 5), sq(5, 3)), engine_rules());
    assert!(root.lion_capture_square().is_some());
    let mut child = root.clone();
    child.make_null_move();
    let expected = net.evaluate(&child).unwrap();
    for cutoff in [true, false] {
        with_network_root_searcher(&net, &root, &[], |searcher| {
            if cutoff {
                searcher.tt.store(
                    search_key(&child),
                    8,
                    1234,
                    None,
                    Bound::Exact,
                    None,
                    1,
                    false,
                );
            }
            net.take_accumulator_stats();
            let mut current = root.clone();
            assert!(searcher.search_null_move(&mut current, 0, 0, 0).is_some());
            let counts = net.take_accumulator_stats();
            if cutoff {
                assert_eq!(counts.updates(), 0);
            } else {
                assert!(counts.incremental_updates > 0);
                searcher.evaluator.assert_accumulator(&child, 1);
                assert_eq!(
                    searcher.evaluator.evaluate(1, child.side_to_move()),
                    expected
                );
            }
            assert_eq!(current, root);
            assert!(searcher.pending_accumulators.iter().all(Option::is_none));
        });
    }
}

#[test]
fn pending_move_updates_accumulator_only_once() {
    let net = fixed_network();
    let root = Position::initial();
    let mv = legal_moves(&root)[0];
    let mut child = root.clone();
    let undo = child.make_move_unchecked(mv, engine_rules());
    let expected = net.evaluate(&child).unwrap();
    with_network_root_searcher(&net, &root, &[], |searcher| {
        searcher.pending_accumulators[1] = Some(PendingAccumulator {
            update: AccumulatorUpdate::Move(undo),
            computed: false,
        });
        net.take_accumulator_stats();
        assert_eq!(searcher.evaluate_at(&child, 1), expected);
        assert_eq!(net.take_accumulator_stats().incremental_updates, 1);
        assert_eq!(searcher.evaluate_at(&child, 1), expected);
        assert_eq!(net.take_accumulator_stats().updates(), 0);
        child.unmake_move(searcher.take_accumulator_move(1));
        assert_eq!(child, root);
    });
}
