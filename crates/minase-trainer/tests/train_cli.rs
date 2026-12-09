//! フェーズ3c-2のCLI、入力検査、進捗と再開の受け入れ契約。
mod common;
#[path = "common/removal.rs"]
mod removal_contract;
use clap::Parser;
use common::training::{document, logs};
use minase_trainer::nnue::{
    layerstack::{Checkpoint, LossKind, Parameter, commands::TrainArgs, trainer::run},
    options::DeviceKind,
    train::Error,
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
    args: TrainArgs,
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
        "--fv-scale",
        "8",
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
    fn empty() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "layerstack-train-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn new() -> Self {
        Self::with_records(common::training::records(false, true))
    }

    fn with_records(records: Vec<u8>) -> Self {
        let fixture = Self::empty();
        fs::write(fixture.0.join("data.mnsd"), records).unwrap();
        fixture
    }
    fn args(&self, output: &str, superbatches: u64) -> TrainArgs {
        let mut a = Parsed::parse_from(argv()).args;
        a.base.data = vec![self.0.join("data.mnsd")];
        a.base.output_dir = self.0.join(output);
        a.base.device = DeviceKind::Cpu;
        a.base.threads = Some(1);
        a.base.batch = 17;
        a.base.validation_sample = 5;
        a.base.superbatches = superbatches.try_into().unwrap();
        a
    }

    fn small_args(&self, output: &str, superbatches: u64) -> TrainArgs {
        let mut args = self.args(output, superbatches);
        args.base.batch = 1;
        args.base.batches_per_superbatch = 1.try_into().unwrap();
        args.base.validation_sample = 2;
        args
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

fn write_small_teacher(
    path: &std::path::Path,
    rules: &str,
    games: &[(u32, &minase_core::Position, i16)],
) {
    use minase::training::records::{Header, Origin, TeacherKind};
    use minase_trainer::data::{Outcome, Sample};
    let header = Header::new(
        rules.into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let records: Vec<_> = games
        .iter()
        .map(|&(game, position, score)| {
            Sample::from_position(
                position,
                score,
                Outcome::Draw,
                game,
                0,
                Origin::RandomSelfplay,
            )
            .unwrap()
        })
        .collect();
    fs::write(path, common::mnsd::independent(header, &records)).unwrap();
}
#[test]
fn required_arguments_and_numeric_domains_are_checked_before_input() {
    for required in [
        "--data",
        "--output-dir",
        "--rules",
        "--teacher-cp-per-logit",
        "--fv-scale",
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
    args.base.teacher_cp_per_logit = 0.0;
    assert!(matches!(
        args.base
            .validate()
            .unwrap_err()
            .downcast_ref::<minase_trainer::nnue::layerstack::Error>(),
        Some(minase_trainer::nnue::layerstack::Error::TeacherScale(0.0))
    ));
    for hours in [0.0, -1.0, 24.1, f64::INFINITY] {
        args.base.time_limit_hours = hours;
        assert!(args.base.validate().is_err());
    }
    let args = Parsed::parse_from(argv()).args;
    assert_eq!(args.base.batch, 16384);
    assert_eq!(args.base.training.lr_ft, 0.001);
    assert_eq!(args.base.training.lr_head, 0.001);
    assert_eq!(args.base.training.weight_decay_ft, 0.0);
    assert_eq!(args.base.training.weight_decay_head, 0.0);
}
#[test]
fn invalid_teacher_scale_exits_before_reading_input() {
    let f = Fixture::empty();
    let bin = env!("CARGO_BIN_EXE_minase-trainer");
    let mut args = argv();
    let at = args
        .iter()
        .position(|&arg| arg == "--teacher-cp-per-logit")
        .unwrap();
    args[at + 1] = "0";
    let output = Command::new(bin)
        .current_dir(&f.0)
        .args(["nnue", "train", "layerstack"])
        .args(&args[1..])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid teacher scale: 0"));
    assert!(!f.0.join("output").exists());
}
#[test]
fn validation_exports_best_weights_even_when_training_moves_farther() {
    use minase_core::Position;
    use minase_trainer::nnue::layerstack::export;
    // Training and validation see the same board but opposing teacher scores.
    // Games 0 and 4 are respectively training and validation for seed 11.
    let f = Fixture::empty();
    let mut args = f.small_args("opposed", 5);
    let board = Position::initial();
    write_small_teacher(
        &args.base.data[0],
        "JCSA",
        &[(0, &board, 2000), (4, &board, -2000)],
    );
    args.base.training.lambda = 1.0;
    args.base.validation_patience = Some(2.try_into().unwrap());
    let result = run(args.clone()).unwrap();
    assert_eq!(result.selected_superbatch, Some(1));
    assert_eq!(result.completed_superbatches, 3);
    let network = fs::read(args.base.output_dir.join("nnue.bin")).unwrap();
    let quantized = |name| {
        let saved = Checkpoint::read(args.base.output_dir.join(name)).unwrap();
        export(&saved.parameters, saved.settings.scale).unwrap()
    };
    assert_eq!(network, quantized("best.npz"));
    assert_ne!(network, quantized("latest.npz"));
}
#[test]
fn cpu_records_initial_validation_planned_updates_and_quarter_pairwise_export() {
    use minase_core::{Color, Position};
    use minase_trainer::nnue::layerstack::{Features, Parameters, Scale, export, forward};
    let f = Fixture::empty();
    let mut args = f.small_args("run", 2);
    args.base.teacher_cp_per_logit = 1039.58;
    args.fv_scale = 11;
    args.loss = LossKind::Kl;
    let board = Position::initial();
    write_small_teacher(
        &args.base.data[0],
        "JCSA",
        &[(0, &board, 120), (4, &board, 120)],
    );
    let summary = run(args.clone()).unwrap();
    assert_eq!((summary.status, summary.completed_steps), ("candidate", 2));
    let rows = logs(&args.base.output_dir);
    assert_eq!(
        rows.iter()
            .map(|row| row["total_steps"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    let scale = Scale::new(1039.58, 11).unwrap();
    let weights = Parameters::initialize(args.base.seed, scale);
    let output = forward(&weights, &Features::from_position(&board, Color::Black))
        .unwrap()
        .output;
    let probability = 1.0 / (1.0 + (-(8128.0 / 11.0) * output / 1039.58).exp());
    // The validation position is a draw with a teacher score of 120 cp and lambda = 0.75.
    let target = f64::from((0.75 / (1.0 + (-120.0_f64 / 1039.58).exp()) + 0.125) as f32);
    let expected_loss = target * (target / probability).ln()
        + (1.0 - target) * ((1.0 - target) / (1.0 - probability)).ln();
    let validation_loss = rows[0]["validation_loss"].as_f64().unwrap();
    assert!((validation_loss - expected_loss).abs() <= 1e-12);
    assert_eq!(rows[0].get("train_loss"), Some(&Value::Null));
    let config = document(args.base.output_dir.join("config.json"));
    assert_eq!(config["architecture"]["kind"], "LayerStack");
    assert_eq!(config["architecture"]["H"], 256);
    assert_eq!(config["architecture"]["K_t"], 1039.58);
    assert_eq!(config["architecture"]["m"], 11);
    assert_eq!(config["architecture"]["K_o"], 8128.0 / 11.0);
    for section in ["settings", "architecture", "arguments"] {
        assert_eq!(config[section]["loss"], "kl", "{section}");
    }
    assert_eq!(config["settings"]["fv_scale"], 11);
    assert_eq!(config["arguments"]["fv_scale"], 11);
    let checkpoint = Checkpoint::read(args.base.output_dir.join("latest.npz")).unwrap();
    assert_eq!(checkpoint.settings.loss, LossKind::Kl);
    assert_eq!(checkpoint.progress.completed_superbatches, 2);
    for p in [Parameter::L1Weights, Parameter::L1SharedWeights] {
        assert_eq!(checkpoint.parameters[p].len(), 16 * 128);
    }
    assert_eq!(
        fs::read(args.base.output_dir.join("nnue.bin")).unwrap(),
        export(&checkpoint.parameters, checkpoint.settings.scale).unwrap()
    );
    assert_eq!(summary.quantization.unwrap()["samples"], 1);
}

#[test]
fn training_report_matches_selected_network_and_samples() {
    use minase::eval::nnue::Network;
    use minase_core::{
        Color::{Black, White},
        PieceKind::{King, Pawn},
        test_util::{position, sq},
    };
    use minase_trainer::nnue::{
        layerstack::{AdamW, Parameters, export},
        train::StopReason,
    };
    use serde_json::json;
    let f = Fixture::empty();
    let mut args = f.small_args("diagnosis", 2);
    args.base.validation_patience = Some(1.try_into().unwrap());
    let pieces = [
        (sq(0, 0), Black, King),
        (sq(11, 11), White, King),
        (sq(4, 4), Black, Pawn),
        (sq(5, 4), Black, Pawn),
        (sq(6, 4), Black, Pawn),
    ];
    let [one, two, three] = [1, 2, 3].map(|pawns| position(Black, &pieces[..2 + pawns]));
    let training = minase_core::Position::initial();
    // Seed 11 assigns games 4, 15 and 22 to validation. For sample seed 1
    // Floyd's draws are 0, 0 from bounds 2, 3; the collision selects index 2.
    write_small_teacher(
        &args.base.data[0],
        "JCSA",
        &[
            (0, &training, 120),
            (4, &one, 120),
            (15, &two, 120),
            (22, &three, 120),
        ],
    );
    run(args.clone()).unwrap();

    let latest_path = args.base.output_dir.join("latest.npz");
    let mut checkpoint = Checkpoint::read(&latest_path).unwrap();
    checkpoint.parameters = Parameters::zeros();
    checkpoint.optimizer = AdamW::new(checkpoint.settings.optimizer).unwrap();
    // The two valid checkpoints have opposite scores for Black pawns
    // (own pawn state 29); removing any pawn distinguishes the two networks.
    let own_pawns = 29 * 72..30 * 72;
    checkpoint.parameters[Parameter::Psqt][own_pawns.clone()].fill(0.0625);
    checkpoint.optimizer.step = 2;
    checkpoint.write(&latest_path).unwrap();
    let latest_net =
        Network::decode(&export(&checkpoint.parameters, checkpoint.settings.scale).unwrap())
            .unwrap();
    assert!(latest_net.evaluate_for(&one, Black).unwrap() > 0);
    checkpoint.parameters[Parameter::Psqt][own_pawns].fill(-0.0625);
    checkpoint.progress.completed_superbatches = 1;
    checkpoint.progress.completed_steps = 1;
    checkpoint.optimizer.step = 1;
    checkpoint
        .write(args.base.output_dir.join("best.npz"))
        .unwrap();
    let expected_network = export(&checkpoint.parameters, checkpoint.settings.scale).unwrap();

    let mut history = logs(&args.base.output_dir);
    for (row, loss) in history.iter_mut().zip([0.8, 0.4, 0.7]) {
        row["validation_loss"] = json!(loss);
    }
    let history = history
        .into_iter()
        .map(|row| row.to_string() + "\n")
        .collect::<String>();
    fs::write(args.base.output_dir.join("training.jsonl"), history).unwrap();

    // Both the budget and patience have been reached at checkpoint 2.
    args.base.resume = Some(args.base.output_dir.clone());
    let summary = run(args.clone()).unwrap();
    assert_eq!(
        (summary.completed_steps, summary.selected_superbatch),
        (2, Some(1))
    );
    assert_eq!(summary.stopped_by, StopReason::ValidationPatience);
    let saved = fs::read(args.base.output_dir.join("nnue.bin")).unwrap();
    assert!(
        saved == expected_network,
        "exported network did not match best.npz"
    );
    let selected = Network::decode(&saved).unwrap();
    assert!(selected.evaluate_for(&one, Black).unwrap() < 0);
    let summary = document(args.base.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "candidate");
    assert_eq!(summary["removal_sign"]["reversals"]["count"], 4);
    removal_contract::assert_report(
        &summary["removal_sign"],
        &selected,
        &[(one, Black), (three, Black)],
    );

    // Only PSQT contributes. At K_o = 1016 a pawn scores -31.75 cp
    // before integer division, which truncates toward zero. One and three
    // pawns therefore give +0.75 and +0.25 cp error; all activations are zero.
    assert_eq!(
        summary["quantization"],
        json!({
            "samples": 2,
            "mean_absolute_cp": 0.5,
            "mean_signed_cp": 0.5,
            "max_absolute_cp": 0.75,
            "ft_saturation": 1.0,
            "l1_square_saturation": 1.0,
            "l1_linear_saturation": 1.0,
            "l2_saturation": 1.0
        })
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
    args.base.batch = 2;
    args.base.validation_sample = 1;
    args.base.lr_schedule = "constant:1".parse().unwrap();
    args.base.batches_per_superbatch = 1.try_into().unwrap();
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
    fs::write(
        &args.base.data[0],
        common::mnsd::independent(header, &records),
    )
    .unwrap();
    let dataset = Dataset::open(&args.base.data, None, 1.try_into().unwrap())
        .unwrap()
        .with_lambda(args.base.training.lambda)
        .unwrap();
    assert_eq!(dataset.training_indices(), [0, 1, 2, 3, 5]);
    run(args.clone()).unwrap();
    // From the fixed SplitMix64/Fisher–Yates order: epoch 1 = [1,5,3,0,2],
    // epoch 2 = [2,0,5,3,1]. Record 2 is a discarded tail, not an extra update.
    let mut first = args.clone();
    first.base.output_dir = f.0.join("one-update");
    first.base.superbatches = 1.try_into().unwrap();
    run(first.clone()).unwrap();
    let mut expected = Checkpoint::read(first.base.output_dir.join("latest.npz")).unwrap();
    for indices in [[3, 0], [2, 0]] {
        let slot = BatchSlot::build(&dataset, FeatureSet::A, &indices).unwrap();
        let features = Features::from_batch(&slot).unwrap();
        let targets = build_targets(
            &slot,
            &[args.base.teacher_cp_per_logit],
            dataset.teacher_lambdas(),
        )
        .unwrap();
        let (_, gradient) = backward(
            &expected.parameters,
            expected.settings.scale,
            expected.settings.loss,
            &features,
            &targets,
        )
        .unwrap();
        expected
            .optimizer
            .update(&mut expected.parameters, &gradient, 1.0)
            .unwrap();
    }
    let actual = Checkpoint::read(args.base.output_dir.join("latest.npz")).unwrap();
    assert_eq!(actual.optimizer.step, 3);
    bits(&actual, &expected);

    let rows = logs(&args.base.output_dir);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[2]["epochs"], 1.0);
    for row in &rows[1..] {
        assert_eq!(row["steps"], 1);
    }
    let config = document(args.base.output_dir.join("config.json"));
    assert_eq!(config["preprocessing"]["updates_per_epoch"], 2);
}

#[test]
fn fewer_than_one_batch_after_subsampling_fails_before_creating_output() {
    let f = Fixture::new();
    let mut args = f.args("too-small", 1);
    // 間引き前は111局面、間引き後は55局面なので、間引き後にだけ1バッチに満たない。
    args.base.batch = 75;
    args.base.train_subsample = Some("positions:2:0".parse().unwrap());
    let error = run(args.clone()).unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<Error>(),
            Some(Error::Invalid(reason)) if reason.contains("training positions")
                && reason.contains("--batch")
        ),
        "{error}"
    );
    assert!(!args.base.output_dir.exists());
}

fn resume_matches(f: &Fixture, full: TrainArgs, splits: &[u64]) {
    run(full.clone()).unwrap();
    let checkpoint = Checkpoint::read(full.base.output_dir.join("latest.npz")).unwrap();
    let network = fs::read(full.base.output_dir.join("nnue.bin")).unwrap();
    for &split in splits {
        let mut first = full.clone();
        first.base.output_dir = f.0.join(format!("resume-{split}"));
        first.base.superbatches = split.try_into().unwrap();
        let before = run(first.clone()).unwrap();
        let steps = split * full.base.batches_per_superbatch.get();
        assert_eq!(before.completed_steps, steps);
        assert_eq!(before.epochs, steps as f64 / UPDATES_PER_EPOCH as f64);

        let mut resumed = first;
        resumed.base.superbatches = full.base.superbatches;
        resumed.base.resume = Some(resumed.base.output_dir.clone());
        resumed.base.threads = Some(2);
        resumed.base.time_limit_hours = 23.0;
        run(resumed.clone()).unwrap();
        bits(
            &checkpoint,
            &Checkpoint::read(resumed.base.output_dir.join("latest.npz")).unwrap(),
        );
        assert_eq!(
            fs::read(resumed.base.output_dir.join("nnue.bin")).unwrap(),
            network,
            "split at update {split}"
        );
    }
}
#[test]
fn cpu_resume_around_and_inside_epoch_is_bit_identical_with_changed_budgets() {
    let f = Fixture::new();
    let mut full = f.args("full", UPDATES_PER_EPOCH + 2);
    full.base.batches_per_superbatch = 1.try_into().unwrap();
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
    full.base.device = DeviceKind::Cuda;
    resume_matches(&f, full, &[1]);
}
fn validation_interval(device: DeviceKind) {
    let f = Fixture::new();
    let mut a = f.args("frequent", 3);
    a.base.device = device;
    let mut b = a.clone();
    b.base.output_dir = f.0.join("sparse");
    b.base.validation_superbatches = 2.try_into().unwrap();
    run(a.clone()).unwrap();
    run(b.clone()).unwrap();
    let sparse = logs(&b.base.output_dir);
    assert_eq!(sparse[1].get("validation_loss"), Some(&Value::Null));
    assert!(sparse[2]["validation_loss"].is_number());
    assert!(sparse[3]["validation_loss"].is_number());
    bits(
        &Checkpoint::read(a.base.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(b.base.output_dir.join("latest.npz")).unwrap(),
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
    cuda.base.device = DeviceKind::Cuda;
    run(cpu.clone()).unwrap();
    run(cuda.clone()).unwrap();
    let cpu = Checkpoint::read(cpu.base.output_dir.join("latest.npz")).unwrap();
    let cuda = Checkpoint::read(cuda.base.output_dir.join("latest.npz")).unwrap();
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
fn nnue_resume_rejection_preserves_all_artifact_bytes() {
    use common::training::{assert_saved_run_is_unchanged, saved_run_for_rejection};
    use minase_trainer::nn::{Error as CheckpointError, checkpoint::MismatchField};
    use serde_json::json;

    let f = Fixture::empty();
    let mut args = f.small_args("resume", 2);
    let board = minase_core::Position::initial();
    write_small_teacher(
        &args.base.data[0],
        "JCSA",
        &[(0, &board, 120), (4, &board, 120)],
    );
    let before = saved_run_for_rejection(
        &args.base.output_dir,
        json!({"seed":2}),
        &[
            "training.jsonl",
            "latest.npz",
            "best.npz",
            "nnue.bin",
            "summary.json",
        ],
    );
    args.base.resume = Some(args.base.output_dir.clone());
    let error = run(args.clone()).unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<CheckpointError>(),
            Some(CheckpointError::CheckpointMismatch(MismatchField::Seed))
        ),
        "{error}"
    );
    assert_saved_run_is_unchanged(&args.base.output_dir, &before);
}

#[test]
fn training_checks_teachers_against_explicit_nondefault_rules() {
    let f = Fixture::empty();
    let mut args = f.small_args("nondefault", 1);
    let board = minase_core::Position::initial();
    write_small_teacher(
        &args.base.data[0],
        "LISHOGI",
        &[(0, &board, 120), (4, &board, 120)],
    );
    args.base.rules = "LISHOGI".into();
    let summary = run(args.clone()).unwrap();
    assert_eq!(summary.completed_steps, 1);
    let config = document(args.base.output_dir.join("config.json"));
    assert_eq!(config["settings"]["rules"], "L1,L2,P0,P3,R1,E1,E3");
}
#[test]
fn subsampling_changes_only_training_and_spill_resume_repeats_it() {
    let f = Fixture::new();
    let mut a = f.args("subsample", 1);
    a.base.train_subsample = Some("positions:2:0".parse().unwrap());
    a.base.buckets = 3;
    a.base.bucket_positions = Some(1000);
    a.base.scratch_dir = Some(f.0.clone());
    // 55局面で3更新の周を一つ越え、次の周の1更新目を終えた時点から再開する。
    a.base.batches_per_superbatch = 4.try_into().unwrap();
    let before = run(a.clone()).unwrap();
    assert_eq!(before.completed_steps, 4);
    assert_eq!(before.epochs, 4.0 / 3.0);
    let config = document(a.base.output_dir.join("config.json"));
    assert_eq!(
        config["preprocessing"]["train_subsample"]["training_positions_after"],
        55
    );
    assert_eq!(config["preprocessing"]["updates_per_epoch"], 3);
    assert_eq!(config["preprocessing"]["validation_positions"], 9);
    let mut b = a.clone();
    b.base.output_dir = f.0.join("continuous");
    b.base.superbatches = 2.try_into().unwrap();
    run(b.clone()).unwrap();
    a.base.resume = Some(a.base.output_dir.clone());
    a.base.superbatches = 2.try_into().unwrap();
    run(a.clone()).unwrap();
    bits(
        &Checkpoint::read(a.base.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(b.base.output_dir.join("latest.npz")).unwrap(),
    );
}

#[test]
fn cli_time_limit_preserves_checkpoint_and_resume_matches_continuous_training() {
    let f = Fixture::new();
    let first = f.args("resume-limit", 1);
    run(first.clone()).unwrap();
    let path = first.base.output_dir.join("latest.npz");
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
        .arg(&first.base.data[0])
        .arg("--output-dir")
        .arg(&first.base.output_dir)
        .arg("--resume")
        .arg(&first.base.output_dir)
        .args([
            "--batch",
            "17",
            "--rules",
            "JCSA",
            "--teacher-cp-per-logit",
            "1072.65",
            "--fv-scale",
            "8",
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
    let summary = document(first.base.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "incomplete");
    assert_eq!(summary["stopped_by"], "time_limit");
    assert_eq!(summary["completed_steps"], before.progress.completed_steps);
    let after = Checkpoint::read(&path).unwrap();
    bits(&before, &after);
    assert!(!first.base.output_dir.join("nnue.bin").exists());
    let mut resumed = first;
    resumed.base.superbatches = 3.try_into().unwrap();
    resumed.base.resume = Some(resumed.base.output_dir.clone());
    run(resumed.clone()).unwrap();
    let full = f.args("complete-limit", 3);
    run(full.clone()).unwrap();
    bits(
        &Checkpoint::read(resumed.base.output_dir.join("latest.npz")).unwrap(),
        &Checkpoint::read(full.base.output_dir.join("latest.npz")).unwrap(),
    );
}

#[test]
fn cpu_bench_reads_mnsd_and_reports_the_requested_profile() {
    let f = Fixture::with_records(common::training::records_for_games(false, false, 1));
    let output = Command::new(env!("CARGO_BIN_EXE_minase-trainer"))
        .args([
            "nnue",
            "bench-step",
            "layerstack",
            "--device",
            "cpu",
            "--threads",
            "1",
            "--batch",
            "1",
            "--steps",
            "2",
            "--seed",
            "1",
            "--lambda",
            "0.75",
            "--teacher-cp-per-logit",
            "1039.58",
            "--fv-scale",
            "11",
            "--loss",
            "kl",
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
    assert_eq!(report["batch"], 1);
    assert_eq!(report["threads"], 1);
    assert_eq!(report["device"], "CPU");
    assert_eq!(report["input_transfer_bytes"], 0);
    for key in [
        "device_array_bytes",
        "gpu_memory_used_bytes",
        "gpu_memory_total_bytes",
    ] {
        assert_eq!(report.get(key), Some(&Value::Null), "{key}");
    }
    let profile = &report["profile"];
    assert_eq!(profile["cpu_backward_includes_forward"], true);
    assert!(report["loss"].as_f64().unwrap().is_finite());
    for key in [
        "compute_ms",
        "elapsed_seconds",
        "input_transfer_ms",
        "supply_seconds",
        "worker_positions_per_second",
    ] {
        assert!(report.get(key).is_some(), "{key}");
    }
    for key in ["forward_ms", "backward_ms", "optimizer_ms"] {
        assert!(profile.get(key).is_some(), "{key}");
    }
}
