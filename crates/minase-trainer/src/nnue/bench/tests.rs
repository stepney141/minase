use super::*;
use crate::{
    nnue::{data::FeatureSet, train::supply::Build},
    test_support::{TempDir, dataset, instant_anchor, write_teacher},
};
use minase_core::Position;
use std::cell::Cell;

#[test]
fn cpu_bench_reports_backward_and_optimizer_intervals() {
    let clock = Cell::new(instant_anchor());
    let advance = |ms| clock.set(clock.get() + Duration::from_millis(ms));
    let timing = Timing::measure_cpu(
        &|| clock.get(),
        &mut (),
        |()| {
            advance(8);
            Ok((0.125, ()))
        },
        |(), ()| {
            advance(4);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        (
            timing.forward,
            timing.backward,
            timing.optimizer,
            timing.loss
        ),
        (0.0, 8.0, 4.0, 0.125)
    );
}

#[test]
fn measure_interval_returns_only_the_work_duration() {
    let clock = Cell::new(instant_anchor() + Duration::from_millis(60));
    let ((), elapsed) = measure_interval(&|| clock.get(), || {
        clock.set(clock.get() + Duration::from_millis(4));
    });
    assert_eq!(elapsed, Duration::from_millis(4));
}

#[test]
fn bench_supply_time_excludes_measured_updates() {
    let dir = TempDir::new();
    let path = dir.join("data.mnsd");
    write_teacher(&path, "JCSA", 11, &[(0, &Position::initial())]);
    let dataset = dataset(&[path], 0.75);

    let build = Build {
        feature_set: FeatureSet::A,
        batch: 1,
        scales: &[1072.65],
    };
    let clock = Cell::new(instant_anchor());
    let (supply, elapsed) = build
        .measure(&dataset, 1, 1, 2, &|| clock.get(), |_| {
            clock.set(clock.get() + Duration::from_millis(9));
            Ok(())
        })
        .unwrap();
    assert_eq!(supply, Duration::ZERO);
    assert_eq!(elapsed, Duration::from_millis(18));
}

#[test]
fn bench_report_uses_supply_seconds_and_averages_update_milliseconds() {
    let mut measurements = Measurements {
        supply: Duration::from_millis(250),
        elapsed: Duration::from_millis(268),
        ..Measurements::default()
    };
    measurements.record(Timing {
        backward: 4.0,
        optimizer: 2.0,
        loss: 0.125,
        ..Timing::default()
    });
    measurements.record(Timing {
        backward: 8.0,
        optimizer: 4.0,
        loss: 0.375,
        ..Timing::default()
    });
    let report = aggregate(
        ReportInfo {
            name: "CPU".to_owned(),
            device: DeviceKind::Cpu,
            threads: 1,
            steps: 2,
            batch: 8,
            profile: true,
            transfer_bytes: 0,
            device_array_bytes: None,
            memory: None,
        },
        measurements,
    );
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
            "elapsed_seconds": 0.268,
            "loss": 0.25,
            "profile": {
                "forward_ms": 0.0,
                "backward_ms": 6.0,
                "optimizer_ms": 3.0,
                "cpu_backward_includes_forward": true,
            },
        })
    );
}

#[test]
fn bench_report_keeps_transfer_milliseconds_separate_from_compute() {
    let mut measurements = Measurements {
        supply: Duration::from_millis(250),
        elapsed: Duration::from_millis(285),
        ..Measurements::default()
    };
    measurements.record(Timing {
        forward: 2.0,
        backward: 5.0,
        optimizer: 4.0,
        transfer: 3.0,
        ..Timing::default()
    });
    measurements.record(Timing {
        forward: 4.0,
        backward: 7.0,
        optimizer: 6.0,
        transfer: 4.0,
        ..Timing::default()
    });
    let report = aggregate(
        ReportInfo {
            name: "test device".to_owned(),
            device: DeviceKind::Cuda,
            threads: 1,
            steps: 2,
            batch: 8,
            profile: true,
            transfer_bytes: 768,
            device_array_bytes: Some(4_096),
            memory: Some((8_192, 16_384)),
        },
        measurements,
    );
    assert_eq!(report["compute_ms"], 14.0);
    assert_eq!(report["input_transfer_ms"], 3.5);
    assert_eq!(report["input_transfer_bytes"], 768);
    assert_eq!(report["device_array_bytes"], 4_096);
    assert_eq!(report["gpu_memory_used_bytes"], 8_192);
    assert_eq!(report["gpu_memory_total_bytes"], 16_384);
    assert_eq!(report["elapsed_seconds"], 0.285);
    assert_eq!(report["profile"]["forward_ms"], 3.0);
    assert_eq!(report["profile"]["backward_ms"], 6.0);
    assert_eq!(report["profile"]["optimizer_ms"], 5.0);
    assert_eq!(report["profile"]["cpu_backward_includes_forward"], false);
}
