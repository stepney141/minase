use super::model::{ALPHA, HALF, Uniform, canonical, unit};
use super::*;
use Parameter::*;
use minase::eval::features::FEATURE_COUNT;
use minase::eval::nnue::{LayerStackNetwork, LayerStackParameters, Network};
use minase_core::test_util::{bench_positions, position_from_codes, sampled_random_positions, sq};
use minase_core::{
    Color, PieceCode, PieceKind, Position, Square,
    rules::{MoveRules, Rules},
};

#[test]
fn time_limit_before_initial_validation_exits_incomplete_without_network() {
    use crate::data::is_validation;
    use crate::nnue::{
        layerstack::commands::TrainArgs,
        options::{DeviceKind, TrainingOptions},
        schedule::LrSchedule,
        train::{self, Args},
    };
    use minase::training::records::{
        Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind, Value, Writer,
    };
    use minase_core::{GameResult, WinReason};
    use std::{fs, num::NonZeroU64, path::PathBuf};

    struct TestDir(PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    let root = std::env::temp_dir().join(format!("nnue-spent-budget-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = TestDir(root);
    let data = fixture.0.join("data.mnsd");
    let output = fixture.0.join("output");
    let seed = 11;
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [1; 32],
        TeacherKind::AlphaBeta,
        200,
        seed,
    )
    .unwrap();
    let mut writer = Writer::new(fs::File::create(&data).unwrap(), header).unwrap();
    let mut games = [false, true].map(|validation| {
        (0..)
            .find(|&game| is_validation(seed, game) == validation)
            .unwrap()
    });
    games.sort_unstable();
    for game in games {
        let record = GameRecord::new(
            game,
            Origin::RandomSelfplay,
            Outcome::Game(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::Resignation,
            }),
            0,
            Position::initial(),
            vec![
                Entry::new(
                    None,
                    Value::AlphaBeta(20),
                    Exclusion::None,
                    Policy::None,
                    None,
                )
                .unwrap(),
            ],
        )
        .unwrap();
        writer.write_game(&record).unwrap();
    }
    writer.finish().unwrap();

    let args = Args {
        buckets: 1,
        bucket_positions: None,
        scratch_dir: None,
        device: DeviceKind::Cpu,
        training: TrainingOptions::new(0.75),
        lr_schedule: LrSchedule::Constant { multiplier: 1.0 },
        data: vec![data],
        train_subsample: None,
        teacher_cp_per_logit: 1072.65,
        rules: "JCSA".into(),
        output_dir: output.clone(),
        lookahead_gamma: None,
        lookahead_plies: None,
        batch: 1,
        superbatches: NonZeroU64::MIN,
        batches_per_superbatch: NonZeroU64::MIN,
        validation_superbatches: NonZeroU64::MIN,
        validation_patience: None,
        seed,
        time_limit_hours: 1.0,
        validation_sample: 1,
        threads: Some(1),
        resume: None,
    };

    let result = train::run_with(
        TrainArgs {
            base: args,
            fv_scale: 8,
            loss: LossKind::Mse,
        },
        serde_json::json!({"kind": "LayerStack"}),
        |args, mut progress| {
            // 前処理や検証にかかる実時間と無関係に、開始時点で1時間の予算を超過させる。
            progress.elapsed_seconds = 7_200.0;
            super::trainer::Trainer::new(args, progress)
        },
    );

    assert!(matches!(
        result.unwrap_err().downcast_ref::<train::Error>(),
        Some(train::Error::Incomplete)
    ));
    let summary: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("summary.json")).unwrap()).unwrap();
    assert_eq!(summary["status"], "incomplete");
    assert!(!output.join("nnue.bin").exists());
    assert!(!output.join("latest.npz").exists());
}

fn scale() -> Scale {
    Scale::new(1072.65, 8).unwrap()
}
fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual={actual:.15e}, expected={expected:.15e}, tolerance={tolerance}"
    );
}
fn settings() -> Settings {
    Settings {
        scale: scale(),
        loss: LossKind::Mse,
        rules: Rules::JCSA,
        lambda: 0.7,
        seed: 314,
        optimizer: OptimizerConfig::default(),
    }
}
fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[test]
fn scale_validates_independent_teacher_and_output_scales() {
    for kt in [
        0.0,
        -1.0,
        1e-306,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert!(matches!(Scale::new(kt, 11), Err(Error::TeacherScale(_))));
    }
    for divisor in [-1, 0] {
        assert!(matches!(
            Scale::new(1039.58, divisor),
            Err(Error::OutputScale(_))
        ));
    }
    let scale = Scale::new(1039.58, 11).unwrap();
    assert_eq!(scale.teacher(), 1039.58);
    assert_eq!(scale.divisor(), 11);
    assert_eq!(scale.ratio(), (8128.0 / 11.0) / 1039.58);
    for divisor in [1, i32::MAX] {
        assert_eq!(Scale::new(1039.58, divisor).unwrap().divisor(), divisor);
    }
}

#[test]
fn kl_loss_is_zero_at_matching_probabilities() {
    let features = [Features::new([vec![], vec![]]).unwrap()];
    let mut weights = Parameters::zeros();
    let scale = Scale::new(8128.0, 1).unwrap();
    for logit in [-2.0, 0.0, 1.5] {
        weights[L3Bias][0] = logit;
        let target = sigmoid(f64::from(logit)) as f32;
        let value = loss(&weights, scale, LossKind::Kl, &features, &[target]).unwrap();
        close(value, 0.0, 1e-12);
    }
}

#[test]
fn kl_loss_is_finite_for_large_logits_and_certain_targets() {
    let features = [Features::new([vec![], vec![]]).unwrap()];
    let mut weights = Parameters::zeros();
    let scale = Scale::new(8128.0, 1).unwrap();
    for (logit, target, expected_loss, expected_gradient) in [
        (-50.0, 0.0, 0.0, 0.0),
        (-50.0, 1.0, 50.0, -1.0),
        (50.0, 0.0, 50.0, 1.0),
        (50.0, 1.0, 0.0, 0.0),
    ] {
        weights[L3Bias][0] = logit;
        let targets = [target];
        let value = loss(&weights, scale, LossKind::Kl, &features, &targets).unwrap();
        let (training_loss, gradient) =
            backward(&weights, scale, LossKind::Kl, &features, &targets).unwrap();
        close(value, expected_loss, 1e-12);
        close(training_loss, expected_loss, 1e-12);
        close(f64::from(gradient[L3Bias][0]), expected_gradient, 1e-12);
    }
}

#[test]
fn kl_output_gradient_matches_centered_difference_at_equal_and_large_teacher_scores() {
    let features = [Features::new([vec![], vec![]]).unwrap()];
    let mut weights = Parameters::zeros();
    let scale = Scale::new(1039.58, 11).unwrap();
    let epsilon = 1.0 / 1024.0;
    // With only the output bias set, changing it changes the real output Y by epsilon.
    for (score, output) in [(0.0, 0.5), (3000.0, 5.0)] {
        let targets = [sigmoid(score / 1039.58) as f32];
        weights[L3Bias][0] = output;
        let (_, gradients) = backward(&weights, scale, LossKind::Kl, &features, &targets).unwrap();
        weights[L3Bias][0] = output + epsilon;
        let upper = loss(&weights, scale, LossKind::Kl, &features, &targets).unwrap();
        weights[L3Bias][0] = output - epsilon;
        let lower = loss(&weights, scale, LossKind::Kl, &features, &targets).unwrap();
        let numerical = (upper - lower) / (2.0 * f64::from(epsilon));
        let analytic = f64::from(gradients[L3Bias][0]);
        assert!(
            (analytic - numerical).abs() < 1e-6,
            "{score} cp: {analytic} vs {numerical}"
        );
    }
}

