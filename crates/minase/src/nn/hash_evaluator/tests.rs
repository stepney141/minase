use super::*;
use crate::diagnostics::bench::BENCH_POSITIONS;
use minase_core::{Game, Rules, parse_sfen};

const INITIAL_BOARD: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";

fn find_moves(game: &Game, texts: [&str; 2]) -> [minase_core::Move; 2] {
    let legal = game.legal_moves();
    texts.map(|text| {
        legal
            .iter()
            .copied()
            .find(|&mv| usi::text_generated(game.position(), mv) == text)
            .unwrap()
    })
}

#[test]
fn fnv1a_matches_published_vectors() {
    for (text, expected) in [
        ("", 0xcbf29ce484222325),
        ("a", 0xaf63dc4c8601ec8c),
        ("foobar", 0x85944171f73967e8),
    ] {
        assert_eq!(fnv1a(text), expected);
    }
}

#[test]
fn initial_value_and_logits_follow_independent_fnv_calculation() {
    let game = Game::from_position(Rules::JCSA, Position::initial());
    let moves = find_moves(&game, ["6i6h", "7i7h"]);
    let mut logits = vec![99.0];
    let mut values = vec![99.0];
    HashEvaluator
        .evaluate(
            &[Query {
                position: game.position(),
                moves: &moves,
            }],
            &mut logits,
            &mut values,
        )
        .unwrap();
    // FNV-1aの64ビットをUTF-8のバイト列に適用し、上位24ビットを2²⁴で割る。
    // 設計書の外でPythonの数行で計算した整数。3uの丸めはf32の乗算1回だけ。
    assert_eq!(values, [12_690_386.0 / 16_777_216.0]);
    assert_eq!(
        logits,
        [
            3.0_f32 * (2_296_928.0 / 16_777_216.0),
            3.0_f32 * (8_863_004.0 / 16_777_216.0)
        ]
    );
}

#[test]
fn batches_and_move_permutations_preserve_each_evaluation() {
    let first = Game::from_position(Rules::JCSA, Position::initial());
    let second = Game::from_position(Rules::JCSA, parse_sfen(BENCH_POSITIONS[1].sfen).unwrap());
    let moves = first.legal_moves();
    let others = second.legal_moves();
    let mut evaluator = HashEvaluator;
    let mut logits = Vec::new();
    let mut values = Vec::new();
    let query = |index: usize| {
        let (game, moves) = [(&first, moves.as_slice()), (&second, others.as_slice())][index];
        Query {
            position: game.position(),
            moves,
        }
    };
    let expected = [0, 1].map(|index| {
        let mut logits = Vec::new();
        let mut values = Vec::new();
        evaluator
            .evaluate(&[query(index)], &mut logits, &mut values)
            .unwrap();
        let [value] = values.as_slice() else {
            panic!("expected one value for query {index}");
        };
        (logits, *value)
    });
    for order in [[0, 1, 0], [1, 0, 0], [0, 0, 1]] {
        evaluator
            .evaluate(&order.map(query), &mut logits, &mut values)
            .unwrap();
        let expected_logits: Vec<_> = order
            .iter()
            .flat_map(|&index| expected[index].0.iter().copied())
            .collect();
        assert_eq!(logits, expected_logits);
        assert_eq!(values, order.map(|index| expected[index].1));
    }
    let reversed: Vec<_> = moves.iter().rev().copied().collect();
    evaluator
        .evaluate(
            &[Query {
                position: first.position(),
                moves: &reversed,
            }],
            &mut logits,
            &mut values,
        )
        .unwrap();
    assert_eq!(
        logits,
        expected[0].0.iter().rev().copied().collect::<Vec<_>>()
    );
    assert_eq!(values, [expected[0].1]);
}

#[test]
fn all_bench_moves_have_bounded_logits_and_values() {
    for entry in BENCH_POSITIONS {
        let game = Game::from_position(Rules::JCSA, parse_sfen(entry.sfen).unwrap());
        let moves = game.legal_moves();
        let mut logits = Vec::new();
        let mut values = Vec::new();
        HashEvaluator
            .evaluate(
                &[Query {
                    position: game.position(),
                    moves: &moves,
                }],
                &mut logits,
                &mut values,
            )
            .unwrap();
        assert_eq!(logits.len(), moves.len());
        assert_eq!(values.len(), 1);
        assert!(logits.iter().all(|value| (0.0..3.0).contains(value)));
        assert!((0.0..1.0).contains(&values[0]));
    }
}

#[test]
fn empty_batches_clear_outputs_and_empty_moves_keep_value() {
    let mut logits = vec![1.0];
    let mut values = vec![1.0];
    HashEvaluator
        .evaluate(&[], &mut logits, &mut values)
        .unwrap();
    assert!(logits.is_empty());
    assert!(values.is_empty());
    logits.push(1.0);
    values.push(1.0);
    HashEvaluator
        .evaluate(
            &[Query {
                position: &Position::initial(),
                moves: &[],
            }],
            &mut logits,
            &mut values,
        )
        .unwrap();
    assert!(logits.is_empty());
    assert_eq!(values, [12_690_386.0 / 16_777_216.0]);
}

#[test]
fn evaluation_includes_lion_capture_but_omits_move_number() {
    // 拡張SFENの4欄とUSI着手を使い、手数欄なしのUTF-8から独立に求めた上位24ビット。
    for (capture, numerator, expected_logits) in [
        ("-", 12_690_386.0, [2_296_928.0, 8_863_004.0]),
        ("7f", 3_637_389.0, [4_798_811.0, 2_918_071.0]),
    ] {
        for number in [1, 99] {
            let position = sfen::parse_extended_sfen(
                &format!("{INITIAL_BOARD} b {capture} {number} -"),
                Rules::JCSA.moves,
            )
            .unwrap()
            .restore_position()
            .unwrap();
            let game = Game::from_position(Rules::JCSA, position);
            let moves = find_moves(&game, ["6i6h", "7i7h"]);
            let mut logits = Vec::new();
            let mut values = Vec::new();
            HashEvaluator
                .evaluate(
                    &[Query {
                        position: game.position(),
                        moves: &moves,
                    }],
                    &mut logits,
                    &mut values,
                )
                .unwrap();
            assert_eq!(values, [numerator / 16_777_216.0]);
            assert_eq!(
                logits,
                expected_logits.map(|n| 3.0_f32 * (n / 16_777_216.0))
            );
        }
    }
}
