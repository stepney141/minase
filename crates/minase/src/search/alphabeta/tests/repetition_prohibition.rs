//! chu-shogi.md第31条R2・R3の反復禁止と、第23条の合法手なしの負けを検査する。

use super::*;
use crate::search::REPETITION_WIN;
use crate::search::alphabeta::pruning::late_move_limit;
use minase_core::rules::parse_rule_set;
use minase_core::{Game, GameResult, GameStatus, RepetitionRule, Rules, WinReason};

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn rules(codes: &str) -> Rules {
    Rules::from_codes(&parse_rule_set(codes).unwrap()).unwrap()
}

/// 捕獲も成りもない金将の往復。白は金将2枚分の駒損をしている。
fn cycle_fixture(rule: RepetitionRule, prefix: bool) -> (Game, [Move; 4]) {
    let rules = Rules {
        repetition: rule,
        ..rules("L0,P0,R1,E1,E2")
    };
    let start = position(
        if prefix { Color::White } else { Color::Black },
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(3, 3), Color::Black, PieceKind::GoldGeneral),
            (sq(5, 3), Color::Black, PieceKind::GoldGeneral),
            (sq(6, 3), Color::Black, PieceKind::GoldGeneral),
            (sq(7, 3), Color::Black, PieceKind::GoldGeneral),
            (sq(2, 8), Color::White, PieceKind::GoldGeneral),
            (
                sq(8, if prefix { 9 } else { 8 }),
                Color::White,
                PieceKind::GoldGeneral,
            ),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    let mut game = Game::from_position(rules, start);
    if prefix {
        play(&mut game, &[step(sq(8, 9), sq(8, 8))]);
    }
    (
        game,
        [
            step(sq(3, 3), sq(3, 4)),
            step(sq(8, 8), sq(8, 7)),
            step(sq(3, 4), sq(3, 3)),
            step(sq(8, 7), sq(8, 8)),
        ],
    )
}

fn play(game: &mut Game, moves: &[Move]) {
    for &mv in moves {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing), "{mv:?}");
    }
}

