use std::sync::atomic::AtomicBool;

use minase_core::Game;
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::rules::parse_rule_set;
use minase_core::test_util::sq;

use super::*;
use crate::search::mate::{MateStats, ZeroClock};

fn work(stop: &AtomicBool) -> Work<'_, '_, '_> {
    Work {
        limit: 32,
        stats: MateStats::EMPTY,
        stop,
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    }
}

fn child(file: u8, value: Value) -> Child {
    Child {
        mv: Move {
            from: sq(0, 0),
            to: sq(file, 1),
            mid: None,
            promote: false,
        },
        value,
    }
}

#[test]
fn a_later_independent_witness_keeps_the_parent_proof_shareable() {
    let path_proof = Value {
        numbers: Numbers::PROVED,
        height: Some(1),
        dependencies: Dependencies {
            repetition: true,
            cutoff: false,
        },
    };
    let independent = child(1, Value::independent(Record::solved(Claim::Proof, 5)));
    let witness = independent.mv;
    let frame = Frame {
        key: 1,
        attacking: true,
        thresholds: Numbers::UNBOUNDED,
        children: vec![child(0, path_proof), independent],
        excluded_path_repetition: true,
    };
    let Step::Finished(report) = frame.step() else {
        panic!("both children prove the claim")
    };
    assert_eq!(report.first_move, Some(witness));
    assert_eq!(report.value.height, Some(6));
    assert!(!report.value.dependencies.is_path_dependent());
    let mut table = Table::new(2).unwrap();
    table.advance();
    report
        .value
        .store(frame.key, &mut table, &mut work(&AtomicBool::new(false)));
    assert_eq!(
        table.lookup(frame.key),
        Some(Record::solved(Claim::Proof, 6))
    );
}

#[test]
fn a_saturated_intermediate_value_remains_finite_and_keeps_its_table_entry() {
    let value = |pn, dn| Value::independent(Record::unresolved(Numbers { pn, dn }));
    let frame = Frame {
        key: 1,
        attacking: true,
        thresholds: Numbers {
            pn: INF,
            dn: FINITE_MAX,
        },
        children: vec![
            child(0, value(2, FINITE_MAX - 1)),
            child(1, value(3, 2)),
            child(2, Value::CUTOFF),
        ],
        excluded_path_repetition: true,
    };
    let Step::Finished(report) = frame.step() else {
        panic!("the sum reaches the threshold")
    };
    assert_eq!(report.claim(), None);
    assert_eq!(report.value.dependencies, Dependencies::default());
    let mut table = Table::new(2).unwrap();
    table.advance();
    report
        .value
        .store(frame.key, &mut table, &mut work(&AtomicBool::new(false)));
    assert_eq!(
        table.lookup(frame.key),
        Some(Record::unresolved(Numbers {
            pn: 2,
            dn: FINITE_MAX,
        }))
    );
}

#[test]
fn the_summed_child_threshold_subtracts_siblings_but_not_the_chosen_child() {
    for attacking in [true, false] {
        let value =
            |pn, dn| Value::independent(Record::unresolved(Numbers { pn, dn }.oriented(attacking)));
        let frame = Frame {
            key: 1,
            attacking,
            thresholds: Numbers { pn: 10, dn: 17 }.oriented(attacking),
            children: vec![child(0, value(2, 4)), child(1, value(6, 8))],
            excluded_path_repetition: false,
        };
        let Step::Descend(0, thresholds) = frame.step() else {
            panic!("the first child is below both bounds")
        };
        assert_eq!(thresholds.oriented(attacking).dn, 9);
        assert!((7..=10).contains(&thresholds.oriented(attacking).pn));
    }
}