#[test]
fn explicit_a_rows_and_rotations_drive_forward_and_gradients() {
    // Bases 17/18 are the mirrored pair for row 11 (rank 1, file 5).
    // Bases 169/178 are the pair for row 85 (piece 1, rank 2, file 1).
    let mut w = Parameters::zeros();
    w[FtWeights][11 * H + 3] = 0.125;
    w[FtWeights][11 * H + 131] = 0.375;
    w[FtWeights][85 * H + 3] = 0.25;
    w[FtWeights][85 * H + 131] = 0.625;
    w[L1Weights][15 * H + 3] = 0.5;
    w[L1Weights][15 * H + 131] = 0.25;
    let f = Features::new([vec![17, 178], vec![18, 169]]).unwrap();
    let actual = forward(&w, &f).unwrap();
    assert_eq!([actual.a[0][3], actual.a[0][131]], [0.75, 0.625]);
    assert_eq!([actual.a[1][3], actual.a[1][131]], [0.625, 0.75]);
    let product = 127.0 / 128.0 * 0.75 * 0.625;
    assert_eq!(actual.output, 0.75 * product);
    let (_, g) = backward(&w, scale(), LossKind::Mse, &[f], &[0.25]).unwrap();
    let gy = f64::from(g[L3Bias][0]);
    assert!(gy > 0.0);
    for (row, channel, opposite) in [
        (11, 3, 0.625),
        (11, 131, 0.75),
        (85, 3, 0.75),
        (85, 131, 0.625),
    ] {
        let expected = gy * (127.0 / 128.0) * 0.75 * opposite;
        close(f64::from(g[FtWeights][row * H + channel]), expected, 1e-8);
    }
}

#[test]
fn initialization_uses_input_fan_in_fixed_seed_and_signed_material() {
    let a = Parameters::initialize(31, scale());
    let b = Parameters::initialize(31, scale());
    assert_eq!(a, b);
    assert_ne!(a, Parameters::initialize(32, scale()));
    for p in Parameter::ALL {
        for &v in &a[p][..p.active_len()] {
            match p {
                FtWeights => assert!(v.abs() <= (1.0_f32 / 13680.0).sqrt()),
                L1Weights | L1SharedWeights | L2Weights | L3Weights => assert!(v.abs() <= 0.01),
                Psqt => (),
                _ => assert_eq!(v, 0.0),
            }
        }
    }
    // 王将、太子、先獅子は0。歩兵の値100は初期化の仕様の例として独立に固定する。
    for side in 0..2 {
        for state in [11, 21] {
            assert!(
                a[Psqt][(side * 47 + state) * 72 * 4..(side * 47 + state + 1) * 72 * 4]
                    .iter()
                    .all(|v| *v == 0.0)
            );
        }
        let sign = if side == 0 { 1.0 } else { -1.0 };
        assert!(
            a[Psqt][(side * 47 + 29) * 72 * 4..(side * 47 + 30) * 72 * 4]
                .iter()
                .all(|&v| v == (sign * 100.0 / 1016.0) as f32)
        );
    }
    assert!(a[Psqt][94 * 72 * 4..].iter().all(|v| *v == 0.0));
    a.validate().unwrap();
    // Independent SplitMix64 conversion, using the specified declaration
    // order and excluding biases, PSQT and padding from the stream.
    for (p, first, last) in [
        (FtWeights, 0x3bbf3003, 0xbb8f7bc7),
        (L1Weights, 0x3b248039, 0xba5cdf37),
        (L1SharedWeights, 0xbbfe1af0, 0x3b265f8e),
        (L2Weights, 0xba9e7b8e, 0x3b324072),
        (L3Weights, 0xbaead7a6, 0xbbd9d116),
    ] {
        assert_eq!(a[p][0].to_bits(), first, "{p:?}");
        assert_eq!(a[p][p.active_len() - 1].to_bits(), last, "{p:?}");
    }
}

#[test]
fn hand_calculated_forward_covers_negative_square_saturation_skip_and_psqt() {
    // p[0]=p[128]=127/512、y0=p0/2+1/8、y1=-1/2、y2=2、y15=p128/4+1/16。
    // z=(alpha*y0², alpha/4, 1, ..., y0, 0, 1, ...)。u0=z0/2+z1/4+z2/8+z15/4+1/8。
    let mut w = Parameters::zeros();
    w[FtBiases][0] = 0.5;
    w[L1Weights][0] = 0.25;
    w[L1SharedWeights][0] = 0.25;
    w[L1Biases][0] = 0.0625;
    w[L1SharedBiases][0] = 0.0625;
    w[L1Biases][1] = -0.5;
    w[L1Biases][2] = 2.0;
    w[L1Weights][15 * H + 128] = 0.25;
    w[L1Biases][15] = 0.0625;
    w[L2Weights][0] = 0.5;
    w[L2Weights][1] = 0.25;
    w[L2Weights][2] = 0.125;
    w[L2Weights][15] = 0.25;
    w[L2Biases][0] = 0.125;
    w[L2Biases][1] = 1.5;
    w[L2Biases][2] = -0.25;
    w[L3Weights][0] = 0.5;
    w[L3Weights][1] = 0.25;
    w[L3Weights][2] = 0.75;
    w[L3Bias][0] = -0.125;
    w[Psqt][0] = 0.25;
    w[Psqt][72 * 4] = -0.5;
    let f = Features::new([vec![0], vec![144]]).unwrap();
    let out = forward(&w, &f).unwrap();
    let p = 127.0 / 512.0;
    let y = p / 2.0 + 0.125;
    let z = 127.0 / 128.0 * y * y;
    // 各層の出力を単精度へ丸める。比較は引き続き完全一致を要求する。
    let u = f64::from((z / 2.0 + (127.0 / 512.0) / 4.0 + 0.125 + y / 4.0 + 0.125) as f32);
    let n = f64::from((u / 2.0 + 0.25 - 0.125 + p / 4.0 + 0.0625) as f32);
    let output = f64::from((n + 0.375) as f32);
    for (j, &value) in out.p.iter().enumerate() {
        assert_eq!(value, if j == 0 || j == 128 { p } else { 0.0 });
    }
    assert_eq!(out.y[0], y);
    assert_eq!(out.y[1], -0.5);
    assert_eq!(out.y[2], 2.0);
    assert_eq!(out.y[15], p / 4.0 + 0.0625);
    assert_eq!(out.z[0], z);
    assert_eq!(out.z[1], 127.0 / 512.0);
    assert_eq!(out.z[2], 1.0);
    assert_eq!(out.z[15], y);
    assert_eq!(out.z[16], 0.0);
    assert_eq!(out.z[17], 1.0);
    assert_eq!(out.u[0], u);
    assert_eq!(out.n, n);
    assert_eq!(out.psqt, [0.25, -0.5]);
    assert_eq!(out.output, output);
    let probability = sigmoid(1016.0 * output / 1072.65);
    close(
        loss(
            &w,
            scale(),
            LossKind::Mse,
            std::slice::from_ref(&f),
            &[0.25],
        )
        .unwrap(),
        (probability - 0.25).powi(2),
        1e-15,
    );
    let (_, g) = backward(&w, scale(), LossKind::Mse, &[f], &[0.25]).unwrap();
    let gy = 2.0 * (probability - 0.25) * probability * (1.0 - probability) * 1016.0 / 1072.65;
    close(f64::from(g[Psqt][0]), gy / 2.0, 1e-8);
    close(f64::from(g[Psqt][72 * 4]), -gy / 2.0, 1e-8);
    close(f64::from(g[L1Biases][15]), gy, 1e-8);
    assert_eq!(g[L1Weights][..16 * H], g[L1SharedWeights]);
    assert_eq!(g[L1Biases][..16], g[L1SharedBiases]);
}