fn with_snapshot(snapshot: &SearchSnapshot, nnue: &Network, test: impl FnOnce(&mut Searcher<'_>)) {
    with_repetition_root_searcher(
        nnue,
        snapshot.position(),
        snapshot.rules(),
        snapshot.repetition(),
        snapshot.history_keys(),
        test,
    );
}

/// 静止探索に捕獲がないことを確認し、禁止手を除く1手読みの値を静的評価から求める。
fn best_allowed_leaf(searcher: &Searcher<'_>, board: &Position, forbidden: Move) -> i32 {
    let mut moves = Vec::new();
    searcher.generator.generate_moves(board, &mut moves);
    moves
        .into_iter()
        .filter(|&mv| mv != forbidden)
        .map(|mv| {
            let mut child = board.clone();
            child.make_move_unchecked(mv, searcher.rules);
            let mut replies = Vec::new();
            searcher.generator.generate_moves(&child, &mut replies);
            assert!(
                replies
                    .iter()
                    .all(|&reply| child.captured_squares(reply).iter().all(Option::is_none))
            );
            -evaluate(searcher.evaluation, &child)
        })
        .max()
        .unwrap()
}

#[test]
fn articles_31_r2_and_23_skip_repetitions_of_start_history_and_path() {
    let nnue = fixed_network();
    for prefix in [false, true] {
        for history_plies in [0, 2, 3] {
            let (mut game, cycle) = cycle_fixture(RepetitionRule::R2, prefix);
            let repeated = game.position().clone();
            play(&mut game, &cycle[..history_plies]);
            let snapshot = SearchSnapshot::from_game(&game).unwrap();
            with_snapshot(&snapshot, &nnue, |searcher| {
                let mut current = snapshot.position().clone();
                for &mv in &cycle[history_plies..3] {
                    push_path_move(searcher, &mut current, Some(mv));
                }
                let ply = (3 - history_plies) as u32;
                let before = current.clone();
                assert!(searcher.move_is_forbidden(&mut current, cycle[3]));
                assert_eq!(current, before);
                let moves = legal_moves(&current);
                zero_depth_one_corrections(searcher, &current, &moves);
                let expected = best_allowed_leaf(searcher, &current, cycle[3]);
                assert!(expected < DRAW_SCORE);
                let nodes = searcher.nodes;
                assert_eq!(
                    searcher.negamax(&mut current, 1, -INFINITY, INFINITY, ply, false),
                    Some(expected)
                );
                // 捕獲のない1手読みでは、禁止手を除いた各候補だけが1ノードを使う。
                assert_eq!(searcher.nodes - nodes, (moves.len() - 1) as u64);
                assert!(searcher.tt.probe(search_key(&repeated), ply + 1).is_none());
                assert_ne!(
                    searcher
                        .tt
                        .probe(search_key(&current), ply)
                        .unwrap()
                        .best_move,
                    Some(cycle[3])
                );
                assert_eq!(current, before);
            });
        }
    }
}

#[test]
fn articles_31_r3_and_23_count_root_once_and_allow_only_second_and_third_occurrences() {
    let nnue = fixed_network();
    for occurrences in 1..=3 {
        for history_plies in [0, 2, 3] {
            let (mut game, cycle) = cycle_fixture(RepetitionRule::R3, false);
            for _ in 1..occurrences {
                play(&mut game, &cycle);
            }
            let root_key = repetition_key(RepetitionRule::R3, game.position());
            play(&mut game, &cycle[..history_plies]);
            let snapshot = SearchSnapshot::from_game(&game).unwrap();
            assert_eq!(
                snapshot
                    .history_keys()
                    .iter()
                    .filter(|&&key| key == root_key)
                    .count(),
                occurrences
            );
            with_snapshot(&snapshot, &nnue, |searcher| {
                let mut current = snapshot.position().clone();
                for &mv in &cycle[history_plies..3] {
                    push_path_move(searcher, &mut current, Some(mv));
                }
                let ply = (3 - history_plies) as u32;
                assert_eq!(
                    searcher.move_is_forbidden(&mut current, cycle[3]),
                    occurrences == 3
                );
                if occurrences < 3 {
                    assert_eq!(
                        searcher.search_move(
                            &mut current,
                            cycle[3],
                            1,
                            -INFINITY,
                            INFINITY,
                            ply,
                            true,
                            0,
                            None,
                            false
                        ),
                        Some(DRAW_SCORE)
                    );
                    assert!(
                        searcher
                            .path_moves
                            .iter()
                            .all(|entry| entry.attacking.is_none())
                    );
                } else {
                    let moves = legal_moves(&current);
                    zero_depth_one_corrections(searcher, &current, &moves);
                    let expected = best_allowed_leaf(searcher, &current, cycle[3]);
                    assert!(expected < DRAW_SCORE);
                    let before = current.clone();
                    let nodes = searcher.nodes;
                    assert_eq!(
                        searcher.negamax(&mut current, 1, -INFINITY, INFINITY, ply, false),
                        Some(expected)
                    );
                    assert_eq!(searcher.nodes - nodes, (moves.len() - 1) as u64);
                    assert_ne!(searcher.pv[ply as usize][0], cycle[3]);
                    assert_eq!(current, before);
                }
            });
        }
    }
}

#[test]
fn articles_31_r3_and_23_add_occurrences_across_history_and_path() {
    let nnue = fixed_network();
    for history_cycles in 0..=2 {
        let (mut game, cycle) = cycle_fixture(RepetitionRule::R3, false);
        for _ in 0..history_cycles {
            play(&mut game, &cycle);
        }
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        with_snapshot(&snapshot, &nnue, |searcher| {
            let mut current = snapshot.position().clone();
            for index in 0..(2 - history_cycles) * 4 + 3 {
                let mv = cycle[index % 4];
                assert!(!searcher.move_is_forbidden(&mut current, mv));
                push_path_move(searcher, &mut current, Some(mv));
            }
            assert!(searcher.move_is_forbidden(&mut current, cycle[3]));
        });
    }
}

fn search_snapshot(snapshot: &SearchSnapshot, nnue: &Network, depth: u32) -> SearchResult {
    let threads = worker_count(1);
    let mut histories = crate::search::HistoryTables::new(threads);
    zero_correction_histories(&mut histories);
    crate::search::search(
        nnue,
        snapshot,
        &depth_limits(depth),
        threads,
        &mut small_tt(),
        &mut histories,
    )
    .unwrap()
}

#[test]
fn articles_31_r2_and_23_do_not_mix_the_forbidden_draw_into_the_best_legal_score() {
    let nnue = fixed_network();
    let mut results = Vec::new();
    for rule in [RepetitionRule::R1, RepetitionRule::R2] {
        let (mut game, cycle) = cycle_fixture(rule, false);
        play(&mut game, &cycle[..3]);
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        let result = search_snapshot(&snapshot, &nnue, 1);
        with_snapshot(&snapshot, &nnue, |searcher| {
            let mut current = snapshot.position().clone();
            searcher.tt.store(
                search_key(&current),
                0,
                0,
                None,
                Bound::Upper,
                Some(cycle[3]),
                0,
                false,
            );
            let moves = legal_moves(&current);
            zero_depth_one_corrections(searcher, &current, &moves);
            let expected = if rule == RepetitionRule::R1 {
                DRAW_SCORE
            } else {
                best_allowed_leaf(searcher, &current, cycle[3])
            };
            assert_eq!(
                searcher.negamax(&mut current, 1, -INFINITY, INFINITY, 0, false),
                Some(expected)
            );
            assert_eq!(result.score, expected);
            if rule == RepetitionRule::R1 {
                assert_eq!(searcher.pv[0][0], cycle[3]);
                assert_eq!(result.best_move, cycle[3]);
            } else {
                assert!(expected < DRAW_SCORE);
                assert_ne!(searcher.pv[0][0], cycle[3]);
                assert_ne!(result.best_move, cycle[3]);
                assert!(game.legal_moves().contains(&result.best_move));
            }
        });
        results.push(result.score);
    }
    assert!(results[1] < results[0]);
}

/// 白王と黒の王を自駒で塞ぎ、白王と仲人には戻りだけを残す。白王が戻ると黒の1手が禁止される。
fn trapped_fixture(rule: RepetitionRule) -> (Game, [Move; 4]) {
    let mut pieces = vec![
        (sq(0, 0), Color::Black, PieceKind::GoBetween),
        (sq(11, 11), Color::Black, PieceKind::King),
        (sq(10, 10), Color::Black, PieceKind::Pawn),
        (sq(10, 11), Color::Black, PieceKind::Pawn),
        (sq(11, 10), Color::Black, PieceKind::Pawn),
        (sq(5, 0), Color::White, PieceKind::King),
        (sq(4, 0), Color::White, PieceKind::Pawn),
        (sq(6, 0), Color::White, PieceKind::Pawn),
        (sq(4, 1), Color::White, PieceKind::Pawn),
        (sq(6, 1), Color::White, PieceKind::Pawn),
        (sq(4, 2), Color::White, PieceKind::Pawn),
        (sq(5, 2), Color::White, PieceKind::Pawn),
        (sq(6, 2), Color::White, PieceKind::Pawn),
    ];
    pieces.extend((2..=11).map(|rank| (sq(0, rank), Color::Black, PieceKind::Pawn)));
    let rules = Rules {
        repetition: rule,
        ..rules("L0,P0,R2,E1,E2")
    };
    (
        Game::from_position(rules, position(Color::White, &pieces)),
        [
            step(sq(5, 0), sq(5, 1)),
            step(sq(0, 0), sq(0, 1)),
            step(sq(5, 1), sq(5, 0)),
            step(sq(0, 1), sq(0, 0)),
        ],
    )
}

#[test]
fn articles_31_r2_r3_and_23_all_forbidden_moves_lose_in_the_repetition_band() {
    check_no_generated_moves_keep_the_mate_score();
    let nnue = fixed_network();
    for rule in [RepetitionRule::R2, RepetitionRule::R3] {
        let (mut game, cycle) = trapped_fixture(rule);
        if rule == RepetitionRule::R3 {
            play(&mut game, &cycle);
            play(&mut game, &cycle);
        }
        play(&mut game, &cycle[..2]);
        assert_eq!(game.legal_moves(), vec![cycle[2]]);
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        assert_eq!(
            game.clone().play(cycle[2]),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Color::White,
                reason: WinReason::Stalemate
            }))
        );
        // R3は合法な再現で先に引き分けと近似するため、再現後の選択肢の減少までは読まない。
        let expected = if rule == RepetitionRule::R2 {
            REPETITION_WIN - 1
        } else {
            DRAW_SCORE
        };
        with_snapshot(&snapshot, &nnue, |searcher| {
            let (best_move, score) = searcher
                .search_root(
                    snapshot.position(),
                    snapshot.root_moves(),
                    2,
                    2,
                    -INFINITY,
                    INFINITY,
                    None,
                )
                .unwrap();
            assert_eq!(best_move, cycle[2]);
            assert_eq!(score, expected);
        });
        with_snapshot(&snapshot, &nnue, |searcher| {
            let mut current = snapshot.position().clone();
            assert_eq!(
                searcher.search_move(
                    &mut current,
                    cycle[2],
                    2,
                    -INFINITY,
                    INFINITY,
                    0,
                    true,
                    1,
                    None,
                    false
                ),
                Some(expected)
            );
            push_path_move(searcher, &mut current, Some(cycle[2]));
            assert_eq!(legal_moves(&current), vec![cycle[3]]);
            let nodes = searcher.nodes;
            assert_eq!(
                searcher.negamax(&mut current, 1, -INFINITY, INFINITY, 1, false),
                Some(-(REPETITION_WIN - 1))
            );
            assert_eq!(searcher.nodes, nodes);
            let hit = searcher.tt.probe(search_key(&current), 1).unwrap();
            assert_eq!(hit.value, None);
            assert_eq!(hit.static_eval, Some(evaluate(&nnue, &current)));
        });
    }
}

