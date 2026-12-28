use super::*;
use crate::test_support::write_npz_members;
use Parameter as P;
use minase::eval::nnue::{Network, SimpleParameters};
use minase_core::Color;

const WIDTH: usize = 16;

struct Directory(std::path::PathBuf);
impl Directory {
    fn new(kind: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-simple-{kind}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scale() -> Scale {
    Scale::new(1072.65).unwrap()
}
fn close(a: f64, b: f64, tolerance: f64) {
    assert!(
        (a - b).abs() <= tolerance,
        "{a} != {b}, tolerance {tolerance}"
    );
}
fn active_model() -> Parameters {
    let mut w = Parameters::zeros(WIDTH).unwrap();
    w[P::FtBiases].fill(0.25);
    w[P::L1Weights].fill(0.015625);
    w[P::L1Biases].fill(0.125);
    w[P::L2Weights].fill(0.03125);
    w[P::L2Biases].fill(0.125);
    w[P::L3Weights].fill(0.0625);
    w[P::L3Bias][0] = -0.125;
    w
}
#[test]
fn hand_computed_forward_and_teacher_scale() {
    // a=1/4, x=1/4, y=32*(1/64)*(1/4)+1/8=1/4,
    // u=32*(1/32)*(1/4)+1/8=3/8, Y=32*(1/16)*(3/8)-1/8=5/8.
    let w = active_model();
    let f = Features::new([vec![], vec![]]).unwrap();
    let actual = forward(&w, &f).unwrap();
    assert!(actual.a.iter().flatten().all(|&v| v == 0.25));
    assert!(actual.x.iter().all(|&v| v == 0.25));
    assert_eq!(actual.y, [0.25; 32]);
    assert_eq!(actual.h1, [0.25; 32]);
    assert_eq!(actual.u, [0.375; 32]);
    assert_eq!(actual.h2, [0.375; 32]);
    assert_eq!(actual.output, 0.625);
    let probability = 1.0 / (1.0 + (-1016.0_f64 * 0.625 / 1072.65).exp());
    close(
        loss(&w, scale(), &[f], &[0.75]).unwrap(),
        (probability - 0.75).powi(2),
        1e-15,
    );
}

// Independent f64 version of the brief's equations. The perturbation is applied
// to one scalar without cloning the 964,224-row matrix or rounding it to f32.
fn precise_loss(
    w: &Parameters,
    features: &[Features],
    targets: &[f32],
    change: (P, usize, f64),
) -> f64 {
    let get = |p: P, i: usize| {
        f64::from(w[p][i])
            + if (p, i) == (change.0, change.1) {
                change.2
            } else {
                0.0
            }
    };
    let c = |x: f64| x.clamp(0.0, 1.0);
    features
        .iter()
        .zip(targets)
        .map(|(f, &target)| {
            let mut x = Vec::new();
            for view in f.views() {
                for j in 0..WIDTH {
                    x.push(c(get(P::FtBiases, j)
                        + view
                            .iter()
                            .map(|&r| {
                                get(P::FtWeights, r * WIDTH + j)
                                    + get(P::FtVirtual, (r % 13392) * WIDTH + j)
                            })
                            .sum::<f64>()));
                }
            }
            let h1: Vec<_> = (0..32)
                .map(|k| {
                    c(get(P::L1Biases, k)
                        + (0..2 * WIDTH)
                            .map(|j| get(P::L1Weights, k * 2 * WIDTH + j) * x[j])
                            .sum::<f64>())
                })
                .collect();
            let h2: Vec<_> = (0..32)
                .map(|k| {
                    c(get(P::L2Biases, k)
                        + (0..32)
                            .map(|j| get(P::L2Weights, k * 32 + j) * h1[j])
                            .sum::<f64>())
                })
                .collect();
            let y = get(P::L3Bias, 0) + (0..32).map(|k| get(P::L3Weights, k) * h2[k]).sum::<f64>();
            (1.0 / (1.0 + (-1016.0 * y / 1072.65).exp()) - f64::from(target)).powi(2)
        })
        .sum::<f64>()
        / targets.len() as f64
}
#[test]
fn all_parameter_arrays_have_correct_gradients_and_virtual_rows_sum_buckets() {
    let mut w = active_model();
    let features = [
        Features::new([vec![7, 13392 + 7], vec![7]]).unwrap(),
        Features::new([vec![2 * 13392 + 7], vec![13392 + 7]]).unwrap(),
    ];
    // All dense connections participate; FT rows in multiple buckets share virtual row 7.
    for p in [P::FtWeights, P::FtVirtual] {
        w[p][7 * WIDTH] = 0.015625;
    }
    let targets = [0.8, 0.1];
    let (_, gradient) = backward(&w, scale(), &features, &targets).unwrap();
    for p in P::ALL {
        let indices: Vec<_> = match p {
            P::FtWeights => [7, 13392 + 7, 2 * 13392 + 7, 42]
                .into_iter()
                .flat_map(|r| r * WIDTH..(r + 1) * WIDTH)
                .collect(),
            P::FtVirtual => [7, 42]
                .into_iter()
                .flat_map(|r| r * WIDTH..(r + 1) * WIDTH)
                .collect(),
            _ => (0..w[p].len()).collect(),
        };
        for i in indices {
            let epsilon = 1e-5;
            let numerical = (precise_loss(&w, &features, &targets, (p, i, epsilon))
                - precise_loss(&w, &features, &targets, (p, i, -epsilon)))
                / (2.0 * epsilon);
            close(
                f64::from(gradient[p][i]),
                numerical,
                2e-8 + 1e-5 * numerical.abs(),
            );
        }
    }
    for j in 0..WIDTH {
        let sum = (0..72)
            .map(|b| f64::from(gradient[P::FtWeights][(b * 13392 + 7) * WIDTH + j]))
            .sum::<f64>();
        close(f64::from(gradient[P::FtVirtual][7 * WIDTH + j]), sum, 1e-8);
    }
    assert!(
        gradient[P::FtWeights]
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .enumerate()
            .filter(|(r, _)| ![7, 13392 + 7, 2 * 13392 + 7].contains(r))
            .all(|(_, row)| row.iter().all(|&v| v == 0.0))
    );
}

#[test]
fn sparse_gradients_round_each_range_before_the_f64_tree() {
    let width = 2;
    let mut w = Parameters::zeros(width).unwrap();
    w[P::FtBiases][0] = 0.25;
    w[P::L1Weights][0] = 1.0;
    w[P::L2Weights][0] = 1.0;
    w[P::L3Weights][0] = 1.0;
    w[P::L3Bias][0] = -0.25;
    let row = SPEC.piece_inputs() + 7;
    let features = vec![Features::new([vec![row], vec![]]).unwrap(); 16];
    let mut targets = [0.5_f32; 16];
    // Output 0 and ratio 1 give dA = (0.5 - target) / 32.
    // The predecessor of 0.5 yields 2^-30, half an ulp at 2^-6.
    targets[0] = 0.0;
    targets[1] = 0.5 - f32::EPSILON / 4.0;
    targets[4] = 1.0;
    targets[8] = targets[1];
    let scale = Scale::new(1016.0).unwrap();
    let (_, g) = backward(&w, scale, &features, &targets).unwrap();

    // The first range loses its residual in f32. The f64 tree keeps the
    // second residual, paired with 2^-6, before cancellation.
    let expected = 2.0_f32.powi(-30).to_bits();
    assert_eq!(g[P::FtWeights][row * width].to_bits(), expected);
    assert_eq!(g[P::FtVirtual][7 * width].to_bits(), expected);
}

#[test]
fn activation_boundary_derivatives_are_zero_in_every_layer() {
    let mut w = active_model();
    let f = Features::new([vec![7], vec![]]).unwrap();
    for boundary in [0.0, 1.0] {
        w[P::FtBiases].fill(boundary);
        let (_, g) = backward(&w, scale(), std::slice::from_ref(&f), &[0.1]).unwrap();
        assert!(g[P::FtBiases].iter().all(|&v| v == 0.0));
        assert_eq!(g[P::FtWeights][7 * WIDTH], 0.0);
        assert_eq!(g[P::FtVirtual][7 * WIDTH], 0.0);
    }
    w[P::FtBiases].fill(0.25);
    w[P::L1Weights].fill(0.0);
    for boundary in [0.0, 1.0] {
        w[P::L1Biases].fill(boundary);
        let (_, g) = backward(&w, scale(), std::slice::from_ref(&f), &[0.1]).unwrap();
        assert!(g[P::L1Biases].iter().all(|&v| v == 0.0));
    }
    w[P::L2Weights].fill(0.0);
    for boundary in [0.0, 1.0] {
        w[P::L2Biases].fill(boundary);
        let (_, g) = backward(&w, scale(), std::slice::from_ref(&f), &[0.1]).unwrap();
        assert!(g[P::L2Biases].iter().all(|&v| v == 0.0));
    }
}
#[test]
fn adam_update_assigns_groups_and_clamps_required_arrays() {
    let mut w = Parameters::zeros(2).unwrap();
    let mut g = Parameters::zeros(2).unwrap();
    for p in P::ALL {
        w[p][0] = 0.25;
        g[p][0] = 0.5;
    }
    let config = OptimizerConfig {
        ft: crate::nn::AdamWGroup {
            lr: 0.01,
            weight_decay: 0.1,
        },
        head: crate::nn::AdamWGroup {
            lr: 0.02,
            weight_decay: 0.2,
        },
    };
    AdamW::new(config, 2)
        .unwrap()
        .update(&mut w, &g, 1.0)
        .unwrap();
    // For the first step both bias-corrected moments recover the input gradient
    // and its square. Only the two feature-transform weight matrices use the FT group.
    for p in P::ALL {
        let expected = if matches!(p, P::FtWeights | P::FtVirtual) {
            0.23975
        } else {
            0.229
        };
        close(f64::from(w[p][0]), expected, 2e-7);
        w[p][0] = 10.0;
        w[p][1.min(g[p].len() - 1)] = -10.0;
        g[p][0] = 0.0;
    }
    AdamW::new(OptimizerConfig::default(), 2)
        .unwrap()
        .update(&mut w, &g, 1.0)
        .unwrap();
    for (p, limit) in [
        (P::FtWeights, 112.0 / 127.0),
        (P::FtVirtual, 112.0 / 127.0),
        (P::FtBiases, 224.0 / 127.0),
        (P::L1Weights, 127.0 / 64.0),
        (P::L1Biases, 127.0 / 64.0),
        (P::L2Weights, 127.0 / 64.0),
        (P::L2Biases, 127.0 / 64.0),
        (P::L3Weights, 127.0 / 64.0),
    ] {
        assert_eq!(&w[p][..2], &[limit, -limit], "{p:?}");
    }
    assert_eq!(w[P::L3Bias][0], -10.0);
}

#[test]
fn adam_update_preserves_state_on_step_overflow() {
    let mut weights = Parameters::zeros(2).unwrap();
    let mut gradients = Parameters::zeros(2).unwrap();
    let mut adam = AdamW::new(OptimizerConfig::default(), 2).unwrap();
    weights[P::FtWeights][0] = 0.5;
    gradients[P::FtWeights][0] = 1.0;
    adam.m[P::FtWeights][0] = 0.25;
    adam.v[P::FtWeights][0] = 0.125;
    adam.step = u64::MAX;
    assert!(matches!(
        adam.update(&mut weights, &gradients, 1.0),
        Err(Error::Invalid("AdamW step overflow"))
    ));
    assert_eq!(weights[P::FtWeights][0], 0.5);
    assert_eq!(adam.m[P::FtWeights][0], 0.25);
    assert_eq!(adam.v[P::FtWeights][0], 0.125);
    assert_eq!(adam.step, u64::MAX);
}

#[test]
fn adam_update_preserves_weights_moments_and_step_on_late_overflow() {
    let mut weights = Parameters::zeros(2).unwrap();
    let mut gradients = Parameters::zeros(2).unwrap();
    let mut adam = AdamW::new(OptimizerConfig::default(), 2).unwrap();
    weights[P::FtWeights][0] = 0.5;
    gradients[P::FtWeights][0] = 1.0;
    adam.m[P::FtWeights][0] = 0.25;
    adam.v[P::FtWeights][0] = 0.125;
    adam.step = 7;
    // The inputs are finite, but squaring the final gradient overflows f32.
    gradients[P::L3Bias][0] = f32::MAX;
    assert!(matches!(
        adam.update(&mut weights, &gradients, 1.0),
        Err(Error::NonFinite("l3_bias", 0))
    ));
    for (params, first) in [(&weights, 0.5), (&adam.m, 0.25), (&adam.v, 0.125)] {
        assert_eq!(params[P::FtWeights][0], first);
        assert!(params[P::FtWeights][1..].iter().all(|v| v.to_bits() == 0));
        assert!(
            P::ALL[1..]
                .iter()
                .all(|&p| params[p].iter().all(|v| v.to_bits() == 0))
        );
    }
    assert_eq!(adam.step, 7);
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
#[test]
fn checkpoint_round_trip_preserves_next_update_bits() {
    let mut cp = Checkpoint::new(
        Parameters::zeros(2).unwrap(),
        checkpoint_settings(),
        progress(),
    )
    .unwrap();
    let mut gradient = Parameters::zeros(2).unwrap();
    gradient[P::FtWeights][0] = 0.5;
    gradient[P::L3Bias][0] = 0.25;
    cp.optimizer
        .update(&mut cp.parameters, &gradient, 1.0)
        .unwrap();
    cp.ft_update_marks[0] = true;
    cp.progress.completed_steps = 1;
    let dir = Directory::new("checkpoint");
    let path = dir.0.join("latest.npz");
    cp.write(&path).unwrap();
    let key = "weights.ft_weights";
    let members = crate::nn::npz::decode_selected(&std::fs::read(&path).unwrap(), &[key]).unwrap();
    // HalfKP_vm has 964,224 real rows, each containing the two width components.
    assert_eq!(members[key].shape, [964_224, 2]);
    drop(members);
    let mut restored = Checkpoint::read(&path).unwrap();
    restored.check_settings(&cp.settings).unwrap();
    let requested = Settings {
        seed: cp.settings.seed + 1,
        ..cp.settings.clone()
    };
    assert!(matches!(
        restored.check_settings(&requested),
        Err(Error::SettingsMismatch)
    ));
    gradient[P::FtWeights][0] = -0.25;
    for saved in [&mut cp, &mut restored] {
        saved
            .optimizer
            .update(&mut saved.parameters, &gradient, 0.5)
            .unwrap();
        assert_eq!(saved.optimizer.step, 2);
    }
    for (a, b) in [
        (&cp.parameters, &restored.parameters),
        (&cp.optimizer.m, &restored.optimizer.m),
        (&cp.optimizer.v, &restored.optimizer.v),
    ] {
        for p in P::ALL {
            assert!(
                a[p].iter()
                    .zip(&b[p])
                    .all(|(x, y)| x.to_bits() == y.to_bits()),
                "{p:?}"
            );
        }
    }
}

fn checkpoint_settings() -> Settings {
    Settings {
        width: 2,
        scale: scale(),
        rules: minase_core::Rules::JCSA,
        lambda: 0.7,
        seed: 71,
        optimizer: OptimizerConfig::default(),
    }
}

#[test]
fn checkpoint_settings_reject_each_trajectory_change() {
    let saved = checkpoint_settings();
    saved.check_compatible(&saved.clone()).unwrap();
    let changes: [fn(&mut Settings); 9] = [
        |s| s.width = 4,
        |s| s.scale = Scale::new(679.03).unwrap(),
        |s| s.rules = minase_core::Rules::LISHOGI,
        |s| s.lambda = 0.6,
        |s| s.seed += 1,
        |s| s.optimizer.ft.lr = 0.01,
        |s| s.optimizer.ft.weight_decay = 0.1,
        |s| s.optimizer.head.lr = 0.02,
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
}

#[test]
fn checkpoint_rejects_wrong_simple_weight_name_and_dimensions() {
    use crate::nn::{self, checkpoint::Writer};
    let directory = Directory::new("checkpoint-shape");
    let path = directory.0.join("bad.npz");
    for (key, expected) in [
        (
            "weights.ft_virtual",
            nn::Error::Format("missing checkpoint array"),
        ),
        ("weights.ft_weights", nn::Error::CheckpointArrayShape),
    ] {
        let mut writer = Writer::with_metadata(std::fs::File::create(&path).unwrap(), "simple", &serde_json::json!({
            "architecture":"Simple", "feature_set":"HalfKPVm", "rules":"JCSA", "progress":progress(),
        })).unwrap();
        writer.scalar("width", 2_u64).unwrap();
        writer.scalar("teacher_scale", 1016.0_f64).unwrap();
        writer.scalar("fv_scale", 8_u64).unwrap();
        writer.scalar("lambda", 0.75_f64).unwrap();
        writer.scalar("seed", 1_u64).unwrap();
        writer.scalar("step", 0_u64).unwrap();
        writer
            .values("optimizer_groups", &[2, 2], &[0.01_f64, 0.0, 0.01, 0.0])
            .unwrap();
        writer.values(key, &[1, 2], &[0.0_f32; 2]).unwrap();
        writer.finish().unwrap();
        let result = Checkpoint::read(&path).map(|_| ());
        assert!(
            match (&result, &expected) {
                (Err(Error::Common(nn::Error::Format(reason))), nn::Error::Format(expected)) =>
                    reason == expected,
                (
                    Err(Error::Common(nn::Error::CheckpointArrayShape)),
                    nn::Error::CheckpointArrayShape,
                ) => true,
                _ => false,
            },
            "{key}: expected {expected:?}, got {result:?}"
        );
    }
}

#[test]
fn checkpoint_round_trips_marks_including_history_only_rows() {
    let mut checkpoint = Checkpoint::new(
        Parameters::zeros(2).unwrap(),
        checkpoint_settings(),
        progress(),
    )
    .unwrap();
    checkpoint.optimizer.m[P::FtWeights][2] = -0.0;
    checkpoint.ft_update_marks[1] = true;
    checkpoint.ft_update_marks[7] = true; // Past update, no remaining weight or moment.
    let dir = Directory::new("marked-checkpoint");
    let path = dir.0.join("latest.npz");
    checkpoint.write(&path).unwrap();
    assert_eq!(
        Checkpoint::read(&path).unwrap().ft_update_marks,
        checkpoint.ft_update_marks
    );
}

#[test]
fn checkpoint_restores_missing_marks_but_rejects_malformed_marks() {
    let mut weights = Parameters::zeros(2).unwrap();
    weights[P::FtWeights][3] = 0.9;
    let mut checkpoint = Checkpoint::new(weights, checkpoint_settings(), progress()).unwrap();
    checkpoint.optimizer.m[P::FtWeights][4] = -0.0; // Row 2 requires an update solely because of its moment.
    checkpoint.ft_update_marks[2] = true;
    let dir = Directory::new("legacy-checkpoint");
    let path = dir.0.join("latest.npz");
    checkpoint.write(&path).unwrap();
    let mut members = crate::nn::npz::decode(&std::fs::read(&path).unwrap()).unwrap();
    let key = "ft_update_marks";
    let mut mask = members.remove(key).unwrap();
    write_npz_members(std::fs::File::create(&path).unwrap(), &members);
    let restored = Checkpoint::read(&path).unwrap();
    let marked_rows: Vec<_> = restored
        .ft_update_marks
        .iter()
        .enumerate()
        .filter_map(|(row, &marked)| marked.then_some(row))
        .collect();
    assert_eq!(marked_rows, [1, 2]);
    drop(restored);

    mask.data[2] = 0;
    members.insert(key.into(), mask);
    write_npz_members(std::fs::File::create(&path).unwrap(), &members);
    let result = Checkpoint::read(&path).map(|_| ());
    assert!(matches!(result, Err(Error::UnmarkedFtRow(2))), "{result:?}");

    let mask = members.get_mut(key).unwrap();
    mask.shape[0] -= 1;
    mask.data.pop();
    write_npz_members(std::fs::File::create(&path).unwrap(), &members);
    assert!(matches!(
        Checkpoint::read(&path),
        Err(Error::Common(crate::nn::Error::CheckpointArrayShape))
    ));
}

/// Independent integer equations from the brief; does not call the engine's affine helpers.
fn integer_reference(p: &SimpleParameters, features: &Features) -> i32 {
    let h = p.width;
    let mut x = Vec::new();
    for rows in features.views() {
        for j in 0..h {
            let sum = i64::from(p.ft_biases[j])
                + rows
                    .iter()
                    .map(|r| i64::from(p.ft_weights[r * h + j]))
                    .sum::<i64>();
            x.push(sum.clamp(0, 127));
        }
    }
    let layer = |weights: &[i8], biases: &[i32], x: &[i64]| -> Vec<i64> {
        biases
            .iter()
            .enumerate()
            .map(|(k, &b)| {
                ((i64::from(b)
                    + x.iter()
                        .enumerate()
                        .map(|(j, &value)| value * i64::from(weights[k * x.len() + j]))
                        .sum::<i64>())
                    >> 6)
                    .clamp(0, 127)
            })
            .collect()
    };
    let h1 = layer(&p.l1_weights, &p.l1_biases, &x);
    let h2 = layer(&p.l2_weights, &p.l2_biases, &h1);
    ((i64::from(p.output_bias)
        + h2.iter()
            .zip(&p.output_weights)
            .map(|(&x, &w)| x * i64::from(w))
            .sum::<i64>())
        / i64::from(p.fv_scale))
    .clamp(-28999, 28999) as i32
}
#[test]
fn exported_network_matches_integer_equations_and_folds_unseen_buckets() {
    let mut w = Parameters::initialize(17, WIDTH).unwrap();
    w[P::FtBiases].fill(0.25);
    w[P::L1Biases].fill(0.25);
    w[P::L2Biases].fill(0.25);
    w[P::L3Weights].fill(0.2);
    w[P::FtVirtual].fill(0.003);
    w[P::FtWeights][(71 * 13392 + 7) * WIDTH] = 0.004;
    w[P::FtVirtual][7 * WIDTH] = 0.004;
    let q = quantize(&w, scale()).unwrap();
    assert_eq!(q.ft_weights[(71 * 13392 + 7) * WIDTH], 1); // 127*(.004+.004), rounded once.
    let net = Network::decode(&export(&w, scale()).unwrap()).unwrap();
    let mut positions = minase_core::test_util::bench_positions();
    positions.extend(minase_core::test_util::sampled_random_positions(
        minase_core::MoveRules::standard(),
    ));
    for position in &positions {
        for side in Color::ALL {
            match Features::from_position(position, side) {
                Ok(f) => assert_eq!(
                    net.evaluate_for(position, side).unwrap(),
                    integer_reference(&q, &f)
                ),
                Err(Error::Anchor(error)) => {
                    assert_eq!(net.evaluate_for(position, side).unwrap_err(), error)
                }
                Err(error) => panic!("{error}"),
            }
        }
    }
    w[P::FtWeights][0] = 200.0;
    w[P::FtVirtual][0] = 200.0;
    assert!(matches!(
        quantize(&w, scale()),
        Err(Error::Quantization { .. })
    ));
    w[P::FtWeights][0] = 1.0;
    w[P::FtVirtual][0] = 1.0; // individually legal i16, but an unsafe accumulator must be rejected by export.
    w[P::FtWeights].fill(10.0);
    assert!(export(&w, scale()).is_err());
}

#[test]
fn quantization_report_distinguishes_signed_mean_absolute_mean_and_maximum() {
    use minase_core::{
        PieceKind::{King, Pawn},
        test_util::{position, sq},
    };

    // With no downstream weights, the only contribution is the bias 1/64.
    // It gives 1016/64 cp as float, and trunc(round(8128/64)/8) = 15 cp as integer.
    let mut bias = Parameters::zeros(2).unwrap();
    bias[P::L3Bias][0] = 1.0 / 64.0;
    bias[P::FtBiases][0] = 0.5;
    bias[P::L1Biases][0] = 0.5;
    bias[P::L2Biases][0] = 0.5;
    let initial = minase_core::Position::initial();
    let samples = Color::ALL.map(|side| (&initial, side));
    let report = quantization_report(&bias, scale(), &samples).unwrap();
    assert_eq!(report.samples, 2);
    close(report.mean_signed_cp, -0.875, 1e-12);
    close(report.mean_absolute_cp, 0.875, 1e-12);
    close(report.max_absolute_cp, 0.875, 1e-12);
    close(report.ft_saturation, 0.5, 1e-12);
    close(report.l1_saturation, 31.0 / 32.0, 1e-12);
    close(report.l2_saturation, 31.0 / 32.0, 1e-12);
    let kings = [
        (sq(0, 0), Color::Black, King),
        (sq(11, 11), Color::White, King),
    ];
    let bare = position(Color::Black, &kings);
    let pawn = position(
        Color::Black,
        &[kings[0], kings[1], (sq(4, 3), Color::Black, Pawn)],
    );
    let features = Features::from_position(&pawn, Color::Black).unwrap();
    let [pawn_row] = features.views()[0].as_slice() else {
        panic!(
            "expected one feature for the pawn, got {:?}",
            features.views()[0]
        );
    };
    bias[P::FtBiases][0] = 0.0;
    bias[P::L1Biases][0] = 0.0;
    bias[P::L2Biases][0] = 0.0;
    bias[P::FtWeights][pawn_row * 2] = 0.75;
    bias[P::L1Weights][0] = 1.0;
    bias[P::L2Weights][0] = 1.0;
    bias[P::L3Weights][0] = -2.0 / 64.0;
    // The pawn passes 0.75 (integer 95) through both hidden layers.
    // The errors are 15 - 15.875 and (127 - 2*95)/8, truncated to -7, minus -7.9375.
    let report = quantization_report(
        &bias,
        scale(),
        &[(&bare, Color::Black), (&pawn, Color::Black)],
    )
    .unwrap();
    assert_eq!(report.samples, 2);
    close(report.mean_signed_cp, 0.03125, 1e-12);
    close(report.mean_absolute_cp, 0.90625, 1e-12);
    close(report.max_absolute_cp, 0.9375, 1e-12);
}
#[test]
fn initialization_consumes_no_randomness_for_virtual_rows() {
    let w = Parameters::initialize(123, WIDTH).unwrap();
    assert!(w[P::FtVirtual].iter().all(|v| v.to_bits() == 0));
    // First and last IEEE-754 values independently evaluated from the specified
    // SplitMix64 stream. FT bias starts immediately after the real weights.
    for (p, first, last) in [
        (P::FtWeights, 0x3b87537a, 0xbb825a74),
        (P::FtBiases, 0x3b807b16, 0xbc216b93),
        (P::L1Weights, 0x3c18f865, 0x39f186bd),
        (P::L1Biases, 0xbc0df86f, 0xbc06c3aa),
        (P::L2Weights, 0x3b2d1900, 0x3be7fbf4),
        (P::L2Biases, 0xbbbc1670, 0xb9ce4b4c),
        (P::L3Weights, 0x3b038ea8, 0xbba1881f),
        (P::L3Bias, 0xb9e8cb9d, 0xb9e8cb9d),
    ] {
        assert_eq!(w[p][0].to_bits(), first, "{p:?}");
        assert_eq!(w[p].last().unwrap().to_bits(), last, "{p:?}");
        assert!(w[p].iter().all(|v| v.abs() <= 0.01));
    }
    w.validate().unwrap();
}

#[test]
fn cpu_loop_records_three_files_exports_and_resumes_with_larger_budget() {
    use minase_core::{
        PieceKind::{King, Pawn},
        test_util::{position, sq},
    };
    let directory = Directory::new("cpu-loop");
    let path = directory.0.join("data.mnsd");
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, King),
            (sq(11, 11), Color::White, King),
            (sq(4, 3), Color::Black, Pawn),
        ],
    );
    crate::test_support::write_teacher(&path, "JCSA", 11, &[(0, &board), (4, &board)]);
    let mut args = crate::test_support::nnue_args();
    args.data = vec![path];
    args.output_dir = directory.0.join("run");
    let first = trainer::run_width(args.clone(), 2).unwrap();
    assert_eq!(first.completed_steps, 1);
    args.resume = Some(args.output_dir.clone());
    args.superbatches = 2.try_into().unwrap();
    let resumed = trainer::run_width(args.clone(), 2).unwrap();
    assert_eq!(
        (resumed.completed_steps, resumed.selected_superbatch),
        (2, Some(2))
    );

    let snapshot = Checkpoint::read(args.output_dir.join("latest.npz")).unwrap();
    assert_eq!(snapshot.optimizer.step, 2);
    let network = std::fs::read(args.output_dir.join("nnue.bin")).unwrap();
    assert_eq!(
        network,
        export(&snapshot.parameters, snapshot.settings.scale).unwrap()
    );
    let records = std::fs::read_to_string(args.output_dir.join("training.jsonl")).unwrap();
    let steps = records
        .lines()
        .map(|line| {
            serde_json::from_str::<crate::nnue::train::SuperbatchRecord>(line)
                .unwrap()
                .total_steps
        })
        .collect::<Vec<_>>();
    assert_eq!(steps, [0, 1, 2]);
    let read = |name| {
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(args.output_dir.join(name)).unwrap(),
        )
        .unwrap()
    };
    assert_eq!(
        read("config.json")["resumes"][0]["completed_superbatches"],
        1
    );
    assert_eq!(read("summary.json")["selected_superbatch"], 2);
}

