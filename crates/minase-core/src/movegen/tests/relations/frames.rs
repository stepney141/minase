use super::*;
use PromotionRule::{P0, P1, P2};

fn check_f1(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    let (left, right) = (sample.moves(pair.0), sample.moves(pair.1));
    let mut changed = 0;
    for diff in differences(left, right) {
        if diff.left == Versions::NONE || diff.right == Versions::NONE {
            let (a, b) = pair_codes(all_rules(), pair);
            move_failure(
                "F1: promotion changed the set of shapes",
                &sample.position,
                &[a, b],
                diff,
            );
        }
        changed += diff.left.changed_count(diff.right);
    }
    changed
}

#[test]
fn article_18_30_promotion_preserves_move_shapes() {
    // 標本は組立て局面 D0 と、着手を指した局面 D2。
    compare_sample_pairs(
        "F1",
        &[
            Change::PromotionBase(P0, P1),
            Change::PromotionBase(P0, P2),
            Change::PromotionBase(P1, P2),
            Change::P3,
            Change::P4,
            Change::P5,
            Change::P6,
        ],
        1_728,
        |_| true,
        check_f1,
    );
}

fn check_f2(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    let mut changed = 0;
    for diff in differences(sample.moves(pair.0), sample.moves(pair.1)) {
        let common_shape = diff.left != Versions::NONE && diff.right != Versions::NONE;
        if common_shape || !diff.shape.takes_lion(&sample.position) {
            let (a, b) = pair_codes(all_rules(), pair);
            move_failure(
                "F2: lion rules changed a common shape's versions or a non-lion capture",
                &sample.position,
                &[a, b],
                diff,
            );
        }
        changed += diff.left.changed_count(diff.right);
    }
    changed
}

#[test]
fn article_13_29_lion_rules_preserve_other_moves_and_versions() {
    // 標本は D0/D2。L4 を外しながら L1 に替える対は、1コードの変更ではない。
    compare_sample_pairs(
        "F2",
        &[
            Change::LionBase(L0, L4),
            Change::LionBase(L0, L1),
            Change::L2,
            Change::L3,
        ],
        960,
        |_| true,
        check_f2,
    );
}

fn check_f3(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    if let Some(diff) = differences(sample.moves(pair.0), sample.moves(pair.1)).next() {
        let (a, b) = pair_codes(all_rules(), pair);
        move_failure(
            "F3: senjishi rules changed moves without a record",
            &sample.position,
            &[a, b],
            diff,
        );
    }
    0
}

#[test]
fn article_14_15_29_senjishi_rules_are_inert_without_record() {
    // 記録なしの標本 D0/D2。L3 の値は変えない。
    compare_sample_pairs(
        "F3",
        &[
            Change::LionBase(L0, L4),
            Change::LionBase(L0, L1),
            Change::LionBase(L4, L1),
            Change::L2,
        ],
        864,
        |sample| sample.position.lion_capture_square().is_none(),
        check_f3,
    );
}
