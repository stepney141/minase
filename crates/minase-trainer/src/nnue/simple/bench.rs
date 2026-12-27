use super::{
    commands::BenchArgs,
    gpu::{engine::Memory, step::Step},
    *,
};
use crate::{
    data::Dataset,
    nnue::{
        bench::{Measurements, ReportInfo, Timing, aggregate, measure_interval},
        data::{BatchSlot, FeatureSet, MAX_BATCH_SIZE},
        gpu::{Device, HostRing},
        options::{self, DeviceKind},
        train::{self, supply::Build},
    },
};
use serde_json::{Value, json};
use std::{num::NonZeroUsize, time::Instant};

// Benchmarking measures batch construction separately from device updates.
enum Execution {
    Cpu {
        weights: Box<Parameters>,
        optimizer: Box<AdamW>,
        scale: Scale,
    },
    Cuda {
        step: Box<Step>,
        ring: Box<HostRing>,
    },
}
impl Execution {
    fn update(
        &mut self,
        batch: &BatchSlot,
        targets: &[f32],
        now: &impl Fn() -> Instant,
    ) -> train::Result<Timing> {
        match self {
            Self::Cpu {
                weights,
                optimizer,
                scale,
            } => {
                let features = Features::from_batch(batch)?;
                let (gradient, backward) =
                    measure_interval(now, || backward(weights, *scale, &features, targets));
                let (loss, gradient) = gradient?;
                let (updated, optimizer) =
                    measure_interval(now, || optimizer.update(weights, &gradient, 1.0));
                updated?;
                Ok(Timing::cpu(backward, optimizer, loss))
            }
            Self::Cuda { step, ring } => {
                let ticket = ring.upload(batch)?;
                let transfer = ring.transfer_timing(&ticket)?;
                let metrics = step.enqueue(ring, &ticket, targets, 1.0)?.collect()?;
                Ok(Timing {
                    forward: f64::from(metrics.forward_ms),
                    backward: f64::from(metrics.backward_ms),
                    optimizer: f64::from(metrics.optimizer_ms),
                    transfer: f64::from(transfer.collect()?),
                    loss: metrics.loss,
                })
            }
        }
    }
}

#[derive(Debug)]
pub(super) enum CheckpointMismatch {
    Width { saved: usize, bench: usize },
    Scale { saved: Scale, bench: Scale },
}

impl std::fmt::Display for CheckpointMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Width { saved, bench } => {
                write!(
                    f,
                    "--checkpoint width is {saved}, but Simple bench requires {bench}"
                )
            }
            Self::Scale { saved, bench } => write!(
                f,
                "--checkpoint teacher scale is {}, but --teacher-cp-per-logit is {}",
                saved.teacher(),
                bench.teacher(),
            ),
        }
    }
}

impl std::error::Error for CheckpointMismatch {}

fn check_checkpoint_settings(
    saved: &Settings,
    width: usize,
    scale: Scale,
) -> std::result::Result<(), CheckpointMismatch> {
    if saved.width != width {
        return Err(CheckpointMismatch::Width {
            saved: saved.width,
            bench: width,
        });
    }
    if saved.scale != scale {
        return Err(CheckpointMismatch::Scale {
            saved: saved.scale,
            bench: scale,
        });
    }
    Ok(())
}

#[derive(Default)]
struct Fractions {
    first: f64,
    last: f64,
    sum: f64,
}

impl Fractions {
    fn record(&mut self, value: f64, first: bool) {
        if first {
            self.first = value;
        }
        self.last = value;
        self.sum += value;
    }

    fn report(&self, steps: f64) -> Value {
        json!({"mean":self.sum/steps,"first":self.first,"last":self.last})
    }
}

struct SkipEstimate {
    marks: Vec<bool>,
    initial_marked_rows: usize,
    marked_rows: usize,
    previous_present: usize,
    width: usize,
    parameter_count: usize,
    adamw_can_skip: bool,
    adamw: Fractions,
    clear: Fractions,
}

impl SkipEstimate {
    fn new(weights: &Parameters, marks: Vec<bool>, weight_decay: f64) -> Self {
        let initial_marked_rows = marks.iter().filter(|&&marked| marked).count();
        Self {
            marks,
            initial_marked_rows,
            marked_rows: initial_marked_rows,
            previous_present: 0,
            width: weights.width(),
            parameter_count: Parameter::ALL.into_iter().map(|p| weights[p].len()).sum(),
            adamw_can_skip: weight_decay == 0.0,
            adamw: Fractions::default(),
            clear: Fractions::default(),
        }
    }

    fn mark_batch(&mut self, batch: &BatchSlot) {
        let mut present = 0;
        for mark in optimizer::present_marks(&mut self.marks, batch) {
            present += 1;
            self.marked_rows += usize::from(!*mark);
            *mark = true;
        }
        self.previous_present = present;
    }

    fn sample(&mut self, batch: &BatchSlot, first: bool) {
        let rows = SPEC.dimensions();
        self.clear
            .record((rows - self.previous_present) as f64 / rows as f64, first);
        self.mark_batch(batch);
        if self.adamw_can_skip {
            let remaining_parameters = (rows - self.marked_rows) * self.width;
            self.adamw.record(
                remaining_parameters as f64 / self.parameter_count as f64,
                first,
            );
        }
    }