#[test]
fn cpu_bench_rejects_checkpoint_for_another_width() {
    let directory = Directory::new("bench-width");
    let args = bench_checkpoint_fixture(&directory);
    assert!(matches!(
        bench::run(&args, 4)
            .unwrap_err()
            .downcast_ref::<bench::CheckpointMismatch>(),
        Some(bench::CheckpointMismatch::Width { saved: 2, bench: 4 })
    ));
}

#[test]
fn cpu_bench_first_update_uses_restored_moments() {
    let directory = Directory::new("bench-moments");
    let args = bench_checkpoint_fixture(&directory);
    let report = bench::run(&args, 2).unwrap();
    // Only the output bias contributes, the scale ratio is 1, and a draw
    // with lambda=0 has target 1/2. Warm-up uses saved step 7; the two
    // measured losses use the biases that follow updates 8 and 9.
    let (mut bias, mut mean, mut square) = (0.5, 0.25, 0.125);
    let residual = |x: f64| 1.0 / (1.0 + (-x).exp()) - 0.5;
    let mut loss = 0.0;
    for step in [8, 9] {
        let r = residual(bias);
        let g = 2.0 * r * (0.25 - r * r);
        mean = 0.9 * mean + 0.1 * g;
        square = 0.999 * square + 0.001 * g * g;
        bias = 0.984 * bias
            - 0.08 * (mean / (1.0 - 0.9_f64.powi(step)))
                / ((square / (1.0 - 0.999_f64.powi(step))).sqrt() + 1e-8);
        loss += residual(bias).powi(2);
    }
    close(report["loss"].as_f64().unwrap(), loss / 2.0, 1e-8);
    assert_eq!(report["skip_estimate"]["initial_marked_rows"], 1);
}

