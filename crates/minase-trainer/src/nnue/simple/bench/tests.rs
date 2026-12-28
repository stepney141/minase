use super::*;
use minase_core::{
    Color::{Black, White},
    PieceKind::{King, Pawn},
    test_util::{position, sq},
};
use std::{cell::Cell, time::Duration};

#[test]
fn simple_cpu_update_returns_both_measured_intervals() {
    let batch = crate::nnue::data::synthetic::synthetic_batch(FeatureSet::HalfKpVm, 1, 1).unwrap();
    let width = 2;
    let mut execution = Execution::Cpu {
        weights: Box::new(Parameters::zeros(width).unwrap()),
        optimizer: Box::new(AdamW::new(OptimizerConfig::default(), width).unwrap()),
        scale: Scale::new(1072.65).unwrap(),
    };
    let start = crate::test_support::instant_anchor();
    let clock = Cell::new(start);
    // Any complete interval has positive duration; no fixed read count or order.
    let now = || {
        let time = clock.get();
        clock.set(time + Duration::from_millis(1));
        time
    };
    let timing = execution.update(&batch, &[0.5], &now).unwrap();
    assert!(
        clock.get() > start,
        "CPU update did not read the supplied clock"
    );
    assert!(timing.backward > 0.0, "backward: {}", timing.backward);
    assert!(timing.optimizer > 0.0, "optimizer: {}", timing.optimizer);
}

#[test]
fn simple_checkpoint_bench_report_excludes_diagnostic_seconds() {
    let mut measurements = Measurements::default();
    measurements.record(Timing::cpu(
        Duration::from_millis(4),
        Duration::from_millis(2),
        0.125,
    ));
    measurements.record(Timing::cpu(
        Duration::from_millis(8),
        Duration::from_millis(4),
        0.375,
    ));
    measurements.supply = Duration::from_millis(250);
    measurements.elapsed = Duration::from_millis(288);
    measurements.diagnostic_seconds = 0.020;
    let estimate = SkipEstimate {
        marks: Vec::new(),
        initial_marked_rows: 8,
        marked_rows: 0,
        previous_present: 0,
        width: 2,
        parameter_count: 123,
        adamw_can_skip: true,
        adamw: Fractions {
            first: 0.75,
            last: 0.25,
            sum: 1.0,
        },
        clear: Fractions {
            first: 0.875,
            last: 0.625,
            sum: 1.5,
        },
    };
    let memory = |moments, gradients, backward, targets| Memory {
        parameters: 17,
        moments,
        gradients,
        input_ring: 11,
        forward: 13,
        backward,
        targets,
    };
    let mut report = report(
        ReportInfo {
            name: "CPU".to_owned(),
            device: DeviceKind::Cpu,
            threads: 1,
            steps: 2,
            batch: 8,
            profile: false,
            transfer_bytes: 0,
            device_array_bytes: None,
            memory: None,
        },
        measurements,
        memory(34, 17, 4, 4),
        memory(0, 0, 0, 2),
        Some(&estimate),
    );
    let elapsed = report
        .as_object_mut()
        .unwrap()
        .remove("elapsed_seconds")
        .unwrap()
        .as_f64()
        .unwrap();
    assert!((elapsed - 0.268).abs() < 1e-12, "{elapsed} seconds");
    assert_eq!(
        report,
        json!({
            "device": "CPU",
            "threads": 1,
            "steps": 2,
            "batch": 8,
            "compute_ms": 9.0,
            "input_transfer_ms": 0.0,
            "input_transfer_bytes": 0,
            "device_array_bytes": null,
            "gpu_memory_used_bytes": null,
            "gpu_memory_total_bytes": null,
            "worker_positions_per_second": 64.0,
            "supply_seconds": 0.25,
            "loss": 0.25,
            "profile": null,
            "training_device_bytes": 100,
            "training_memory": {"parameters": 17, "moments": 34, "gradients": 17, "input_ring": 11,
                                "forward": 13, "backward": 4, "targets": 4},
            "validation_device_bytes": 43,
            "validation_memory": {"parameters": 17, "moments": 0, "gradients": 0, "input_ring": 11,
                                  "forward": 13, "backward": 0, "targets": 2},
            "skip_estimate": {
                "initial_marked_rows": 8,
                "parameter_count": 123,
                "real_rows": 964224,
                "adamw_skippable_fraction": {"mean": 0.5, "first": 0.75, "last": 0.25},
                "clear_skippable_fraction": {"mean": 0.75, "first": 0.875, "last": 0.625},
            },
        })
    );
}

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
    let a = slot(a);
    let b = slot(b);
    let weights = Parameters::zeros(2).unwrap();
    let mut estimate = SkipEstimate::new(&weights, marks.clone(), 0.0);
    estimate.sample(&a, true);
    estimate.sample(&b, false);
    let report = estimate.report(2.0);
    let mut decayed = SkipEstimate::new(&weights, marks, 0.1);
    decayed.sample(&a, true);
    decayed.sample(&b, false);
    let decayed = decayed.report(2.0);
    assert_eq!(
        decayed["adamw_skippable_fraction"],
        serde_json::json!({"first": 0.0, "last": 0.0, "mean": 0.0}),
    );
    assert_eq!(
        decayed["clear_skippable_fraction"],
        report["clear_skippable_fraction"]
    );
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