fn check_no_generated_moves_keep_the_mate_score() {
    let game = Game::from_position(
        rules("L0,P0,R2,E1,E2"),
        position(
            Color::White,
            &[
                (sq(0, 11), Color::Black, PieceKind::King),
                (sq(1, 11), Color::Black, PieceKind::Pawn),
                (sq(0, 10), Color::Black, PieceKind::Lance),
                (sq(1, 10), Color::Black, PieceKind::Lance),
                (sq(10, 0), Color::White, PieceKind::King),
            ],
        ),
    );
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    let nnue = fixed_network();
    with_snapshot(&snapshot, &nnue, |searcher| {
        let mut current = snapshot.position().clone();
        push_path_move(searcher, &mut current, Some(step(sq(10, 0), sq(10, 1))));
        assert!(legal_moves(&current).is_empty());
        assert_eq!(
            searcher.negamax(&mut current, 1, -INFINITY, INFINITY, 1, false),
            Some(-MATE + 1)
        );
        let hit = searcher.tt.probe(search_key(&current), 1).unwrap();
        assert_eq!(hit.value, None);
        assert_eq!(hit.static_eval, Some(evaluate(&nnue, &current)));
    });
}

#[test]
pub(super) fn articles_31_r2_and_23_forbidden_tt_killer_and_quiet_moves_do_not_consume_ranks_or_nodes()
 {
    let nnue = fixed_network();
    // 白の候補は王3手、金6手、歩1手であり、金の戻り1手だけが禁止される。
    // 禁止手を除いた候補数と、現在の静かな手の上限から探索件数を求める。
    let mut game = Game::from_position(
        rules("L0,P0,R2,E1,E2"),
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(3, 3), Color::Black, PieceKind::GoldGeneral),
                (sq(5, 3), Color::Black, PieceKind::GoldGeneral),
                (sq(2, 8), Color::White, PieceKind::Pawn),
                (sq(8, 8), Color::White, PieceKind::GoldGeneral),
                (sq(11, 11), Color::White, PieceKind::King),
            ],
        ),
    );
    let cycle = [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ];
    play(&mut game, &cycle[..3]);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    let forbidden = cycle[3];
    let allowed: Vec<_> = legal_moves(snapshot.position())
        .into_iter()
        .filter(|&mv| mv != forbidden)
        .collect();
    assert_eq!(allowed, game.legal_moves());
    assert_eq!(allowed.len(), 9);
    let reference = SearchSnapshot::from_parts(
        snapshot.position().clone(),
        snapshot.rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        vec![],
        allowed.clone(),
    )
    .unwrap();
    for source in ["tt", "killer", "quiet"] {
        for mode in ["full", "lmp", "lmr", "cutoff"] {
            let mut outcomes = Vec::new();
            for (is_reference, input) in [(false, &snapshot), (true, &reference)] {
                with_snapshot(input, &nnue, |searcher| {
                    let mut current = snapshot.position().clone();
                    zero_position_correction(searcher, &current);
                    searcher.seek_mate = true;
                    searcher.null_move_ply = Some(0);
                    searcher.tt.store(
                        search_key(&current),
                        0,
                        0,
                        None,
                        Bound::Upper,
                        None,
                        0,
                        true,
                    );
                    // 履歴値を異ならせ、根と内部ノードの整列の違いに左右されない順序を与える。
                    for (index, mv) in allowed.iter().enumerate() {
                        searcher.history[current.side_to_move().index()][mv.from.dense_index()]
                            [mv.to.dense_index()] = 900 - index as i32;
                    }
                    searcher.history[current.side_to_move().index()]
                        [forbidden.from.dense_index()][forbidden.to.dense_index()] = 1000;
                    if source == "tt" {
                        searcher.tt.store(
                            search_key(&current),
                            0,
                            0,
                            None,
                            Bound::Upper,
                            Some(forbidden),
                            0,
                            false,
                        );
                    } else if source == "killer" {
                        searcher.killers[0][0] = Some(forbidden);
                    }
                    let static_eval = evaluate(&nnue, &current);
                    let (depth, alpha, beta, child_score) = match mode {
                        // 根はLMRを行わないため、全窓の対照は双方でLMRのない深さ1とする。
                        "full" => (1, -INFINITY, INFINITY, 0),
                        // 静的評価より低いalphaでfutilityを避け、improving側の上限を使う。
                        "lmp" => (2, static_eval - 1, static_eval, -(static_eval - 1)),
                        "lmr" => (5, -INFINITY, INFINITY, -static_eval),
                        "cutoff" => (2, -INFINITY, 100, -200),
                        _ => unreachable!(),
                    };
                    // 全窓の比較以外では子の値を固定し、深い反復や静止探索の差を除く。
                    // `forbidden_move_does_not_reduce_the_first_allowed_search`は別に深さの段差を検査する。
                    if mode != "full" {
                        for &mv in &allowed {
                            let mut child = current.clone();
                            child.make_move_unchecked(mv, searcher.rules);
                            searcher.tt.store(
                                search_key(&child),
                                10,
                                child_score,
                                None,
                                Bound::Exact,
                                None,
                                1,
                                false,
                            );
                        }
                    }
                    let (best_move, score) = if is_reference {
                        searcher
                            .search_root(
                                &current,
                                if mode == "lmp" {
                                    // 根では枝刈りしないので、内部ノードが読む候補だけを対照へ渡す。
                                    &input.root_moves()[..allowed
                                        .len()
                                        .min(late_move_limit(2, true).max(1) as usize)]
                                } else {
                                    input.root_moves()
                                },
                                depth,
                                depth,
                                alpha,
                                beta,
                                None,
                            )
                            .unwrap()
                    } else {
                        let score = searcher
                            .negamax(&mut current, depth, alpha, beta, 0, false)
                            .unwrap();
                        assert_eq!(
                            searcher.history[current.side_to_move().index()]
                                [forbidden.from.dense_index()][forbidden.to.dense_index()],
                            1000
                        );
                        (searcher.pv[0][0], score)
                    };
                    assert!(allowed.contains(&best_move));
                    assert_eq!(current, *snapshot.position());
                    if mode == "cutoff" {
                        assert_eq!(searcher.nodes, 1, "source={source}, mode={mode}");
                    } else if mode != "full" {
                        assert_eq!(
                            searcher.nodes,
                            if mode == "lmp" {
                                allowed.len().min(late_move_limit(2, true).max(1) as usize) as u64
                            } else {
                                allowed.len() as u64
                            },
                            "source={source}, mode={mode}"
                        );
                    }
                    outcomes.push((searcher.nodes, best_move, score));
                });
            }
            assert_eq!(outcomes[0], outcomes[1], "source={source}, mode={mode}");
        }
    }
}

