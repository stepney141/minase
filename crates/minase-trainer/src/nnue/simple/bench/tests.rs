use super::*;
use crate::nnue::data::synthetic::synthetic_batch;
use std::{cell::RefCell, time::Duration};

#[test]
fn simple_cpu_bench_reports_backward_and_optimizer_intervals() {
    let batch = synthetic_batch(FeatureSet::HalfKpVm, 1, 1).unwrap();
    let width = 2;
    let mut execution = Execution::Cpu {
        weights: Box::new(Parameters::zeros(width).unwrap()),
        optimizer: Box::new(AdamW::new(OptimizerConfig::default(), width).unwrap()),
        scale: Scale::new(1072.65).unwrap(),
    };
    let start = Instant::now();
    let instants = RefCell::new([0, 8, 11, 15].into_iter());
    let now = || start + Duration::from_millis(instants.borrow_mut().next().unwrap());
    let timing = execution.update(&batch, &[0.5], &now).unwrap();
    assert_eq!(
        (timing.forward, timing.backward, timing.optimizer),
        (0.0, 8.0, 4.0)
    );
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