fn bench_checkpoint_fixture(directory: &Directory) -> commands::BenchArgs {
    use crate::nnue::options::{DeviceKind, TrainingOptions};
    use minase_core::{
        PieceKind::{King, Pawn},
        test_util::{position, sq},
    };
    let data = directory.0.join("data.mnsd");
    let path = directory.0.join("latest.npz");
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, King),
            (sq(11, 11), Color::White, King),
            (sq(4, 3), Color::Black, Pawn),
        ],
    );
    crate::test_support::write_teacher(&data, "JCSA", 11, &[(0, &board)]);

    let mut settings = checkpoint_settings();
    settings.scale = Scale::new(1016.0).unwrap();
    settings.optimizer.head.lr = 0.08;
    settings.optimizer.head.weight_decay = 0.2;
    let mut checkpoint =
        Checkpoint::new(Parameters::zeros(2).unwrap(), settings, progress()).unwrap();
    checkpoint.parameters[P::L3Bias][0] = 0.5;
    checkpoint.optimizer.m[P::L3Bias][0] = 0.25;
    checkpoint.optimizer.v[P::L3Bias][0] = 0.125;
    checkpoint.optimizer.step = 7;
    checkpoint.progress.completed_steps = 7;
    checkpoint.ft_update_marks[0] = true;
    checkpoint.write(&path).unwrap();

    commands::BenchArgs {
        check: commands::CheckArgs {
            batch: 1,
            seed: 1,
            teacher_cp_per_logit: 1016.0,
            training: TrainingOptions {
                lambda: 0.0,
                lr_ft: 0.001,
                lr_head: 0.125,
                weight_decay_ft: 0.0,
                weight_decay_head: 0.75,
            },
        },
        device: DeviceKind::Cpu,
        steps: 2,
        threads: Some(1),
        data: vec![data],
        checkpoint: Some(path),
        profile: false,
    }
}
