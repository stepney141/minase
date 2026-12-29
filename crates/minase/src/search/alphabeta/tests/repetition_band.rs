//! chu-shogi.md第31条repetition:fourfold-drawの攻撃側の負けと、repetition:forbid-any・repetition:forbid-fourthおよび第23条の禁止手しかない負けを保護する。
//! 専用の帯は対局履歴と探索経路に依存する。経路に依存する値を置換表や補正履歴へ保存せず、枝刈りから保護する。

use super::negamax::with_budgeted_root_searcher;
use super::*;
use crate::eval::nnue::EVALUATION_LIMIT;
use crate::search::alphabeta::negamax::{can_prune_moves, null_move_cutoff_score};
#[cfg(feature = "tuning")]
use crate::search::alphabeta::pruning::see_margin;
use crate::search::{REPETITION_BAND_START, REPETITION_WIN, in_repetition_band};

#[test]
fn fourfold_repetition_band_boundaries_exclude_normal_evaluation_and_mates() {
    // 設計書の勝ち29,743、最大256手、通常評価の上限28,999から定まる境界。
    // eval::nnue::testsのfinal_sum_is_clamped_once_and_linear_division_truncates_toward_zero
    // も、Nnueが返す最大・最小値を±28,999として検査する。
    for sign in [-1, 1] {
        for (magnitude, expected) in [
            (0, false),
            (EVALUATION_LIMIT, false),
            (29_486, false),
            (29_487, true),
            (29_740, true),
            (29_743, true),
            (29_744, false),
            (30_000, false),
        ] {
            assert_eq!(in_repetition_band(sign * magnitude), expected);
        }
    }
}

#[test]
fn negamax_wide_window_rejects_repetition_band_tt_cutoff() {
    let board = bare_kings();
    for score in [REPETITION_WIN - 3, -(REPETITION_WIN - 3)] {
        for (bound, alpha, beta) in [
            (Bound::Exact, -INFINITY, INFINITY),
            (Bound::Lower, -INFINITY, score),
            (Bound::Upper, score, INFINITY),
        ] {
            let table = small_tt();
            table.store(search_key(&board), 1, score, None, bound, None, 0, false);
            let (actual, _) = run_negamax(&board, 1, alpha, beta, 0, &table);
            assert!(
                !in_repetition_band(actual),
                "反復のない局面で置換表の値を返した: {actual}, stored={score}, {bound:?}"
            );
        }
    }
}

#[test]
fn fourfold_repetition_band_negamax_searches_tt_move_first() {
    let board = staged_picker_fixture();
    let tt_move = step(fs(7, 12), fs(8, 12));
    let capture = step(fs(6, 8), fs(6, 5));
    // 置換表の指示がなければ捕獲が静かな手に先行する。どちらも反復で1ノードで完了する。
    let history = repeated_root_children(&board, &[tt_move, capture]);
    with_budgeted_root_searcher(&board, &history, Some(1), |searcher| {
        searcher.tt.store(
            search_key(&board),
            1,
            REPETITION_WIN - 3,
            None,
            Bound::Exact,
            Some(tt_move),
            0,
            false,
        );
        assert_eq!(
            searcher.negamax(&mut board.clone(), 1, -INFINITY, INFINITY, 0, false),
            None
        );
        assert_eq!(searcher.nodes, 1);
        assert_eq!(searcher.pv[0], [tt_move]);
    });
}

