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
        dependencies: Dependencies {
            repetition: true,
            cutoff: false,
        },
    };
    let independent = child(1, Value::independent(Numbers::PROVED));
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
    let mut table = Table::new(2).unwrap();
    table.advance();
    report
        .value
        .store(frame.key, &mut table, &mut work(&AtomicBool::new(false)));
    assert_eq!(table.lookup(frame.key), Some(Numbers::PROVED));
}

#[test]
fn a_saturated_intermediate_value_remains_finite_and_keeps_its_table_entry() {
    let value = |pn, dn| Value::independent(Numbers { pn, dn });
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
        Some(Numbers {
            pn: 2,
            dn: FINITE_MAX
        })
    );
}

#[test]
fn the_summed_child_threshold_subtracts_siblings_but_not_the_chosen_child() {
    for attacking in [true, false] {
        let value = |pn, dn| Value::independent(Numbers { pn, dn }.oriented(attacking));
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
        assert_eq!(thresholds, Numbers { pn: 7, dn: 9 }.oriented(attacking));
    }
}

#[test]
fn article_31_r1_r3_a_repeated_position_strictly_below_the_root_stays_local() {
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
        assert_eq!(table.lookup(key), Some(Numbers::UNEXPANDED));
    }
}