/// 隔離プロセスの固定係数で、禁止手の直後に読む最初の許可手に減深が掛からないことを確かめる。
#[cfg(feature = "tuning")]
pub(super) fn forbidden_move_does_not_reduce_the_first_allowed_search() {
    let nnue = fixed_network();
    let (mut game, cycle) = cycle_fixture(RepetitionRule::R2, false);
    play(&mut game, &cycle[..3]);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    let forbidden = cycle[3];
    let board = snapshot.position();
    let allowed = game.legal_moves();
    let target = allowed[0];
    assert!(!allowed.contains(&forbidden));
    let reference = SearchSnapshot::from_parts(
        board.clone(),
        snapshot.rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        Vec::new(),
        allowed.clone(),
    )
    .unwrap();

    let mut child = board.clone();
    child.make_move_unchecked(target, snapshot.rules());
    for source in ["tt", "killer", "quiet"] {
        let setup = |searcher: &mut Searcher<'_>, include_forbidden: bool| {
            searcher.null_move_ply = Some(0);
            let root_hint = (include_forbidden && source == "tt").then_some(forbidden);
            searcher.tt.store(
                search_key(board),
                0,
                0,
                Some(0),
                Bound::Upper,
                root_hint,
                0,
                false,
            );
            if include_forbidden && source == "killer" {
                searcher.killers[0][0] = Some(forbidden);
            }
            for (mv, score) in [(forbidden, 1600), (target, 1000)] {
                searcher.history[board.side_to_move().index()][mv.from.dense_index()]
                    [mv.to.dense_index()] = score;
            }
            // 深さ9の最初の手は深さ8。禁止手を順位に数えると固定の2手減深で深さ6になり、
            // 深さ7の下界を誤用して、実際にβを超える手を捨てる。
            searcher.tt.store(
                search_key(&child),
                7,
                100,
                Some(-1000),
                Bound::Lower,
                None,
                1,
                true,
            );
            for reply in legal_moves(&child) {
                let mut grandchild = child.clone();
                grandchild.make_move_unchecked(reply, snapshot.rules());
                searcher.tt.store(
                    search_key(&grandchild),
                    16,
                    1000,
                    Some(1000),
                    Bound::Exact,
                    None,
                    2,
                    true,
                );
            }
            for &mv in allowed.iter().filter(|&&mv| mv != target) {
                let mut alternative = board.clone();
                alternative.make_move_unchecked(mv, snapshot.rules());
                searcher.tt.store(
                    search_key(&alternative),
                    16,
                    1000,
                    Some(1000),
                    Bound::Exact,
                    None,
                    1,
                    true,
                );
            }
        };
        let mut expected = None;
        with_snapshot(&reference, &nnue, |searcher| {
            setup(searcher, false);
            expected = searcher.search_root(board, &allowed, 9, 9, 0, 1, None);
        });
        let (best, score) = expected.unwrap();
        assert_eq!(best, target);
        assert!(
            score >= 1,
            "{source}: control score {score} must exceed alpha"
        );
        with_snapshot(&snapshot, &nnue, |searcher| {
            setup(searcher, true);
            let mut current = board.clone();
            assert_eq!(
                searcher.negamax(&mut current, 9, 0, 1, 0, false),
                Some(score),
                "{source}"
            );
            assert_eq!(searcher.pv[0][0], target, "{source}");
            assert!(
                searcher.nodes > 1,
                "{source}: the shallow TT bound must not cut off"
            );
            assert_eq!(current, *board);
        });
    }
}

