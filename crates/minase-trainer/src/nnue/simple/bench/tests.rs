use super::*;
use minase_core::{
    Color::{Black, White},
    PieceKind::{King, Pawn},
    test_util::{position, sq},
};

#[test]
fn bench_settings_reject_different_teacher_scales_for_same_divisor() {
    let saved = Settings {
        width: 2,
        scale: Scale::new(1072.65).unwrap(),
        rules: minase_core::Rules::JCSA,
        lambda: 0.75,
        seed: 1,
        optimizer: OptimizerConfig::default(),
    };
    let other_scale = Scale::new(1070.0).unwrap();
    assert_eq!((saved.scale.divisor(), other_scale.divisor()), (8, 8));
    check_checkpoint_settings(&saved, 2, saved.scale).unwrap();
    assert!(matches!(
        check_checkpoint_settings(&saved, 2, other_scale),
        Err(CheckpointMismatch::Scale { saved: actual, bench }) if actual == saved.scale && bench == other_scale
    ));
    assert!(matches!(
        check_checkpoint_settings(&saved, 4, saved.scale),
        Err(CheckpointMismatch::Width { saved: 2, bench: 4 })
    ));
}

#[test]
fn skip_fractions_distinguish_previous_present_and_cumulative_marks() {
    let kings = [(sq(0, 0), Black, King), (sq(11, 11), White, King)];
    let common = (sq(3, 4), Black, Pawn);
    let a = position(
        Black,
        &[kings[0], kings[1], common, (sq(4, 5), Black, Pawn)],
    );
    let b = position(
        Black,
        &[
            kings[0],
            kings[1],
            common,
            (sq(5, 6), Black, Pawn),
            (sq(6, 7), White, Pawn),
        ],
    );
    let slot = |p| BatchSlot::from_evaluation_positions(FeatureSet::HalfKpVm, &[p], Black).unwrap();
    let real_rows = 964_224;
    let mut marks = vec![false; real_rows];
    marks[real_rows - 1] = true; // neither batch uses this row
    let mut estimate = SkipEstimate::new(&Parameters::zeros(2).unwrap(), marks);
    estimate.sample(&slot(a), true);
    estimate.sample(&slot(b), false);
    let report = estimate.report(2.0);
    // Two views of each non-king piece: four rows in A, six in B, two
    // of them shared. The checkpoint's marked row adds one to each union.
    let parameter_count = (964_224 + 13_392 + 1 + 64) * 2 + 32 * 32 + 3 * 32 + 1;
    assert_eq!(report["initial_marked_rows"], 1);
    assert_eq!(report["parameter_count"], parameter_count);
    let check = |name, first: f64, last: f64| {
        let values: &Value = &report[name];
        for (field, expected) in [
            ("first", first),
            ("last", last),
            ("mean", (first + last) / 2.0),
        ] {
            let actual = values[field].as_f64().unwrap();
            assert!(
                (actual - expected).abs() < 1e-12,
                "{name}.{field}: {actual} vs {expected}"
            );
        }
    };
    let fraction = |marked| ((real_rows - marked) * 2) as f64 / parameter_count as f64;
    check("adamw_skippable_fraction", fraction(5), fraction(9));
    check(
        "clear_skippable_fraction",
        1.0,
        (real_rows - 4) as f64 / real_rows as f64,
    );
}