    fn report(&self, steps: f64) -> Value {
        json!({
            "initial_marked_rows": self.initial_marked_rows,
            "real_rows": SPEC.dimensions(),
            "parameter_count": self.parameter_count,
            "adamw_skippable_fraction": self.adamw.report(steps),
            "clear_skippable_fraction": self.clear.report(steps),
        })
    }
}

pub(super) fn run(args: &BenchArgs, width: usize) -> train::Result<Value> {
    if args.steps < 2 || !(1..=MAX_BATCH_SIZE).contains(&args.check.batch) {
        return Err(
            train::Error::Invalid("bench requires --steps >= 2 and a valid --batch").into(),
        );
    }
    if args.checkpoint.is_none() {
        args.check.training.validate()?;
    }
    let scale = Scale::new(args.check.teacher_cp_per_logit)?;
    let threads = options::workers(args.threads)?;
    let workers =
        NonZeroUsize::new(threads).ok_or(train::Error::Invalid("--threads must be positive"))?;
    let dataset =
        Dataset::open(&args.data, None, workers)?.with_lambda(args.check.training.lambda)?;
    if dataset.training_indices().len() < args.check.batch {
        return Err(
            train::Error::Invalid("bench requires at least one full training batch").into(),
        );
    }
    let scales = vec![scale.teacher(); dataset.teacher_classes().len()];
    let (weights, optimizer, mut skip_estimate) = if let Some(path) = &args.checkpoint {
        let checkpoint = Checkpoint::read(path)?;
        check_checkpoint_settings(&checkpoint.settings, width, scale)?;
        let estimate = SkipEstimate::new(
            &checkpoint.parameters,
            checkpoint.ft_update_marks,
            checkpoint.settings.optimizer.ft.weight_decay,
        );
        (checkpoint.parameters, checkpoint.optimizer, Some(estimate))
    } else {
        (
            Parameters::initialize(args.check.seed, width)?,
            AdamW::new(commands::optimizer_config(&args.check.training), width)?,
            None,
        )
    };
    let (mut execution, name, transfer_bytes, device_array_bytes, memory) = match args.device {
        DeviceKind::Cpu => (
            Execution::Cpu {
                weights: Box::new(weights),
                optimizer: Box::new(optimizer),
                scale,
            },
            "CPU".to_owned(),
            0,
            None,
            None,
        ),
        DeviceKind::Cuda => {
            let device = Device::new(0)?;
            let step = Box::new(Step::new(
                device.clone(),
                &weights,
                &optimizer,
                skip_estimate
                    .as_ref()
                    .map(|estimate| estimate.marks.as_slice()),
                scale,
                args.check.batch,
            )?);
            drop(weights);
            drop(optimizer);
            let ring = Box::new(HostRing::new(
                &device,
                FeatureSet::HalfKpVm,
                args.check.batch,
            )?);
            let bytes = step.device_bytes()?;
            let (free, total) = device.memory_info()?;
            let transfer_bytes = ring.transfer_bytes();
            (
                Execution::Cuda { step, ring },
                device.name().to_owned(),
                transfer_bytes,
                Some(bytes),
                Some((total - free, total)),
            )
        }
    };
    let training_memory = gpu::engine::memory(width, args.check.batch, true)?;
    let validation_memory = gpu::engine::memory(width, args.check.batch, false)?;
    let build = Build {
        feature_set: FeatureSet::HalfKpVm,
        batch: args.check.batch,
        scales: &scales,
    };
    let warmup = build.one(&dataset, &dataset.training_indices()[..args.check.batch])?;
    #[expect(
        clippy::disallowed_methods,
        reason = "Simpleベンチマークに実時間の時計を渡す"
    )]
    let now = Instant::now;
    execution.update(&warmup.slot, &warmup.targets, &now)?;
    if let Some(estimate) = &mut skip_estimate {
        estimate.mark_batch(&warmup.slot);
    }
    let mut measurements = Measurements::default();
    let mut measured = 0;
    (measurements.supply, measurements.elapsed) = build.measure(
        &dataset,
        threads,
        args.check.seed,
        args.steps,
        &now,
        |batch| {
            measurements.record(execution.update(&batch.slot, &batch.targets, &now)?);
            // The estimate is diagnostic work, not part of the reported wall time.
            if let Some(estimate) = &mut skip_estimate {
                let ((), diagnostic) =
                    measure_interval(&now, || estimate.sample(&batch.slot, measured == 0));
                measurements.diagnostic_seconds += diagnostic.as_secs_f64();
            }
            measured += 1;
            Ok(())
        },
    )?;
    Ok(report(
        ReportInfo {
            name,
            device: args.device,
            threads,
            steps: args.steps,
            batch: args.check.batch,
            profile: args.profile,
            transfer_bytes,
            device_array_bytes,
            memory,
        },
        measurements,
        training_memory,
        validation_memory,
        skip_estimate.as_ref(),
    ))
}

fn report(
    info: ReportInfo,
    measurements: Measurements,
    training_memory: Memory,
    validation_memory: Memory,
    skip_estimate: Option<&SkipEstimate>,
) -> Value {
    let steps = info.steps;
    let mut report = aggregate(info, measurements);
    report["training_device_bytes"] = json!(training_memory.total());
    report["training_memory"] = json!(training_memory);
    report["validation_device_bytes"] = json!(validation_memory.total());
    report["validation_memory"] = json!(validation_memory);
    if let Some(estimate) = skip_estimate {
        report["skip_estimate"] = estimate.report(steps as f64);
    }
    report
}

#[cfg(test)]
mod tests;