fn p2_fixture(rule: RepetitionRule) -> (Game, Position, Move) {
    let rules = Rules {
        repetition: rule,
        ..rules("L1,L3,P2,P5,P6,R2,E1,E2")
    };
    let mut game = Game::from_position(
        rules,
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(4, 7), Color::Black, PieceKind::SilverGeneral),
                (sq(10, 10), Color::White, PieceKind::GoldGeneral),
                (sq(11, 11), Color::White, PieceKind::King),
            ],
        ),
    );
    play(&mut game, &[step(sq(4, 7), sq(4, 8))]);
    let waiting = game.position().clone();
    play(
        &mut game,
        &[
            step(sq(10, 10), sq(10, 9)),
            step(sq(4, 8), sq(5, 9)),
            step(sq(10, 9), sq(10, 10)),
        ],
    );
    (game, waiting, step(sq(5, 9), sq(4, 8)))
}

#[test]
fn articles_31_r2_r3_and_23_p2_waiting_rights_do_not_hide_a_repetition() {
    for rule in [RepetitionRule::R2, RepetitionRule::R3] {
        let (game, waiting, returning) = p2_fixture(rule);
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        assert!(waiting.promotion_deferred().contains(sq(4, 8)));
        assert_eq!(snapshot.history_keys()[1], waiting.zobrist());
        with_snapshot(&snapshot, &fixed_network(), |searcher| {
            let mut current = snapshot.position().clone();
            let before = current.clone();
            assert_eq!(
                searcher.move_is_forbidden(&mut current, returning),
                rule == RepetitionRule::R2
            );
            assert_eq!(current, before);
            assert_eq!(
                game.legal_moves().contains(&returning),
                rule == RepetitionRule::R3
            );
            if rule == RepetitionRule::R3 {
                assert_eq!(
                    searcher.search_move(
                        &mut current,
                        returning,
                        1,
                        -INFINITY,
                        INFINITY,
                        0,
                        true,
                        0,
                        None,
                        false
                    ),
                    Some(DRAW_SCORE)
                );
            }
            current.make_move_unchecked(returning, searcher.rules);
            assert!(current.promotion_deferred().is_empty());
            assert_eq!(current.zobrist(), waiting.zobrist());
            assert_ne!(search_key(&current), search_key(&waiting));
        });
        // 待機状態を持つ根も、成り権を含めず経路の先頭へ積む。
        let root_game = Game::from_position(game.rules(), waiting.clone());
        let root_snapshot = SearchSnapshot::from_game(&root_game).unwrap();
        with_snapshot(&root_snapshot, &fixed_network(), |searcher| {
            assert_eq!(searcher.path_keys, vec![waiting.zobrist()]);
        });
    }
}