fn smooth_weights() -> Parameters {
    let mut w = Parameters::initialize(19, scale());
    w[Psqt].fill(0.0);
    w[FtBiases].fill(0.375);
    for p in [L1Weights, L1SharedWeights] {
        for v in &mut w[p] {
            *v = 0.0005 + v.abs() * 0.1;
        }
    }
    for (k, bias) in w[L1Biases][..15].iter_mut().enumerate() {
        *bias = if k % 3 == 0 { -0.375 } else { 0.25 };
    }
    w[L1Biases][15] = 0.125;
    w[L2Weights].fill(0.015625);
    w[L2Biases].fill(0.25);
    w[L3Weights].fill(0.03125);
    w
}

#[test]
fn finite_differences_cover_all_parameter_arrays_and_all_active_components() {
    let mut w = smooth_weights();
    // 同じ正準行を左右両側、両視点、複数局面から参照し、回転した勾配の和を検査する。
    let features = [
        Features::new([vec![0, 11, 144], vec![12, 155]]).unwrap(),
        Features::new([vec![11, 12], vec![144, 0]]).unwrap(),
    ];
    let targets = [0.125, 0.25];
    let (_, g) = backward(&w, scale(), LossKind::Mse, &features, &targets).unwrap();
    let active = [0, 6, 72];
    for p in Parameter::ALL {
        for i in 0..p.count() {
            let used = match p {
                FtWeights => active.contains(&(i / H)),
                Psqt => i % 4 == 0 && active.contains(&(i / 4)),
                L1Weights => i < 16 * H,
                L1Biases => i < 16,
                L2Weights => i < 32 * 30,
                L2Biases | L3Weights => i < 32,
                L3Bias => i == 0,
                _ => true,
            };
            if !used {
                assert_eq!(g[p][i], 0.0, "{p:?}[{i}]");
                continue;
            }
            let old = w[p][i];
            let lo = old - 0.001;
            let hi = old + 0.001;
            let objective = |weights: &Parameters| -> f64 {
                features
                    .iter()
                    .zip(targets)
                    .map(|(f, t)| {
                        (sigmoid(1016.0 / 1072.65 * finite_difference_output(weights, f))
                            - f64::from(t))
                        .powi(2)
                    })
                    .sum::<f64>()
                    / 2.0
            };
            w[p][i] = hi;
            let plus = objective(&w);
            w[p][i] = lo;
            let minus = objective(&w);
            w[p][i] = old;
            let numerical = (plus - minus) / (f64::from(hi) - f64::from(lo));
            let analytic = f64::from(g[p][i]);
            let tolerance = 1e-3 * analytic.abs().max(numerical.abs()) + 1e-10;
            assert!(
                (numerical - analytic).abs() <= tolerance,
                "{p:?}[{i}] numerical={numerical}, analytic={analytic}"
            );
        }
    }
    assert_eq!(g[L1Weights][..16 * H], g[L1SharedWeights]);
    assert_eq!(g[L1Biases][..16], g[L1SharedBiases]);
}

#[test]
fn activation_derivatives_are_zero_at_both_boundaries() {
    // Closest f32 on either side of sqrt(128/127). Each L1 bias is wired
    // through just one branch and the unclipped L2 channel 0.
    let lo = f32::from_bits(0x3f8080c1);
    let hi = f32::from_bits(0x3f8080c2);
    let features = [Features::new([vec![], vec![]]).unwrap()];
    let cases: &[(bool, &[(f32, f64)])] = &[
        (
            false,
            &[(-1.0, 0.0), (0.0, 0.0), (0.5, 1.0), (1.0, 0.0), (2.0, 0.0)],
        ),
        (
            true,
            &[
                (0.0, 0.0),
                (-0.5, -127.0 / 128.0),
                (0.5, 127.0 / 128.0),
                (-lo, -127.0 / 64.0 * f64::from(lo)),
                (lo, 127.0 / 64.0 * f64::from(lo)),
                (-hi, 0.0),
                (hi, 0.0),
                (-2.0, 0.0),
                (2.0, 0.0),
            ],
        ),
    ];
    for &(square, cases) in cases {
        let mut w = Parameters::zeros();
        let offset = if square { 0 } else { 15 };
        w[L2Biases][0] = 0.25;
        w[L3Weights][0] = 1.0;
        for (i, &(input, _)) in cases.iter().enumerate() {
            w[L1Biases][i] = input;
            w[L2Weights][offset + i] = 1.0 / 64.0;
        }
        let (_, g) = backward(&w, scale(), LossKind::Mse, &features, &[0.0]).unwrap();
        let gy = f64::from(g[L3Bias][0]);
        assert!(gy > 0.0);
        for (i, &(_, derivative)) in cases.iter().enumerate() {
            close(f64::from(g[L1Biases][i]), gy * derivative / 64.0, 1e-9);
        }
    }
}

#[test]
fn adam_matches_two_hand_calculated_updates_and_both_groups() {
    use crate::nn::AdamWGroup;
    let config = OptimizerConfig {
        ft: AdamWGroup {
            lr: 0.002,
            weight_decay: 0.1,
        },
        head: AdamWGroup {
            lr: 0.004,
            weight_decay: 0.2,
        },
    };
    let mut opt = AdamW::new(config).unwrap();
    let mut w = Parameters::zeros();
    let mut g = Parameters::zeros();
    // IEEE-754 f32 arithmetic evaluated independently from the two AdamW
    // updates (β1=.9, β2=.999, ε=1e-8, effective rates .001 and .002).
    for (step, grad, ft, head, m, v) in [
        (1, 0.25, 0xba83126f, 0xbb03126f, 0x3ccccccd, 0x3883126f),
        (2, -0.125, 0xbaa5f7de, 0xbb25edcd, 0x3c23d70a, 0x38a3b57d),
    ] {
        for p in Parameter::ALL {
            g[p][0] = grad;
        }
        opt.update(&mut w, &g, 0.5).unwrap();
        for p in Parameter::ALL {
            let expected = if matches!(p, FtWeights | Psqt) {
                ft
            } else {
                head
            };
            assert_eq!(w[p][0].to_bits(), expected);
            assert_eq!(opt.m[p][0].to_bits(), m);
            assert_eq!(opt.v[p][0].to_bits(), v);
        }
        assert_eq!(opt.step, step);
    }
    for p in Parameter::ALL {
        assert!(w[p][p.active_len()..].iter().all(|v| v.to_bits() == 0));
        assert!(opt.m[p][p.active_len()..].iter().all(|v| v.to_bits() == 0));
        assert!(opt.v[p][p.active_len()..].iter().all(|v| v.to_bits() == 0));
    }
}