#[test]
fn article_31_r1_r3_only_a_fixed_history_escape_is_shareable() {
    for code in ["L0,P0,R1,E1,E2", "L0,P0,R3,E1,E2"] {
        // X -> 1a1b escapes the rook's check and recreates Y. Every other reply
        // leaves the king capturable, so the disproof depends on the path to Y.
        let rules = Rules::from_codes(&parse_rule_set(code).unwrap()).unwrap();
        let start = parse_extended_sfen(
            "10R1/8K1k1/11B/12/12/12/12/12/12/12/12/12 b - 1",
            rules.moves,
        )
        .unwrap()
        .restore_position()
        .unwrap();
        let mut path = Game::from_position(rules, start);
        for text in ["4b3b", "2b1b", "2a2b", "1b1a", "2b2a"] {
            path.play(usi::parse(path.position(), text).unwrap())
                .unwrap();
        }
        // Y is on the live path, not the original root or immutable pre-root history.
        let mut position = path.position().clone();
        let key = search_key(&position);
        let tree = Tree {
            attacker: Color::Black,
            max_ply: 7,
            rules,
            generator: MoveGenerator::new(rules.moves),
            fixed_history: &[],
            initial_path: &path.repetition_key_history()[..1],
            path: path.repetition_key_history()[1..].to_vec(),
        };
        let mut table = Table::new(2).unwrap();
        table.advance();
        let frame = tree
            .expand(
                &mut position,
                &mut Vec::new(),
                &table,
                5,
                Numbers::UNBOUNDED,
                key,
            )
            .unwrap();
        let Step::Finished(report) = frame.step() else {
            panic!("the repeated reply refutes the claim")
        };
        assert_eq!(report.claim(), Some(Claim::Disproof));
        assert!(report.value.dependencies.repetition);
        report
            .value
            .store(key, &mut table, &mut work(&AtomicBool::new(false)));
        assert_eq!(table.lookup(key), Some(Record::UNEXPANDED));

        // With the same repeated position in fixed history, the escape is shareable.
        let tree = Tree {
            fixed_history: &path.repetition_key_history()
                [..path.repetition_key_history().len() - 1],
            initial_path: &[],
            path: Vec::new(),
            ..tree
        };
        let frame = tree
            .expand(
                &mut position,
                &mut Vec::new(),
                &table,
                0,
                Numbers::UNBOUNDED,
                key,
            )
            .unwrap();
        let escape = usi::parse(&position, "1a1b").unwrap();
        let reply = frame
            .children
            .iter()
            .find(|child| child.mv == escape)
            .unwrap();
        assert_eq!(reply.value.numbers, Numbers::DISPROVED);
        assert_eq!(reply.value.height, Some(0));
        let Step::Finished(report) = frame.step() else {
            panic!("the fixed-history reply refutes the claim")
        };
        report
            .value
            .store(key, &mut table, &mut work(&AtomicBool::new(false)));
        assert_eq!(table.lookup(key), Some(Record::solved(Claim::Disproof, 1)));
    }
}

#[test]
fn minimized_threshold_leaves_room_without_exceeding_the_parent_or_infinity() {
    for (best, second, parent, capped) in [
        (2, 30, 5, Some(5)),
        (1, 1, INF, None),
        (20, 20, INF, None),
        (30, 40, INF, None),
        (FINITE_MAX, FINITE_MAX, INF, Some(INF)),
    ] {
        let limits = [true, false].map(|attacking| {
            let value = |pn| {
                Value::independent(Record::unresolved(
                    Numbers { pn, dn: 1 }.oriented(attacking),
                ))
            };
            let frame = Frame {
                key: 1,
                attacking,
                thresholds: Numbers {
                    pn: parent,
                    dn: INF,
                }
                .oriented(attacking),
                children: vec![child(0, value(best)), child(1, value(second))],
                excluded_path_repetition: false,
            };
            let Step::Descend(0, limits) = frame.step() else {
                panic!("the best child is below the parent thresholds")
            };
            limits.oriented(attacking)
        });
        assert_eq!(limits[0], limits[1]);
        let limit = limits[0].pn;
        assert!(limit > best && limit <= parent);
        assert!(limit >= parent.min(second.saturating_add(1).min(INF)));
        if let Some(cap) = capped {
            assert_eq!(limit, cap);
        } else {
            assert!(limit < INF);
        }
    }
}

