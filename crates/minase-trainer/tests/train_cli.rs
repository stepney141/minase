//! フェーズ3c-2のCLI、入力検査、進捗と再開の受け入れ契約。
mod common;
#[path = "common/removal.rs"]
mod removal_contract;
use clap::Parser;
use common::training::{document, logs};
use minase_trainer::nnue::{
    layerstack::{Checkpoint, Parameter, trainer::run},
    options::DeviceKind,
    train::{Args, Error},
};
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
#[derive(Parser)]
struct Parsed {
    #[command(flatten)]
    args: Args,
}
fn argv() -> Vec<&'static str> {
    vec![
        "train",
        "--data",
        "missing.mnsd",
        "--output-dir",
        "output",
        "--rules",
        "L0,P0,R1,E0",
        "--teacher-cp-per-logit",
        "1072.65",
        "--lambda",
        "0.75",
        "--superbatches",
        "3",
        "--batches-per-superbatch",
        "2",
        "--validation-superbatches",
        "1",
        "--lr-schedule",
        "cosine:3:0.027",
    ]
}

// 教師は40対局×3局面で、seed=11では検証用の3対局を除いた111局面が訓練用になる。
// batch=17では6更新分と9局面の端数がある。
const UPDATES_PER_EPOCH: u64 = 6;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "layerstack-train-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("data.mnsd"),
            common::training::records(false, true),
        )
        .unwrap();
        Self(root)
    }
    fn args(&self, output: &str, superbatches: u64) -> Args {
        let mut a = Parsed::parse_from(argv()).args;
        a.data = vec![self.0.join("data.mnsd")];
        a.output_dir = self.0.join(output);
        a.device = DeviceKind::Cpu;
        a.threads = Some(1);
        a.batch = 17;
        a.validation_sample = 5;
        a.superbatches = superbatches.try_into().unwrap();
        a
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn bits(a: &Checkpoint, b: &Checkpoint) {
    assert_eq!(a.optimizer.step, b.optimizer.step);
    for (a, b) in [
        (&a.parameters, &b.parameters),
        (&a.optimizer.m, &b.optimizer.m),
        (&a.optimizer.v, &b.optimizer.v),
    ] {
        for p in Parameter::ALL {
            assert!(
                a[p].iter()
                    .zip(&b[p])
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{p:?}"
            );
        }
    }
}
#[test]
fn required_arguments_and_numeric_domains_are_checked_before_input() {
    for required in [
        "--data",
        "--output-dir",
        "--rules",
        "--teacher-cp-per-logit",
        "--lambda",
        "--superbatches",
        "--validation-superbatches",
        "--lr-schedule",
    ] {
        let mut args = argv();
        let i = args.iter().position(|&v| v == required).unwrap();
        args.drain(i..i + 2);
        assert_eq!(
            Parsed::try_parse_from(args).err().unwrap().kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }
    let mut args = Parsed::parse_from(argv()).args;
    args.teacher_cp_per_logit = 0.0;
    assert!(matches!(
        args.validate()
            .unwrap_err()
            .downcast_ref::<minase_trainer::nnue::layerstack::Error>(),
        Some(minase_trainer::nnue::layerstack::Error::TeacherScale(0.0))
    ));
    for hours in [0.0, -1.0, 24.1, f64::INFINITY] {
        args.time_limit_hours = hours;
        assert!(args.validate().is_err());
    }
    let args = Parsed::parse_from(argv()).args;
    assert_eq!(args.batch, 16384);
    assert_eq!(args.training.lr_ft, 0.001);
    assert_eq!(args.training.lr_head, 0.001);
    assert_eq!(args.training.weight_decay_ft, 0.0);
    assert_eq!(args.training.weight_decay_head, 0.0);
}
#[test]
fn layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input() {
    let bin = env!("CARGO_BIN_EXE_minase-trainer");
    for command in ["train", "check-equivalence", "bench-step"] {
        let output = Command::new(bin)
            .args(["nnue", command, "layerstack", "--help"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("--teacher-cp-per-logit")
        );
    }
    let mut args = argv();
    let at = args
        .iter()
        .position(|&arg| arg == "--teacher-cp-per-logit")
        .unwrap();
    args[at + 1] = "0";
    let output = Command::new(bin)
        .args(["nnue", "train", "layerstack"])
        .args(&args[1..])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid teacher scale: 0"));
}
#[test]
fn validation_plateau_keeps_first_trained_checkpoint_across_resume() {
    let fixture = Fixture::new();
    let mut args = fixture.args("plateau", 2);
    // 最小倍率0.027でも単精度で正の微小な学習率を使い、検証損失を同率にする。
    args.training.lr_ft = 1e-30;
    args.training.lr_head = 1e-30;
    args.validation_patience = Some(2.try_into().unwrap());
    let first = run(args.clone()).unwrap();
    assert_eq!(first.selected_superbatch, Some(1));
    assert_eq!(first.completed_superbatches, 2);
    let exported = fs::read(args.output_dir.join("nnue.bin")).unwrap();

    args.superbatches = 6.try_into().unwrap();
    args.resume = Some(args.output_dir.clone());
    let resumed = run(args.clone()).unwrap();
    assert_eq!(resumed.stopped_by.to_string(), "validation_patience");
    assert_eq!(resumed.completed_superbatches, 3);
    assert_eq!(resumed.selected_superbatch, Some(1));
    assert_eq!(
        resumed.selected_validation_loss,
        first.selected_validation_loss
    );
    assert_eq!(
        fs::read(args.output_dir.join("nnue.bin")).unwrap(),
        exported
    );
    for (file, boundary) in [("best.npz", 1), ("latest.npz", 3)] {
        assert_eq!(
            Checkpoint::read(args.output_dir.join(file))
                .unwrap()
                .progress
                .completed_superbatches,
            boundary
        );
    }
}
#[test]
fn validation_exports_best_weights_even_when_training_moves_farther() {
    use minase::training::records::{Header, Origin, TeacherKind};
    use minase_core::Position;
    use minase_trainer::data::{Outcome, Sample, is_validation};
    use minase_trainer::nnue::layerstack::export;

    // 同じ盤面に訓練と検証で逆の探索値を与え、学習の進行とともに検証誤差を悪化させる。
    let f = Fixture::new();
    let mut args = f.args("opposed", 5);
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let samples: Vec<_> = (0..40)
        .map(|game| {
            let score = if is_validation(11, game) { -2000 } else { 2000 };
            Sample::from_position(
                &Position::initial(),
                score,
                Outcome::Draw,
                game,
                0,
                Origin::RandomSelfplay,
            )
            .unwrap()
        })
        .collect();
    fs::write(&args.data[0], common::mnsd::independent(header, &samples)).unwrap();
    args.training.lambda = 1.0;
    args.validation_patience = Some(2.try_into().unwrap());
    let result = run(args.clone()).unwrap();
    assert_eq!(result.selected_superbatch, Some(1));
    assert_eq!(result.completed_superbatches, 3);
    let network = fs::read(args.output_dir.join("nnue.bin")).unwrap();
    let quantized = |name| {
        let saved = Checkpoint::read(args.output_dir.join(name)).unwrap();
        export(&saved.parameters, saved.settings.scale).unwrap()
    };
    assert_eq!(network, quantized("best.npz"));
    assert_ne!(network, quantized("latest.npz"));
}
#[test]
fn cpu_records_initial_validation_planned_updates_and_tatara_export() {
    let f = Fixture::new();
    let args = f.args("run", 3);
    let dir = args.output_dir.clone();
    let summary = run(args.clone()).unwrap();
    assert_eq!(summary.completed_steps, 6);
    assert_eq!(summary.status, "candidate");
    let rows = logs(&dir);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0]["total_steps"], 0);
    assert!(rows[0]["validation_loss"].is_number());
    assert_eq!(rows[0].get("train_loss"), Some(&Value::Null));
    for (i, row) in rows.iter().enumerate().skip(1) {
        assert_eq!(row["steps"], 2);
        assert_eq!(row["total_steps"], i * 2);
    }
    let config = document(dir.join("config.json"));
    assert_eq!(config["architecture"]["kind"], "LayerStack");
    assert_eq!(config["architecture"]["H"], 256);
    assert_eq!(config["architecture"]["K_t"], 1072.65);
    assert_eq!(config["architecture"]["m"], 8);
    assert_eq!(config["architecture"]["K_o"], 1016.0);
    let summary = document(dir.join("summary.json"));
    assert_eq!(summary["epochs"], 1.0);
    assert_eq!(summary["removal_sign"]["positions"], 5);
    assert_eq!(summary["removal_sign"]["removals"], 20);
    assert_eq!(summary["removal_sign"]["reversals"]["total"], 20);
    assert_eq!(summary["removal_sign"]["terminal_removal_count"], 0);
    assert_eq!(summary["selected_superbatch"], 3);
    let mut checkpoint = Checkpoint::read(dir.join("latest.npz")).unwrap();
    assert_eq!(checkpoint.progress.completed_superbatches, 3);
    use minase_trainer::nnue::layerstack::{export, quantization_report};
    let saved = fs::read(dir.join("nnue.bin")).unwrap();
    assert_eq!(
        saved,
        export(&checkpoint.parameters, checkpoint.settings.scale).unwrap()
    );
    let network = minase::eval::nnue::Network::decode(&saved).unwrap();
    let dataset =
        minase_trainer::data::Dataset::open(&args.data, None, 1.try_into().unwrap()).unwrap();
    assert_eq!(dataset.validation_indices().len(), 9);
    // Floyd's seeded sample of five positions among the nine validation records.
    let selected = [0_usize, 1, 3, 4, 5];
    let samples: Vec<_> = selected
        .iter()
        .map(|&i| {
            let sample = dataset.record(dataset.validation_indices()[i]).unwrap();
            (sample.to_position().unwrap(), sample.side_to_move())
        })
        .collect();
    removal_contract::assert_report(&summary["removal_sign"], &network, &samples);
    let borrowed: Vec<_> = samples
        .iter()
        .map(|(position, side)| (position, *side))
        .collect();
    let expected = serde_json::to_value(
        quantization_report(&checkpoint.parameters, checkpoint.settings.scale, &borrowed).unwrap(),
    )
    .unwrap();
    assert_eq!(expected["samples"], 5);
    assert!(expected["max_absolute_cp"].as_f64().unwrap() > 0.0);
    assert_eq!(summary["quantization"], expected);
    // 反転を確実に作り、記録値が学習の成否を変えないことを確かめる。
    for weight in
        &mut checkpoint.parameters[Parameter::Psqt][..minase_trainer::nnue::layerstack::ROWS - 1]
    {
        *weight = -*weight;
    }
    checkpoint.write(dir.join("latest.npz")).unwrap();
    let mut resumed = args;
    resumed.resume = Some(dir.clone());
    assert_eq!(run(resumed).unwrap().status, "candidate");
    let reversed = document(dir.join("summary.json"));
    assert_eq!(reversed["removal_sign"]["reversals"]["count"], 20);
    let network =
        minase::eval::nnue::Network::decode(&fs::read(dir.join("nnue.bin")).unwrap()).unwrap();
    removal_contract::assert_report(&reversed["removal_sign"], &network, &samples);
    // 診断は別の標本抽出方式を使うため、学習が選んだ標本だけを入力にする。
    let records: Vec<_> = selected
        .into_iter()
        .map(|i| dataset.record(dataset.validation_indices()[i]).unwrap())
        .collect();
    let selected_path = f.0.join("selected.mnsd");
    fs::write(
        &selected_path,
        common::mnsd::independent(dataset.headers().next().unwrap().clone(), &records),
    )
    .unwrap();
    let diagnostic_path = f.0.join("removal.json");
    let output = Command::new(env!("CARGO_BIN_EXE_minase-trainer"))
        .args(["diag", "nnue-removal", "--data"])
        .arg(selected_path)
        .arg("--float")
        .arg(dir.join("latest.npz"))
        .arg("--net")
        .arg(dir.join("nnue.bin"))
        .args(["--sample", "5", "--seed", "1", "--output"])
        .arg(&diagnostic_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let diagnostic = document(diagnostic_path);
    assert_eq!(
        reversed["removal_sign"]["reversals"],
        diagnostic["reversals"]
    );
}

#[test]
fn cpu_training_discards_the_tail_and_records_epochs() {
    use minase::training::records::{Header, Origin, TeacherKind};
    use minase_core::{Color, PieceKind, Position};
    use minase_trainer::{
        data::{Dataset, Outcome, Sample},
        nnue::{
            data::{BatchSlot, FeatureSet, build_targets},
            layerstack::{Features, backward},
        },
    };

    let f = Fixture::new();
    let mut args = f.args("epochs", 3);
    args.batch = 2;
    args.validation_sample = 1;
    args.lr_schedule = "constant:1".parse().unwrap();
    args.batches_per_superbatch = 1.try_into().unwrap();
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let records: Vec<_> = (0..6)
        .map(|i| {
            let position: Position = common::position(
                &[
                    (0, 0, Color::Black, PieceKind::King),
                    (11, 11, Color::White, PieceKind::King),
                    (i as u8, 3, Color::Black, PieceKind::Pawn),
                ],
                Color::Black,
                None,
            );
            Sample::from_position(
                &position,
                300 * i as i16,
                Outcome::Win,
                i,
                0,
                Origin::RandomSelfplay,
            )
            .unwrap()
        })
        .collect();
    fs::write(&args.data[0], common::mnsd::independent(header, &records)).unwrap();
    let dataset = Dataset::open(&args.data, None, 1.try_into().unwrap())
        .unwrap()
        .with_lambda(args.training.lambda)
        .unwrap();
    assert_eq!(dataset.training_indices(), [0, 1, 2, 3, 5]);
    run(args.clone()).unwrap();
    // From the fixed SplitMix64/Fisher–Yates order: epoch 1 = [1,5,3,0,2],
    // epoch 2 = [2,0,5,3,1]. Record 2 is a discarded tail, not an extra update.
    let mut first = args.clone();
    first.output_dir = f.0.join("one-update");
    first.superbatches = 1.try_into().unwrap();
    run(first.clone()).unwrap();
    let mut expected = Checkpoint::read(first.output_dir.join("latest.npz")).unwrap();
    for indices in [[3, 0], [2, 0]] {
        let slot = BatchSlot::build(&dataset, FeatureSet::A, &indices).unwrap();
        let features = Features::from_batch(&slot).unwrap();
        let targets = build_targets(
            &slot,
            &[args.teacher_cp_per_logit],
            dataset.teacher_lambdas(),
        )
        .unwrap();
        let (_, gradient) = backward(
            &expected.parameters,
            expected.settings.scale,
            &features,
            &targets,
        )
        .unwrap();
        expected
            .optimizer
            .update(&mut expected.parameters, &gradient, 1.0)
            .unwrap();
    }
    let actual = Checkpoint::read(args.output_dir.join("latest.npz")).unwrap();
    assert_eq!(actual.optimizer.step, 3);
    bits(&actual, &expected);

    let rows = logs(&args.output_dir);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[2]["epochs"], 1.0);
    for row in &rows[1..] {
        assert_eq!(row["steps"], 1);
        // 丸めで秒数と速度の積から局面数を戻す。
        let seconds = row["training_seconds"].as_f64().unwrap();
        let positions_per_second = row["training_positions_per_second"].as_f64().unwrap();
        assert_eq!((seconds * positions_per_second).round(), args.batch as f64);
    }
    let config = document(args.output_dir.join("config.json"));
    assert_eq!(config["preprocessing"]["updates_per_epoch"], 2);
}

#[test]
fn fewer_than_one_batch_after_subsampling_fails_before_creating_output() {
    let f = Fixture::new();
    let mut args = f.args("too-small", 1);
    // 間引き前は111局面、間引き後は55局面なので、間引き後にだけ1バッチに満たない。
    args.batch = 75;
    args.train_subsample = Some("positions:2:0".parse().unwrap());
    let error = run(args.clone()).unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<Error>(),
            Some(Error::Invalid(reason)) if reason.contains("training positions")
                && reason.contains("--batch")
        ),
        "{error}"
    );
    assert!(!args.output_dir.exists());
}