#[test]
fn adam_clips_only_the_required_arrays_and_rejects_bad_inputs_atomically() {
    let mut w = Parameters::zeros();
    let mut g = Parameters::zeros();
    let mut opt = AdamW::new(OptimizerConfig::default()).unwrap();
    for p in Parameter::ALL {
        let boundary = match p {
            FtWeights | FtBiases => 224.0 / 127.0,
            L1Weights | L1SharedWeights => 127.0 / 128.0,
            Psqt | L3Bias => 10.0,
            _ => 127.0 / 64.0,
        };
        w[p][0] = boundary;
        w[p][1.min(p.active_len() - 1)] = -boundary;
        if !matches!(p, Psqt | L3Bias) {
            // 境界からさらに外へ動かす勾配で、更新後の制限を検査する。
            g[p][0] = -1.0;
            g[p][1] = 1.0;
        }
    }
    opt.update(&mut w, &g, 1.0).unwrap();
    for p in Parameter::ALL {
        let specified_limit = match p {
            FtWeights | FtBiases => Some(224.0 / 127.0),
            L1Weights | L1SharedWeights => Some(127.0 / 128.0),
            Psqt | L3Bias => None,
            _ => Some(127.0 / 64.0),
        };
        if let Some(limit) = specified_limit {
            assert_eq!(w[p][0], limit);
            assert_eq!(w[p][1], -limit);
        } else {
            assert_eq!(w[p][p.active_len().min(2) - 1], -10.0);
        }
    }
    let original = w.clone();
    let state = opt.clone();
    let bad_multipliers = [
        -1.0,
        0.0,
        f64::NAN,
        f64::INFINITY,
        f64::from_bits(1),
        1e-44,
        1e42,
    ];
    for multiplier in bad_multipliers {
        assert!(opt.update(&mut w, &g, multiplier).is_err());
        assert_eq!(w, original);
        assert_eq!(opt, state);
    }
    g[L3Bias][0] = f32::MAX;
    assert!(opt.update(&mut w, &g, 1.0).is_err());
    assert_eq!(w, original);
    assert_eq!(opt, state);
    g[L3Bias][0] = 0.0;
    g[FtWeights][(ROWS - 1) * H] = 1.0;
    assert!(opt.update(&mut w, &g, 1.0).is_err());
    assert_eq!(w, original);
    assert_eq!(opt, state);
}

#[test]
fn adam_accepts_smallest_f32_rate_and_rejects_decay_and_step_overflow_atomically() {
    let mut w = Parameters::zeros();
    let mut g = Parameters::zeros();
    g[FtWeights][0] = 1.0;
    let mut config = OptimizerConfig::default();
    config.ft.lr = f64::from(f32::from_bits(1));
    let mut optimizer = AdamW::new(config).unwrap();
    optimizer.update(&mut w, &g, 1.0).unwrap();
    assert_eq!(optimizer.step, 1);
    assert_eq!(w[FtWeights][0].to_bits(), 0x80000001);
    assert_eq!(optimizer.m[FtWeights][0], 0.1);
    assert_eq!(optimizer.v[FtWeights][0], 0.001);

    let weights = w.clone();
    optimizer.step = u64::MAX;
    let saved = optimizer.clone();
    assert!(matches!(
        optimizer.update(&mut w, &g, 1.0),
        Err(Error::Invalid("AdamW step overflow"))
    ));
    assert_eq!(w, weights);
    assert_eq!(optimizer, saved);

    optimizer.step = 1;
    optimizer.config.head.lr = 1.0;
    optimizer.config.head.weight_decay = f64::MAX;
    let saved = optimizer.clone();
    assert!(matches!(
        optimizer.update(&mut w, &g, 1.0),
        Err(Error::Invalid(
            "AdamW scaled learning rate or decay overflow"
        ))
    ));
    assert_eq!(w, weights);
    assert_eq!(optimizer, saved);
}

#[test]
fn adam_l1_boundaries_allow_export_of_shared_sums() {
    let mut w = Parameters::zeros();
    let mut g = Parameters::zeros();
    for p in [L1Weights, L1SharedWeights, L1Biases, L1SharedBiases] {
        for (i, gradient) in g[p].iter_mut().enumerate() {
            *gradient = if i % 2 == 0 { -1.0 } else { 1.0 };
        }
    }
    let mut opt = AdamW::new(OptimizerConfig {
        head: crate::nn::AdamWGroup {
            lr: 2.0,
            weight_decay: 0.0,
        },
        ..OptimizerConfig::default()
    })
    .unwrap();
    // 同符号の更新で両配列を正負の境界まで動かし、和の書き出しを検査する。
    opt.update(&mut w, &g, 1.0).unwrap();
    let bytes = export(&w, scale()).unwrap();
    Network::decode(&bytes).unwrap();
    let q = quantize(&w, scale()).unwrap();
    for (bucket, head) in q.dense.iter().enumerate() {
        for (i, &value) in head.l1_weights.iter().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            assert_eq!(w[L1Weights][bucket * 16 * H + i], sign * (127.0 / 128.0));
            assert_eq!(w[L1SharedWeights][i], sign * (127.0 / 128.0));
            assert_eq!(value, if i % 2 == 0 { 127 } else { -127 });
        }
        for (i, &value) in head.l1_biases.iter().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            assert_eq!(w[L1Biases][bucket * 16 + i], sign * (127.0 / 64.0));
            assert_eq!(w[L1SharedBiases][i], sign * (127.0 / 64.0));
            assert_eq!(value, if i % 2 == 0 { 32_258 } else { -32_258 });
        }
    }
}

fn positions() -> Vec<Position> {
    bench_positions()
        .into_iter()
        .chain(sampled_random_positions(MoveRules::standard()))
        .collect()
}

fn counted_position(count: usize) -> Position {
    let piece = |side, kind| PieceCode::new(side, kind).unwrap();
    let mut pieces = vec![
        (sq(0, 0), piece(Color::Black, PieceKind::King)),
        (sq(11, 11), piece(Color::White, PieceKind::King)),
        (sq(4, 5), piece(Color::Black, PieceKind::Rook)),
    ];
    let filler: Vec<_> = Square::all()
        .filter(|s| !pieces.iter().any(|&(square, _)| square == *s))
        .take(count - pieces.len())
        .map(|s| (s, piece(Color::Black, PieceKind::Pawn)))
        .collect();
    pieces.extend(filler);
    let mut position = position_from_codes(Color::Black, &pieces);
    position.set_lion_capture(Some(sq(11, 11))).unwrap();
    assert_eq!(position.occupied().popcount() as usize, count);
    position
}

fn distinct_bucket_weights() -> (Parameters, [usize; 2]) {
    use minase::eval::features::{feature_index, lion_feature_index};
    let rook = PieceCode::new(Color::Black, PieceKind::Rook).unwrap();
    let rook_rows = Color::ALL.map(|side| feature_index(side, rook, sq(4, 5)));
    let lion_row = lion_feature_index(Color::Black, sq(11, 11));
    let mut w = Parameters::zeros();
    w[L3Bias].copy_from_slice(&[0.0, 0.25, 0.5, 0.75]);
    let psqt = w[Psqt].as_chunks_mut::<4>().0;
    psqt[canonical(rook_rows[0])] = [0.125, 0.25, 0.375, 0.5];
    psqt[canonical(lion_row)] = [0.0625, 0.125, 0.1875, 0.25];
    (w, rook_rows)
}

#[test]
fn bucket_boundaries_and_synthetic_equivalence_coverage() {
    use crate::nnue::data::{FeatureSet, synthetic::synthetic_batch};

    assert_eq!(
        [0, 1, 2, 25, 26, 50, 51, 75, 76, 92, 144].map(piece_count_bucket),
        [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3]
    );
    let batch = synthetic_batch(FeatureSet::A, 11, 71).unwrap();
    let features = Features::from_batch(&batch).unwrap();
    let w = Parameters::zeros();
    let buckets: Vec<_> = features
        .iter()
        .map(|f| reference::forward_validated(&w, f).bucket)
        .collect();
    assert_eq!(buckets, [0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3]);
    assert_eq!(features[5].occupied_count(), 60);
}