fn capture_board() -> (Position, Move) {
    let board = position(
        Color::Black,
        &[
            (sq(11, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(0, 7), Color::Black, PieceKind::Pawn),
            (sq(0, 8), Color::White, PieceKind::GoldGeneral),
            (sq(4, 7), Color::Black, PieceKind::Pawn),
            (sq(4, 8), Color::White, PieceKind::Pawn),
        ],
    );
    let tt_move = Move {
        promote: true,
        ..step(sq(4, 7), sq(4, 8))
    };
    assert!(legal_moves(&board).contains(&tt_move));
    (board, tt_move)
}

#[test]
fn article_31_fourfold_repetition_band_quiesce_searches_the_exact_tt_capture_first() {
    let (board, tt_move) = capture_board();
    let unpromoted = Move {
        promote: false,
        ..tt_move
    };
    assert!(legal_moves(&board).contains(&unpromoted));
    let beta = 1_000;

    with_budgeted_root_searcher(&board, &[], Some(1), |searcher| {
        searcher.tt.store(
            search_key(&board),
            0,
            REPETITION_WIN - 3,
            Some(DRAW_SCORE),
            Bound::Exact,
            Some(tt_move),
            0,
            false,
        );
        // 成る手だけが最初の捕獲で親のβに届くよう、2つの子に異なる正確値を仕込む。
        for (capture, score) in [(tt_move, -beta), (unpromoted, 2 - beta)] {
            let mut child = board.clone();
            child.make_move_unchecked(capture, engine_rules());
            searcher.tt.store(
                search_key(&child),
                0,
                score,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
        }
        assert_eq!(
            searcher.quiesce(&mut board.clone(), beta - 1, beta, 0),
            Some(beta)
        );
        assert_eq!(searcher.nodes, 1);
        let hit = searcher
            .tt
            .inspect(&board, 0)
            .expect("the root must have a TT record");
        assert_eq!(hit.best_move, Some(tt_move));
    });
}

#[test]
fn fourfold_repetition_band_protection_keeps_mate_tt_cutoffs() {
    let (board, tt_move) = capture_board();
    for (score, bound, alpha, beta) in [
        (29_990, Bound::Exact, -INFINITY, INFINITY),
        (-29_990, Bound::Exact, -INFINITY, INFINITY),
        (29_990, Bound::Lower, -INFINITY, 29_955),
        (-29_990, Bound::Upper, -29_955, INFINITY),
    ] {
        with_root_searcher(&board, &[], |searcher| {
            searcher.tt.store(
                search_key(&board),
                32,
                score,
                None,
                bound,
                Some(tt_move),
                5,
                false,
            );
            set_test_path_ply(searcher, 40);
            let expected = if score > 0 { 29_955 } else { -29_955 };
            assert_eq!(
                searcher.negamax(&mut board.clone(), 2, alpha, beta, 40, false),
                Some(expected)
            );
            let (quiesce_alpha, quiesce_beta) = match bound {
                Bound::Lower => (expected - 1, expected),
                Bound::Upper => (expected, expected + 1),
                Bound::Exact => (0, 1),
            };
            assert_eq!(
                searcher.quiesce(&mut board.clone(), quiesce_alpha, quiesce_beta, 40),
                Some(expected)
            );
            assert_eq!(searcher.nodes, 0);
        });
    }
}

#[test]
fn fourfold_repetition_band_deep_mate_corrected_into_band_is_not_a_tt_cutoff() {
    let board = bare_kings();
    for sign in [-1, 1] {
        let table = small_tt();
        table.store(
            search_key(&board),
            32,
            sign * 29_744,
            None,
            Bound::Exact,
            None,
            5,
            false,
        );
        // 保存距離251手に読み出し位置40手を足すと291手となり、専用の帯へ入る。
        assert_eq!(
            table
                .probe(search_key(&board), 40)
                .unwrap()
                .value
                .unwrap()
                .score,
            sign * 29_709
        );
        let (score, nodes) = run_negamax(&board, 1, -INFINITY, INFINITY, 40, &table);
        assert!(score.abs() < 29_487);
        assert!(nodes > 0);
    }
}

static EMPTY_REPETITION_HISTORY: std::sync::LazyLock<RepetitionHistory> =
    std::sync::LazyLock::new(|| RepetitionHistory::new(&[]));

#[test]
fn fourfold_repetition_band_is_not_reused_after_only_game_history_changes() {
    let board = repetition_fixture();
    let mut repeated_child = board.clone();
    repeated_child.make_move_unchecked(repetition_move(), engine_rules());
    let history = [search_key(&repeated_child), search_key(&board)];
    let (expected, _) = run_negamax(&board, 2, -INFINITY, INFINITY, 0, &small_tt());
    assert!(expected <= -29_744, "履歴なしでは王駒を失う");
    // repetition:fourfold-drawの勝敗と、repetition:forbid-any・repetition:forbid-fourthで全手禁止だった負けのいずれも同じ保護を受ける。
    for score in [29_740, -29_740, -29_487] {
        with_root_searcher(&board, &history, |searcher| {
            assert_eq!(
                searcher.negamax(&mut board.clone(), 2, -INFINITY, INFINITY, 0, false),
                Some(0)
            );
            // 経路依存の勝敗を前の探索の記録として置き、値を再利用しないことを確かめる。
            searcher.tt.store(
                search_key(&board),
                32,
                score,
                None,
                Bound::Exact,
                Some(repetition_move()),
                0,
                false,
            );
            searcher.repetition_history = &EMPTY_REPETITION_HISTORY;
            searcher.nodes = 0;
            assert_eq!(
                searcher.negamax(&mut board.clone(), 2, -INFINITY, INFINITY, 0, false),
                Some(expected)
            );
            assert!(searcher.nodes > 0);
        });
    }
}

#[test]
fn fourfold_repetition_band_protection_leaves_draw_reuse_as_a_known_approximation() {
    let board = repetition_fixture();
    let mut child = board.clone();
    child.make_move_unchecked(repetition_move(), engine_rules());
    let history = [search_key(&child), search_key(&board)];
    with_root_searcher(&board, &history, |searcher| {
        assert_eq!(
            searcher.negamax(&mut board.clone(), 2, -INFINITY, INFINITY, 0, false),
            Some(0)
        );
        searcher.repetition_history = &EMPTY_REPETITION_HISTORY;
        searcher.nodes = 0;
        // DRAW_SCOREの0は通常評価と区別できない。履歴を変えても祖先に保存された0を
        // 再利用し得ることは、chu-shogi.md第31条repetition:fourfold-drawを探索で近似する際の既知の制約である。
        assert_eq!(
            searcher.negamax(&mut board.clone(), 2, -INFINITY, INFINITY, 0, false),
            Some(DRAW_SCORE)
        );
        assert_eq!(searcher.nodes, 0);
    });
}

#[test]
fn fourfold_repetition_band_windows_disable_reverse_futility_and_razoring() {
    let board = bare_kings();
    for depth in [1, 2] {
        for (alpha, beta) in [
            (-29_488, -29_487),
            (-29_487, -29_486),
            (29_486, 29_487),
            (29_487, 29_488),
        ] {
            let (_, nodes) = run_negamax(&board, depth, alpha, beta, 0, &small_tt());
            assert!(nodes > 0, "depth={depth}, alpha={alpha}, beta={beta}");
        }
    }
}

#[test]
fn fourfold_repetition_band_windows_disable_futility_and_late_move_pruning() {
    let board = super::late_move::quiet_board();
    let moves = legal_moves(&board);
    assert!(moves.len() > 1);
    let history = repeated_root_children(&board, &moves);
    for depth in [1, 2, 3] {
        for alpha in [29_486, 29_487, 29_740] {
            with_root_searcher(&board, &history, |searcher| {
                searcher.tt.store(
                    search_key(&board),
                    0,
                    0,
                    None,
                    Bound::Upper,
                    Some(moves[0]),
                    0,
                    false,
                );
                assert_eq!(
                    searcher.negamax(&mut board.clone(), depth, alpha, alpha + 1, 0, false),
                    Some(0)
                );
                assert_eq!(
                    searcher.nodes,
                    moves.len() as u64,
                    "depth={depth}, alpha={alpha}"
                );
            });
        }
    }
}

#[cfg(feature = "tuning")]
pub(super) fn fourfold_repetition_band_windows_disable_see_pruning() {
    let board = position(
        Color::Black,
        &[
            (sq(11, 0), Color::Black, PieceKind::King),
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(5, 3), Color::Black, PieceKind::Rook),
            (sq(5, 4), Color::White, PieceKind::Pawn),
            (sq(5, 5), Color::White, PieceKind::Pawn),
        ],
    );
    let capture = Move {
        from: sq(5, 3),
        mid: None,
        to: sq(5, 4),
        promote: false,
    };
    let quiet = Move {
        from: sq(11, 0),
        mid: None,
        to: sq(10, 0),
        promote: false,
    };
    let moves = legal_moves(&board);
    let history = repeated_root_children(&board, &moves);
    for depth in [2, 3] {
        with_root_searcher(&board, &history, |searcher| {
            assert!(!royal_under_attack(&board));
            assert!(see_prunes(
                &board,
                engine_rules(),
                capture,
                -see_margin(crate::eval::piece_values::pawn_value(), depth, 0)
            ));
            searcher.tt.store(
                search_key(&board),
                0,
                0,
                None,
                Bound::Upper,
                Some(quiet),
                0,
                false,
            );
            assert_eq!(
                searcher.negamax(&mut board.clone(), depth, 29_486, 29_487, 0, false),
                Some(0)
            );
            assert_eq!(searcher.nodes, moves.len() as u64);
        });
    }
}

#[test]
fn fourfold_repetition_band_loss_keeps_later_quiets_and_captures_eligible() {
    // 反復による勝敗の値を、静かな手と捕獲手が共有する枝刈り判定へ渡す。
    for score in [-30_000, -29_744, -29_743, -29_740, -29_487] {
        assert!(!can_prune_moves(score), "score={score}");
    }
    for score in [-29_486, -28_999, 0, 29_487, 29_744] {
        assert!(can_prune_moves(score), "score={score}");
    }
}

#[test]
fn fourfold_repetition_band_beta_disables_null_move() {
    let board = position(
        Color::Black,
        &[
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(5, 1), Color::Black, PieceKind::GoldGeneral),
            (sq(11, 0), Color::Black, PieceKind::King),
        ],
    );
    let moves = legal_moves(&board);
    let history = repeated_root_children(&board, &moves);
    for beta in [-29_740, -29_487, 29_487, 29_740] {
        with_root_searcher(&board, &history, |searcher| {
            searcher.tt.store(
                search_key(&board),
                0,
                0,
                None,
                Bound::Upper,
                Some(moves[0]),
                0,
                false,
            );
            let mut passed = board.clone();
            passed.make_null_move();
            searcher.tt.store(
                search_key(&passed),
                32,
                -29_990,
                None,
                Bound::Exact,
                None,
                1,
                false,
            );
            assert_eq!(
                searcher.negamax(&mut board.clone(), 8, beta - 1, beta, 0, false),
                Some(0)
            );
            assert_eq!(
                searcher.nodes,
                if beta < 0 { 1 } else { moves.len() as u64 }
            );
        });
    }
}

