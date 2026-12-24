#![expect(
    unsafe_code,
    reason = "cudarcでNVRTCの共有ライブラリの有無を独立に調べ、勾配のCUDAカーネルをテストから直接起動する"
)]

use super::super::commands::{ATOL, RTOL};
use super::engine::{BackwardBuffers, ForwardBuffers, Targets};
use super::*;
use super::{
    engine::{Evaluator, memory_bytes},
    step::Step,
};
use crate::data::{Outcome, Sample};
use crate::nnue::{
    data::{BatchSlot, FeatureSet},
    gpu::HostRing,
    simple::{
        AdamW, Features, OptimizerConfig, Scale, backward, model::Uniform,
        reference::forward_validated,
    },
};
use minase_core::{Color, PieceCode, PieceKind, PositionBuilder, Square};

fn scale() -> Scale {
    Scale::new(1072.65).unwrap()
}
fn batch(n: usize) -> BatchSlot {
    let mut rng = Uniform(493);
    let mut records = Vec::new();
    for b in 0..n {
        let side = Color::ALL[b % 2];
        let mut squares: Vec<_> = Square::all().collect();
        for j in (1..squares.len()).rev() {
            let k = (((rng.next() + 1.0) / 2.0) * (j + 1) as f64) as usize;
            squares.swap(j, k);
        }
        let mut builder = PositionBuilder::new(side);
        for (j, &square) in squares[..[2, 3, 45, 90, 144][b % 5]].iter().enumerate() {
            let kinds = [
                PieceKind::Pawn,
                PieceKind::Rook,
                PieceKind::Lion,
                PieceKind::SilverGeneral,
                PieceKind::Bishop,
            ];
            let kind = if j < 2 {
                if b % 7 == 0 {
                    PieceKind::CrownPrince
                } else {
                    PieceKind::King
                }
            } else {
                kinds[(j + b) % kinds.len()]
            };
            let color = if j % 2 == 0 { side } else { side.opposite() };
            let piece = if kind == PieceKind::CrownPrince {
                PieceCode::new_promoted(color, kind).unwrap()
            } else {
                PieceCode::new(color, kind).unwrap()
            };
            builder.put(square, piece).unwrap();
        }
        let mut position = builder.finish().unwrap();
        if b % 2 == 0 {
            position.set_lion_capture(Some(squares[1])).unwrap();
        }
        records.push(
            Sample::from_position(
                &position,
                0,
                [Outcome::Loss, Outcome::Draw, Outcome::Win][b % 3],
                0,
                b as u16,
                minase::training::records::Origin::RandomSelfplay,
            )
            .unwrap(),
        );
    }
    BatchSlot::from_records(FeatureSet::HalfKpVm, &records, &vec![0.0; n], &vec![0; n]).unwrap()
}
fn weights() -> Parameters {
    let mut w = Parameters::initialize(19, 16).unwrap();
    let mut rng = Uniform(71);
    for p in Parameter::ALL {
        for v in &mut w[p] {
            *v += (rng.next()
                * if p == Parameter::FtWeights {
                    0.005
                } else {
                    0.1
                }) as f32;
        }
    }
    for v in &mut w[Parameter::FtBiases] {
        *v += 0.4;
    }
    w[Parameter::L1Biases][0] = -0.5;
    w[Parameter::L1Biases][1] = 1.5;
    w[Parameter::L2Biases][0] = -0.5;
    w[Parameter::L2Biases][1] = 1.5;
    w
}
fn close(name: &str, actual: f64, expected: f64) {
    assert!(
        actual.is_finite()
            && expected.is_finite()
            && (actual - expected).abs() <= ATOL + RTOL * expected.abs(),
        "{name}: GPU={actual:.15e}, CPU={expected:.15e}, abs={:.3e}",
        (actual - expected).abs()
    );
}
fn compare(a: &Parameters, b: &Parameters) {
    assert_eq!(a.width(), b.width());
    for p in Parameter::ALL {
        for (i, (&a, &b)) in a[p].iter().zip(&b[p]).enumerate() {
            if !a.is_finite() || !b.is_finite() || a.to_bits() != b.to_bits() {
                close(&format!("{}[{i}]", p.name()), f64::from(a), f64::from(b));
            }
        }
    }
}
fn bits(a: &Parameters, b: &Parameters) {
    for p in Parameter::ALL {
        assert_eq!(
            a[p].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            b[p].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "{p:?}"
        );
    }
}
use super::super::commands::forward_values;

