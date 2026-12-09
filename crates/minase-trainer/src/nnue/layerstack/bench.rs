use super::{commands::BenchArgs, gpu::step::Step, *};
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
use serde_json::Value;
use std::{num::NonZeroUsize, time::Instant};

// Benchmarking measures batch construction separately from device updates.
enum Execution {
    Cpu {
        weights: Box<Parameters>,
        optimizer: Box<AdamW>,
        scale: Scale,
        loss: LossKind,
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
                loss,
            } => {
                let features = Features::from_batch(batch)?;
                let (gradient, backward) =
                    measure_interval(now, || backward(weights, *scale, *loss, &features, targets));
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

pub(super) fn run(args: BenchArgs) -> train::Result<Value> {
    if args.steps < 2 || !(1..=MAX_BATCH_SIZE).contains(&args.check.batch) {
        return Err(
            train::Error::Invalid("bench requires --steps >= 2 and a valid --batch").into(),
        );
    }
    args.check.training.validate()?;
    let scale = Scale::new(args.check.teacher_cp_per_logit, args.check.fv_scale)?;
    let threads = options::workers(args.threads)?;
    let dataset = Dataset::open(
        &args.data,
        None,
        NonZeroUsize::new(threads).expect("validated workers"),
    )?
    .with_lambda(args.check.training.lambda)?;
    if dataset.training_indices().len() < args.check.batch {
        return Err(
            train::Error::Invalid("bench requires at least one full training batch").into(),
        );
    }
    let scales = vec![scale.teacher(); dataset.teacher_classes().len()];
    let weights = Parameters::initialize(args.check.seed, scale);
    let optimizer = AdamW::new(args.check.training.optimizer())?;
    let (mut execution, name, transfer_bytes, device_array_bytes, memory) = match args.device {
        DeviceKind::Cpu => (
            Execution::Cpu {
                weights: Box::new(weights),
                optimizer: Box::new(optimizer),
                scale,
                loss: args.check.loss,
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
                scale,
                args.check.loss,
                args.check.batch,
            )?);
            let ring = Box::new(HostRing::new(&device, FeatureSet::A, args.check.batch)?);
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
    let build = Build {
        feature_set: FeatureSet::A,
        batch: args.check.batch,
        scales: &scales,
    };
    let warmup = build.one(&dataset, &dataset.training_indices()[..args.check.batch])?;
    #[expect(
        clippy::disallowed_methods,
        reason = "LayerStackベンチマークに実時間の時計を渡す"
    )]
    let now = Instant::now;
    execution.update(&warmup.slot, &warmup.targets, &now)?;
    let mut measurements = Measurements::default();
    (measurements.supply, measurements.elapsed) = build.measure(
        &dataset,
        threads,
        args.check.seed,
        args.steps,
        &now,
        |batch| {
            measurements.record(execution.update(&batch.slot, &batch.targets, &now)?);
            Ok(())
        },
    )?;
    Ok(aggregate(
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
    ))
}

#[cfg(test)]
mod tests;
