//! FM学習の数式、固定PST、再現性、出力と拒否条件を検証する。
use minase_trainer::data::{Outcome, Sample};
#[path = "common/checkpoint.rs"]
mod checkpoint_contract;
mod common;
#[path = "fm_train/fixture.rs"]
mod support;
use clap::Parser;
use common::training::{compare_checkpoints, document, logs};
use common::{mirror, position};
use minase::eval::{
    features::{FEATURE_COUNT, active_features, mirror_feature},
    pst::{self, FM_RANK, Pst},
};
use minase_core::{Color, PieceKind, Position};
use minase_trainer::error::{ContractError, GradientGroup};
use minase_trainer::nn::checkpoint::MismatchField;
use minase_trainer::{
    data::Dataset,
    fm::{self, Adam, Args, Batch, Checkpoint, Model, batch::PADDING},
    nn::npz,
};
use serde_json::json;
use std::{fs, path::PathBuf};
use support::*;

#[derive(Parser)]
struct Arguments {
    #[command(flatten)]
    args: Args,
}
fn argv() -> Vec<&'static str> {
    vec![
        "trainer",
        "--teacher-cp-per-logit",
        "calibrate",
        "--lambda",
        "0.75",
        "--data",
        "records.bin",
        "--init",
        "pst.bin",
        "--output-dir",
        "output",
        "--epochs",
        "2",
        "--patience",
        "5",
    ]
}
fn small_positions() -> Vec<Position> {
    [Color::Black, Color::White]
        .into_iter()
        .map(|side| {
            position(
                &[
                    (4, 0, Color::Black, PieceKind::King),
                    (7, 11, Color::White, PieceKind::King),
                    (2, 4, Color::Black, PieceKind::Pawn),
                    (8, 7, Color::White, PieceKind::Rook),
                ],
                side,
                Some((3, 5)),
            )
        })
        .collect()
}
fn small_batch() -> (Model, Batch) {
    let positions = small_positions();
    let records: Vec<_> = positions
        .iter()
        .map(|p| {
            Sample::from_position(
                p,
                200,
                Outcome::Win,
                1,
                0,
                minase::training::records::Origin::RandomSelfplay,
            )
            .unwrap()
        })
        .collect();
    let base = Pst::from_weights(
        &vec![[72, -91]; FEATURE_COUNT],
        minase_trainer::pst::v0_piece_values(),
        317.25,
        "L0,P0,R1,E0",
    )
    .unwrap();
    let batch = Batch::from_records(&base, &records, &[0, 1], &[0.2, 0.8]).unwrap();
    let mut mask = vec![false; FEATURE_COUNT];
    for &f in batch.columns().iter().flatten().filter(|&&f| f != PADDING) {
        mask[f as usize] = true;
    }
    let model = Model::initialize(mask.clone(), 317.25, 42).unwrap();
    (
        Model::from_weights(
            model.v(),
            std::array::from_fn(|f| (f as f32 - 14.0) * 0.03),
            mask,
            317.25,
        )
        .unwrap(),
        batch,
    )
}