#[test]
fn articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights() {
    let nnue = fixed_network();
    for rule in [RepetitionRule::R2, RepetitionRule::R3] {
        let (game, waiting, _) = p2_fixture(rule);
        let root_game = Game::from_position(game.rules(), waiting.clone());
        let snapshot = SearchSnapshot::from_game(&root_game).unwrap();
        for null in [false, true] {
            with_snapshot(&snapshot, &nnue, |searcher| {
                let mut current = waiting.clone();
                let mv = step(sq(10, 10), sq(10, 9));
                let mut child = current.clone();
                if null {
                    child.make_null_move();
                } else {
                    child.make_move_unchecked(mv, searcher.rules);
                }
                assert_ne!(search_key(&child), child.zobrist());
                if null {
                    assert!(
                        searcher
                            .search_null_move(&mut current, 1, INFINITY, 0)
                            .is_some()
                    );
                } else {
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
                }
                // 子の展開、成り権を含む置換表キー、および探索後の復元を確かめる。
                // 探索中だけ存在する子の経路キーはここでは観測しない。
                assert!(searcher.nodes > u64::from(!null));
                assert!(searcher.tt.probe(search_key(&child), 1).is_some());
                assert!(searcher.tt.probe(child.zobrist(), 1).is_none());
                assert_eq!(current, waiting);
                assert_eq!(searcher.path_keys, vec![waiting.zobrist()]);
                assert!(searcher.path_moves.is_empty());
                assert_eq!(searcher.null_move_boundary, None);
            });

            // 同じ盤面で成り権のない着手が、実探索中に積んだ子を再現する。
            with_snapshot(&snapshot, &nnue, |searcher| {
                let mut current = waiting.clone();
                let gold = step(sq(10, 10), sq(10, 9));
                let (gold_from, gold_to) = if null {
                    (gold.to, gold.from)
                } else {
                    (gold.from, gold.to)
                };
                let mut predecessor = position(
                    Color::White,
                    &[
                        (sq(0, 0), Color::Black, PieceKind::King),
                        (sq(4, 8), Color::Black, PieceKind::SilverGeneral),
                        (gold_from, Color::White, PieceKind::GoldGeneral),
                        (sq(11, 11), Color::White, PieceKind::King),
                    ],
                );
                let replay = step(gold_from, gold_to);
                let mut repeated = predecessor.clone();
                repeated.make_move_unchecked(replay, searcher.rules);

                searcher.interrupt_at = Some((u64::from(!null), StopReason::NodeLimit));
                if null {
                    assert_eq!(
                        searcher.search_null_move(&mut current, 1, INFINITY, 0),
                        None
                    );
                } else {
                    assert_eq!(
                        searcher.search_move(
                            &mut current,
                            gold,
                            2,
                            -INFINITY,
                            INFINITY,
                            0,
                            true,
                            1,
                            None,
                            false,
                        ),
                        None
                    );
                }
                let key = searcher
                    .path_state_at_interrupt
                    .expect("must visit the child")
                    .path_key;
                assert_eq!(key, repeated.zobrist());
                // R3では既往がもう2回要る。nullの手前にある同じ鍵はR2/R3とも数えない。
                let prior_count = if rule == RepetitionRule::R2 { 0 } else { 2 };
                if null {
                    searcher.path_keys.push(key);
                    searcher.null_move_boundary = Some(searcher.path_keys.len());
                }
                searcher
                    .path_keys
                    .extend(std::iter::repeat_n(repeated.zobrist(), prior_count));
                assert!(!searcher.move_is_forbidden(&mut predecessor, replay));
                searcher.path_keys.push(key);
                assert!(searcher.move_is_forbidden(&mut predecessor, replay));
            });
        }
    }
}