#[test]
fn training_routes_dense_and_psqt_gradients_by_board_columns_but_shares_l1() {
    use crate::nnue::data::{BatchSlot, FeatureSet};

    let (w, rook_rows) = distinct_bucket_weights();
    let positions = [25, 26, 60, 76].map(counted_position);
    let batch =
        BatchSlot::from_evaluation_positions(FeatureSet::A, &positions, Color::Black).unwrap();
    let features = Features::from_batch(&batch).unwrap();
    // The lion feature contributes to PSQT but is excluded from the piece count.
    assert_eq!(features[0].views().each_ref().map(Vec::len), [26, 26]);
    let expected = [0.09375, 0.4375, 0.78125, 1.125];
    for (bucket, (feature, position)) in features.iter().zip(&positions).enumerate() {
        for f in [feature, &Features::from_position(position, Color::Black)] {
            let forward = reference::forward_validated(&w, f);
            assert_eq!(forward.bucket, bucket);
            assert_eq!(forward.output, expected[bucket]);
        }
    }
    let scale = Scale::new(8128.0, 1).unwrap();
    let (_, grad) = backward(&w, scale, LossKind::Kl, &features, &[0.25; 4]).unwrap();
    let gy = expected.map(|output| ((sigmoid(output) - 0.25) / 4.0) as f32);
    for (bucket, derivative) in gy.into_iter().enumerate() {
        assert_eq!(grad[L3Bias][bucket], derivative);
        assert_eq!(grad[L1Biases][bucket * 16 + 15], derivative);
        assert_eq!(
            grad[Psqt][canonical(rook_rows[0]) * 4 + bucket],
            derivative / 2.0,
        );
        assert_eq!(
            grad[Psqt][canonical(rook_rows[1]) * 4 + bucket],
            -derivative / 2.0,
        );
    }
    // The shared gradient sums the four f32 derivatives in f64 and rounds the total once.
    assert_eq!(
        grad[L1SharedBiases][15],
        gy.into_iter().map(f64::from).sum::<f64>() as f32
    );
}

#[test]
fn removing_a_piece_reselects_the_head_with_the_remaining_pieces() {
    let (w, rows) = distinct_bucket_weights();
    let position = counted_position(26);
    let before =
        diagnostics::Accumulator::new(&w, &Features::from_position(&position, Color::Black));
    let after = before.without(&w, rows);
    assert_eq!(before.output(&w), 0.4375);
    // Removing the rook crosses into bucket 0. The remaining lion PSQT contributes 1/32.
    assert_eq!(after.output(&w), 0.03125);
}

#[test]
fn shared_l1_rounds_once_per_head_in_minimum_width_evaluation() {
    let mut w = Parameters::zeros();
    w[FtBiases][0] = 1.0;
    w[L1SharedWeights][15 * H] = 0.375 / 64.0;
    w[L1SharedBiases][15] = 0.375 / 8128.0;
    for bucket in 0..4 {
        w[L1Weights][bucket * 16 * H + 15 * H] = (bucket as f32 + 0.375) / 64.0;
        w[L1Biases][bucket * 16 + 15] = (2.0 * bucket as f32 + 0.375) / 8128.0;
    }
    let mut q = quantize(&w, Scale::new(8128.0, 1).unwrap()).unwrap();
    // The first pair in each view is the only nonzero input. Keep those two columns.
    q.width = 2;
    q.ft_biases = vec![q.ft_biases[0], q.ft_biases[H / 2]];
    q.ft_weights = vec![0; FEATURE_COUNT * 2];
    for head in &mut q.dense {
        head.l1_weights = head
            .l1_weights
            .as_chunks::<H>()
            .0
            .iter()
            .flat_map(|row| [row[0], row[H / 2]])
            .collect();
    }
    let net = LayerStackNetwork::new(q).unwrap();
    for (count, expected) in [(25, 127), (26, 255), (60, 383), (76, 511)] {
        // Pairwise produces 126, the rounded weights are 1..=4 and biases 1, 3, 5, 7.
        assert_eq!(net.evaluate(&counted_position(count)), expected);
    }
}
fn mirror(position: &Position) -> Position {
    let square = |s: Square| Square::new(11 - s.file(), s.rank()).unwrap();
    let pieces = position
        .occupied()
        .into_iter()
        .map(|s| (square(s), position.piece_at(s).unwrap()))
        .collect::<Vec<_>>();
    let mut reflected = position_from_codes(position.side_to_move(), &pieces);
    reflected
        .set_lion_capture(position.lion_capture_square().map(square))
        .unwrap();
    reflected
}
fn perturbed_weights() -> Parameters {
    let mut w = Parameters::initialize(2718, scale());
    let mut rng = Uniform(123);
    for p in Parameter::ALL {
        for v in &mut w[p][..p.active_len()] {
            *v += (rng.next() * if p == FtWeights { 0.005 } else { 0.1 }) as f32;
        }
    }
    for v in &mut w[FtBiases] {
        *v += 0.4;
    }
    w[L1Biases][0] = -0.5;
    w[L1Biases][1] = 1.5;
    w[L2Biases][0] = 1.5;
    w[L2Biases][1] = -0.5;
    w
}

#[test]
fn mirror_invariance_holds_for_bench_and_random_game_positions() {
    let w = perturbed_weights();
    for position in positions() {
        for side in Color::ALL {
            let a = forward(&w, &Features::from_position(&position, side)).unwrap();
            let b = forward(&w, &Features::from_position(&mirror(&position), side)).unwrap();
            close(a.output, b.output, 1e-6);
        }
    }
    LayerStackNetwork::new(quantize(&w, scale()).unwrap()).unwrap();
}

// tatara形式のLayerStackの整数式に基づく参照。エンジンの活性化、累算器、評価関数を呼ばない。
fn integer_reference(q: &LayerStackParameters, features: &Features) -> i32 {
    let bucket = match features.views()[0].iter().filter(|&&f| f < 13_536).count() {
        0..=25 => 0,
        26..=50 => 1,
        51..=75 => 2,
        _ => 3,
    };
    let dense = &q.dense[bucket];
    let mut input = [0_i64; 256];
    let mut sums = [0_i64; 2];
    for (v, rows) in features.views().iter().enumerate() {
        let mut a: [i64; 256] = std::array::from_fn(|j| i64::from(q.ft_biases[j]));
        for &f in rows {
            for (j, x) in a.iter_mut().enumerate() {
                *x += i64::from(q.ft_weights[f * 256 + j]);
            }
            sums[v] += i64::from(q.psqt_weights[f * 4 + bucket]);
        }
        for j in 0..128 {
            input[v * 128 + j] = (a[j].clamp(0, 127) * a[j + 128].clamp(0, 127)) >> 7;
        }
    }
    let y: [i64; 16] = std::array::from_fn(|k| {
        input
            .iter()
            .enumerate()
            .fold(i64::from(dense.l1_biases[k]), |s, (j, x)| {
                s + i64::from(dense.l1_weights[k * 256 + j]) * x
            })
    });
    let z: [i64; 30] = std::array::from_fn(|j| {
        if j < 15 {
            ((y[j] * y[j]) >> 19).clamp(0, 127)
        } else {
            (y[j - 15] >> 6).clamp(0, 127)
        }
    });
    let u: [i64; 32] = std::array::from_fn(|k| {
        let pre = z
            .iter()
            .enumerate()
            .fold(i64::from(dense.l2_biases[k]), |s, (j, x)| {
                s + i64::from(dense.l2_weights[k * 30 + j]) * x
            });
        (pre >> 6).clamp(0, 127)
    });
    let n = u
        .iter()
        .enumerate()
        .fold(i64::from(dense.output_bias) + y[15], |s, (j, x)| {
            s + i64::from(dense.output_weights[j]) * x
        });
    ((n + (sums[0] - sums[1]) / 2) / i64::from(q.fv_scale)).clamp(-28999, 28999) as i32
}