#[test]
fn cli_enforces_required_budgets_and_ranges() {
    let args = Arguments::try_parse_from(argv()).unwrap().args;
    args.validate().unwrap();
    assert_eq!(
        (
            args.batch,
            args.seed,
            args.lr,
            args.weight_decay,
            args.lambda_res,
            args.validation_sample
        ),
        (4096, 1, 1e-3, 1e-4, 1e-4, 10000)
    );
    assert_eq!(args.lambda, 0.75);
    for flag in ["--data", "--init", "--output-dir", "--epochs", "--patience"] {
        let mut v = argv();
        let i = v.iter().position(|&v| v == flag).unwrap();
        v.drain(i..i + 2);
        assert_eq!(
            Arguments::try_parse_from(v).err().unwrap().kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }
    for (flag, value) in [
        ("--epochs", "0"),
        ("--epochs", "201"),
        ("--patience", "0"),
        ("--batch", "0"),
        ("--threads", "0"),
        ("--lr", "0"),
        ("--lr", "NaN"),
        ("--weight-decay", "-1"),
        ("--lambda-res", "inf"),
        ("--validation-sample", "0"),
    ] {
        let mut v: Vec<String> = argv().into_iter().map(str::to_owned).collect();
        if let Some(i) = v.iter().position(|v| v == flag) {
            v[i + 1] = value.into();
        } else {
            v.push(format!("{flag}={value}"));
        }
        let args = Arguments::try_parse_from(v).unwrap().args;
        let error = args.validate().unwrap_err();
        common::training::assert_invalid_argument(error.as_ref(), flag);
    }
    for extra in [
        vec!["--rank", "16"],
        vec!["--lookahead-gamma", "0.9"],
        vec!["--lookahead-plies", "40"],
    ] {
        let mut v = argv();
        let expected = if extra[0] == "--rank" {
            clap::error::ErrorKind::UnknownArgument
        } else {
            clap::error::ErrorKind::MissingRequiredArgument
        };
        v.extend(extra);
        assert_eq!(Arguments::try_parse_from(v).err().unwrap().kind(), expected);
    }
}

#[test]
fn mirrored_features_and_integer_pst_match_a_physically_reflected_board() {
    let weights: Vec<_> = (0..FEATURE_COUNT)
        .map(|i| [((i % 12).pow(2) * 8) as i16, -((i % 12).pow(2) as i16) * 8])
        .collect();
    let base = Pst::from_weights(
        &weights,
        minase_trainer::pst::v0_piece_values(),
        317.25,
        "L0,P0,R1,E0",
    )
    .unwrap();
    for p in small_positions() {
        let reflected = mirror(&p);
        let record = Sample::from_position(
            &p,
            0,
            Outcome::Draw,
            1,
            0,
            minase::training::records::Origin::RandomSelfplay,
        )
        .unwrap();
        let batch = Batch::from_records(&base, &[record], &[1], &[0.5]).unwrap();
        let mut expected = Vec::new();
        active_features(&reflected, |f| expected.push(f as u32));
        assert_eq!(
            batch.columns()[0]
                .iter()
                .copied()
                .filter(|&f| f != PADDING)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(batch.baseline()[0], pst::evaluate_pst(&base, &reflected));
        assert_ne!(batch.baseline()[0], pst::evaluate_pst(&base, &p));
    }
}

#[test]
fn observations_include_all_training_mirrors_and_exclude_validation_only_features() {
    let (_fixture, args) = Fixture::new(false, false);

    let dataset = Dataset::open(&args.data, None, std::num::NonZeroUsize::new(1).unwrap()).unwrap();
    let counts = fm::feature_observations(&dataset).unwrap();
    let mut expected = vec![0; FEATURE_COUNT];
    for &i in dataset.training_indices() {
        let p = dataset.record(i).unwrap().to_position().unwrap();
        for p in [&p, &mirror(&p)] {
            active_features(p, |f| expected[f] += 1);
        }
    }
    assert_eq!(counts, expected);
    let mut validation_only = Vec::new();
    for &i in dataset.validation_indices() {
        active_features(&dataset.record(i).unwrap().to_position().unwrap(), |f| {
            if counts[f] == 0 {
                validation_only.push(f)
            }
        });
    }
    assert!(!validation_only.is_empty());
    let model = Model::initialize(counts.iter().map(|&c| c > 0).collect(), 317.25, 7).unwrap();
    assert!(model.a().iter().all(|&v| v == 0.0));
    for f in validation_only {
        assert_eq!(model.v()[f], [0.0; FM_RANK]);
    }
    assert!(
        model
            .v()
            .iter()
            .enumerate()
            .any(|(f, v)| counts[f] > 0 && v != &model.v()[mirror_feature(f)])
    );
    assert_eq!(
        model,
        Model::initialize(model.mask().to_vec(), 317.25, 7).unwrap()
    );
}

#[test]
fn mirror_hash_is_stateless_and_uses_full_epoch_and_position_numbers() {
    let indices = [0, 1, 2, 17, u32::MAX as u64 + 1, u64::MAX];
    let bits: Vec<_> = indices.iter().map(|&i| fm::mirror_bit(7, 3, i)).collect();
    for (&i, &bit) in indices.iter().zip(&bits).rev() {
        assert_eq!(bit, fm::mirror_bit(7, 3, i));
    }
    // mirror_bitのSplitMix64の合成を独立な整数演算で求めた固定値である。
    assert_eq!(bits, vec![1, 1, 0, 0, 1, 1]);
    for (seed, epoch) in [(8, 3), (7, 4)] {
        assert!((0..100).any(|i| fm::mirror_bit(7, 3, i) != fm::mirror_bit(seed, epoch, i)));
    }
}

// Independent oracle: enumerate unordered feature pairs, without the squared-sum identity.
fn pair_loss(model: &Model, batch: &Batch, coefficient: f64) -> f64 {
    let mut total = 0.0;
    for (b, columns) in batch.columns().iter().enumerate() {
        let features: Vec<_> = columns.iter().copied().filter(|&f| f != PADDING).collect();
        let mut phi = 0.0;
        for (i, &left) in features.iter().enumerate() {
            for &right in &features[i + 1..] {
                for f in 0..FM_RANK {
                    phi += f64::from(model.a()[f])
                        * f64::from(model.v()[left as usize][f])
                        * f64::from(model.v()[right as usize][f]);
                }
            }
        }
        let z = f64::from(batch.baseline()[b] as f32 / model.cp_per_logit()) + phi;
        let target = [0.2_f32, 0.8][b] as f64;
        total += z.exp().ln_1p() - z * target + coefficient * phi * phi;
    }
    total / batch.len() as f64
}

#[test]
fn both_gradients_including_regularization_match_pairwise_numerical_derivatives() {
    let (model, batch) = small_batch();
    for lambda in [0.0, 0.7] {
        let g = fm::gradients(&model, &batch, lambda, 3).unwrap();
        assert!((g.losses.total() - pair_loss(&model, &batch, lambda)).abs() < 1e-14);
        let features: Vec<_> = batch
            .columns()
            .iter()
            .flatten()
            .copied()
            .filter(|&f| f != PADDING)
            .collect();
        for &feature in &features {
            for f in [0, 17, 31] {
                let mut v = model.v().to_vec();
                let x = v[feature as usize][f];
                let plus = x + 1e-3;
                let minus = x - 1e-3;
                v[feature as usize][f] = plus;
                let high = Model::from_weights(
                    &v,
                    *model.a(),
                    model.mask().to_vec(),
                    model.cp_per_logit(),
                )
                .unwrap();
                v[feature as usize][f] = minus;
                let low = Model::from_weights(
                    &v,
                    *model.a(),
                    model.mask().to_vec(),
                    model.cp_per_logit(),
                )
                .unwrap();
                let numerical = (pair_loss(&high, &batch, lambda)
                    - pair_loss(&low, &batch, lambda))
                    / f64::from(plus - minus);
                assert!(
                    (f64::from(g.weights[feature as usize * FM_RANK + f]) - numerical).abs()
                        < 1e-6 + numerical.abs() * 5e-4
                );
            }
        }
        for f in 0..FM_RANK {
            let mut a = *model.a();
            let x = a[f];
            let plus = x + 1e-3;
            let minus = x - 1e-3;
            a[f] = plus;
            let high =
                Model::from_weights(model.v(), a, model.mask().to_vec(), model.cp_per_logit())
                    .unwrap();
            a[f] = minus;
            let low =
                Model::from_weights(model.v(), a, model.mask().to_vec(), model.cp_per_logit())
                    .unwrap();
            let numerical = (pair_loss(&high, &batch, lambda) - pair_loss(&low, &batch, lambda))
                / f64::from(plus - minus);
            assert!(
                (f64::from(g.weights[(FEATURE_COUNT + 1) * FM_RANK + f]) - numerical).abs()
                    < 1e-6 + numerical.abs() * 5e-4
            );
        }
    }
}

#[test]
fn gradients_and_all_adam_elements_are_bitwise_independent_of_threads() {
    let (model, batch) = small_batch();
    let expected = fm::gradients(&model, &batch, 0.7, 1).unwrap();
    let mut reference = model.clone();
    let mut adam = Adam::new(1e-3, 1e-4).unwrap();
    adam.update(&mut reference, &expected.weights, 1).unwrap();
    for threads in [2, 3, 8] {
        let g = fm::gradients(&model, &batch, 0.7, threads).unwrap();
        assert_eq!(expected.losses, g.losses);
        assert_eq!(
            expected
                .weights
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
            g.weights.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        let mut current = model.clone();
        let mut opt = Adam::new(1e-3, 1e-4).unwrap();
        opt.update(&mut current, &g.weights, threads).unwrap();
        assert_eq!(current, reference);
        assert_eq!(opt, adam);
        let bits = |model: &Model, optimizer: &Adam| {
            model
                .v()
                .iter()
                .flatten()
                .chain(model.a())
                .chain(optimizer.m())
                .chain(optimizer.v())
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        };
        assert_eq!(bits(&current, &opt), bits(&reference, &adam));
    }
    // A row missing from the next batch still decays its moments and its weight.
    let old = reference.clone();
    let old_m = adam.m().to_vec();
    let old_v = adam.v().to_vec();
    adam.update(&mut reference, &vec![0.0; expected.weights.len()], 3)
        .unwrap();
    let i = expected.weights.iter().position(|&g| g != 0.0).unwrap();
    assert_eq!(adam.m()[i], old_m[i] + (0.0 - old_m[i]) * 0.1);
    assert_eq!(adam.v()[i], old_v[i] * 0.999);
    assert_ne!(reference.v(), old.v());
    for (f, &observed) in reference.mask().iter().enumerate() {
        if !observed {
            assert_eq!(reference.v()[f], [0.0; FM_RANK]);
        }
    }
}

#[test]
fn continuous_and_resumed_training_match_weights_moments_losses_and_exports() {
    for with_fm in [false, true] {
        let (fixture, args) = Fixture::new(false, with_fm);
        let summary = fm::train(args.clone()).unwrap();
        assert_eq!(summary.last_epoch, 2);
        assert_eq!(summary.gradients.len(), 5);
        assert_eq!(summary.gradients[0].embedding, 0.0);
        assert!(summary.gradients[1..].iter().any(|g| g.embedding > 0.0));
        let mut split = args.clone();
        split.output_dir = fixture.root.join("resumed");
        split.epochs = 1;
        fm::train(split.clone()).unwrap();
        fs::remove_file(split.output_dir.join("best.npz")).unwrap();
        use std::io::Write;
        fs::OpenOptions::new()
            .append(true)
            .open(split.output_dir.join("training.jsonl"))
            .unwrap()
            .write_all(b"{\"epoch\":2")
            .unwrap();
        split.resume = Some(split.output_dir.clone());
        split.epochs = 2;
        split.patience = 7;
        split.threads = Some(3);
        if !with_fm {
            checkpoint_contract::rejects_changed_checkpoint_inputs(&split.output_dir, || {
                fm::train(split.clone()).unwrap_err()
            });
        }
        fm::train(split.clone()).unwrap();
        for file in ["latest.npz", "best.npz"] {
            compare_checkpoints(&args.output_dir.join(file), &split.output_dir.join(file));
        }
        for file in ["fm.bin", "fm-float.npz"] {
            assert_eq!(
                fs::read(args.output_dir.join(file)).unwrap(),
                fs::read(split.output_dir.join(file)).unwrap()
            );
        }
        let continuous = logs(&args.output_dir);
        let resumed = logs(&split.output_dir);
        for rows in [&continuous, &resumed] {
            // 111 training positions, batched by 16 including the short last batch.
            common::training::assert_epoch_updates(rows, &[[0, 0, 0], [1, 7, 7], [2, 7, 14]]);
            for key in ["mean", "std", "max_absolute"] {
                assert_eq!(rows[0]["phi"][key].as_f64(), Some(0.0), "initial phi.{key}");
            }
        }
        for (epoch, (a, b)) in continuous.iter().zip(resumed).enumerate() {
            common::training::assert_resumed_losses(
                a,
                &b,
                epoch,
                &["train_loss", "regularization_loss", "total_loss"],
            );
            common::training::assert_resumed_phi(&a["phi"], &b["phi"]);
            assert_eq!(a["phi"]["samples"], 9, "continuous epoch {epoch}");
            assert_eq!(b["phi"]["samples"], 9, "resumed epoch {epoch}");
        }
        let init = Pst::decode(&fs::read(&args.init).unwrap()).unwrap();
        let output = Pst::decode(&fs::read(args.output_dir.join("fm.bin")).unwrap()).unwrap();
        // 初期局面の記録には、保存したPSTとFMの両方を含める。
        let initial_score = pst::evaluate(&output, &Position::initial());
        assert_eq!(summary.initial_position_score, Some(initial_score));
        assert_eq!(
            document(args.output_dir.join("summary.json"))["initial_position_score"],
            initial_score
        );
        assert!(output.fm_weights().is_some());
        assert_eq!(init.weights(), output.weights());
        assert_eq!(
            init.cp_per_logit().to_bits(),
            output.cp_per_logit().to_bits()
        );
        assert_eq!(init.rule_set(), output.rule_set());
        for state in 0..pst::PIECE_STATE_COUNT {
            assert_eq!(
                init.piece_value_of_state(state),
                output.piece_value_of_state(state)
            );
        }
        let arrays = npz::decode(&fs::read(args.output_dir.join("fm-float.npz")).unwrap()).unwrap();
        assert_eq!(arrays.len(), 3);
        assert_eq!(arrays["V"].shape, [FEATURE_COUNT, FM_RANK]);
        assert_eq!(arrays["V"].dtype, "<f4");
        assert_eq!(arrays["a"].shape, [FM_RANK]);
        assert_eq!(arrays["mask"].dtype, "|b1");
        assert_eq!(arrays["mask"].shape, [FEATURE_COUNT]);
        assert_eq!(
            document(args.output_dir.join("config.json"))["preprocessing"]["teacher_lambdas"],
            json!([0.75])
        );
    }
}

#[test]
fn fm_resume_rejection_preserves_all_artifact_bytes() {
    use common::training::{assert_saved_run_is_unchanged, saved_run_for_rejection};
    let (_fixture, mut args) = Fixture::with_games(false, false, 5);
    let before = saved_run_for_rejection(
        &args.output_dir,
        json!({"seed":2}),
        &[
            "latest.npz",
            "best.npz",
            "training.jsonl",
            "fm.bin",
            "fm-float.npz",
            "summary.json",
        ],
    );
    args.resume = Some(args.output_dir.clone());
    let error = fm::train(args.clone()).unwrap_err();
    checkpoint_contract::assert_mismatch(error.as_ref(), MismatchField::Seed);
    assert_saved_run_is_unchanged(&args.output_dir, &before);
}

#[test]
fn zero_correction_is_exported_but_excluded() {
    let (_fixture, mut args) = Fixture::with_games(false, false, 5);
    let initial = Pst::decode(&fs::read(&args.init).unwrap()).unwrap();
    let baseline = Pst::from_weights(
        &vec![[8; 2]; FEATURE_COUNT],
        std::array::from_fn(|state| initial.piece_value_of_state(state)),
        initial.cp_per_logit(),
        initial.rule_set(),
    )
    .unwrap();
    fs::write(&args.init, baseline.encode()).unwrap();
    args.epochs = 1;
    args.batch = 1000;
    args.lr = 1e-300;
    let summary = fm::train(args.clone()).unwrap();
    assert_eq!(summary.status, "excluded_zero_correction");
    assert!(summary.quarter_zero_check.unwrap().identically_zero);
    // 1 cp for each of the 92 pieces in the initial position; the correction is zero.
    assert_eq!(summary.initial_position_score, Some(92));
    let summary = document(args.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "excluded_zero_correction");
    assert_eq!(summary["initial_position_score"], 92);
    let output = Pst::decode(&fs::read(args.output_dir.join("fm.bin")).unwrap()).unwrap();
    let fm = output.fm_weights().unwrap();
    assert_eq!(fm.exponent, 0);
    assert!(fm.embeddings.iter().flatten().all(|&v| v == 0));
}

#[test]
fn five_zero_embedding_gradients_fail_and_preserve_their_record() {
    let (_fixture, mut args) = Fixture::with_games(false, false, 5);
    args.batch = 2;
    args.epochs = 1;
    args.lr = 1e-300;
    assert_eq!(
        fm::train(args.clone())
            .unwrap_err()
            .downcast_ref::<ContractError>(),
        Some(&ContractError::ZeroGradient(GradientGroup::Embedding))
    );
    let summary = document(args.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "error");
    let norms = summary["gradients"].as_array().unwrap();
    assert_eq!(norms.len(), 5);
    for (i, norm) in norms.iter().enumerate() {
        assert_eq!(norm["step"], i + 1);
        assert_eq!(norm["embedding"], 0.0);
    }
    assert!(norms.iter().any(|norm| norm["a"].as_f64().unwrap() > 0.0));
    assert!(!args.output_dir.join("fm.bin").exists());
    assert!(!args.output_dir.join("fm-float.npz").exists());
}

#[test]
fn quantization_failure_keeps_both_exports_and_records_failure() {
    let (_fixture, mut args) = Fixture::new(true, false);
    args.epochs = 1;
    fm::train(args.clone()).unwrap();
    // 有効なチェックポイントに正のFM補正を置く。PSTは既に評価上限に達しているため、
    // 実数の合計と切り詰めた整数評価の誤差は2 cpを超える。
    let mut checkpoint = Checkpoint::read(args.output_dir.join("latest.npz")).unwrap();
    let mask = checkpoint.model.mask().to_vec();
    let v = mask
        .iter()
        .map(|&observed| [if observed { 0.5 } else { 0.0 }; FM_RANK])
        .collect::<Vec<_>>();
    checkpoint.model =
        Model::from_weights(&v, [0.5; FM_RANK], mask, checkpoint.model.cp_per_logit()).unwrap();
    for name in ["latest.npz", "best.npz"] {
        checkpoint.write(args.output_dir.join(name)).unwrap();
    }
    args.resume = Some(args.output_dir.clone());
    assert_eq!(
        fm::train(args.clone())
            .unwrap_err()
            .downcast_ref::<ContractError>(),
        Some(&ContractError::Quantization)
    );
    for file in ["fm.bin", "fm-float.npz", "latest.npz", "best.npz"] {
        assert!(args.output_dir.join(file).exists(), "{file}");
    }
    let summary = document(args.output_dir.join("summary.json"));
    assert_eq!(summary["status"], "quantization_error");
    assert_eq!(summary["quantization"]["passed"], false);
    assert!(
        summary["quantization"]["mean_absolute_error_cp"]
            .as_f64()
            .unwrap()
            > 2.0
    );
    assert_eq!(summary["initial_position_score"], 28999);
}

#[test]
fn fm_checkpoint_rejects_crc_corruption_and_another_model_kind() {
    use minase_trainer::{
        nn::{
            self,
            checkpoint::{Configuration, Progress},
        },
        pst as pst_trainer,
    };
    let checkpoint = Checkpoint {
        model: Model::initialize(vec![false; FEATURE_COUNT], 317.25, 1).unwrap(),
        optimizer: Adam::new(0.001, 0.0001).unwrap(),
        progress: Progress {
            epoch: 0,
            best: None,
            elapsed_seconds: 0.0,
            seed: 1,
            config: Configuration::from_document(
                &json!({"settings":{}, "inputs":{}, "preprocessing":{}}),
            )
            .unwrap(),
        },
        gradients: vec![],
    };
    let mut bytes = Vec::new();
    checkpoint.encode(&mut bytes).unwrap();
    let arrays = npz::decode_selected(&bytes, &["meta"]).unwrap();
    let meta: serde_json::Value = serde_json::from_slice(&arrays["meta"].data).unwrap();
    assert_eq!(meta["kind"], "fm");
    assert_eq!(
        Checkpoint::decode(&bytes).unwrap().progress,
        checkpoint.progress
    );

    let reject_format = |input: &[u8], case: &str| {
        let error = Checkpoint::decode(input).err();
        assert!(
            matches!(
                error
                    .as_ref()
                    .and_then(|error| error.downcast_ref::<nn::Error>()),
                Some(nn::Error::Format(_))
            ),
            "{case}: {error:?}"
        );
    };
    let other_kind = checkpoint_contract::with_meta(&bytes, |meta| meta["kind"] = json!("pst"));
    reject_format(&other_kind, "FM archive with PST kind");
    checkpoint_contract::rejects_invalid_schema(&bytes, |input| Checkpoint::decode(input).is_ok());
    let pst_checkpoint = pst_trainer::Checkpoint {
        model: pst_trainer::Model::initialize(&vec![[0.0; 2]; FEATURE_COUNT], 317.25).unwrap(),
        optimizer: pst_trainer::Adam::new(0.001).unwrap(),
        progress: checkpoint.progress,
    };
    let mut pst_bytes = Vec::new();
    pst_checkpoint.encode(&mut pst_bytes).unwrap();
    assert_eq!(
        pst_trainer::Checkpoint::decode(&pst_bytes).unwrap(),
        pst_checkpoint
    );
    let pst_with_fm_kind =
        checkpoint_contract::with_meta(&pst_bytes, |meta| meta["kind"] = json!("fm"));
    let decoded = pst_trainer::Checkpoint::decode(&pst_with_fm_kind);
    assert!(
        matches!(decoded, Err(pst_trainer::Error::Nn(nn::Error::Format(_)))),
        "PST archive with FM kind: expected a format error, got {:?}",
        decoded.err()
    );

    // Flip a mantissa bit of the scalar, keeping a valid positive scale
    // and leaving the ZIP CRC and NPY header unchanged.
    let member = b"cp_per_logit.npy";
    let start = bytes
        .windows(member.len())
        .position(|part| part == member)
        .unwrap()
        + member.len();
    let header_len = u16::from_le_bytes(bytes[start + 8..start + 10].try_into().unwrap());
    bytes[start + 10 + usize::from(header_len)] ^= 1;
    let error = Checkpoint::decode(&bytes).err();
    assert!(
        matches!(
            error.as_deref().and_then(|e| e.downcast_ref::<nn::Error>()),
            Some(nn::Error::Format("ZIP CRC32"))
        ),
        "CRC mismatch in cp_per_logit: {error:?}"
    );
}

#[test]
fn nonempty_output_without_checkpoint_is_rejected_and_untouched() {
    let (_fixture, mut args) = Fixture::with_games(false, false, 5);
    args.epochs = 1;
    fs::create_dir(&args.output_dir).unwrap();
    let file = args.output_dir.join("config.json");
    fs::write(&file, b"preserve this file verbatim\n").unwrap();
    assert_eq!(
        fm::train(args.clone())
            .unwrap_err()
            .downcast_ref::<ContractError>(),
        Some(&ContractError::OutputNotEmpty)
    );
    assert_eq!(fs::read(&file).unwrap(), b"preserve this file verbatim\n");
    let entries = fs::read_dir(&args.output_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(entries, [file]);
}

#[test]
fn fm_training_accepts_existing_empty_output_directory() {
    let (_fixture, mut args) = Fixture::with_games(false, false, 5);
    args.epochs = 1;
    fs::create_dir(&args.output_dir).unwrap();
    let summary = fm::train(args.clone()).unwrap();
    assert_eq!((summary.last_epoch, summary.total_steps), (1, 1));
    let saved = Checkpoint::read(args.output_dir.join("latest.npz")).unwrap();
    assert_eq!(saved.progress.epoch, 1);
}

#[test]
fn one_epoch_wires_permutation_tail_batches_and_mirror_bits_to_updates() {
    let (_fixture, mut args) = Fixture::new(false, true);
    args.batch = 6;
    args.seed = 1;
    fs::write(
        &args.data[0],
        common::training::records_for_games(false, true, 8),
    )
    .unwrap();
    args.epochs = 1;
    let dataset = Dataset::open(&args.data, None, std::num::NonZeroUsize::new(1).unwrap())
        .unwrap()
        .with_lambda(args.lambda)
        .unwrap();
    let base = Pst::decode(&fs::read(&args.init).unwrap()).unwrap();
    let mask = fm::feature_observations(&dataset)
        .unwrap()
        .into_iter()
        .map(|n| n > 0)
        .collect();
    let mut model = Model::initialize(mask, base.cp_per_logit(), args.seed).unwrap();
    let mut optimizer = Adam::new(args.lr, args.weight_decay).unwrap();
    let teacher_cp_per_logit: Vec<_> = dataset
        .estimate_teacher_cp_per_logit()
        .unwrap()
        .into_iter()
        .map(|value| match value {
            Some(value) => value.value,
            None => f64::NAN,
        })
        .collect();
    let order = common::training::TRAINING_ORDER_8_GAMES;
    assert_eq!(dataset.training_indices().len(), order.len());
    assert_eq!(order.len() % args.batch, 3);
    // Independently evaluated hash(seed=1, epoch=1, index) on this presentation order.
    let mirrors = [
        0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 1, 0, 1,
    ];
    for (indices, mirrors) in order.chunks(args.batch).zip(mirrors.chunks(args.batch)) {
        let batch =
            Batch::from_indices(&dataset, &base, indices, mirrors, &teacher_cp_per_logit).unwrap();
        let gradients = fm::gradients(&model, &batch, args.lambda_res, 1).unwrap();
        optimizer.update(&mut model, &gradients.weights, 1).unwrap();
    }
    fm::train(args.clone()).unwrap();
    let checkpoint = Checkpoint::read(args.output_dir.join("latest.npz")).unwrap();
    assert_eq!(checkpoint.model, model);
    assert_eq!(checkpoint.optimizer, optimizer);
}
