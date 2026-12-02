use super::*;
use Parameter as P;
use minase::eval::nnue::{Network, SimpleParameters};
use minase_core::Color;

#[path = "../../../tests/common/removal.rs"]
mod removal_contract;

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
fn adam_two_steps_groups_and_clipping() {
    let mut w = Parameters::zeros(WIDTH).unwrap();
    let mut g = Parameters::zeros(WIDTH).unwrap();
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
    let mut adam = AdamW::new(config, WIDTH).unwrap();
    for step in 1..=2 {
        adam.update(&mut w, &g, 1.0).unwrap();
        for p in P::ALL {
            let (lr, decay) = if matches!(p, P::FtWeights | P::FtVirtual) {
                (0.01, 0.1)
            } else {
                (0.02, 0.2)
            };
            let mut expected = 0.25;
            for _ in 0..step {
                expected = expected * (1.0 - lr * decay) - lr * 0.5 / (0.5 + 1e-8);
            }
            close(f64::from(w[p][0]), expected, 2e-7);
            close(
                f64::from(adam.m[p][0]),
                0.5 * (1.0 - 0.9_f64.powi(step)),
                1e-7,
            );
            close(
                f64::from(adam.v[p][0]),
                0.25 * (1.0 - 0.999_f64.powi(step)),
                1e-7,
            );
        }
    }
    // A zero current gradient still decays both moments and updates every
    // parameter, including real and virtual rows absent from the batch.
    let before: Vec<_> = P::ALL.map(|p| w[p][0]).into();
    for p in P::ALL {
        g[p].fill(0.0);
    }
    adam.update(&mut w, &g, 1.0).unwrap();
    for p in P::ALL {
        let group = if matches!(p, P::FtWeights | P::FtVirtual) {
            config.ft
        } else {
            config.head
        };
        let m = 0.5 * (1.0 - 0.9_f64.powi(2)) * 0.9;
        let v = 0.25 * (1.0 - 0.999_f64.powi(2)) * 0.999;
        let expected = f64::from(before[p as usize]) * (1.0 - group.lr * group.weight_decay)
            - group.lr * (m / (1.0 - 0.9_f64.powi(3)))
                / ((v / (1.0 - 0.999_f64.powi(3))).sqrt() + 1e-8);
        close(f64::from(w[p][0]), expected, 2e-7);
        close(f64::from(adam.m[p][0]), m, 1e-7);
        close(f64::from(adam.v[p][0]), v, 1e-7);
    }
    for p in P::ALL {
        w[p][0] = 10.0;
        w[p][1.min(g[p].len() - 1)] = -10.0;
        g[p].fill(0.0);
    }
    let mut adam = AdamW::new(OptimizerConfig::default(), WIDTH).unwrap();
    adam.update(&mut w, &g, 1.0).unwrap();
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
        assert_eq!(w[p][0], limit);
        assert_eq!(w[p][1], -limit);
    }
    assert_eq!(w[P::L3Bias][0], -10.0);
}