#[test]
fn exported_engine_matches_independent_integer_stages_on_both_perspectives() {
    let w = perturbed_weights();
    let q = quantize(&w, scale()).unwrap();
    let network = Network::decode(&export(&w, scale()).unwrap()).unwrap();
    for position in positions() {
        for side in Color::ALL {
            assert_eq!(
                network.evaluate_for(&position, side).unwrap(),
                integer_reference(&q, &Features::from_position(&position, side))
            );
        }
    }
}

#[test]
fn export_adds_shared_terms_before_rounding_and_checks_ranges() {
    let mut w = Parameters::zeros();
    w[L1Weights][0] = 0.375 / 64.0;
    w[L1SharedWeights][0] = 0.375 / 64.0;
    w[L1Biases][0] = 0.375 / 8128.0;
    w[L1SharedBiases][0] = 0.375 / 8128.0;
    w[FtWeights][0] = 0.75 / 127.0;
    w[FtWeights][128] = -0.75 / 127.0;
    w[FtBiases][0] = 0.5;
    w[FtBiases][1] = -0.5;
    let q = quantize(&w, scale()).unwrap();
    assert_eq!(q.ft_biases[0], 64);
    assert_eq!(q.ft_biases[1], -64);
    assert_eq!(q.ft_biases[128], 64);
    assert_eq!(q.ft_biases[129], -64);
    assert_eq!(q.dense[0].l1_weights[0], 1);
    assert_eq!(q.dense[0].l1_biases[0], 1);
    // 半幅回転とバイアス共有を展開後の整数で検査する。
    assert_eq!(q.ft_weights[0], 1);
    assert_eq!(q.ft_weights[128], -1);
    assert_eq!(q.ft_weights[11 * 256], -1);
    assert_eq!(q.ft_weights[11 * 256 + 128], 1);
    for (p, value, name) in [
        (FtWeights, 300.0, "ft_weights"),
        (L1Weights, 2.0, "l1_weights+l1_shared_weights"),
        (Psqt, 300000.0, "psqt"),
    ] {
        let mut invalid = w.clone();
        invalid[p][0] = value;
        match export(&invalid, scale()).unwrap_err() {
            Error::Quantization { name: n, index, .. } => {
                assert_eq!(n, name);
                assert_eq!(index, 0);
            }
            e => panic!("unexpected {e}"),
        }
    }
    // 型に収まっても、エンジンの累算値・PSQT・バイアス制約に反すれば拒否する。
    let mut invalid = Parameters::zeros();
    invalid[FtWeights][..(ROWS - 1) * H].fill(2.0);
    assert!(matches!(export(&invalid, scale()), Err(Error::Network(_))));
    let mut invalid = Parameters::zeros();
    invalid[Psqt][0] = 600.0;
    assert!(matches!(export(&invalid, scale()), Err(Error::Network(_))));
    let mut invalid = Parameters::zeros();
    invalid[L3Bias][0] = 10000.0;
    assert!(matches!(export(&invalid, scale()), Err(Error::Network(_))));
    // 所定の第1層の制限は、全升が最大値でもエンジンの検査を通る。
    let mut bounded = Parameters::zeros();
    bounded[FtWeights][..(ROWS - 1) * H].fill(224.0 / 127.0);
    bounded[FtBiases].fill(224.0 / 127.0);
    LayerStackNetwork::new(quantize(&bounded, scale()).unwrap()).unwrap();
}

#[test]
fn quantization_report_has_signed_absolute_maximum_errors_and_saturation() {
    // 後段のバイアス1/64のみ。8128/64=127、整数評価127/8=15、実数評価1016/64=15.875。
    let mut w = Parameters::zeros();
    w[L3Bias].fill(1.0 / 64.0);
    let ps = bench_positions();
    let samples = ps
        .iter()
        .flat_map(|p| Color::ALL.map(|s| (p, s)))
        .collect::<Vec<_>>();
    let r = quantization_report(&w, scale(), &samples).unwrap();
    assert_eq!(r.samples, samples.len());
    for (actual, expected) in [
        (r.mean_signed_cp, -0.875),
        (r.mean_absolute_cp, 0.875),
        (r.max_absolute_cp, 0.875),
        (r.ft_saturation, 1.0),
        (r.l1_square_saturation, 1.0),
        (r.l1_linear_saturation, 1.0),
        (r.l2_saturation, 1.0),
    ] {
        close(actual, expected, 1e-12 * (1.0 + expected.abs()));
    }
    // それぞれの分母を独立に確かめる。1つの共有FTバイアスが両視点で4成分を非飽和にする。
    w[FtBiases][0] = 0.5;
    for bucket in 0..4 {
        w[L1Biases][bucket * 16] = 0.5;
        w[L1Biases][bucket * 16 + 1] = -0.5;
        w[L2Biases][bucket * 32] = 0.5;
    }
    let r = quantization_report(&w, scale(), &samples).unwrap();
    for (actual, expected) in [
        (r.ft_saturation, 127.0 / 128.0),
        (r.l1_square_saturation, 13.0 / 15.0),
        (r.l1_linear_saturation, 14.0 / 15.0),
        (r.l2_saturation, 31.0 / 32.0),
    ] {
        close(actual, expected, 1e-12 * (1.0 + expected.abs()));
    }
    assert!(quantization_report(&w, scale(), &[]).is_err());
}

#[test]
fn checkpoint_reads_own_keys_and_resumes_with_same_next_update() {
    let settings = Settings {
        scale: Scale::new(1039.58, 11).unwrap(),
        loss: LossKind::Kl,
        ..settings()
    };
    let mut checkpoint = Checkpoint {
        progress: progress(),
        parameters: Parameters::initialize(settings.seed, settings.scale),
        optimizer: AdamW::new(settings.optimizer).unwrap(),
        settings,
    };
    let mut gradients = Parameters::zeros();
    for p in Parameter::ALL {
        for (i, g) in gradients[p][..p.active_len()].iter_mut().enumerate() {
            *g = ((i % 7) as f32 - 3.0) * 0.001;
        }
    }
    checkpoint
        .optimizer
        .update(&mut checkpoint.parameters, &gradients, 0.7)
        .unwrap();
    checkpoint.progress.completed_steps = checkpoint.optimizer.step;
    let dir = crate::test_support::TempDir::new();
    let path = dir.join("latest.npz");
    checkpoint.write(&path).unwrap();
    let mut resumed = Checkpoint::read(&path).unwrap();
    assert_eq!(resumed.settings.scale.teacher(), 1039.58);
    assert_eq!(resumed.settings.scale.divisor(), 11);
    assert_eq!(resumed.settings.loss, LossKind::Kl);
    resumed.check_settings(&checkpoint.settings).unwrap();
    let requested = Settings {
        seed: checkpoint.settings.seed + 1,
        ..checkpoint.settings.clone()
    };
    assert!(matches!(
        resumed.check_settings(&requested),
        Err(Error::SettingsMismatch)
    ));
    for c in [&mut checkpoint, &mut resumed] {
        c.optimizer
            .update(&mut c.parameters, &gradients, 0.4)
            .unwrap();
    }
    assert_eq!(checkpoint.optimizer.step, 2);
    for (a, b) in [
        (&checkpoint.parameters, &resumed.parameters),
        (&checkpoint.optimizer.m, &resumed.optimizer.m),
        (&checkpoint.optimizer.v, &resumed.optimizer.v),
    ] {
        for p in Parameter::ALL {
            for (x, y) in a[p].iter().zip(&b[p]) {
                assert_eq!(x.to_bits(), y.to_bits());
            }
        }
    }

    drop((checkpoint, resumed, gradients));
    let mut members =
        crate::nn::npz::read(std::io::BufReader::new(std::fs::File::open(&path).unwrap())).unwrap();
    assert_eq!(members["buckets"].data, 4_u64.to_le_bytes());
    for prefix in ["weights", "m", "v"] {
        for (name, shape) in [
            ("ft_weights", &[6841, 256][..]),
            ("ft_biases", &[128]),
            ("psqt", &[6841, 4]),
            ("l1_weights", &[4, 16, 256]),
            ("l1_biases", &[4, 16]),
            ("l1_shared_weights", &[16, 256]),
            ("l1_shared_biases", &[16]),
            ("l2_weights", &[4, 32, 30]),
            ("l2_biases", &[4, 32]),
            ("l3_weights", &[4, 32]),
            ("l3_bias", &[4]),
        ] {
            assert_eq!(members[&format!("{prefix}.{name}")].shape, shape);
        }
    }
    // Preserve the NPZ layout and checksums; only a decoded AdamW variance is invalid.
    members.get_mut("v.l3_bias").unwrap().data[..4].copy_from_slice(&(-1.0_f32).to_le_bytes());
    crate::test_support::write_npz_members(
        std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
        &members,
    );
    drop(members);
    assert!(matches!(
        Checkpoint::read(&path),
        Err(Error::Invalid("negative AdamW variance"))
    ));
}