#[test]
fn cuda_sources_match_the_available_nvrtc_environment() {
    // SAFETY: the independent loader probe only checks for the NVRTC shared library.
    let available = unsafe { cudarc::nvrtc::sys::is_culib_present() };
    let result = crate::nnue::gpu::device::compile_sources(&SOURCES, (8, 6));
    if available {
        result.expect("NVRTC is installed, so Simple CUDA sources must compile");
    } else {
        assert!(matches!(
            result,
            Err(InfrastructureError::CompilerUnavailable)
        ));
    }
}
#[test]
fn memory_16384_fits_budget_without_folded_weights_or_sparse_partials() {
    // From the phase 4b contract: W=[964224,256], V=[13392,256],
    // FT bias=256, L1=[32,512]+32, L2=[32,32]+32, L3=32+1.
    let params = (964224 + 13392) * 256 + 256 + 32 * 512 + 32 + 1024 + 32 + 32 + 1;
    assert_eq!(parameter_count(256), params);
    let ring = crate::nnue::gpu::ring::device_bytes(FeatureSet::HalfKpVm, 16384).unwrap();
    let forward = 4 * 16384 * 1153 + 8 * (128 * 7 + 7) + 4;
    let backward = 4 * 16384 * 577 + 8 * 128 * 17761;
    let real_rows = 964_224;
    let segments = real_rows + (2 * 145 * 16384 - real_rows) / 128;
    let row_state = real_rows * 5 + 4 * (segments + 1);
    let train = 16 * params + ring + forward + backward + row_state + 8 * 16384;
    let validation = 4 * params + ring + forward + 4 * 16384;
    assert_eq!(memory_bytes(256, 16384, true).unwrap(), train);
    assert_eq!(memory_bytes(256, 16384, false).unwrap(), validation);
    assert!(train as f64 <= 5.5 * 1073741824.0);
    println!("Simple H=256 B=16384: train={train}, validation={validation} bytes");
    println!(
        "train: {:?}, validation: {:?}",
        engine::memory(256, 16384, true).unwrap(),
        engine::memory(256, 16384, false).unwrap()
    );
    assert!(memory_bytes(256, 0, true).is_err());
    assert!(memory_bytes(256, crate::nnue::data::MAX_BATCH_SIZE + 1, true).is_err());
    assert!(memory_bytes(3, 16384, true).is_err());
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_forward_backward_validation_and_repeat_bits() {
    let device = Device::new(0).unwrap();
    let w = weights();
    let mut evaluator = Evaluator::new(device.clone(), &w, scale(), 4096).unwrap();
    let k = Kernels::new(&device).unwrap();
    let dw = upload(&device, &w).unwrap();
    let mut f = ForwardBuffers::new(&device, 4096, 16).unwrap();
    let marks = vec![false; SPEC.dimensions()];
    let mut d = BackwardBuffers::new(&device, 4096, 16, &marks).unwrap();
    let mut t = Targets::new(&device, 4096).unwrap();
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 4096).unwrap();
    let repeated = BatchSlot::from_evaluation_positions(
        FeatureSet::HalfKpVm,
        &vec![minase_core::Position::initial(); 257],
        Color::Black,
    )
    .unwrap();
    for batch in [batch(100), batch(4096), repeated, batch(129), batch(1)] {
        let n = batch.len();
        let targets: Vec<_> = (0..n).map(|i| (i % 11) as f32 / 10.0).collect();
        let features = Features::from_batch(&batch).unwrap();
        if n == 100 {
            assert_sparse_dense_and_different_king_buckets(&batch, &features);
        }
        let (loss, gradient) = backward(&w, scale(), &features, &targets).unwrap();
        let first = evaluator.evaluate(&batch, &targets).unwrap();
        let second = evaluator.evaluate(&batch, &targets).unwrap();
        assert_eq!(features.len(), n, "CPU features");
        assert_eq!(first.forward.len(), n, "first GPU evaluation");
        assert_eq!(second.forward.len(), n, "second GPU evaluation");
        close("loss", first.validation.loss_sum / n as f64, loss);
        assert_eq!(
            first.validation.loss_sum.to_bits(),
            second.validation.loss_sum.to_bits()
        );
        let statistics = evaluator.validate(&batch, &targets).unwrap();
        assert_eq!(statistics.loss_sum, first.validation.loss_sum);
        assert_eq!(statistics.sums, first.validation.sums);
        let cpu_stats = super::super::trainer::validation(&w, scale(), &batch, &targets).unwrap();
        for (key, expected) in cpu_stats.sums {
            close(&key, first.validation.sums[&key], expected);
            assert_eq!(
                first.validation.sums[&key].to_bits(),
                second.validation.sums[&key].to_bits()
            );
        }
        for ((a, b), feature) in first.forward.iter().zip(&second.forward).zip(&features) {
            let cpu = forward_validated(&w, feature);
            // Each view has one accumulator; their clipped outputs are concatenated.
            for result in [a, b, &cpu] {
                assert_eq!(result.a.each_ref().map(Vec::len), [16, 16]);
                assert_eq!(result.x.len(), 32);
            }
            for ((a, b), c) in forward_values(a)
                .into_iter()
                .zip(forward_values(b))
                .zip(forward_values(&cpu))
            {
                close("forward", a, c);
                assert_eq!(a.to_bits(), b.to_bits());
            }
        }
        let mut previous = None;
        for _ in 0..2 {
            t.upload(&device, &targets).unwrap();
            let ticket = ring.upload(&batch).unwrap();
            let input = ring.input(&ticket).unwrap();
            f.launch(&device, &k, &dw, input, &t.values, scale())
                .unwrap();
            d.launch(&device, &k, (&dw, scale()), input, &t.values, &mut f)
                .unwrap();
            ring.finish(ticket).unwrap();
            check_status(&device, &f.nonfinite).unwrap();
            let actual = download(&device, &d.gradients, 16).unwrap();
            compare(&actual, &gradient);
            if let Some(previous) = previous {
                bits(&actual, &previous);
            }
            previous = Some(actual);
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_one_three_updates_reproducibility_and_snapshot_resume() {
    let device = Device::new(0).unwrap();
    for n in [100, 4096] {
        let batch = batch(n);
        let features = Features::from_batch(&batch).unwrap();
        let values: Vec<_> = (0..n).map(|i| (i % 11) as f32 / 10.0).collect();
        let mut w = weights();
        // Saturation/clipping for both groups, with both signs. Preserve enough
        // unsaturated units to exercise every downstream derivative.
        for p in Parameter::ALL {
            if let Some(limit) = p.limit() {
                w[p][0] = limit + 0.01;
                w[p][1] = -limit - 0.01;
                w[p][2] = limit;
                w[p][3] = -limit;
                w[p][4] = limit - 0.01;
                w[p][5] = -limit + 0.01;
            }
        }
        let mut optimizer = AdamW::new(
            OptimizerConfig {
                ft: crate::nn::AdamWGroup {
                    lr: 0.002,
                    weight_decay: 0.1,
                },
                head: crate::nn::AdamWGroup {
                    lr: 0.004,
                    weight_decay: 0.2,
                },
            },
            16,
        )
        .unwrap();
        let mut gpu = Step::new(device.clone(), &w, &optimizer, None, scale(), n).unwrap();
        let mut repeat = Step::new(device.clone(), &w, &optimizer, None, scale(), n).unwrap();
        let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, n).unwrap();
        let mut repeated_ring = HostRing::new(&device, FeatureSet::HalfKpVm, n).unwrap();
        let mut resumed = None;
        for iteration in 1..=3 {
            let (loss, g) = backward(&w, scale(), &features, &values).unwrap();
            optimizer.update(&mut w, &g, 0.7).unwrap();
            let ticket = ring.upload(&batch).unwrap();
            let actual = gpu
                .enqueue(&mut ring, &ticket, &values, 0.7)
                .unwrap()
                .collect()
                .unwrap();
            close("update loss", actual.loss, loss);
            compare(&gpu.gradients().unwrap(), &g);
            assert_eq!(actual.step, iteration);
            let ticket = repeated_ring.upload(&batch).unwrap();
            repeat
                .enqueue(&mut repeated_ring, &ticket, &values, 0.7)
                .unwrap()
                .collect()
                .unwrap();
            let (gw, go, marks) = gpu.snapshot().unwrap();
            assert_eq!(gpu.weights().unwrap(), gw);
            let (rw, ro, _) = repeat.snapshot().unwrap();
            compare(&gw, &w);
            compare(&go.m, &optimizer.m);
            compare(&go.v, &optimizer.v);
            assert_eq!(go.step, optimizer.step);
            bits(&gw, &rw);
            bits(&go.m, &ro.m);
            bits(&go.v, &ro.v);
            if let Some(ref mut resumed) = resumed {
                let (state, resumed_ring): &mut (Step, HostRing) = resumed;
                let ticket = resumed_ring.upload(&batch).unwrap();
                state
                    .enqueue(resumed_ring, &ticket, &values, 0.7)
                    .unwrap()
                    .collect()
                    .unwrap();
                let (sw, so, _) = state.snapshot().unwrap();
                bits(&gw, &sw);
                bits(&go.m, &so.m);
                bits(&go.v, &so.v);
                assert_eq!(so.step, go.step);
            }
            if iteration == 1 {
                resumed = Some((
                    Step::new(device.clone(), &gw, &go, Some(&marks), scale(), n).unwrap(),
                    HostRing::new(&device, FeatureSet::HalfKpVm, n).unwrap(),
                ));
            }
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_asynchronous_results_reject_reuse_and_nonfinite_snapshot() {
    let device = Device::new(0).unwrap();
    let batch = batch(100);
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 100).unwrap();
    let w = weights();
    let opt = AdamW::new(OptimizerConfig::default(), 16).unwrap();
    let mut gpu = Step::new(device.clone(), &w, &opt, None, scale(), 100).unwrap();
    let values = vec![0.25; 100];
    let first_ticket = ring.upload(&batch).unwrap();
    for multiplier in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::from_bits(1)] {
        // The smallest positive value underflows when multiplied by lr.
        assert!(
            gpu.enqueue(&mut ring, &first_ticket, &values, multiplier)
                .is_err()
        );
        assert_eq!(gpu.step(), 0);
    }
    let first = gpu.enqueue(&mut ring, &first_ticket, &values, 1.0).unwrap();
    let ticket = ring.upload(&batch).unwrap();
    let second = gpu.enqueue(&mut ring, &ticket, &values, 1.0).unwrap();
    let third_ticket = ring.upload(&batch).unwrap();
    assert!(gpu.enqueue(&mut ring, &third_ticket, &values, 1.0).is_err());
    assert_eq!(first.collect().unwrap().step, 1);
    let third = gpu.enqueue(&mut ring, &third_ticket, &values, 1.0).unwrap();
    assert_eq!(second.collect().unwrap().step, 2);
    assert_eq!(third.collect().unwrap().step, 3);
    assert_eq!(gpu.snapshot().unwrap().1.step, 3);
    let mut bad = w;
    bad[Parameter::L1Weights].fill(f32::MAX);
    let mut gpu = Step::new(device, &bad, &opt, None, scale(), 100).unwrap();
    let ticket = ring.upload(&batch).unwrap();
    let result = gpu.enqueue(&mut ring, &ticket, &values, 1.0).unwrap();
    assert!(gpu.weights().is_err());
    assert!(gpu.snapshot().is_err());
    assert!(result.collect().is_err());
    assert!(gpu.weights().is_err());
    assert!(gpu.snapshot().is_err());
}

fn assert_sparse_dense_and_different_king_buckets(b: &BatchSlot, features: &[Features]) {
    assert_eq!(features.len(), b.len());
    assert!(
        features
            .iter()
            .any(|f| f.views().iter().any(|v| v.len() == 145))
    );
    assert!(
        features
            .iter()
            .any(|f| f.views().iter().any(|v| v.is_empty()))
    );
    let buckets: std::collections::BTreeSet<_> = b
        .features()
        .iter()
        .filter(|&&r| r != u32::MAX)
        .map(|&r| r as usize / SPEC.piece_inputs())
        .collect();
    assert!(buckets.len() > 1);
    assert!(
        b.features()
            .iter()
            .any(|&r| r != u32::MAX && r as usize % SPEC.piece_inputs() >= 13248)
    );
    assert!(b.features().contains(&u32::MAX));
    assert!(b.first_layer_inverse().entries().len() > 128);
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_activation_derivatives_at_zero_and_one_match_reference() {
    let device = Device::new(0).unwrap();
    let batch = batch(129);
    let targets = vec![0.25; batch.len()];
    for boundary in [
        Parameter::FtBiases,
        Parameter::L1Biases,
        Parameter::L2Biases,
    ] {
        let mut w = Parameters::zeros(16).unwrap();
        let desired = |p, j: usize| {
            if p == boundary {
                [0.0, 1.0, 0.5][j % 3]
            } else {
                0.5
            }
        };
        for (j, bias) in w[Parameter::FtBiases][..16].iter_mut().enumerate() {
            *bias = desired(Parameter::FtBiases, j);
        }
        // Binary-exact compensation keeps the chosen layer at 0, 1 or 0.5,
        // while all other layers remain interior with nonzero downstream slopes.
        for k in 0..32 {
            w[Parameter::L1Weights][k * 32 + k % 16] = 0.125;
            w[Parameter::L1Biases][k] =
                desired(Parameter::L1Biases, k) - 0.125 * desired(Parameter::FtBiases, k % 16);
            w[Parameter::L2Weights][k * 32 + k] = 0.125;
            w[Parameter::L2Biases][k] =
                desired(Parameter::L2Biases, k) - 0.125 * desired(Parameter::L1Biases, k);
        }
        w[Parameter::L3Weights].fill(0.01);
        let features = Features::from_batch(&batch).unwrap();
        let (_, expected) = backward(&w, scale(), &features, &targets).unwrap();
        let opt = AdamW::new(OptimizerConfig::default(), 16).unwrap();
        let mut gpu = Step::new(device.clone(), &w, &opt, None, scale(), batch.len()).unwrap();
        let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, batch.len()).unwrap();
        let ticket = ring.upload(&batch).unwrap();
        gpu.enqueue(&mut ring, &ticket, &targets, 1.0)
            .unwrap()
            .collect()
            .unwrap();
        let actual = gpu.gradients().unwrap();
        compare(&actual, &expected);
        for (j, value) in actual[boundary].iter().enumerate() {
            if j % 3 < 2 {
                assert_eq!(*value, 0.0, "{boundary:?}[{j}] boundary derivative");
            } else {
                assert_ne!(*value, 0.0, "{boundary:?}[{j}] interior derivative");
            }
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU with at least 5.5 GiB free and NVRTC"]
fn gpu_width256_batch16384_memory_and_update() {
    let device = Device::new(0).unwrap();
    let w = Parameters::initialize(71, 256).unwrap();
    let opt = AdamW::new(OptimizerConfig::default(), 256).unwrap();
    device.compute.synchronize().unwrap();
    let before = device.memory_info().unwrap().0;
    let mut step = Step::new(device.clone(), &w, &opt, None, scale(), 16384).unwrap();
    drop(w);
    drop(opt);
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 16384).unwrap();
    let batch = batch(16384);
    let targets = vec![0.25; batch.len()];
    let ticket = ring.upload(&batch).unwrap();
    let update = step
        .enqueue(&mut ring, &ticket, &targets, 1.0)
        .unwrap()
        .collect()
        .unwrap();
    assert_eq!(update.step, 1);
    assert!(update.loss.is_finite());
    let after = device.memory_info().unwrap().0;
    let bytes = step.device_bytes().unwrap();
    assert!(bytes as f64 <= 5.5 * 1073741824.0);
    println!(
        "Simple H=256 B=16384: payload={bytes}, device usage increment={} bytes",
        before as i128 - after as i128
    );
    println!(
        "training={:?}; validation={:?}",
        engine::memory(256, 16384, true).unwrap(),
        engine::memory(256, 16384, false).unwrap()
    );
    // Forward-only validation uses the same weights without a host snapshot.
    let v = step.validate(&mut ring, &batch, &targets).unwrap();
    assert!(v.loss_sum.is_finite());
    assert_eq!(step.step(), 1);
}

// The specified gradient is the sum of per-position products. Binary-exact
// factors give an independent analytic oracle; cancellation detects f32 sums.
#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_head_tiles_preserve_f64_sums_and_partial_boundaries() {
    use cudarc::driver::PushKernelArg;
    let device = Device::new(0).unwrap();
    let kernels = Kernels::new(&device).unwrap();
    for (h, n) in [(16, 1), (48, 129), (256, 257), (16, 16385)] {
        let mut f = vec![0.0_f32; n * forward_len(h)];
        let mut d = vec![0.0_f32; n * backward_len(h)];
        let mut sum = 0.0_f64;
        for b in 0..n {
            let factor = [16777216.0_f32, 1.0, -16777216.0][b % 3];
            sum += f64::from(factor);
            let f = &mut f[b * forward_len(h)..(b + 1) * forward_len(h)];
            let d = &mut d[b * backward_len(h)..(b + 1) * backward_len(h)];
            for j in 0..2 * h {
                f[2 * h + j] = (j + 1) as f32 / 1024.0;
                d[j] = factor * (j + 1) as f32 / 1024.0;
            }
            for j in 0..32 {
                f[4 * h + 32 + j] = (j + 1) as f32 / 64.0;
                f[4 * h + 96 + j] = (j + 1) as f32 / 128.0;
                d[2 * h + j] = factor * (j + 1) as f32 / 32.0;
                d[2 * h + 32 + j] = factor * (j + 1) as f32 / 64.0;
            }
            d[2 * h + 64] = factor / 128.0;
        }
        let f = device.compute.clone_htod(&f).unwrap();
        let d = device.compute.clone_htod(&d).unwrap();
        let blocks = n.div_ceil(128) as u32;
        let columns = head_len(h) as u32;
        let mut partials = device
            .compute
            .alloc_zeros::<f64>(blocks as usize * head_len(h))
            .unwrap();
        let mut gradients = device.compute.alloc_zeros::<f32>(head_len(h)).unwrap();
        let mut status = device.compute.alloc_zeros::<u32>(1).unwrap();
        let width = h as u32;
        let mut args = device.compute.launch_builder(&kernels.head_partials);
        let count = n as u32;
        args.arg(&f)
            .arg(&d)
            .arg(&mut partials)
            .arg(&count)
            .arg(&width)
            .arg(&columns);
        // SAFETY: buffers cover n positions and ceil(n/128) head partials;
        // the final column tile and position block are masked by the kernel.
        unsafe {
            args.launch(grid(head_len(h).div_ceil(32), blocks as usize).unwrap())
                .unwrap();
        }
        let mut args = device.compute.launch_builder(&kernels.head_reduce);
        // No feature rows are needed to test head reduction: R=K=0 makes
        // Layout.ftb=0, so the entire writable region is exactly head_len(h).
        let zero = 0_u32;
        args.arg(&partials)
            .arg(&mut gradients)
            .arg(&blocks)
            .arg(&width)
            .arg(&zero)
            .arg(&zero)
            .arg(&columns)
            .arg(&mut status);
        // SAFETY: the zero-row layout places the head at offset 0, within
        // gradients. All partials were initialized on the same compute stream.
        unsafe {
            args.launch(grid(head_len(h).div_ceil(32), 1).unwrap())
                .unwrap();
        }
        check_status(&device, &status).unwrap();
        let actual = device.compute.clone_dtoh(&gradients).unwrap();
        let mut c = 0;
        for p in Parameter::ALL.into_iter().skip(2) {
            for j in 0..p.count(h) {
                let coefficient = match p {
                    Parameter::FtBiases => (2 * j + h + 2) as f64 / 1024.0,
                    Parameter::L1Weights => {
                        ((j / (2 * h) + 1) * (j % (2 * h) + 1)) as f64 / 32768.0
                    }
                    Parameter::L1Biases => (j + 1) as f64 / 32.0,
                    Parameter::L2Weights => ((j / 32 + 1) * (j % 32 + 1)) as f64 / 4096.0,
                    Parameter::L2Biases => (j + 1) as f64 / 64.0,
                    Parameter::L3Weights => (j + 1) as f64 / 16384.0,
                    Parameter::L3Bias => 1.0 / 128.0,
                    _ => unreachable!(),
                };
                assert_eq!(
                    actual[c],
                    (sum * coefficient) as f32,
                    "h={h}, n={n}, {p:?}[{j}]"
                );
                c += 1;
            }
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_virtual_reduce_skips_unwritten_rows_and_preserves_bucket_order() {
    use cudarc::driver::PushKernelArg;

    let device = Device::new(0).unwrap();
    let kernels = Kernels::new(&device).unwrap();
    let stream = &device.compute;
    let (h, k, buckets) = (130, 2, 72);
    let rows = buckets * k;
    let big = (1_u64 << 60) as f32;
    let mid = (1_u32 << 24) as f32;
    let residual = |j: usize| (j + 1) as f32 / 256.0;
    // Poison unwritten real rows and both output rows. The second virtual row
    // has no inputs, but still must be overwritten with positive zeros.
    let mut values = vec![f32::NAN; (rows + k) * h];
    let mut starts = vec![0_u32; rows + 1];
    for (bucket, term) in [(0, big), (31, 1.0), (32, -big), (63, mid), (71, -mid)] {
        let row = bucket * k;
        values[row * h..(row + 1) * h].fill(term);
        starts[row + 1] = 1;
    }
    let row = 64 * k;
    for (j, value) in values[row * h..(row + 1) * h].iter_mut().enumerate() {
        *value = residual(j);
    }
    starts[row + 1] = 1;
    for row in 0..rows {
        starts[row + 1] += starts[row];
    }

    let starts = stream.clone_htod(&starts).unwrap();
    let mut gradients = stream.clone_htod(&values).unwrap();
    let mut status = stream.alloc_zeros::<u32>(1).unwrap();
    let (width, real_rows, virtual_rows) = (h as u32, rows as u32, k as u32);
    let mut args = stream.launch_builder(&kernels.virtual_reduce);
    args.arg(&starts)
        .arg(&mut gradients)
        .arg(&width)
        .arg(&real_rows)
        .arg(&virtual_rows)
        .arg(&mut status);
    // SAFETY: the starts cover all real rows and the gradients have (rows+k)*h
    // values. Each 128-thread block owns one virtual row and masks padded lanes.
    unsafe {
        args.launch(grid(k, 1).unwrap()).unwrap();
    }
    check_status(&device, &status).unwrap();
    let actual = stream.clone_dtoh(&gradients).unwrap();
    let (nonempty, empty) = actual[rows * h..].split_at(h);
    for (j, (&sum, &zero)) in nonempty.iter().zip(empty).enumerate() {
        // The first 1 is lost after adding 2^60. The residual is retained
        // after adding 2^24 in f64 but would be lost in f32.
        assert_eq!(sum.to_bits(), residual(j).to_bits(), "column {j}");
        assert_eq!(zero.to_bits(), 0, "empty virtual row, column {j}");
    }
}

// Changing both anchor buckets, with the piece and mirror orientation fixed,
// changes the real rows without changing the shared virtual rows.
fn shifted_anchor_batch(rank: u8, n: usize) -> BatchSlot {
    use minase_core::{
        Color::{Black, White},
        PieceKind::{King, Pawn},
        test_util::{position, sq},
    };
    let pieces = [
        (sq(8, rank), Black, King),
        (sq(8, 11 - rank), White, King),
        (sq(2, 5), Black, Pawn),
    ];
    let count = if rank == 3 { 2 } else { 3 };
    let positions = vec![position(Black, &pieces[..count]); n];
    BatchSlot::from_evaluation_positions(FeatureSet::HalfKpVm, &positions, Black).unwrap()
}

fn sparse_model() -> Parameters {
    let mut w = Parameters::zeros(2).unwrap();
    w[Parameter::FtWeights][0] = -0.0;
    w[Parameter::FtWeights][1] = f32::from_bits(1);
    w[Parameter::FtBiases].fill(0.25);
    w[Parameter::L1Weights].fill(0.015625);
    w[Parameter::L1Biases].fill(0.125);
    w[Parameter::L2Weights].fill(0.03125);
    w[Parameter::L2Biases].fill(0.125);
    w[Parameter::L3Weights].fill(0.0625);
    w
}

fn update(
    step: &mut Step,
    ring: &mut HostRing,
    batch: &BatchSlot,
    values: &[f32],
) -> super::step::StepMetrics {
    let ticket = ring.upload(batch).unwrap();
    step.enqueue(ring, &ticket, values, 1.0)
        .unwrap()
        .collect()
        .unwrap()
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_sparse_reduce_rounds_each_range_before_the_f64_tree() {
    use crate::nnue::data::{PackedOccurrence, SENTINEL};
    use cudarc::driver::PushKernelArg;

    let device = Device::new(0).unwrap();
    let kernels = Kernels::new(&device).unwrap();
    let stream = &device.compute;
    let (h, n) = (34, 129);
    let stride = backward_len(h);
    let mut backward = vec![0.0_f32; n * stride];
    let term = |j: usize| (j + 1) as f32 / 128.0;
    for j in 0..h {
        if j.is_multiple_of(2) {
            let big = (1_u32 << 24) as f32;
            // With 33 occurrences per range, partials are (big, -big, 1, 0).
            // Range 0 loses its 1 in f32; the tree must retain range 2's 1.
            backward[j] = big;
            backward[stride + j] = 1.0;
            backward[33 * stride + j] = -big;
            backward[66 * stride + j] = 1.0;
        } else {
            let big = (1_u64 << 60) as f32;
            // Position 32 still belongs to range 0 and loses its small term.
            // The (2, 1) tree then cancels the large terms and retains 3 * term.
            backward[j] = big;
            backward[32 * stride + j] = term(j);
            backward[33 * stride + j] = term(j);
            backward[66 * stride + j] = -big;
            backward[128 * stride + j] = 2.0 * term(j);
        }
    }

    let entries: Vec<_> = (0..n)
        .map(|b| PackedOccurrence::new(b, 0, 0, false).unwrap().word())
        .collect();
    let starts = stream.clone_htod(&[0_u32, 2]).unwrap();
    let offsets = stream.clone_htod(&[0_u32, 128, n as u32]).unwrap();
    let entries = stream.clone_htod(&entries).unwrap();
    let features = stream.clone_htod(&[0_u32, SENTINEL].repeat(n)).unwrap();
    let backward = stream.clone_htod(&backward).unwrap();
    let mut gradients = stream.alloc_zeros::<f32>(h).unwrap();
    let mut written_rows = stream.alloc_zeros::<u32>(2).unwrap();
    let mut update_marks = stream.alloc_zeros::<bool>(1).unwrap();
    let mut update_rows = stream.alloc_zeros::<u32>(1).unwrap();
    let mut update_count = stream.alloc_zeros::<u32>(1).unwrap();
    let mut status = stream.alloc_zeros::<u32>(1).unwrap();
    let (width, columns) = (h as u32, 1_u32);
    let mut args = stream.launch_builder(&kernels.sparse_reduce);
    args.arg(&starts)
        .arg(&offsets)
        .arg(&entries)
        .arg(&features)
        .arg(&backward)
        .arg(&mut gradients)
        .arg(&mut written_rows)
        .arg(&mut update_marks)
        .arg(&mut update_rows)
        .arg(&mut update_count)
        .arg(&width)
        .arg(&columns)
        .arg(&mut status);
    // SAFETY: both segments identify row 0 through valid occurrences. Buffers
    // cover one real row, two segments, and 129 positions; padded lanes do not load.
    unsafe {
        args.launch(grid(2, 1).unwrap()).unwrap();
    }
    check_status(&device, &status).unwrap();
    let actual = stream.clone_dtoh(&gradients).unwrap();
    for (j, value) in actual.into_iter().enumerate() {
        let expected = if j.is_multiple_of(2) {
            1.0
        } else {
            3.0 * term(j)
        };
        assert_eq!(value.to_bits(), expected.to_bits(), "column {j}");
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_sparse_updates_clear_disappearing_rows_and_match_cpu() {
    let device = Device::new(0).unwrap();
    let mut w = sparse_model();
    let width = w.width();
    let real = Parameter::FtWeights;
    let clipped = 1;
    w[real][clipped * width] = 1.0;
    let original = w[real].to_vec();
    let mut opt = AdamW::new(OptimizerConfig::default(), width).unwrap();
    let mut step = Step::new(device.clone(), &w, &opt, None, scale(), 129).unwrap();
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 129).unwrap();
    let values = [0.75; 129];
    let mut shared_rows = None;
    let mut seen = vec![false; SPEC.dimensions()];
    let mut present = seen.clone();
    // The first batch includes a follower segment; the middle batch has no
    // segments at all. The four nonempty batches share virtual rows.
    let layouts = [(1, 129), (2, 3), (3, 1), (4, 2), (5, 1)];
    let batches = layouts.map(|(rank, n)| shifted_anchor_batch(rank, n));
    for (index, batch) in batches.iter().enumerate() {
        let targets = &values[..batch.len()];
        let features = Features::from_batch(batch).unwrap();
        present.fill(false);
        for &r in features.iter().flat_map(|f| f.views()).flatten() {
            present[r] = true;
        }
        if index != 2 {
            let views = features[0].views();
            let virtual_rows = views.each_ref().map(|rows| rows[0] % SPEC.piece_inputs());
            assert_eq!(*shared_rows.get_or_insert(virtual_rows), virtual_rows);
        }
        let (loss, gradients) = backward(&w, scale(), &features, targets).unwrap();
        opt.update(&mut w, &gradients, 1.0).unwrap();
        let metrics = update(&mut step, &mut ring, batch, targets);
        close("update loss", metrics.loss, loss);
        assert_eq!(metrics.step, opt.step);

        let actual = step.gradients().unwrap();
        let (weights, adam, marks) = step.snapshot().unwrap();
        compare(&actual, &gradients);
        compare(&weights, &w);
        compare(&adam.m, &opt.m);
        compare(&adam.v, &opt.v);
        let mut nonzero = false;
        for (row, (&present, seen)) in present.iter().zip(&mut seen).enumerate() {
            let elements = row * width..(row + 1) * width;
            let g = &actual[real][elements.clone()];
            if present {
                assert!(!*seen && row != clipped, "fixture repeats real row {row}");
                *seen = true;
                nonzero |= g.iter().any(|&g| g != 0.0);
            } else {
                assert!(g.iter().all(|g| g.to_bits() == 0), "gradient row {row}");
            }
            assert_eq!(marks[row], *seen || row == clipped);
            if !marks[row] {
                for j in elements {
                    assert_eq!(weights[real][j].to_bits(), original[j].to_bits());
                    assert_eq!(adam.m[real][j].to_bits(), 0);
                    assert_eq!(adam.v[real][j].to_bits(), 0);
                }
            }
        }
        assert_eq!(nonzero, index != 2);
        assert_eq!(weights[real][clipped * width], 112.0_f32 / 127.0);
        if index == 0 {
            // Reuse both input slots before clearing the first batch's rows.
            for next in &batches[1..3] {
                step.validate(&mut ring, next, &values[..next.len()])
                    .unwrap();
            }
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_marked_and_legacy_snapshots_resume_with_identical_bits() {
    let device = Device::new(0).unwrap();
    let w = sparse_model();
    let opt = AdamW::new(OptimizerConfig::default(), w.width()).unwrap();
    let mut marks = vec![false; SPEC.dimensions()];
    marks[0] = true; // Historical mark with zero moments, absent from all these batches.
    let mut full = Step::new(device.clone(), &w, &opt, Some(&marks), scale(), 2).unwrap();
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 2).unwrap();
    update(
        &mut full,
        &mut ring,
        &shifted_anchor_batch(1, 2),
        &[0.75; 2],
    );
    let (w, opt, marks) = full.snapshot().unwrap();
    let mut marked = Step::new(device.clone(), &w, &opt, Some(&marks), scale(), 2).unwrap();
    let mut legacy = Step::new(device.clone(), &w, &opt, None, scale(), 2).unwrap();

    for rank in 2..=5 {
        let batch = shifted_anchor_batch(rank, 2);
        let values = [0.75; 2];
        let expected = update(&mut full, &mut ring, &batch, &values);
        let gradients = full.gradients().unwrap();
        let (w, opt, _) = full.snapshot().unwrap();
        for (step, saved_mark) in [(&mut marked, true), (&mut legacy, false)] {
            let actual = update(step, &mut ring, &batch, &values);
            assert_eq!(actual.loss.to_bits(), expected.loss.to_bits());
            assert_eq!(actual.step, expected.step);
            bits(&step.gradients().unwrap(), &gradients);
            let (actual_w, actual_opt, marks) = step.snapshot().unwrap();
            bits(&actual_w, &w);
            bits(&actual_opt.m, &opt.m);
            bits(&actual_opt.v, &opt.v);
            assert_eq!(marks[0], saved_mark);
        }
    }
}

#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_positive_ft_decay_updates_unmarked_absent_rows() {
    let device = Device::new(0).unwrap();
    let mut w = sparse_model();
    let real = Parameter::FtWeights;
    w[real][0] = 0.5;
    let config = OptimizerConfig {
        ft: crate::nn::AdamWGroup {
            lr: 0.25,
            weight_decay: 1.0,
        },
        ..OptimizerConfig::default()
    };
    let opt = AdamW::new(config, w.width()).unwrap();
    let mut step = Step::new(device.clone(), &w, &opt, None, scale(), 1).unwrap();
    let mut ring = HostRing::new(&device, FeatureSet::HalfKpVm, 1).unwrap();
    let batch = shifted_anchor_batch(1, 1);
    assert!(!batch.features().contains(&0));
    update(&mut step, &mut ring, &batch, &[0.75]);

    let (weights, adam, marks) = step.snapshot().unwrap();
    assert!(!marks[0]);
    assert_eq!(weights[real][0].to_bits(), 0.375_f32.to_bits());
    assert_eq!(adam.m[real][0].to_bits(), 0);
    assert_eq!(adam.v[real][0].to_bits(), 0);
}