#[test]
fn solved_heights_use_the_shortest_witness_or_the_longest_required_child() {
    for (attacking, existential, claim) in [
        (true, true, Claim::Proof),
        (false, true, Claim::Disproof),
        (true, false, Claim::Disproof),
        (false, false, Claim::Proof),
    ] {
        let frame = Frame {
            key: 1,
            attacking,
            thresholds: Numbers::UNBOUNDED,
            children: [8, 2, 4, 5]
                .into_iter()
                .enumerate()
                .map(|(i, height)| {
                    child(i as u8, Value::independent(Record::solved(claim, height)))
                })
                .collect(),
            excluded_path_repetition: false,
        };
        let Step::Finished(report) = frame.step() else {
            panic!("every child establishes the claim")
        };
        assert_eq!(report.claim(), Some(claim));
        assert_eq!(report.value.height, Some(if existential { 3 } else { 9 }));
        assert_eq!(
            report.first_move,
            existential.then_some(frame.children[1].mv)
        );

        let saturated = Frame {
            children: vec![child(
                0,
                Value::independent(Record::solved(claim, FINITE_MAX)),
            )],
            ..frame
        };
        let Step::Finished(report) = saturated.step() else {
            panic!("the child establishes the claim")
        };
        assert_eq!(report.value.height, Some(FINITE_MAX));
    }
}

fn capture_game(sfen: &str) -> Game {
    let rules = Rules::from_codes(&parse_rule_set("L0,P0,R1,E1,E2").unwrap()).unwrap();
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    Game::from_position(rules, position)
}

const DEFENDER_CAPTURE: &str = "K11/12/12/12/12/12/12/7B4/12/9B2/12/r10k w - 1";

#[test]
fn terminal_positions_record_the_number_of_moves_needed() {
    let mut stalemate = capture_game("10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1");
    stalemate
        .play(usi::parse(stalemate.position(), "4c3c").unwrap())
        .unwrap();
    assert!(stalemate.legal_moves().is_empty());
    for (game, attacker, claim, height) in [
        (
            capture_game("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1"),
            Color::Black,
            Claim::Proof,
            1,
        ),
        (
            capture_game(DEFENDER_CAPTURE),
            Color::Black,
            Claim::Disproof,
            1,
        ),
        (stalemate, Color::White, Claim::Proof, 0),
        (
            capture_game("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1"),
            Color::Black,
            Claim::Disproof,
            0,
        ),
    ] {
        let mut table = Table::new(2).unwrap();
        table.advance();
        let mut dfpn = Dfpn::new(&mut table, attacker, game.rules().moves);
        let report = dfpn
            .search(
                Research {
                    game: &game,
                    attacker,
                    max_ply: 1,
                    ply: 0,
                    root_history_len: game.repetition_key_history().len(),
                    expand_root: false,
                },
                &mut work(&AtomicBool::new(false)),
            )
            .unwrap();
        assert_eq!(report.claim(), Some(claim));
        assert_eq!(report.value.height, Some(height));
        assert_eq!(
            table.lookup(search_key(game.position())),
            Some(Record::solved(claim, height))
        );
    }
}

#[test]
fn an_unanswered_check_counts_the_reply_and_the_royal_capture() {
    let mut game = capture_game("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1");
    game.play(usi::parse(game.position(), "2c1c").unwrap())
        .unwrap();
    let mut table = Table::new(2).unwrap();
    table.advance();
    let report = Dfpn::new(&mut table, Color::Black, game.rules().moves)
        .search(
            Research {
                game: &game,
                attacker: Color::Black,
                max_ply: 2,
                ply: 0,
                root_history_len: game.repetition_key_history().len(),
                expand_root: false,
            },
            &mut work(&AtomicBool::new(false)),
        )
        .unwrap();
    assert_eq!(report.claim(), Some(Claim::Proof));
    assert_eq!(report.value.height, Some(2));
}

#[test]
fn cached_and_royal_capture_heights_propagate_to_advice_and_search() {
    let root = capture_game("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1");
    let checking = usi::parse(root.position(), "2c1c").unwrap();
    let mut child = root.clone();
    child.play(checking).unwrap();
    let mut table = Table::new(2).unwrap();
    table.advance();
    table.store(
        search_key(child.position()),
        Record::solved(Claim::Proof, 4),
    );
    let mut dfpn = Dfpn::new(&mut table, Color::Black, root.rules().moves);
    let defending = capture_game(DEFENDER_CAPTURE);
    let capture = usi::parse(defending.position(), "12l12a").unwrap();
    assert_eq!(
        dfpn.lookup(defending.position(), capture),
        Some((Claim::Disproof, 0))
    );
    assert_eq!(
        dfpn.lookup(root.position(), checking),
        Some((Claim::Proof, 4))
    );
    for (game, ply, height) in [(&child, 1, 4), (&root, 0, 5)] {
        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        ledger.limit = 1;
        let report = dfpn
            .search(
                Research {
                    game,
                    attacker: Color::Black,
                    max_ply: 5,
                    ply,
                    root_history_len: 1,
                    expand_root: false,
                },
                &mut ledger,
            )
            .unwrap();
        assert_eq!(report.claim(), Some(Claim::Proof));
        assert_eq!(report.value.height, Some(height));
    }
}