#[test]
fn adam_rejects_unrepresentable_rates_and_step_overflow_without_updates() {
    let mut w = Parameters::zeros(2).unwrap();
    let mut g = Parameters::zeros(2).unwrap();
    g[P::FtWeights][0] = 1.0;
    g[P::L3Bias][0] = 1.0;
    let original = w.clone();
    let config = OptimizerConfig::default();
    for (config, multiplier, step) in [
        (config, 0.0, 0),
        (config, -1.0, 0),
        (config, f64::NAN, 0),
        (config, f64::INFINITY, 0),
        (config, f64::from_bits(1), 0),
        (config, 1e-60, 0),
        (config, 1.0, u64::MAX),
        (
            OptimizerConfig {
                ft: crate::nn::AdamWGroup {
                    lr: f64::MAX,
                    weight_decay: 0.0,
                },
                ..config
            },
            2.0,
            0,
        ),
        (
            OptimizerConfig {
                ft: crate::nn::AdamWGroup {
                    lr: 1e40,
                    weight_decay: 0.0,
                },
                ..config
            },
            1.0,
            0,
        ),
        (
            OptimizerConfig {
                head: crate::nn::AdamWGroup {
                    lr: 1.0,
                    weight_decay: f64::MAX,
                },
                ..config
            },
            1.0,
            0,
        ),
    ] {
        let mut opt = AdamW::new(config, 2).unwrap();
        opt.step = step;
        let before = opt.clone();
        assert!(opt.update(&mut w, &g, multiplier).is_err());
        assert_eq!(w, original);
        assert_eq!(opt, before);
    }
    let mut opt = AdamW::new(config, 2).unwrap();
    opt.update(&mut w, &g, 0.7).unwrap();
    assert_eq!(opt.step, 1);
    for p in [P::FtWeights, P::L3Bias] {
        close(f64::from(w[p][0]), -0.0007, 1e-10);
    }
    let rate = crate::nn::AdamWGroup {
        lr: f64::from(f32::from_bits(1)),
        weight_decay: 0.0,
    };
    let mut w = original;
    let mut opt = AdamW::new(
        OptimizerConfig {
            ft: rate,
            head: rate,
        },
        2,
    )
    .unwrap();
    opt.update(&mut w, &g, 1.0).unwrap();
    assert_eq!(opt.step, 1);
    for p in [P::FtWeights, P::L3Bias] {
        assert_eq!(w[p][0].to_bits(), 0x80000001);
    }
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
fn checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays() {
    let mut cp = Checkpoint {
        parameters: active_model(),
        optimizer: AdamW::new(OptimizerConfig::default(), WIDTH).unwrap(),
        ft_update_marks: vec![false; SPEC.dimensions()],
        settings: Settings {
            width: WIDTH,
            scale: scale(),
            rules: minase_core::Rules::JCSA,
            lambda: 0.7,
            seed: 71,
            optimizer: OptimizerConfig::default(),
        },
        progress: progress(),
    };
    let f = [Features::new([vec![7], vec![13392 + 7]]).unwrap()];
    let (_, g) = backward(&cp.parameters, scale(), &f, &[0.2]).unwrap();
    cp.optimizer.update(&mut cp.parameters, &g, 1.0).unwrap();
    for &row in f.iter().flat_map(|features| features.views()).flatten() {
        cp.ft_update_marks[row] = true;
    }
    cp.progress.completed_steps = 1;
    let mut bytes = Vec::new();
    cp.encode(&mut bytes).unwrap();
    let directory = Directory::new("checkpoint");
    let path = directory.0.join("latest.npz");
    cp.write(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let mut restored = Checkpoint::read(&path).unwrap();
    assert_eq!(cp, restored);
    for change in 0..7 {
        let mut settings = cp.settings.clone();
        match change {
            0 => settings.width = 32,
            1 => settings.scale = Scale::new(679.03).unwrap(),
            2 => settings.lambda = 0.6,
            3 => settings.seed += 1,
            4 => settings.rules = minase_core::Rules::LISHOGI,
            5 => settings.optimizer.ft.lr = 0.01,
            _ => settings.optimizer.head.weight_decay = 0.1,
        };
        assert!(matches!(
            restored.check_settings(&settings),
            Err(Error::SettingsMismatch)
        ));
    }
    restored.check_settings(&cp.settings).unwrap(); // Execution budget is absent from Settings.
    let (_, g) = backward(&cp.parameters, scale(), &f, &[0.9]).unwrap();
    cp.optimizer.update(&mut cp.parameters, &g, 0.5).unwrap();
    restored
        .optimizer
        .update(&mut restored.parameters, &g, 0.5)
        .unwrap();
    for p in P::ALL {
        for (a, b) in [
            (&cp.parameters, &restored.parameters),
            (&cp.optimizer.m, &restored.optimizer.m),
            (&cp.optimizer.v, &restored.optimizer.v),
        ] {
            assert!(
                a[p].iter()
                    .zip(&b[p])
                    .all(|(x, y)| x.to_bits() == y.to_bits())
            );
        }
    }
    // Rebuild NPZ entries through the public container codec to preserve ZIP checksums.
    let entries = crate::nn::npz::decode(&bytes).unwrap();
    for kind in 0..4 {
        let mut changed = entries.clone();
        match kind {
            0 => {
                changed.remove("weights.ft_virtual");
            }
            1 => {
                changed.insert("unexpected".into(), changed["width"].clone());
            }
            2 => {
                changed.insert(
                    "weights.l3_bias".into(),
                    crate::nn::npz::Array {
                        dtype: "<f8".into(),
                        shape: vec![1],
                        data: vec![0; 8],
                    },
                );
            }
            _ => {
                changed.insert(
                    "weights.l3_bias".into(),
                    crate::nn::npz::Array {
                        dtype: "<f4".into(),
                        shape: vec![1, 1],
                        data: vec![0; 4],
                    },
                );
            }
        }
        assert!(
            Checkpoint::decode(
                &crate::nn::npz::encode(
                    &changed
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.clone()))
                        .collect::<Vec<_>>()
                )
                .unwrap()
            )
            .is_err()
        );
    }
}

