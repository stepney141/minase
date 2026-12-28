use super::*;
use PromotionRule::{OneMoveRecovery, Standard, ZoneWithEntryDelay};
use witnesses::{WL1, WL1_DEST, WL1_FAR, WP_F1, WP_F1_CONTROL};

fn check_f1(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    let (left, right) = (sample.moves(pair.0), sample.moves(pair.1));
    let mut changed = 0;
    for diff in differences(left, right) {
        if diff.left == Versions::NONE || diff.right == Versions::NONE {
            let (a, b) = pair_codes(all_rules(), pair);
            move_failure(
                "F1: promotion changed the set of shapes",
                sample.position(pair.0),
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
    // 標本 D0/D2 と、最奥段で獅子を取る D0 の証人・対照。
    compare_position_pairs(
        "F1",
        &[
            Change::PromotionBase(Standard, OneMoveRecovery),
            Change::PromotionBase(Standard, ZoneWithEntryDelay),
            Change::PromotionBase(OneMoveRecovery, ZoneWithEntryDelay),
            Change::LanceLastRankRescue,
            Change::GoBetweenLastRankRescue,
            Change::DeferredPawnLastRankOnly,
            Change::ForcedLastRankPromotion,
        ],
        1_728,
        witnesses::positions(&[&WP_F1, &WP_F1_CONTROL]).chain(samples()),
        check_f1,
    );
    witnesses::assert_absolute_count("F1", 2);
}

fn check_f2((sample, clear): (&PositionMoves, bool), pair: (usize, usize)) -> u32 {
    let position = sample.position(pair.0);
    let mut changed = 0;
    for diff in differences(
        sample.moves_at(pair.0, clear),
        sample.moves_at(pair.1, clear),
    ) {
        let common_shape = diff.left != Versions::NONE && diff.right != Versions::NONE;
        if common_shape || !diff.shape.takes_lion(position) {
            let (a, b) = pair_codes(all_rules(), pair);
            sample.fail_at(
                "F2: lion rules changed a common shape's versions or a non-lion capture",
                pair.0,
                clear,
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
    // 標本 D0/D2、WL1 の D2、および WL1-dest の p⁻。
    compare_position_pairs(
        "F2",
        &[
            Change::LionBase(Protected, ProtectedNonLion),
            Change::LionBase(Protected, UnconditionalNonLion),
            Change::LionBase(ProtectedNonLion, UnconditionalNonLion),
            Change::KirinPromotionRecapture,
            Change::PerStepProtection,
        ],
        1_152,
        samples()
            .iter()
            .chain(witnesses::positions(WL1))
            .map(|sample| (sample, false))
            .chain(witnesses::positions(&[&WL1_DEST]).map(|sample| (sample, true))),
        check_f2,
    );
    witnesses::assert_absolute("F2");
}

fn check_f3(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    if let Some(diff) = differences(
        sample.moves_without_record(pair.0),
        sample.moves_without_record(pair.1),
    )
    .next()
    {
        let (a, b) = pair_codes(all_rules(), pair);
        sample.fail_at(
            "F3: senjishi rules changed moves without a record",
            pair.0,
            true,
            &[a, b],
            diff,
        );
    }
    0
}

#[test]
fn article_14_15_29_senjishi_rules_are_inert_without_record() {
    // 記録なしの標本 D0/D2 と、WL1-far の p⁻。per-step-protection の値は変えない。
    compare_position_pairs(
        "F3",
        &[
            Change::LionBase(Protected, ProtectedNonLion),
            Change::LionBase(Protected, UnconditionalNonLion),
            Change::LionBase(ProtectedNonLion, UnconditionalNonLion),
            Change::KirinPromotionRecapture,
        ],
        864,
        witnesses::positions(&[&WL1_FAR]).chain(
            samples()
                .iter()
                .filter(|sample| sample.position(0).lion_capture_square().is_none()),
        ),
        check_f3,
    );
    witnesses::assert_absolute("F3");
}