#[test]
fn fourfold_repetition_band_null_move_cutoff_returns_beta_instead_of_a_win() {
    // 反復判定の実装前でも、null moveの結果に適用する制限は帯の境界で固定する。
    for score in [29_487, 29_740, 29_743, 29_744, 29_999] {
        assert_eq!(null_move_cutoff_score(score, 123), 123);
    }
    for score in [124, 28_999, 29_486] {
        assert_eq!(null_move_cutoff_score(score, 123), score);
    }
}

#[test]
fn fourfold_repetition_band_normalizes_initial_and_moved_aspiration_edges() {
    let edge = REPETITION_BAND_START;
    let initial_high = AspirationWindow::initial(Some((edge - 1, 1)));
    assert_eq!(initial_high.beta, INFINITY);
    assert!((-edge..edge).contains(&initial_high.alpha));
    let initial_low = AspirationWindow::initial(Some((-edge + 1, 1)));
    assert_eq!(initial_low.alpha, -INFINITY);
    assert!((-edge..edge).contains(&initial_low.beta));

    let mut high = AspirationWindow::initial(Some((edge - 2, 1)));
    high.widen_high(edge - 1);
    assert_eq!(high.beta, INFINITY);
    assert!((-edge..edge).contains(&high.alpha));

    let mut low = AspirationWindow::initial(Some((-edge + 2, 1)));
    low.widen_low(-edge + 1);
    assert_eq!(low.alpha, -INFINITY);
    assert!((-edge..edge).contains(&low.beta));
}

