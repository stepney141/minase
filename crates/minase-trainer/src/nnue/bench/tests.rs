use super::*;
use crate::test_support::instant_anchor;
use crate::{
    data::Dataset,
    nnue::{data::FeatureSet, train::supply::Build},
};
use minase::training::records::{
    Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind,
    Value as RecordValue, Writer,
};
use minase_core::Position;
use std::{cell::Cell, fs, num::NonZeroUsize, path::PathBuf};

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
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_file(&self.0).unwrap();
        }
    }

    let path =
        std::env::temp_dir().join(format!("trainer-bench-supply-{}.mnsd", std::process::id()));
    let file = fs::File::create_new(&path).unwrap();
    let fixture = Fixture(path);
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let mut writer = Writer::new(file, header).unwrap();
    let entry = Entry::new(
        None,
        RecordValue::AlphaBeta(120),
        Exclusion::None,
        Policy::None,
        None,
    )
    .unwrap();
    let game = GameRecord::new(
        0,
        Origin::RandomSelfplay,
        Outcome::MaxPlyDraw,
        29,
        Position::initial(),
        vec![entry],
    )
    .unwrap();
    writer.write_game(&game).unwrap();
    writer.finish().unwrap();
    let dataset = Dataset::open(std::slice::from_ref(&fixture.0), None, NonZeroUsize::MIN)
        .unwrap()
        .with_lambda(0.75)
        .unwrap();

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
    assert_eq!(report["profile"]["forward_ms"], 3.0);
    assert_eq!(report["profile"]["cpu_backward_includes_forward"], false);
}