#[test]
fn articles_31_r2_r3_and_23_search_prohibitions_equal_referee_prohibitions() {
    let nnue = fixed_network();
    for rule in [RepetitionRule::R2, RepetitionRule::R3] {
        let (mut game, cycle) = cycle_fixture(rule, true);
        for occurrence in 1..=if rule == RepetitionRule::R3 { 3 } else { 1 } {
            play(&mut game, &cycle[..3]);
            let snapshot = SearchSnapshot::from_game(&game).unwrap();
            with_snapshot(&snapshot, &nnue, |searcher| {
                let mut current = snapshot.position().clone();
                let generated = legal_moves(&current);
                let allowed = game.legal_moves();
                let expected: Vec<_> = generated
                    .iter()
                    .copied()
                    .filter(|mv| !allowed.contains(mv))
                    .collect();
                let actual: Vec<_> = generated
                    .into_iter()
                    .filter(|&mv| searcher.move_is_forbidden(&mut current, mv))
                    .collect();
                assert_eq!(actual, expected);
                if rule == RepetitionRule::R2 || occurrence == 3 {
                    assert_eq!(actual, vec![cycle[3]]);
                } else {
                    assert!(actual.is_empty());
                }
            });
            if rule == RepetitionRule::R3 && occurrence < 3 {
                play(&mut game, &cycle[3..]);
            }
        }
    }
}