#[test]
fn expanding_a_cached_root_recovers_the_witness_for_either_side() {
    let rules = minase_core::Rules::from_codes(&parse_rule_set("L0,P0,R1,E1,E2").unwrap()).unwrap();
    let position = parse_extended_sfen("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1", rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    let game = Game::from_position(rules, position);
    let witness = usi::parse(game.position(), "1b1a").unwrap();
    for (attacker, claim) in [
        (Color::Black, Claim::Proof),
        (Color::White, Claim::Disproof),
    ] {
        let mut table = Table::new(1).unwrap();
        table.advance();
        table.store(search_key(game.position()), Record::solved(claim, 1));
        let mut dfpn = Dfpn::new(&mut table, attacker, rules.moves);
        let stop = AtomicBool::new(false);
        let mut ledger = work(&stop);
        let request = || Research {
            game: &game,
            attacker,
            ply: 1,
            max_ply: 2,
            root_history_len: 1,
            expand_root: false,
        };
        assert_eq!(
            dfpn.research(request(), &mut ledger),
            Some((claim, None, false))
        );
        assert_eq!(
            dfpn.research(
                Research {
                    expand_root: true,
                    ..request()
                },
                &mut ledger
            ),
            Some((claim, Some(witness), false))
        );
    }
}

#[test]
fn defender_frame_returns_the_non_capture_disproof_witness() {
    let child = child(1, Value::independent(Record::solved(Claim::Disproof, 2)));
    let witness = child.mv;
    let frame = Frame {
        key: 1,
        attacking: false,
        thresholds: Numbers::UNBOUNDED,
        children: vec![child],
        excluded_path_repetition: false,
    };
    let Step::Finished(report) = frame.step() else {
        panic!("the defender has an escape");
    };
    assert_eq!(report.claim(), Some(Claim::Disproof));
    assert_eq!(report.first_move, Some(witness));
}

#[test]
fn expanding_the_root_excludes_a_cached_proof_that_repeats_the_inherited_path() {
    let mut game = capture_game("11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1");
    for text in ["1a2a", "1c2c", "2a1a"] {
        let mv = usi::parse(game.position(), text).unwrap();
        assert_eq!(game.play(mv), Ok(minase_core::GameStatus::Ongoing));
    }
    let repeated = usi::parse(game.position(), "2c1c").unwrap();
    let alternative = usi::parse(game.position(), "3b2a").unwrap();
    let child_key = |mv| {
        let mut child = game.position().clone();
        child.make_move_unchecked(mv, game.rules().moves);
        search_key(&child)
    };
    let distinct_index_bits = (child_key(repeated) ^ child_key(alternative)).trailing_zeros() + 1;
    for has_alternative in [false, true] {
        let entries = if has_alternative {
            1 << distinct_index_bits
        } else {
            1
        };
        let mut table = Table::new(entries).unwrap();
        table.advance();
        assert!(!table.store(child_key(repeated), Record::solved(Claim::Proof, 1)));
        if has_alternative {
            assert!(!table.store(child_key(alternative), Record::solved(Claim::Proof, 2)));
        }
        let mut search = Dfpn::new(&mut table, Color::Black, game.rules().moves);
        let stop = AtomicBool::new(false);
        let result = search.research(
            Research {
                game: &game,
                attacker: Color::Black,
                ply: 3,
                max_ply: 5,
                root_history_len: 1,
                expand_root: true,
            },
            &mut work(&stop),
        );
        if has_alternative {
            assert_eq!(result, Some((Claim::Proof, Some(alternative), false)));
        } else {
            assert!(
                matches!(result, Some((Claim::Disproof, _, _))),
                "{result:?}"
            );
        }
    }
}