#[test]
fn checkpoint_rejects_wrong_architecture_features_width_buckets_and_scale() {
    use crate::nn::checkpoint::Writer;
    let dir = crate::test_support::TempDir::new();
    let path = dir.join("header.npz");
    for (architecture, features, width, buckets, teacher, divisor, cause) in [
        ("Simple", "A", 256_u64, 4_u64, 1016.0_f64, 8_u64, "header"),
        ("LayerStack", "HalfKPVm", 256, 4, 1016.0, 8, "header"),
        ("LayerStack", "A", 128, 4, 1016.0, 8, "header"),
        ("LayerStack", "A", 256, 1, 1016.0, 8, "header"),
        ("LayerStack", "A", 256, 4, f64::NAN, 8, "teacher"),
        ("LayerStack", "A", 256, 4, 1016.0, 0, "divisor"),
        (
            "LayerStack",
            "A",
            256,
            4,
            1016.0,
            i32::MAX as u64 + 1,
            "divisor",
        ),
    ] {
        let mut writer = Writer::with_metadata(std::fs::File::create(&path).unwrap(), "layerstack", &serde_json::json!({
            "architecture":architecture, "feature_set":features, "rules":"JCSA", "loss":"mse", "progress":progress(),
        })).unwrap();
        writer.scalar("width", width).unwrap();
        writer.scalar("buckets", buckets).unwrap();
        writer.scalar("teacher_scale", teacher).unwrap();
        writer.scalar("fv_scale", divisor).unwrap();
        writer.finish().unwrap();
        let error = Checkpoint::read(&path).unwrap_err();
        match cause {
            "header" => assert!(
                matches!(
                    error,
                    Error::Invalid("checkpoint architecture, features, width or bucket count")
                ),
                "{error:?}"
            ),
            "teacher" => assert!(
                matches!(error, Error::TeacherScale(value) if value.is_nan()),
                "{error:?}"
            ),
            _ => assert!(
                matches!(error, Error::OutputScale(value) if value == divisor as f64),
                "{error:?}"
            ),
        }
    }
}

#[test]
fn checkpoint_rejects_wrong_layerstack_weight_name_and_dimensions() {
    use crate::nn::{self, checkpoint::Writer};
    let dir = crate::test_support::TempDir::new();
    let path = dir.join("bad.npz");
    for (name, cause) in [
        ("weights.ft_biases", "missing checkpoint array"),
        ("weights.ft_weights", "checkpoint array dtype or shape"),
    ] {
        let mut writer = Writer::with_metadata(std::fs::File::create(&path).unwrap(), "layerstack", &serde_json::json!({
            "architecture":"LayerStack", "feature_set":"A", "rules":"JCSA", "loss":"mse", "progress":progress(),
        })).unwrap();
        writer.scalar("width", 256_u64).unwrap();
        writer.scalar("buckets", 4_u64).unwrap();
        writer.scalar("teacher_scale", 1016.0_f64).unwrap();
        writer.scalar("fv_scale", 8_u64).unwrap();
        writer.scalar("lambda", 0.75_f64).unwrap();
        writer.scalar("seed", 1_u64).unwrap();
        writer.scalar("step", 0_u64).unwrap();
        writer
            .values("optimizer_groups", &[2, 2], &[0.01_f64, 0.0, 0.01, 0.0])
            .unwrap();
        writer.values(name, &[1, 2], &[0.0_f32; 2]).unwrap();
        writer.finish().unwrap();
        assert!(
            matches!(Checkpoint::read(&path), Err(Error::Common(nn::Error::Format(reason))) if reason == cause),
            "{name}"
        );
    }
}

#[test]
fn checkpoint_settings_reject_layerstack_trajectory_changes() {
    let saved = settings();
    let changes: [fn(&mut Settings); 10] = [
        |s| s.scale = Scale::new(679.03, s.scale.divisor()).unwrap(),
        |s| s.scale = Scale::new(s.scale.teacher(), 11).unwrap(),
        |s| s.loss = LossKind::Kl,
        |s| s.rules = Rules::LISHOGI,
        |s| s.lambda = 0.5,
        |s| s.seed += 1,
        |s| s.optimizer.ft.lr = 0.002,
        |s| s.optimizer.ft.weight_decay = 0.1,
        |s| s.optimizer.head.lr = 0.003,
        |s| s.optimizer.head.weight_decay = 0.2,
    ];
    for change in changes {
        let mut changed = saved.clone();
        change(&mut changed);
        assert!(
            matches!(
                saved.check_compatible(&changed),
                Err(Error::SettingsMismatch)
            ),
            "{changed:?}"
        );
    }
    let mut invalid = saved.clone();
    invalid.lambda = 1.5;
    assert!(matches!(
        saved.check_compatible(&invalid),
        Err(Error::Invalid("lambda"))
    ));
}

#[test]
fn layerstack_optimizer_rejects_negative_variance_and_nonzero_padding() {
    let mut optimizer = AdamW::new(OptimizerConfig::default()).unwrap();
    optimizer.v[L3Bias][0] = -1.0;
    assert!(matches!(
        optimizer.validate(),
        Err(Error::Invalid("negative AdamW variance"))
    ));
    optimizer.v[L3Bias][0] = 0.0;
    *optimizer.m[Psqt].last_mut().unwrap() = 1.0;
    assert!(matches!(
        optimizer.validate(),
        Err(Error::Invalid("nonzero padding"))
    ));
}

#[test]
fn bad_external_arguments_return_errors() {
    assert!(Features::new([vec![FEATURE_COUNT], vec![]]).is_err());
    assert!(Features::new([vec![0; 146], vec![]]).is_err());
    let f = Features::new([vec![], vec![]]).unwrap();
    let mut w = Parameters::zeros();
    for target in [-1.0, 1.1, f32::NAN, f32::INFINITY] {
        assert!(
            backward(
                &w,
                scale(),
                LossKind::Mse,
                std::slice::from_ref(&f),
                &[target]
            )
            .is_err()
        );
    }
    assert!(loss(&w, scale(), LossKind::Mse, &[], &[]).is_err());
    assert!(backward(&w, scale(), LossKind::Mse, std::slice::from_ref(&f), &[]).is_err());
    w[L3Bias][0] = f32::NAN;
    assert!(forward(&w, &f).is_err());
    let mut s = settings();
    s.lambda = f64::NAN;
    assert!(s.validate().is_err());
    assert!(Checkpoint::decode(b"not a checkpoint").is_err());
}