pub(super) fn write_npz_members(
    output: impl std::io::Write,
    members: &std::collections::BTreeMap<String, crate::nn::npz::Array>,
) {
    let mut writer = crate::nn::npz::Writer::new(output);
    for (key, array) in members {
        writer
            .member(key, &array.dtype, &array.shape, array.data.len(), |out| {
                out.write_all(&array.data)
            })
            .unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members() {
    let width = 2;
    let config = OptimizerConfig::default();
    let mut parameters = Parameters::zeros(width).unwrap();
    // Row 0 is at the clipping boundaries. Each of rows 1–6 needs an
    // update for one independent reason, and row 7 records only history.
    let limit = 112.0_f32 / 127.0;
    parameters[P::FtWeights][..2].copy_from_slice(&[-limit, limit]);
    parameters[P::FtWeights][11] = 0.9;
    parameters[P::FtWeights][12] = -0.9;
    parameters[P::FtVirtual][0] = 1.0; // Virtual rows cannot require real-row marks.
    let mut checkpoint = Checkpoint::new(
        parameters,
        Settings {
            width,
            scale: scale(),
            rules: minase_core::Rules::JCSA,
            lambda: 0.7,
            seed: 71,
            optimizer: config,
        },
        progress(),
    )
    .unwrap();
    let mut recovered = vec![false; 964_224];
    recovered[5..=6].fill(true);
    assert_eq!(checkpoint.ft_update_marks, recovered);
    checkpoint.optimizer.m[P::FtWeights][3] = 0.125;
    checkpoint.optimizer.m[P::FtWeights][4] = -0.0;
    checkpoint.optimizer.v[P::FtWeights][7] = 0.25;
    checkpoint.optimizer.v[P::FtWeights][8] = -0.0;
    checkpoint.optimizer.m[P::FtVirtual][1] = -0.0;
    checkpoint.ft_update_marks[1..=7].fill(true);
    recovered[1..=6].fill(true);
    let mut bytes = Vec::new();
    checkpoint.encode(&mut bytes).unwrap();
    assert_eq!(
        Checkpoint::decode(&bytes).unwrap().ft_update_marks,
        checkpoint.ft_update_marks
    );
    let mut members = crate::nn::npz::decode(&bytes).unwrap();
    let key = "ft_update_marks";
    let array = members.remove(key).unwrap();
    assert_eq!(array.dtype, "|b1");
    assert_eq!(array.shape, [964_224]);
    bytes.clear();
    write_npz_members(&mut bytes, &members);
    assert_eq!(
        Checkpoint::decode(&bytes).unwrap().ft_update_marks,
        recovered
    );

    members.insert(key.into(), array);
    for row in 1..=6 {
        members.get_mut(key).unwrap().data[row] = 0;
        bytes.clear();
        write_npz_members(&mut bytes, &members);
        assert!(matches!(
            Checkpoint::decode(&bytes),
            Err(Error::UnmarkedFtRow(index)) if index == row
        ));
        members.get_mut(key).unwrap().data[row] = 1;
    }
    let marks = members.get_mut(key).unwrap();
    marks.data[0] = 2;
    bytes.clear();
    write_npz_members(&mut bytes, &members);
    assert!(matches!(Checkpoint::decode(&bytes), Err(Error::Common(_))));

    let marks = members.get_mut(key).unwrap();
    marks.data[0] = 0;
    marks.data.pop();
    marks.shape[0] -= 1;
    bytes.clear();
    write_npz_members(&mut bytes, &members);
    assert!(matches!(Checkpoint::decode(&bytes), Err(Error::Common(_))));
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
    // With no downstream weights, the only contribution is the bias 1/64.
    // It gives 1016/64 cp as float, and trunc(round(8128/64)/8) = 15 cp as integer.
    let mut bias = Parameters::zeros(2).unwrap();
    bias[P::L3Bias][0] = 1.0 / 64.0;
    bias[P::FtBiases][0] = 0.5;
    bias[P::L1Biases][0] = 0.5;
    bias[P::L2Biases][0] = 0.5;
    let position = minase_core::Position::initial();
    let samples = Color::ALL.map(|side| (&position, side));
    let report = quantization_report(&bias, scale(), &samples).unwrap();
    assert_eq!(report.samples, 2);
    close(report.mean_signed_cp, -0.875, 1e-12);
    close(report.mean_absolute_cp, 0.875, 1e-12);
    close(report.max_absolute_cp, 0.875, 1e-12);
    close(report.ft_saturation, 0.5, 1e-12);
    close(report.l1_saturation, 31.0 / 32.0, 1e-12);
    close(report.l2_saturation, 31.0 / 32.0, 1e-12);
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
    use clap::Parser;
    use minase::training::records::{
        Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind, Value, Writer,
    };
    #[derive(Parser)]
    struct Parsed {
        #[command(flatten)]
        args: crate::nnue::train::Args,
    }
    let directory = Directory::new("cpu-loop");
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let path = directory.0.join("data.mnsd");
    let mut writer = Writer::new(std::fs::File::create(&path).unwrap(), header).unwrap();
    // 黒の最後の太子は終局除外し、白の太子は王将が残るので評価する。
    use minase_core::{PieceCode, PieceKind, PositionBuilder, Square};
    let mut builder = PositionBuilder::new(Color::Black);
    for (index, color, kind) in [
        (0, Color::Black, PieceKind::CrownPrince),
        (143, Color::White, PieceKind::King),
        (142, Color::White, PieceKind::CrownPrince),
        (30, Color::Black, PieceKind::Pawn),
        (110, Color::White, PieceKind::Pawn),
    ] {
        let piece = if kind == PieceKind::CrownPrince {
            PieceCode::new_promoted(color, kind).unwrap()
        } else {
            PieceCode::new(color, kind).unwrap()
        };
        builder
            .put(Square::from_dense(index).unwrap(), piece)
            .unwrap();
    }
    let position = builder.finish().unwrap();
    for game in 0..240 {
        let record = GameRecord::new(
            game,
            Origin::RandomSelfplay,
            Outcome::Game(minase_core::GameResult::Win {
                winner: Color::Black,
                reason: minase_core::WinReason::Resignation,
            }),
            0,
            position.clone(),
            vec![
                Entry::new(
                    None,
                    Value::AlphaBeta(120),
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
    let mut args = Parsed::parse_from([
        "train",
        "--data",
        "unused",
        "--output-dir",
        "unused",
        "--rules",
        "JCSA",
        "--teacher-cp-per-logit",
        "1072.65",
        "--lambda",
        "0.75",
        "--superbatches",
        "2",
        "--batches-per-superbatch",
        "2",
        "--validation-superbatches",
        "1",
        "--lr-schedule",
        "cosine:3:0.027",
        "--device",
        "cpu",
        "--batch",
        "17",
        "--threads",
        "1",
        "--validation-sample",
        "3",
    ])
    .args;
    args.data = vec![path];
    args.output_dir = directory.0.join("run");
    let summary = trainer::run_width(args.clone(), WIDTH).unwrap();
    assert_eq!(summary.completed_steps, 4);
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(args.output_dir.join("summary.json")).unwrap())
            .unwrap();
    assert_eq!(saved["removal_sign"]["positions"], 3);
    assert_eq!(saved["removal_sign"]["removals"], 3 * 3);
    assert_eq!(saved["removal_sign"]["reversals"]["total"], 3 * 3);
    assert_eq!(saved["removal_sign"]["terminal_removal_count"], 3);
    args.resume = Some(args.output_dir.clone());
    args.superbatches = 3.try_into().unwrap();
    let summary = trainer::run_width(args.clone(), WIDTH).unwrap();
    assert_eq!(summary.completed_steps, 6);
    for name in ["training.jsonl", "summary.json", "config.json", "nnue.bin"] {
        assert!(args.output_dir.join(name).is_file());
    }
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(args.output_dir.join("config.json")).unwrap())
            .unwrap();
    assert_eq!(config["architecture"]["kind"], "Simple");
    assert_eq!(config["architecture"]["feature_set"], "HalfKPVm");
    assert_eq!(config["architecture"]["H"], 16);
    let records = std::fs::read_to_string(args.output_dir.join("training.jsonl")).unwrap();
    assert_eq!(records.lines().count(), 4);
    let network =
        Network::decode(&std::fs::read(args.output_dir.join("nnue.bin")).unwrap()).unwrap();
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(args.output_dir.join("summary.json")).unwrap())
            .unwrap();
    assert_eq!(saved["status"], "candidate");
    removal_contract::assert_report(
        &saved["removal_sign"],
        &network,
        &vec![(position, Color::Black); 3],
    );
    #[derive(Parser)]
    struct Diagnostic {
        #[command(subcommand)]
        command: crate::diagnostics::Command,
    }
    let report_path = directory.0.join("removal.json");
    let diagnostic = Diagnostic::parse_from([
        "diag",
        "nnue-removal",
        "--data",
        args.data[0].to_str().unwrap(),
        "--float",
        args.output_dir.join("latest.npz").to_str().unwrap(),
        "--net",
        args.output_dir.join("nnue.bin").to_str().unwrap(),
        "--sample",
        "3",
        "--seed",
        "1",
        "--output",
        report_path.to_str().unwrap(),
    ]);
    crate::diagnostics::run(diagnostic.command).unwrap();
    let diagnostic: serde_json::Value =
        serde_json::from_slice(&std::fs::read(report_path).unwrap()).unwrap();
    assert_eq!(saved["removal_sign"]["reversals"], diagnostic["reversals"]);
    assert_eq!(
        saved["removal_sign"]["terminal_removal_count"],
        diagnostic["terminal_removal_count"]
    );
}

#[test]
fn cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions() {
    use bench::CheckpointMismatch;
    use clap::Parser;
    use minase::training::records::{
        Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind, Value, Writer,
    };
    use minase_core::{
        Color::{Black, White},
        PieceKind::{King, Pawn},
        Position,
        test_util::{position, sq},
    };
    use std::collections::BTreeSet;

    #[derive(Parser)]
    struct Parsed {
        #[command(flatten)]
        args: commands::BenchArgs,
    }
    let directory = Directory::new("bench-checkpoint");
    let data = directory.0.join("data.mnsd");
    let path = directory.0.join("latest.npz");
    let header = Header::new(
        "JCSA".into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let mut writer = Writer::new(std::fs::File::create(&data).unwrap(), header).unwrap();
    let sparse = |file, rank| {
        position(
            Black,
            &[
                (sq(0, 0), Black, King),
                (sq(11, 11), White, King),
                (sq(file, rank), Black, Pawn),
            ],
        )
    };
    let positions = [sparse(3, 4), sparse(4, 5), Position::initial()];
    // All three games are in the training split; seed 1's first epoch visits [1, 2, 0].
    for (game, position) in positions.iter().enumerate() {
        let record = GameRecord::new(
            game as u32,
            Origin::RandomSelfplay,
            Outcome::MaxPlyDraw,
            29,
            position.clone(),
            vec![
                Entry::new(
                    None,
                    Value::AlphaBeta(120),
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

    let width = 2;
    let scale = scale();
    let mut config = OptimizerConfig::default();
    config.head.lr = 0.08;
    config.head.weight_decay = 0.2;
    let mut cp = Checkpoint {
        parameters: Parameters::zeros(width).unwrap(),
        optimizer: AdamW::new(config, width).unwrap(),
        ft_update_marks: vec![false; SPEC.dimensions()],
        settings: Settings {
            width,
            scale,
            rules: minase_core::Rules::JCSA,
            lambda: 0.7,
            seed: 71,
            optimizer: config,
        },
        progress: progress(),
    };
    cp.parameters[P::L3Bias][0] = 0.5;
    cp.optimizer.m[P::L3Bias][0] = 0.25;
    cp.optimizer.v[P::L3Bias][0] = 0.125;
    cp.optimizer.step = 7;
    cp.progress.completed_steps = 7;

    let [warmup, first_measured, last_measured] =
        positions.map(|position| Features::from_position(&position, Black).unwrap());
    let rows = |features: &Features| -> BTreeSet<usize> {
        features.views().iter().flatten().copied().collect()
    };
    let warmup_rows = rows(&warmup);
    let first_measured_rows = rows(&first_measured);
    let last_measured_rows = rows(&last_measured);
    let real_rows = 964_224;
    let inactive = (0..real_rows)
        .find(|row| {
            !warmup_rows.contains(row)
                && !first_measured_rows.contains(row)
                && !last_measured_rows.contains(row)
        })
        .unwrap();
    cp.optimizer.m[P::FtWeights][inactive * width] = -0.0;
    cp.ft_update_marks[inactive] = true;
    cp.write(&path).unwrap();

    let mut args = Parsed::parse_from([
        "bench-step",
        "--device",
        "cpu",
        "--threads",
        "1",
        "--steps",
        "2",
        "--batch",
        "1",
        "--seed",
        "1",
        "--teacher-cp-per-logit",
        "1072.65",
        "--lambda",
        "0",
        "--lr-head",
        "0.125",
        "--weight-decay-head",
        "0.75",
        "--data",
        data.to_str().unwrap(),
        "--checkpoint",
        path.to_str().unwrap(),
    ])
    .args;
    let mismatch = bench::run(&args, 4).unwrap_err();
    assert!(matches!(
        mismatch.downcast_ref::<CheckpointMismatch>(),
        Some(CheckpointMismatch::Width { saved: 2, bench: 4 })
    ));
    let wrong_scale = Scale::new(1070.0).unwrap();
    assert_eq!(scale.divisor(), wrong_scale.divisor());
    args.check.teacher_cp_per_logit = wrong_scale.teacher();
    let mismatch = bench::run(&args, width).unwrap_err();
    assert!(matches!(
        mismatch.downcast_ref::<CheckpointMismatch>(),
        Some(CheckpointMismatch::Scale { saved, bench }) if *saved == scale && *bench == wrong_scale
    ));
    args.check.teacher_cp_per_logit = scale.teacher();
    let report = bench::run(&args, width).unwrap();
    args.checkpoint = None;
    assert!(
        bench::run(&args, width)
            .unwrap()
            .get("skip_estimate")
            .is_none()
    );

    // With λ=0 and draw results, the target is 1/2. The first measured loss
    // follows one AdamW step from the saved moments; the last follows two.
    let (_, grad) = backward(&cp.parameters, scale, std::slice::from_ref(&warmup), &[0.5]).unwrap();
    cp.optimizer.update(&mut cp.parameters, &grad, 1.0).unwrap();
    let (first_loss, grad) = backward(&cp.parameters, scale, &[first_measured], &[0.5]).unwrap();
    cp.optimizer.update(&mut cp.parameters, &grad, 1.0).unwrap();
    let last_loss = loss(&cp.parameters, scale, &[last_measured], &[0.5]).unwrap();
    close(
        report["loss"].as_f64().unwrap(),
        (first_loss + last_loss) / 2.0,
        1e-10,
    );

    let estimate = &report["skip_estimate"];
    let parameter_count = (real_rows + 13_392 + 1 + 64) * width + 32 * 32 + 3 * 32 + 1;
    assert_eq!(estimate["real_rows"], real_rows);
    assert_eq!(estimate["initial_marked_rows"], 1);
    assert_eq!(estimate["parameter_count"], parameter_count);
    let mut observed: BTreeSet<_> = warmup_rows.union(&first_measured_rows).copied().collect();
    let adamw_fraction =
        |observed: usize| ((real_rows - 1 - observed) * width) as f64 / parameter_count as f64;
    let first_adamw = adamw_fraction(observed.len());
    observed.extend(last_measured_rows);
    let last_adamw = adamw_fraction(observed.len());
    let adamw = &estimate["adamw_skippable_fraction"];
    close(adamw["first"].as_f64().unwrap(), first_adamw, 1e-12);
    close(adamw["last"].as_f64().unwrap(), last_adamw, 1e-12);
    close(
        adamw["mean"].as_f64().unwrap(),
        (first_adamw + last_adamw) / 2.0,
        1e-12,
    );
    let clear = &estimate["clear_skippable_fraction"];
    let first_clear = (real_rows - warmup_rows.len()) as f64 / real_rows as f64;
    let last_clear = (real_rows - first_measured_rows.len()) as f64 / real_rows as f64;
    close(clear["first"].as_f64().unwrap(), first_clear, 1e-12);
    close(clear["last"].as_f64().unwrap(), last_clear, 1e-12);
    close(
        clear["mean"].as_f64().unwrap(),
        (first_clear + last_clear) / 2.0,
        1e-12,
    );
}