#[test]
fn articles_31_r2_r3_and_23_null_move_counts_only_the_latest_subtree() {
    let nnue = fixed_network();
    for rule in [RepetitionRule::R2, RepetitionRule::R3] {
        let (mut game, cycle) = cycle_fixture(rule, false);
        if rule == RepetitionRule::R3 {
            play(&mut game, &cycle);
            play(&mut game, &cycle);
        }
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        with_snapshot(&snapshot, &nnue, |searcher| {
            let mut current = snapshot.position().clone();
            for &mv in &cycle[..3] {
                push_path_move(searcher, &mut current, Some(mv));
            }
            assert!(searcher.move_is_forbidden(&mut current, cycle[3]));
            // 2回の仮想手番交代で盤面と手番を保ち、最後の境界より前の履歴を照合から外す。
            push_path_move(searcher, &mut current, None);
            push_path_move(searcher, &mut current, None);
            assert!(!searcher.move_is_forbidden(&mut current, cycle[3]));
            push_path_move(searcher, &mut current, Some(cycle[3]));
            for occurrence in 1..=if rule == RepetitionRule::R3 { 3 } else { 1 } {
                for &mv in &cycle[..3] {
                    push_path_move(searcher, &mut current, Some(mv));
                }
                let forbidden = rule == RepetitionRule::R2 || occurrence == 3;
                assert_eq!(
                    searcher.move_is_forbidden(&mut current, cycle[3]),
                    forbidden
                );
                if !forbidden {
                    push_path_move(searcher, &mut current, Some(cycle[3]));
                }
            }
        });
    }
}

#[test]
fn articles_31_r1_r2_and_23_keep_r1_keys_and_history_equal_to_search_keys() {
    let (mut game, cycle) = cycle_fixture(RepetitionRule::R1, false);
    let mut keys = vec![search_key(game.position())];
    for mv in cycle {
        play(&mut game, &[mv]);
        assert_eq!(
            repetition_key(RepetitionRule::R1, game.position()),
            search_key(game.position())
        );
        keys.push(search_key(game.position()));
    }
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    assert_eq!(snapshot.history_keys(), keys);
    let (game, waiting, _) = p2_fixture(RepetitionRule::R1);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    assert_eq!(
        repetition_key(RepetitionRule::R1, &waiting),
        search_key(&waiting)
    );
    assert_eq!(snapshot.history_keys()[1], search_key(&waiting));
    assert_ne!(snapshot.history_keys()[1], waiting.zobrist());
    with_snapshot(&snapshot, &fixed_network(), |searcher| {
        // R1は適用不能な手であっても局面を変更せず、禁止の判定だけを直ちに終える。
        let mut current = Position::empty(Color::Black);
        let before = current.clone();
        assert!(!searcher.move_is_forbidden(&mut current, step(sq(0, 0), sq(0, 1))));
        assert_eq!(current, before);
        assert_eq!(searcher.path_keys, vec![search_key(snapshot.position())]);
    });
}