#[test]
fn asymmetric_first_layer_rotates_and_sums_gradients_without_averaging() {
    // θ[0,0]=1/8、θ[0,128]=1/4、β0=1/4。
    // us={f0,Mf0}では両成分5/8、them={f0}では(3/8,1/2)。
    // y15=p_us/2+p_them/4だけを出力し、両視点の取り違えも検出する。
    let mut w = Parameters::zeros();
    w[FtWeights][0] = 0.125;
    w[FtWeights][128] = 0.25;
    w[FtBiases][0] = 0.25;
    w[L1Weights][15 * H] = 0.5;
    w[L1Weights][15 * H + 128] = 0.25;
    let features = Features::new([vec![0, 11], vec![0]]).unwrap();
    let f = forward(&w, &features).unwrap();
    assert_eq!(f.a[0][0], 0.625);
    assert_eq!(f.a[0][128], 0.625);
    assert_eq!(f.a[1][0], 0.375);
    assert_eq!(f.a[1][128], 0.5);
    let pus = 127.0 / 128.0 * 25.0 / 64.0;
    let pthem = 127.0 / 128.0 * 3.0 / 16.0;
    assert_eq!(f.p[0], pus);
    assert_eq!(f.p[128], pthem);
    assert_eq!(f.output, pus / 2.0 + pthem / 4.0);
    let sigma = sigmoid(1016.0 / 1072.65 * (pus / 2.0 + pthem / 4.0));
    let gy = 2.0 * (sigma - 0.25) * sigma * (1.0 - sigma) * 1016.0 / 1072.65;
    let (_, g) = backward(&w, scale(), LossKind::Mse, &[features], &[0.25]).unwrap();
    // θ0はusの両回転とthemの第1成分から、θ128はthemの第2成分からも加算を受ける。
    close(
        f64::from(g[FtWeights][0]),
        gy * 127.0 / 128.0 * (0.625 + 0.125),
        1e-8,
    );
    close(
        f64::from(g[FtWeights][128]),
        gy * 127.0 / 128.0 * (0.625 + 0.09375),
        1e-8,
    );
    close(
        f64::from(g[FtBiases][0]),
        gy * 127.0 / 128.0 * (0.625 + 0.125 + 0.09375),
        1e-8,
    );
    close(f64::from(g[Psqt][0]), gy / 2.0, 1e-8);
}

#[test]
fn integer_psqt_halves_and_final_scores_truncate_negative_odd_values_toward_zero() {
    use minase_core::{PieceCode, PieceKind};
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let position = position_from_codes(Color::Black, &[(Square::new(0, 0).unwrap(), pawn)]);
    for sign in [1.0_f32, -1.0] {
        let mut w = Parameters::zeros();
        // 自駒の歩兵、相対段0、筋0。相手駒側の行は0のままとする。
        w[Psqt][29 * 72 * 4] = sign * 17.0 / 8128.0;
        w[L3Bias][0] = 1.0 / 8128.0;
        let q = quantize(&w, scale()).unwrap();
        let net = Network::decode(&export(&w, scale()).unwrap()).unwrap();
        let expected = if sign > 0.0 { [1, 0] } else { [0, 1] };
        // (+17/2+1)/8=1、(-17/2+1)/8=0。各除算を0方向に丸める。
        for (side, expected) in Color::ALL.into_iter().zip(expected) {
            assert_eq!(
                integer_reference(&q, &Features::from_position(&position, side)),
                expected
            );
            assert_eq!(net.evaluate_for(&position, side).unwrap(), expected);
        }
    }
}

// 差分の差し引きで単精度の丸めが増幅しないよう、数式の目的関数だけを倍精度で評価する。
fn finite_difference_output(w: &Parameters, features: &Features) -> f64 {
    let c = |x: f64| x.clamp(0.0, 1.0);
    let mut a = [[0.0; H]; 2];
    let mut psqt = [0.0; 2];
    for (v, rows) in features.views().iter().enumerate() {
        for (j, value) in a[v].iter_mut().enumerate() {
            *value = f64::from(w[FtBiases][j % HALF]);
        }
        for &f in rows {
            let row = canonical(f);
            psqt[v] += f64::from(w[Psqt][row * 4]);
            for (j, value) in a[v].iter_mut().enumerate() {
                *value += f64::from(w[FtWeights][row * H + unit(f, j)]);
            }
        }
    }
    let p: [f64; H] =
        std::array::from_fn(|j| ALPHA * c(a[j / HALF][j % HALF]) * c(a[j / HALF][j % HALF + HALF]));
    let y: [f64; 16] = std::array::from_fn(|k| {
        let bias = f64::from(w[L1Biases][k]) + f64::from(w[L1SharedBiases][k]);
        p.iter().enumerate().fold(bias, |s, (i, x)| {
            s + (f64::from(w[L1Weights][k * H + i]) + f64::from(w[L1SharedWeights][k * H + i])) * x
        })
    });
    let z: [f64; 30] = std::array::from_fn(|i| {
        if i < 15 {
            c(ALPHA * y[i] * y[i])
        } else {
            c(y[i - 15])
        }
    });
    let u: [f64; 32] = std::array::from_fn(|k| {
        z.iter()
            .enumerate()
            .fold(f64::from(w[L2Biases][k]), |s, (i, x)| {
                s + f64::from(w[L2Weights][k * 30 + i]) * x
            })
    });
    let n = u
        .iter()
        .enumerate()
        .fold(f64::from(w[L3Bias][0]) + y[15], |s, (i, x)| {
            s + f64::from(w[L3Weights][i]) * c(*x)
        });
    n + (psqt[0] - psqt[1]) / 2.0
}

#[test]
fn forward_uses_single_precision_and_the_gpu_reduction_tree() {
    let mut w = Parameters::zeros();
    w[FtBiases][0] = 0.5;
    w[FtWeights][0] = 16_777_216.0;
    w[FtWeights][72 * H] = -16_777_216.0;
    let f = Features::new([vec![0, 144], vec![]]).unwrap();
    // (0.5 + 2^24) - 2^24 is zero in f32 and 0.5 in f64.
    assert_eq!(forward(&w, &f).unwrap().a[0][0], 0.0);

    let mut w = Parameters::zeros();
    w[FtBiases].fill(0.5);
    w[L1Weights][15 * H] = 67_108_864.0;
    w[L1Weights][15 * H + 1] = -67_108_864.0;
    w[L1Weights][15 * H + 16] = 1.0;
    let empty = Features::new([vec![], vec![]]).unwrap();
    // p=127/512. The 16,8,4,2,1 tree first adds p to 127*2^17,
    // where f32 rounds it away, then cancels the two large terms.
    // An ascending sum or an f64 tree instead retains p.
    let result = forward(&w, &empty).unwrap();
    assert_eq!(result.y[15], 0.0);
    assert_eq!(result.output, 0.0);
}

#[test]
fn psqt_preserves_small_residuals_with_single_precision_compensation() {
    let mut w = Parameters::zeros();
    w[Psqt][0] = 67_108_864.0;
    w[Psqt][72 * 4] = 1.0;
    w[Psqt][144 * 4] = -67_108_864.0;
    let f = Features::new([vec![0, 144, 288], vec![]]).unwrap();
    let result = forward(&w, &f).unwrap();
    assert_eq!(result.psqt, [1.0, 0.0]);
    assert_eq!(result.output, 0.5);
}

fn progress() -> crate::nnue::train::Progress {
    crate::nnue::train::Progress {
        completed_superbatches: 0,
        completed_steps: 0,
        elapsed_seconds: 0.0,
        config: crate::nn::checkpoint::Configuration {
            settings: serde_json::json!({}),
            inputs: serde_json::json!({}),
            preprocessing: serde_json::json!({}),
        },
    }
}
