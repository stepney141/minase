//! chu-shogi.md第31条repetition:fourfold-drawの引き分けの値と、repetition:forbid-any・repetition:forbid-fourthへの非適用を検査する。

use super::*;
use crate::search::{REPETITION_WIN, in_repetition_band};
use minase_core::{Game, GameStatus, RepetitionRule, Rules};

#[test]
fn article_31_fourfold_draw_value_defaults_and_validation() {
    let game = Game::new(Rules::JCSA);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    assert_eq!(snapshot.draw_value(), DRAW_SCORE);
    for (value, valid) in [
        (-28_999, true),
        (-50, true),
        (0, true),
        (50, true),
        (28_999, true),
        (i32::MIN, false),
        (-29_000, false),
        (29_000, false),
        (i32::MAX, false),
    ] {
        let result = snapshot.clone().with_draw_value(value);
        if valid {
            assert_eq!(result.unwrap().draw_value(), value, "value={value}");
        } else {
            assert!(
                matches!(result, Err(SearchError::InvalidDrawValue { value: rejected }) if rejected == value),
                "value={value}"
            );
        }
    }
}

fn play(game: &mut Game, moves: &[Move]) {
    for &mv in moves {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
}

fn with_snapshot(snapshot: &SearchSnapshot, nnue: &Network, test: impl FnOnce(&mut Searcher<'_>)) {
    with_draw_value_root_searcher(
        nnue,
        snapshot.position(),
        snapshot.rules(),
        snapshot.repetition(),
        snapshot.draw_value(),
        snapshot.history_keys(),
        test,
    );
}

/// 根の開始位置をずらし、先手番と後手番の両方で同じ周回を作る。
fn rotated_cycle(black_attacks: bool, white_attacks: bool, offset: usize) -> (Position, [Move; 4]) {
    let (mut root, mut cycle) = rook_cycle(black_attacks, white_attacks);
    for &mv in &cycle[..offset] {
        root.make_move_unchecked(mv, engine_rules());
    }
    cycle.rotate_left(offset);
    (root, cycle)
}

#[test]
fn article_31_fourfold_draw_value_signs_path_cycles_from_both_root_colors() {
    let nnue = fixed_network();
    for attacks in [false, true] {
        // 根の鍵が対局履歴になくても、探索経路内だけで引き分ける。
        let (root, cycle) = rook_cycle(attacks, attacks);
        with_root_searcher(&root, &[], |searcher| {
            let mut current = root.clone();
            for &mv in &cycle[..3] {
                push_path_move(searcher, &mut current, Some(mv));
            }
            assert_eq!(complete_cycle(searcher, &mut current, cycle[3]), DRAW_SCORE);
        });
        for offset in [0, 1] {
            let (root, cycle) = rotated_cycle(attacks, attacks, offset);
            for prefix in [0, 1] {
                for draw_value in [-50, 0] {
                    let snapshot = snapshot_for(&root).with_draw_value(draw_value).unwrap();
                    with_snapshot(&snapshot, &nnue, |searcher| {
                        let mut current = root.clone();
                        for index in 0..prefix + 3 {
                            push_path_move(searcher, &mut current, Some(cycle[index % 4]));
                        }
                        let mv = cycle[(prefix + 3) % 4];
                        let mut returned = current.clone();
                        returned.make_move_unchecked(mv, engine_rules());
                        assert_eq!(
                            path_repetition(searcher, search_key(&returned)),
                            Some(RepetitionMatch::Path(prefix))
                        );
                        // 4手目は相手、5手目は根と同じ側の着手になる。
                        let expected = if prefix == 0 { -draw_value } else { draw_value };
                        assert_eq!(complete_cycle(searcher, &mut current, mv), expected);
                    });
                }
            }
        }
    }
}

#[test]
fn article_31_fourfold_draw_value_signs_history_cycles_from_both_root_colors() {
    let nnue = fixed_network();
    for attacks in [false, true] {
        for offset in [0, 1] {
            let (start, cycle) = rotated_cycle(attacks, attacks, offset);
            for history_plies in [2, 3] {
                let mut game = Game::from_position(Rules::JCSA, start.clone());
                play(&mut game, &cycle[..history_plies]);
                for draw_value in [-50, 0] {
                    let snapshot = SearchSnapshot::from_game(&game)
                        .unwrap()
                        .with_draw_value(draw_value)
                        .unwrap();
                    with_snapshot(&snapshot, &nnue, |searcher| {
                        let mut current = game.position().clone();
                        for &mv in &cycle[history_plies..3] {
                            push_path_move(searcher, &mut current, Some(mv));
                        }
                        assert_eq!(
                            path_repetition(searcher, search_key(&start)),
                            Some(RepetitionMatch::History(0))
                        );
                        // 履歴が3手なら根自身の手、2手なら相手の応手で周回を閉じる。
                        let expected = if history_plies == 3 {
                            draw_value
                        } else {
                            -draw_value
                        };
                        assert_eq!(complete_cycle(searcher, &mut current, cycle[3]), expected);
                    });
                }
            }
        }
    }
}

#[test]
fn article_31_fourfold_draw_value_keeps_repetition_win_and_loss_in_their_band() {
    let nnue = fixed_network();
    for attacker in Color::ALL {
        for offset in [0, 1] {
            let (start, cycle) =
                rotated_cycle(attacker == Color::Black, attacker == Color::White, offset);
            for history_plies in [0, 2, 3] {
                let mut game = Game::from_position(Rules::JCSA, start.clone());
                play(&mut game, &cycle[..history_plies]);
                for draw_value in [-50, 0, 50] {
                    let snapshot = SearchSnapshot::from_game(&game)
                        .unwrap()
                        .with_draw_value(draw_value)
                        .unwrap();
                    with_snapshot(&snapshot, &nnue, |searcher| {
                        let mut current = game.position().clone();
                        for &mv in &cycle[history_plies..3] {
                            push_path_move(searcher, &mut current, Some(mv));
                        }
                        let distance = (4 - history_plies) as i32;
                        let expected = if current.side_to_move() == attacker {
                            -(REPETITION_WIN - distance)
                        } else {
                            REPETITION_WIN - distance
                        };
                        let score = complete_cycle(searcher, &mut current, cycle[3]);
                        assert_eq!(score, expected);
                        assert!(in_repetition_band(score));
                    });
                }
            }
        }
    }
}

#[test]
fn article_31_fourfold_negative_draw_value_selects_a_quiet_move_over_a_history_draw() {
    let nnue = fixed_network();
    let (root, cycle) = rook_cycle(false, false);
    let mut game = Game::from_position(Rules::JCSA, root);
    play(&mut game, &cycle[..3]);
    assert_eq!(game.consecutive_attacking_moves(), Some([0; 2]));
    let returning = cycle[3];
    let quiet = step(sq(8, 7), sq(9, 7));
    assert!(game.legal_moves().contains(&quiet));
    let snapshot = SearchSnapshot::from_parts(
        game.position().clone(),
        game.rules().moves,
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        game.repetition_key_history().to_vec(),
        vec![returning, quiet],
    )
    .unwrap();
    for draw_value in [-50, 0] {
        let input = snapshot.clone().with_draw_value(draw_value).unwrap();
        let mut table = small_tt();
        let mut child = game.position().clone();
        child.make_move_unchecked(quiet, game.rules().moves);
        // 根から見て-50 < -20 < 0。子の手番側から見た値は+20となる。
        table.store(
            search_key(&child),
            8,
            20,
            None,
            Bound::Exact,
            None,
            1,
            false,
        );
        let result = crate::search::search(
            &nnue,
            &input,
            &depth_limits(2),
            DEFAULT_THREADS,
            &mut table,
            &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        )
        .unwrap();
        let expected = if draw_value == -50 {
            (quiet, -20)
        } else {
            (returning, DRAW_SCORE)
        };
        assert_eq!((result.best_move, result.score), expected);
        assert_eq!(result.depth, 2);
    }
}

#[test]
fn article_31_fourfold_draw_value_does_not_change_forbid_any_or_forbid_fourth_search() {
    let nnue = fixed_network();
    for rule in [RepetitionRule::ForbidAny, RepetitionRule::ForbidFourth] {
        for occurrences in 1..=if rule == RepetitionRule::ForbidFourth {
            2
        } else {
            1
        } {
            let (root, cycle) = rook_cycle(false, false);
            let mut game = Game::from_position(
                Rules {
                    repetition: rule,
                    ..Rules::JCSA
                },
                root,
            );
            for _ in 1..occurrences {
                play(&mut game, &cycle);
            }
            play(&mut game, &cycle[..3]);
            let snapshot = SearchSnapshot::from_game(&game).unwrap();
            // repetition:forbid-anyの再現は禁止手であり、repetition:forbid-fourthでは2回目・3回目の出現が許される。
            assert_eq!(
                snapshot.root_moves().contains(&cycle[3]),
                rule == RepetitionRule::ForbidFourth
            );
            let mut outcomes = Vec::new();
            for draw_value in [0, -50] {
                let input = snapshot.clone().with_draw_value(draw_value).unwrap();
                with_snapshot(&input, &nnue, |searcher| {
                    let mut current = game.position().clone();
                    assert_eq!(
                        searcher.move_is_forbidden(&mut current, cycle[3]),
                        rule == RepetitionRule::ForbidAny
                    );
                    if rule == RepetitionRule::ForbidFourth {
                        assert_eq!(complete_cycle(searcher, &mut current, cycle[3]), DRAW_SCORE);
                    }
                });
                let result = crate::search::search(
                    &nnue,
                    &input,
                    &depth_limits(2),
                    DEFAULT_THREADS,
                    &mut small_tt(),
                    &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
                )
                .unwrap();
                outcomes.push((result.score, result.best_move, result.nodes));
            }
            assert_eq!(outcomes[0], outcomes[1]);
        }
    }
}
