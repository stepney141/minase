//! 補正後の静的評価による良化判定を検査する。

use super::*;
#[cfg(feature = "tuning")]
use crate::search::alphabeta::pruning::corrected_static_eval;
use crate::search::alphabeta::{negamax::improving, pruning::is_improving};
// Stockfish src/search.cpp:883。等号と比較相手がない場合は偽とする。
#[test]
fn improving_requires_a_strictly_greater_evaluation() {
    for (current, expected) in [(99, false), (100, false), (101, true)] {
        assert!(!is_improving(current, None));
        assert_eq!(is_improving(current, Some(100)), expected);
    }
}

#[test]
fn improving_reads_exactly_the_two_plies_earlier_slot() {
    let evals = [200, 200, 100, 200, 200];
    assert!(!improving(&evals, 101, 0));
    assert!(!improving(&evals, 101, 1));
    assert!(improving(&evals, 101, 4));
}

#[test]
fn static_evaluation_is_saved_on_the_null_move_path() {
    let board = bare_kings();
    let mut child = board.clone();
    child.make_null_move();
    with_root_searcher(&board, &[], |searcher| {
        zero_position_correction(searcher, &child);
        assert!(
            searcher
                .tt
                .store_static_eval(search_key(&child), 125, false)
        );
        searcher.static_evals[1] = -125;
        let score = searcher.search_null_move(&mut board.clone(), 1, -1, 0);
        assert!(score.is_some());
        assert_eq!(searcher.static_evals[1], 125);
    });
}

// 良化はlmrDepthに影響し得るが、futility pruning自体の適用を妨げない。
#[test]
fn quiet_futility_prunes_even_when_the_position_is_improving() {
    let board = bare_kings();
    let moves = legal_moves(&board);
    let history = repeated_root_children(&board, &moves);
    let static_eval = evaluate(test_network(), &board);
    let alpha = static_eval + 10 * crate::eval::piece_values::pawn_value();
    for improved in [false, true] {
        with_repetition_root_searcher(
            test_network(),
            &board,
            engine_rules(),
            SearchRepetition::ForbidFourth,
            &history,
            |searcher| {
                searcher.tt.store(
                    search_key(&board),
                    0,
                    0,
                    None,
                    Bound::Upper,
                    Some(moves[0]),
                    2,
                    true,
                );
                zero_position_correction(searcher, &board);
                searcher.static_evals[0] = static_eval - i32::from(improved);
                assert!(!royal_under_attack(&board));
                set_test_path_ply(searcher, 2);
                let score = searcher
                    .negamax(&mut board.clone(), 1, alpha, alpha + 2, 2, false)
                    .unwrap();
                assert_eq!(
                    searcher.static_evals[2] > searcher.static_evals[0],
                    improved
                );
                assert!(score < alpha && score.abs() < MATE_THRESHOLD);
                assert_eq!(searcher.nodes, 1, "improved={improved}");
            },
        );
    }
}

// Stockfish src/search.cpp:846-884。現在と2手前の双方に補正を含めて比べる。
#[cfg(feature = "tuning")]
pub(super) fn improving_uses_corrected_evaluations() {
    let board = bare_kings();
    for (previous_difference, expected_improving) in [(1, true), (0, false)] {
        with_root_searcher(&board, &[], |searcher| {
            let side = board.side_to_move();
            zero_position_correction(searcher, &board);
            store_position_correction(searcher, &board, 512);
            let correction = position_correction(searcher, side, 2);
            let raw = evaluate(searcher.evaluation, &board);
            let corrected = corrected_static_eval(raw, correction);
            assert_ne!(corrected, raw);
            searcher.static_evals[0] = corrected - previous_difference;
            set_test_path_ply(searcher, 2);
            searcher
                .negamax(&mut board.clone(), 1, -INFINITY, INFINITY, 2, false)
                .unwrap();
            assert_eq!(searcher.static_evals[2], corrected);
            assert_eq!(
                improving(&searcher.static_evals, searcher.static_evals[2], 2),
                expected_improving
            );
        });
    }
}

// 根と浅い枝刈りの対象外の通常ノードも、補正後の値を保持する。
#[cfg(feature = "tuning")]
pub(super) fn root_and_full_window_nodes_store_corrected_evaluation() {
    let board = bare_kings();
    for root in [false, true] {
        with_root_searcher(&board, &[], |searcher| {
            let side = board.side_to_move();
            zero_position_correction(searcher, &board);
            store_position_correction(searcher, &board, 512);
            let correction = position_correction(searcher, side, 0);
            let raw = evaluate(searcher.evaluation, &board);
            let corrected = corrected_static_eval(raw, correction);
            assert_ne!(corrected, raw);
            searcher.static_evals[0] = i32::MIN;
            if root {
                assert!(
                    searcher
                        .search_root(
                            &board,
                            &legal_moves(&board),
                            2,
                            2,
                            -INFINITY,
                            INFINITY,
                            None
                        )
                        .is_some()
                );
            } else {
                assert!(
                    searcher
                        .negamax(&mut board.clone(), 2, -INFINITY, INFINITY, 0, false)
                        .is_some()
                );
            }
            assert_eq!(searcher.static_evals[0], corrected);
        });
    }
}
