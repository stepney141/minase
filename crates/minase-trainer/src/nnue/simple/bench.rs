use super::{commands::BenchArgs, gpu::step::Step, *};
use crate::{
    data::{Dataset, epoch_permutation},
    nnue::{
        data::{BatchSlot, FeatureSet, MAX_BATCH_SIZE, build_batches, build_targets},
        gpu::{Device, HostRing},
        options::{self, DeviceKind},
        train,
    },
};
use serde_json::{Value, json};
use std::{num::NonZeroUsize, time::Instant};

// Benchmarking retains one device implementation and supplies bounded groups of batches.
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
#[derive(Default)]
struct Timing {
    forward: f64,
    backward: f64,
    optimizer: f64,
    transfer: f64,
    loss: f64,
}
impl Execution {
    fn update(&mut self, batch: &BatchSlot, targets: &[f32]) -> train::Result<Timing> {
        match self {
            Self::Cpu {
                weights,
                optimizer,
                scale,
            } => {
                let features = Features::from_batch(batch)?;
                let started = Instant::now();
                let (loss, gradient) = backward(weights, *scale, &features, targets)?;
                let backward = started.elapsed().as_secs_f64() * 1000.0;
                let started = Instant::now();
                optimizer.update(weights, &gradient, 1.0)?;
                Ok(Timing {
                    backward,
                    optimizer: started.elapsed().as_secs_f64() * 1000.0,
                    loss,
                    ..Timing::default()
                })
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

// The checkpoint has validated shapes; only the real feature-transformer rows are marked.
pub(super) fn initial_marks(weights: &Parameters, optimizer: &AdamW) -> (Vec<bool>, usize) {
    let p = Parameter::FtWeights;
    let width = weights.width();
    let limit = p.limit();
    let mut count = 0;
    let marks = weights[p]
        .chunks_exact(width)
        .zip(optimizer.m[p].chunks_exact(width))
        .zip(optimizer.v[p].chunks_exact(width))
        .map(|((weights, m), v)| {
            let marked = m.iter().zip(v).any(|(m, v)| m.to_bits() | v.to_bits() != 0)
                || limit.is_some_and(|limit| weights.iter().any(|w| w.abs() > limit));
            count += usize::from(marked);
            marked
        })
        .collect();
    (marks, count)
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
    adamw: Fractions,
    clear: Fractions,
}

impl SkipEstimate {
    fn new(weights: &Parameters, optimizer: &AdamW) -> Self {
        let (marks, initial_marked_rows) = initial_marks(weights, optimizer);
        Self {
            marks,
            initial_marked_rows,
            marked_rows: initial_marked_rows,
            previous_present: 0,
            width: weights.width(),
            parameter_count: Parameter::ALL.into_iter().map(|p| weights[p].len()).sum(),
            adamw: Fractions::default(),
            clear: Fractions::default(),
        }
    }

    fn mark_batch(&mut self, batch: &BatchSlot) {
        let mut present = 0;
        let starts = batch.first_layer_inverse().starts();
        for (bounds, mark) in starts.windows(2).zip(&mut self.marks) {
            if bounds[0] != bounds[1] {
                present += 1;
                self.marked_rows += usize::from(!*mark);
                *mark = true;
            }
        }
        self.previous_present = present;
    }

    fn sample(&mut self, batch: &BatchSlot, first: bool) {
        let rows = SPEC.dimensions();
        self.clear
            .record((rows - self.previous_present) as f64 / rows as f64, first);
        self.mark_batch(batch);
        let remaining_parameters = (rows - self.marked_rows) * self.width;
        self.adamw.record(
            remaining_parameters as f64 / self.parameter_count as f64,
            first,
        );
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
        if checkpoint.settings.width != width {
            return Err(CheckpointMismatch::Width {
                saved: checkpoint.settings.width,
                bench: width,
            }
            .into());
        }
        if checkpoint.settings.scale != scale {
            return Err(CheckpointMismatch::Scale {
                saved: checkpoint.settings.scale,
                bench: scale,
            }
            .into());
        }
        let estimate = SkipEstimate::new(&checkpoint.parameters, &checkpoint.optimizer);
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
    let warmup = build_batches(
        &dataset,
        FeatureSet::HalfKpVm,
        &[&dataset.training_indices()[..args.check.batch]],
    )?
    .remove(0);
    execution.update(
        &warmup,
        &build_targets(&warmup, &scales, dataset.teacher_lambdas())?,
    )?;
    if let Some(estimate) = &mut skip_estimate {
        estimate.mark_batch(&warmup);
    }
    let mut total = Timing::default();
    let (mut epoch, mut cursor, mut measured) = (1, 0, 0);
    let mut indices = epoch_permutation(dataset.training_indices(), args.check.seed, epoch);
    let started = Instant::now();
    let mut supply_seconds = 0.0;
    let mut estimate_seconds = 0.0;
    while measured < args.steps {
        let mut group = Vec::new();
        for _ in 0..threads.min(args.steps - measured) {
            if cursor + args.check.batch > indices.len() {
                epoch += 1;
                cursor = 0;
                indices = epoch_permutation(dataset.training_indices(), args.check.seed, epoch);
            }
            group.push(indices[cursor..cursor + args.check.batch].to_vec());
            cursor += args.check.batch;
        }
        let supply = Instant::now();
        let ranges: Vec<_> = group.iter().map(Vec::as_slice).collect();
        let batches = build_batches(&dataset, FeatureSet::HalfKpVm, &ranges)?;
        let batches = batches
            .into_iter()
            .map(|batch| {
                let targets = build_targets(&batch, &scales, dataset.teacher_lambdas())?;
                Ok((batch, targets))
            })
            .collect::<crate::nnue::data::Result<Vec<_>>>()?;
        supply_seconds += supply.elapsed().as_secs_f64();
        for (batch, targets) in batches {
            let t = execution.update(&batch, &targets)?;
            total.forward += t.forward;
            total.backward += t.backward;
            total.optimizer += t.optimizer;
            total.transfer += t.transfer;
            total.loss += t.loss;
            // The estimate is diagnostic work, not part of the reported wall time.
            if let Some(estimate) = &mut skip_estimate {
                let estimate_started = Instant::now();
                estimate.sample(&batch, measured == 0);
                estimate_seconds += estimate_started.elapsed().as_secs_f64();
            }
            measured += 1;
        }
    }
    let n = args.steps as f64;
    let mut report = json!({"device":name,"threads":threads,"steps":args.steps,"batch":args.check.batch,
    "compute_ms":(total.forward+total.backward+total.optimizer)/n,
    "input_transfer_ms":total.transfer/n,"input_transfer_bytes":transfer_bytes,
    "device_array_bytes":device_array_bytes,"training_memory":training_memory,"training_device_bytes":training_memory.total(),"validation_memory":validation_memory,"validation_device_bytes":validation_memory.total(),"gpu_memory_used_bytes":memory.map(|(used,_)|used),"gpu_memory_total_bytes":memory.map(|(_,total)|total),
    "worker_positions_per_second":n*args.check.batch as f64/supply_seconds,"supply_seconds":supply_seconds,"elapsed_seconds":started.elapsed().as_secs_f64()-estimate_seconds,"loss":total.loss/n,
    "profile": args.profile.then(||json!({"forward_ms":total.forward/n,"backward_ms":total.backward/n,"optimizer_ms":total.optimizer/n,"cpu_backward_includes_forward":args.device==DeviceKind::Cpu}))});
    if let Some(estimate) = skip_estimate {
        report["skip_estimate"] = estimate.report(n);
    }
    Ok(report)
}