#[test]
fn fourfold_repetition_band_scores_do_not_update_correction_history() {
    let board = bare_kings();
    for score in [29_487, 29_740, 29_743, -29_487, -29_740, -29_743] {
        for bound in [Bound::Exact, Bound::Lower, Bound::Upper] {
            with_root_searcher(&board, &[], |searcher| {
                let key = material_key(&board);
                searcher.correction.update(
                    Color::Black,
                    key,
                    CorrectionTableKind::Material,
                    31,
                    128,
                );
                let before =
                    searcher
                        .correction
                        .read(Color::Black, key, CorrectionTableKind::Material);
                // 反復による勝敗の値を、negamaxの出口で使う更新処理へ渡す。
                searcher.update_correction(&board, 2, 0, score, bound, false, 0, None);
                assert_eq!(
                    searcher
                        .correction
                        .read(Color::Black, key, CorrectionTableKind::Material),
                    before,
                    "{score}, {bound:?}"
                );
            });
        }
    }
    // 直前の通常範囲は引き続き学習対象となる。
    for (score, bound) in [(-29_486, Bound::Upper), (29_486, Bound::Exact)] {
        with_root_searcher(&board, &[], |searcher| {
            let key = material_key(&board);
            let read = |searcher: &Searcher<'_>| {
                searcher
                    .correction
                    .read(Color::Black, key, CorrectionTableKind::Material)
            };
            let before = read(searcher);
            searcher.update_correction(&board, 2, 0, score, bound, false, 0, None);
            assert_eq!(read(searcher).cmp(&before), score.cmp(&0));
        });
    }
}