fn resume_matches(f: &Fixture, full: Args, splits: &[u64]) {
    run(full.clone()).unwrap();
    let checkpoint = Checkpoint::read(full.output_dir.join("latest.npz")).unwrap();
    let network = fs::read(full.output_dir.join("nnue.bin")).unwrap();
    for &split in splits {
        let mut first = full.clone();
        first.output_dir = f.0.join(format!("resume-{split}"));
        first.superbatches = split.try_into().unwrap();
        let before = run(first.clone()).unwrap();
        let steps = split * full.batches_per_superbatch.get();
        assert_eq!(before.completed_steps, steps);
        assert_eq!(before.epochs, steps as f64 / UPDATES_PER_EPOCH as f64);

        let mut resumed = first;
        resumed.superbatches = full.superbatches;
        resumed.resume = Some(resumed.output_dir.clone());
        resumed.threads = Some(2);
        resumed.time_limit_hours = 23.0;
        run(resumed.clone()).unwrap();
        bits(
            &checkpoint,
            &Checkpoint::read(resumed.output_dir.join("latest.npz")).unwrap(),
        );
        assert_eq!(
            fs::read(resumed.output_dir.join("nnue.bin")).unwrap(),
            network,
            "split at update {split}"
        );
    }
}
#[test]
fn cpu_resume_around_and_inside_epoch_is_bit_identical_with_changed_budgets() {
    let f = Fixture::new();
    let mut full = f.args("full", UPDATES_PER_EPOCH + 2);
    full.batches_per_superbatch = 1.try_into().unwrap();
    // 1周目の最後の更新の手前、確定直後（2周目の先頭）、1周目の途中。
    let splits = [
        UPDATES_PER_EPOCH - 1,
        UPDATES_PER_EPOCH,
        UPDATES_PER_EPOCH / 2,
    ];
    resume_matches(&f, full, &splits);
}
#[test]
#[ignore = "requires a CUDA GPU"]
fn gpu_resume_inside_epoch_is_bit_identical() {
    let f = Fixture::new();
    let mut full = f.args("full", 3);
    full.device = DeviceKind::Cuda;
    resume_matches(&f, full, &[1]);
}
fn validation_interval(device: DeviceKind) {
    let f = Fixture::new();
    let mut a = f.args("frequent", 3);
    a.device = device;
    let mut b = a.clone();
    b.output_dir = f.0.join("sparse");
    b.validation_superbatches = 2.try_into().unwrap();
    run(a.clone()).unwrap();
    run(b.clone()).unwrap();
    let sparse = logs(&b.output_dir);
    assert_eq!(sparse[1].get("validation_loss"), Some(&Value::Null));
    assert!(sparse[2]["validation_loss"].is_number());
    assert!(sparse[3]["validation_loss"].is_number());
    bits(
        &Checkpoint::read(a.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(b.output_dir.join("latest.npz")).unwrap(),
    );
}
#[test]
fn cpu_validation_interval_does_not_change_training() {
    validation_interval(DeviceKind::Cpu);
}
#[test]
#[ignore = "requires a CUDA GPU"]
fn gpu_validation_interval_does_not_change_training() {
    validation_interval(DeviceKind::Cuda);
}
#[test]
#[ignore = "requires a CUDA GPU"]
fn gpu_one_superbatch_matches_cpu_with_existing_tolerance() {
    let f = Fixture::new();
    let cpu = f.args("cpu", 1);
    let mut cuda = f.args("cuda", 1);
    cuda.device = DeviceKind::Cuda;
    run(cpu.clone()).unwrap();
    run(cuda.clone()).unwrap();
    let cpu = Checkpoint::read(cpu.output_dir.join("latest.npz")).unwrap();
    let cuda = Checkpoint::read(cuda.output_dir.join("latest.npz")).unwrap();
    for p in Parameter::ALL {
        for (&a, &e) in cuda.parameters[p].iter().zip(&cpu.parameters[p]) {
            assert!(
                (f64::from(a) - f64::from(e)).abs() <= 1e-6 + 1e-5 * f64::from(e).abs(),
                "{p:?}"
            );
        }
    }
}
#[test]
fn resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts() {
    use minase_trainer::nn::{Error as CheckpointError, checkpoint::MismatchField};

    let f = Fixture::new();
    let a = f.args("run", 1);
    run(a.clone()).unwrap();
    let names = [
        "config.json",
        "training.jsonl",
        "nnue.bin",
        "latest.npz",
        "summary.json",
    ];
    let saved = names.map(|name| fs::read(a.output_dir.join(name)).unwrap());
    let copy = f.0.join("copy.mnsd");
    fs::copy(&a.data[0], &copy).unwrap();
    for (change, cause) in [
        ("teacher-scale", MismatchField::Settings),
        ("lambda", MismatchField::Lambda),
        ("seed", MismatchField::Seed),
        ("batch", MismatchField::Batch),
        ("copy", MismatchField::Inputs),
        ("rules", MismatchField::Settings),
    ] {
        let mut b = a.clone();
        b.resume = Some(b.output_dir.clone());
        b.superbatches = 2.try_into().unwrap();
        match change {
            "teacher-scale" => b.teacher_cp_per_logit = 679.03,
            "lambda" => b.training.lambda = 0.5,
            "seed" => b.seed += 1,
            "batch" => b.batch += 1,
            "copy" => b.data = vec![copy.clone()],
            "rules" => {
                use minase::training::records::{Header, Reader};
                let mut reader = Reader::new(fs::File::open(&a.data[0]).unwrap()).unwrap();
                let old = reader.header();
                let header = Header::new(
                    "LISHOGI".into(),
                    old.generation_commit().into(),
                    *old.network_checksum(),
                    old.teacher_kind(),
                    old.teacher_search_budget(),
                    old.seed(),
                )
                .unwrap();
                let mut games = Vec::new();
                while let Some(game) = reader.read_game().unwrap() {
                    games.push(game.record().clone());
                }
                let path = f.0.join("lishogi.mnsd");
                fs::write(&path, common::mnsd::bytes(header, &games)).unwrap();
                b.data = vec![path];
                b.rules = "LISHOGI".into();
            }
            _ => unreachable!(),
        }
        let error = run(b).unwrap_err();
        assert!(
            matches!(
                error.downcast_ref::<CheckpointError>(),
                Some(CheckpointError::CheckpointMismatch(field)) if *field == cause
            ),
            "{change}: {error}"
        );
        for (name, bytes) in names.into_iter().zip(&saved) {
            assert_eq!(
                &fs::read(a.output_dir.join(name)).unwrap(),
                bytes,
                "{change}: {name}"
            );
        }
    }
}

#[test]
fn resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts() {
    use minase_trainer::nn::{Error as CheckpointError, checkpoint::MismatchField};

    let f = Fixture::new();
    let mut args = f.args("legacy-config", 1);
    run(args.clone()).unwrap();

    let config_path = args.output_dir.join("config.json");
    let mut config = document(&config_path);
    let _ = config["preprocessing"]
        .as_object_mut()
        .unwrap()
        .remove("updates_per_epoch");
    fs::write(config_path, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
    let names = [
        "config.json",
        "latest.npz",
        "nnue.bin",
        "summary.json",
        "training.jsonl",
    ];
    let artifacts = names.map(|name| fs::read(args.output_dir.join(name)).unwrap());

    args.resume = Some(args.output_dir.clone());
    args.superbatches = 2.try_into().unwrap();
    let error = run(args.clone()).unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<CheckpointError>(),
            Some(CheckpointError::CheckpointMismatch(
                MismatchField::Preprocessing
            ))
        ),
        "{error}"
    );
    for (name, bytes) in names.into_iter().zip(artifacts) {
        assert_eq!(
            fs::read(args.output_dir.join(name)).unwrap(),
            bytes,
            "{name}"
        );
    }
}

