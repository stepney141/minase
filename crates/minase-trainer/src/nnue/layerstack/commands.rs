//! LayerStackのCPU/CUDA一致検査と更新時間の計測。
use super::{
    gpu::{engine::Evaluator, step::Step},
    *,
};
use crate::nnue::{
    data::{FeatureSet, synthetic::synthetic_batch},
    gpu::{ATOL, Device, Equivalence, HostRing, RTOL},
    options::{DeviceKind, TrainingOptions},
    train,
};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, clap::Args)]
/// CPU/CUDA一致検査の条件。
pub struct CheckArgs {
    #[arg(long)]
    /// 1バッチの局面数。
    pub batch: usize,
    #[arg(long)]
    /// 初期化と合成局面の乱数シード。
    pub seed: u64,
    #[arg(long)]
    /// 教師の勝率尺度、cp/ロジット。
    pub teacher_cp_per_logit: f64,
    #[command(flatten)]
    /// 学習率、重み減衰と教師の混合比。
    pub training: TrainingOptions,
}
#[derive(clap::Args)]
/// 更新時間の計測条件。
pub struct BenchArgs {
    #[command(flatten)]
    /// 合成入力と最適化器の条件。
    pub check: CheckArgs,
    #[arg(long, value_enum, default_value_t = DeviceKind::Cuda)]
    /// 計測する実行デバイス。
    pub device: DeviceKind,
    #[arg(long, default_value_t = 10)]
    /// 計測する更新数。
    pub steps: usize,
    #[arg(long)]
    /// CPUの入力供給の並列度。
    pub threads: Option<usize>,
    /// バッチ供給の計測に使うMNSDファイル。
    #[arg(long, required = true, num_args = 1..)]
    pub data: Vec<PathBuf>,
    /// 前進、後退、最適化と転送の時間内訳を出力する。
    #[arg(long)]
    pub profile: bool,
}
/// 前進、検証、連続更新の重みと両モーメントを照合する。
pub fn check(args: CheckArgs) -> train::Result<Value> {
    args.training.validate()?;
    let scale = Scale::new(args.teacher_cp_per_logit)?;
    let batch = synthetic_batch(FeatureSet::A, args.batch, args.seed)?;
    let features = Features::from_batch(&batch)?;
    let targets = crate::nnue::data::build_targets(
        &batch,
        &[scale.teacher(); 3],
        &[args.training.lambda; 3],
    )?;
    let mut weights = Parameters::initialize(args.seed, scale);
    let mut optimizer = AdamW::new(args.training.optimizer())?;
    let device = Device::new(0)?;
    let mut evaluator = Evaluator::new(device.clone(), &weights, scale, args.batch)?;
    let validation_device_bytes = evaluator.device_bytes()?;
    let actual = evaluator.evaluate(&batch, &targets)?;
    let mut report = Equivalence::default();
    for (feature, actual) in features.iter().zip(&actual.forward) {
        let expected = forward(&weights, feature)?;
        for (actual, expected) in forward_values(actual)
            .into_iter()
            .zip(forward_values(&expected))
        {
            report.compare(actual, expected)?;
        }
    }
    let (expected, lower, upper) = super::trainer::validation(&weights, scale, &batch, &targets)?;
    for (actual, expected) in actual
        .validation
        .sums()
        .into_iter()
        .chain([actual.square_lower as f64, actual.square_upper as f64])
        .zip(
            expected
                .sums()
                .into_iter()
                .chain([lower as f64, upper as f64]),
        )
    {
        report.compare(actual, expected)?;
    }
    drop(evaluator);
    let mut step = Step::new(device.clone(), &weights, &optimizer, scale, args.batch)?;
    let mut ring = HostRing::new(&device, FeatureSet::A, args.batch)?;
    for _ in 0..3 {
        let (loss, gradients) = backward(&weights, scale, &features, &targets)?;
        optimizer.update(&mut weights, &gradients, 1.0)?;
        let ticket = ring.upload(&batch)?;
        let actual = step.enqueue(&mut ring, &ticket, &targets, 1.0)?.collect()?;
        report.compare(actual.loss, loss)?;
        if actual.step != optimizer.step {
            return Err(train::Error::Invalid("CPU/CUDA update count differs").into());
        }
        let gpu_gradients = step.gradients()?;
        for p in Parameter::ALL {
            for (&a, &e) in gpu_gradients[p].iter().zip(&gradients[p]) {
                report.compare(f64::from(a), f64::from(e))?;
            }
        }
        let (gpu, adam) = step.snapshot()?;
        for (gpu, cpu) in [
            (&gpu, &weights),
            (&adam.m, &optimizer.m),
            (&adam.v, &optimizer.v),
        ] {
            for p in Parameter::ALL {
                for (&a, &e) in gpu[p].iter().zip(&cpu[p]) {
                    report.compare(f64::from(a), f64::from(e))?;
                }
            }
        }
    }
    Ok(
        json!({"device": device.name(), "validation_device_bytes": validation_device_bytes, "comparisons": report.comparisons, "max_absolute_error": report.max_absolute, "max_relative_error": report.max_relative, "atol": ATOL, "rtol": RTOL}),
    )
}
fn forward_values(f: &Forward) -> Vec<f64> {
    f.a.iter()
        .flatten()
        .chain(&f.p)
        .chain(&f.y)
        .chain(&f.z)
        .chain(&f.u)
        .copied()
        .chain([f.n, f.psqt[0], f.psqt[1], f.output])
        .collect()
}
/// 実データを供給して更新時間を測る。
pub fn bench(args: BenchArgs) -> train::Result<Value> {
    super::bench::run(args)
}

#[cfg(test)]
mod tests {
    fn assert_equivalence_report(report: &serde_json::Value, comparisons: usize) {
        assert_eq!(report["comparisons"], comparisons);
        assert_eq!(report["atol"], 1e-6);
        assert_eq!(report["rtol"], 1e-5);
        assert!(!report["device"].as_str().unwrap().is_empty());
        assert!(report["validation_device_bytes"].as_u64().unwrap() > 0);
        for field in ["max_absolute_error", "max_relative_error"] {
            let value = report[field].as_f64().unwrap();
            assert!(value.is_finite() && value >= 0.0, "{field}: {value}");
        }
    }

    #[test]
    #[ignore = "requires a CUDA GPU"]
    fn gpu_check_equivalence_reports_compared_forward_validation_and_updates() {
        let batch = 129;
        let report = super::check(super::CheckArgs {
            batch,
            seed: 71,
            teacher_cp_per_logit: 1072.65,
            training: crate::nnue::options::TrainingOptions::new(0.75),
        })
        .unwrap();
        // Per position: two 256-component accumulators, 256 products,
        // 16 L1, 30 activations, 32 L2, and four output contributions.
        let forward = 2 * 256 + 256 + 16 + 30 + 32 + 4;
        let parameters = 6_841 * 257 + 128 + 2 * 16 * (256 + 1) + 32 * (30 + 2) + 1;
        let validation = 12 + 2;
        assert_equivalence_report(
            &report,
            batch * forward + validation + 3 * (1 + 4 * parameters),
        );
    }
}