#[test]
fn rules_are_parsed_and_checked_for_every_teacher() {
    let f = Fixture::new();
    let lishogi = f.0.join("lishogi.mnsd");
    let header = minase::training::records::Header::new(
        "LISHOGI".into(),
        "1".repeat(40),
        [4; 32],
        minase::training::records::TeacherKind::AlphaBeta,
        200,
        19,
    )
    .unwrap();
    let samples: Vec<_> = (0..120)
        .map(|game| {
            minase_trainer::data::Sample::from_position(
                &common::positions()[0],
                100,
                minase_trainer::data::Outcome::Win,
                game,
                0,
                minase::training::records::Origin::RandomSelfplay,
            )
            .unwrap()
        })
        .collect();
    fs::write(&lishogi, common::mnsd::independent(header, &samples)).unwrap();
    let mut a = f.args("both", 1);
    a.data.push(lishogi.clone());
    assert!(matches!(
        run(a).unwrap_err().downcast_ref::<Error>(),
        Some(Error::Invalid("MNSD rule set differs from --rules"))
    ));
    let mut a = f.args("equivalent", 1);
    a.data = vec![lishogi];
    a.rules = minase_core::Rules::LISHOGI.to_string();
    run(a.clone()).unwrap();
    a.rules = "LISHOGI".into();
    a.resume = Some(a.output_dir.clone());
    run(a).unwrap();
}
#[test]
fn subsampling_changes_only_training_and_spill_resume_repeats_it() {
    let f = Fixture::new();
    let mut a = f.args("subsample", 1);
    a.train_subsample = Some("positions:2:0".parse().unwrap());
    a.buckets = 3;
    a.bucket_positions = Some(1000);
    a.scratch_dir = Some(f.0.clone());
    // 55局面で3更新の周を一つ越え、次の周の1更新目を終えた時点から再開する。
    a.batches_per_superbatch = 4.try_into().unwrap();
    let before = run(a.clone()).unwrap();
    assert_eq!(before.completed_steps, 4);
    assert_eq!(before.epochs, 4.0 / 3.0);
    let config = document(a.output_dir.join("config.json"));
    assert_eq!(
        config["preprocessing"]["train_subsample"]["training_positions_after"],
        55
    );
    assert_eq!(config["preprocessing"]["updates_per_epoch"], 3);
    assert_eq!(config["preprocessing"]["validation_positions"], 9);
    let mut b = a.clone();
    b.output_dir = f.0.join("continuous");
    b.superbatches = 2.try_into().unwrap();
    run(b.clone()).unwrap();
    a.resume = Some(a.output_dir.clone());
    a.superbatches = 2.try_into().unwrap();
    run(a.clone()).unwrap();
    bits(
        &Checkpoint::read(a.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(b.output_dir.join("latest.npz")).unwrap(),
    );
}

/// A new run whose budget is already spent stops before the first validation.
#[test]
fn time_limit_before_initial_validation_exits_incomplete_without_network() {
    let f = Fixture::new();
    let mut a = f.args("timeout", 1);
    a.time_limit_hours = 1e-12;
    assert!(matches!(
        run(a.clone()).unwrap_err().downcast_ref::<Error>(),
        Some(Error::Incomplete)
    ));
    assert_eq!(
        document(a.output_dir.join("summary.json"))["status"],
        "incomplete"
    );
    assert!(!a.output_dir.join("nnue.bin").exists());
    assert!(!a.output_dir.join("latest.npz").exists());
}

#[test]
fn cli_time_limit_preserves_checkpoint_and_resume_matches_continuous_training() {
    let f = Fixture::new();
    let first = f.args("resume-limit", 1);
    run(first.clone()).unwrap();
    let path = first.output_dir.join("latest.npz");
    let mut before = Checkpoint::read(&path).unwrap();
    // The committed checkpoint has already used two hours; the CLI budget is one.
    before.progress.elapsed_seconds = 7_200.0;
    before.write(&path).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_minase-trainer"))
        .args([
            "nnue",
            "train",
            "layerstack",
            "--device",
            "cpu",
            "--threads",
            "1",
            "--data",
        ])
        .arg(&first.data[0])
        .arg("--output-dir")
        .arg(&first.output_dir)
        .arg("--resume")
        .arg(&first.output_dir)
        .args([
            "--batch",
            "17",
            "--rules",
            "JCSA",
            "--teacher-cp-per-logit",
            "1072.65",
            "--lambda",
            "0.75",
            "--superbatches",
            "3",
            "--batches-per-superbatch",
            "2",
            "--validation-superbatches",
            "1",
            "--validation-sample",
            "5",
            "--lr-schedule",
            "cosine:3:0.027",
            "--time-limit-hours",
            "1",
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let summary = document(first.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "incomplete");
    assert_eq!(summary["stopped_by"], "time_limit");
    assert_eq!(summary["completed_steps"], before.progress.completed_steps);
    let after = Checkpoint::read(&path).unwrap();
    bits(&before, &after);
    assert!(after.progress.elapsed_seconds >= 7_200.0);
    assert!(!first.output_dir.join("nnue.bin").exists());
    let mut resumed = first;
    resumed.superbatches = 3.try_into().unwrap();
    resumed.resume = Some(resumed.output_dir.clone());
    run(resumed.clone()).unwrap();
    let full = f.args("complete-limit", 3);
    run(full.clone()).unwrap();
    bits(
        &Checkpoint::read(resumed.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(full.output_dir.join("latest.npz")).unwrap(),
    );
}

#[test]
fn cpu_bench_uses_mnsd_and_reports_update_and_supply_times() {
    let f = Fixture::new();
    let output = Command::new(env!("CARGO_BIN_EXE_minase-trainer"))
        .args([
            "nnue",
            "bench-step",
            "layerstack",
            "--device",
            "cpu",
            "--threads",
            "2",
            "--batch",
            "8",
            "--steps",
            "2",
            "--seed",
            "1",
            "--lambda",
            "0.75",
            "--teacher-cp-per-logit",
            "1072.65",
            "--profile",
            "--data",
        ])
        .arg(f.0.join("data.mnsd"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["steps"], 2);
    assert_eq!(report["batch"], 8);
    assert_eq!(report["device"], "CPU");
    let seconds = report["supply_seconds"].as_f64().unwrap();
    let speed = report["worker_positions_per_second"].as_f64().unwrap();
    assert!((seconds * speed - 16.0).abs() < 1e-12);
    let profile = &report["profile"];
    assert_eq!(profile["cpu_backward_includes_forward"], true);
    let reported_ms = report["compute_ms"].as_f64().unwrap();
    let stage_ms = ["forward_ms", "backward_ms", "optimizer_ms"]
        .into_iter()
        .map(|key| profile[key].as_f64().unwrap())
        .sum::<f64>();
    assert!((reported_ms - stage_ms).abs() <= 1e-12 * (1.0 + stage_ms.abs()));
    for key in [
        "compute_ms",
        "supply_seconds",
        "worker_positions_per_second",
    ] {
        let value = report[key].as_f64().unwrap();
        assert!(value.is_finite() && value > 0.0, "{key}");
    }
    assert!(report["profile"]["backward_ms"].as_f64().unwrap() > 0.0);
    assert!(report["profile"]["optimizer_ms"].as_f64().unwrap() > 0.0);
}
