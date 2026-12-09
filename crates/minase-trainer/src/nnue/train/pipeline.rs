//! 順序付き供給を、容量3の供給と返却の2チャネルで更新側につなぐ。
//! 構築と投入の前にそれぞれ期限を確認し、指定した更新回数で供給を区切る。
//! 更新側は投入済みの結果を回収し、両チャネルを閉じてから供給スレッドを回収する。
//! 供給側のエラーを受信側の「途中終了」で隠さずに返す。

use super::{
    Error, Result,
    backend::{Buffer, StepMetrics, TrainerBackend},
    supply::{self, Batch, Build, Order, Ordered, ThreadResult},
};
use crate::{
    data::{Dataset, EpochReader, SpillStore},
    nnue::{data::FeatureSet, gpu, schedule::LrSchedule},
};
use std::{
    num::NonZeroU64,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    time::Instant,
};

struct Prepared {
    host: Buffer,
    targets: Vec<f32>,
}

#[derive(Default)]
pub(super) struct Training {
    pub loss: f64,
    pub compute_seconds: f64,
    pub steps: u64,
    pub positions: usize,
    /// この区間の最初に投入した更新の倍率。
    pub first_multiplier: Option<f64>,
    /// この区間の最後に投入した更新の倍率。
    pub last_multiplier: Option<f64>,
    pub gpu_used_bytes: Option<usize>,
    pub gpu_total_bytes: Option<usize>,
}

impl Training {
    /// 周をまたぐ区間の記録を更新順に合算する。
    pub fn append(&mut self, next: Self) -> Result<()> {
        self.loss += next.loss;
        self.compute_seconds += next.compute_seconds;
        self.steps += next.steps;
        self.positions = self
            .positions
            .checked_add(next.positions)
            .ok_or(Error::Invalid("training position count overflow"))?;
        if self.first_multiplier.is_none() {
            self.first_multiplier = next.first_multiplier;
        }
        self.last_multiplier = next.last_multiplier;
        self.gpu_used_bytes = self.gpu_used_bytes.max(next.gpu_used_bytes);
        self.gpu_total_bytes = next.gpu_total_bytes;
        Ok(())
    }

    fn collect(&mut self, metrics: StepMetrics) -> Result<()> {
        let positions = metrics.positions;
        if !metrics.loss_sum.is_finite() {
            return Err(gpu::Error::Invalid("non-finite training loss").into());
        }
        self.loss += metrics.loss_sum;
        self.compute_seconds += metrics.compute_seconds;
        self.steps += 1;
        self.positions = self
            .positions
            .checked_add(positions)
            .ok_or(gpu::Error::Invalid("training position count overflow"))?;
        Ok(())
    }
}

pub(super) struct Supply<'a> {
    pub dataset: &'a Dataset,
    pub indices: &'a [u64],
    pub teacher_cp_per_logit: &'a [f64],
    pub workers: usize,
    pub options: BatchOptions,
}

fn stage(
    batches: &mut Ordered<'_, Batch>,
    buffers: [Buffer; 3],
    recycled: Receiver<Buffer>,
    sender: SyncSender<Prepared>,
) -> ThreadResult<()> {
    let mut initial = buffers.into_iter();
    for _ in 0..batches.len() {
        let Some(mut host) = initial.next().or_else(|| recycled.recv().ok()) else {
            break; // 更新側が返却チャネルを閉じた。
        };
        let prepared = batches
            .use_next(|Batch { slot, targets }| {
                host.fill(slot)?;
                Ok::<_, gpu::Error>(Prepared { host, targets })
            })?
            .transpose()?;
        let Some(prepared) = prepared else { break };
        if sender.send(prepared).is_err() {
            break;
        }
    }
    Ok(())
}

/// 周の部分列を、指定した更新回数だけ学ぶ。
pub(super) fn train_batches(
    supply: Supply<'_>,
    backend: &mut impl TrainerBackend,
) -> Result<Option<Training>> {
    let build = Build {
        feature_set: supply.options.feature_set,
        batch: supply.options.batch,
        scales: supply.teacher_cp_per_logit,
    };
    let order = Order {
        workers: supply.workers,
        deadline: Some(supply.options.deadline),
    };
    train_batches_inner(supply.options, backend, |buffers, recycled, sender| {
        build.memory(supply.dataset, supply.indices, order, |batches| {
            stage(batches, buffers, recycled, sender)
        })?
    })
}

/// 周とsuperbatchの境界のうち、先に到達する位置までの更新条件。
#[derive(Clone, Copy)]
pub(super) struct BatchOptions {
    pub feature_set: FeatureSet,
    pub batch: usize,
    pub schedule: LrSchedule,
    pub batches_per_superbatch: NonZeroU64,
    pub steps: u64,
    pub deadline: Instant,
}

/// 両供給元の更新と結果回収を同じ順序で実行する。
fn train_batches_inner(
    options: BatchOptions,
    backend: &mut impl TrainerBackend,
    produce: impl FnOnce([Buffer; 3], Receiver<Buffer>, SyncSender<Prepared>) -> ThreadResult<()> + Send,
) -> Result<Option<Training>> {
    if options.steps == 0 {
        return Ok(Some(Training::default()));
    }
    let (mut queue, buffers) = backend.queue(options.batch)?;
    let memory = backend.memory()?;
    std::thread::scope(|scope| {
        let (sender, receiver) = sync_channel(3);
        let (recycle, recycled) = sync_channel(3);
        let producer = std::thread::Builder::new()
            .name("nnue-train-supply".into())
            .spawn_scoped(scope, || produce(buffers, recycled, sender))?;
        let consumed = catch_unwind(AssertUnwindSafe(|| -> Result<_> {
            let mut training = Training {
                gpu_used_bytes: memory.map(|(used, _)| used),
                gpu_total_bytes: memory.map(|(_, total)| total),
                ..Training::default()
            };
            let mut submitted = 0;
            while submitted < options.steps && super::deadline_now() < options.deadline {
                let Ok(mut prepared) = receiver.recv() else {
                    break;
                };
                if super::deadline_now() >= options.deadline {
                    break;
                }
                let multiplier = options
                    .schedule
                    .multiplier(backend.step(), options.batches_per_superbatch);
                let result = backend.train_step(
                    &mut queue,
                    &mut prepared.host,
                    &prepared.targets,
                    multiplier,
                )?;
                if training.first_multiplier.is_none() {
                    training.first_multiplier = Some(multiplier);
                }
                training.last_multiplier = Some(multiplier);
                // 3面だけを循環させる。fillはその面の転送完了を待ってから書き込む。
                let _ = recycle.send(prepared.host);
                if let Some(previous) = result {
                    training.collect(previous)?;
                }
                submitted += 1;
            }
            Ok((training, submitted))
        }));
        let drained = backend.flush_pending_loss();
        let consumed = consumed.map(|consumed| -> Result<Option<Training>> {
            let last = drained?;
            let (mut training, submitted) = consumed?;
            if let Some(last) = last {
                training.collect(last)?;
            }
            if super::deadline_now() >= options.deadline {
                return Ok(None);
            }
            if submitted != options.steps {
                return Err(Error::Invalid(
                    "batch worker stopped before completing the requested updates",
                )
                .into());
            }
            Ok(Some(training))
        });
        // 3面はすべて供給・更新・返却のいずれかにあり、両端を閉じれば面待ちも解ける。
        drop(receiver);
        drop(recycle);
        let supplied = producer.join();
        match consumed {
            Ok(result) => {
                // 元の供給エラーを、受信側の「途中終了」で隠さない。
                supplied
                    .map_err(|_| crate::nnue::data::Error::WorkerPanicked)?
                    .map_err(supply::caller_error)?;
                result
            }
            Err(panic) => resume_unwind(panic),
        }
    })
}

/// 同じエポックの読み手を借り、この区間の更新回数を超えて読み進めない。
pub(super) fn train_spill_batches(
    store: &SpillStore,
    reader: &mut EpochReader<'_>,
    workers: usize,
    scales: &[f64],
    options: BatchOptions,
    backend: &mut impl TrainerBackend,
) -> Result<Option<Training>> {
    let build = Build {
        feature_set: options.feature_set,
        batch: options.batch,
        scales,
    };
    let order = Order {
        workers,
        deadline: Some(options.deadline),
    };
    let count = usize::try_from(options.steps)?;
    train_batches_inner(options, backend, move |buffers, recycled, sender| {
        build.spill(
            count,
            store.teacher_lambdas(),
            order,
            || reader.next_chunk(options.batch),
            |batches| stage(batches, buffers, recycled, sender),
        )?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nnue::{
        data::{BatchSlot, synthetic::synthetic_batch},
        train::{
            Progress,
            backend::{Queue, Validation},
        },
    };
    use crate::test_support::{instant_anchor, receive};
    use minase_core::{Color, Position};
    use serde_json::Value;
    use std::{
        path::Path,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    struct Deferred {
        steps: u64,
        pending: Option<StepMetrics>,
        fail_second: bool,
        ready_to_fail: Option<Receiver<()>>,
    }
    impl TrainerBackend for Deferred {
        fn name(&self) -> &str {
            "deferred test backend"
        }
        fn feature_set(&self) -> FeatureSet {
            FeatureSet::A
        }
        fn step(&self) -> u64 {
            self.steps
        }
        fn memory(&self) -> Result<Option<(usize, usize)>> {
            Ok(None)
        }
        fn queue(&self, _: usize) -> Result<(Queue, [Buffer; 3])> {
            Ok((Queue::Cpu, std::array::from_fn(|_| Buffer::Cpu(None))))
        }
        fn train_step(
            &mut self,
            _: &mut Queue,
            _: &mut Buffer,
            targets: &[f32],
            _: f64,
        ) -> Result<Option<StepMetrics>> {
            if self.fail_second && self.steps == 1 {
                if let Some(ready) = self.ready_to_fail.take() {
                    receive(&ready, Duration::from_secs(5)).unwrap();
                }
                return Err(Error::Invalid("injected update failure").into());
            }
            self.steps += 1;
            Ok(self.pending.replace(StepMetrics {
                loss_sum: self.steps as f64,
                positions: targets.len(),
                compute_seconds: 0.01,
            }))
        }
        fn flush_pending_loss(&mut self) -> Result<Option<StepMetrics>> {
            Ok(self.pending.take())
        }
        fn validate_step(&mut self, _: &BatchSlot, _: &[f32]) -> Result<Validation> {
            panic!("validation is outside the supply pipeline")
        }
        fn statistics(&mut self, _: Option<&Validation>) -> Result<Value> {
            panic!("statistics are outside the supply pipeline")
        }
        fn save_checkpoint(&mut self, _: &Path, _: &Progress) -> Result<()> {
            panic!("saving is outside the supply pipeline")
        }
        fn export(
            &mut self,
            _: &Path,
            _: &[(Position, Color)],
            _: Option<(&Path, u64)>,
        ) -> Result<Value> {
            panic!("export is outside the supply pipeline")
        }
    }
    #[test]
    fn delayed_losses_are_drained_on_completion_failure_and_expiration() {
        for mode in 0..3 {
            let mut backend = Deferred {
                // Model a submitted result still outstanding when the deadline is already reached.
                steps: u64::from(mode == 2),
                pending: (mode == 2).then_some(StepMetrics {
                    loss_sum: 7.5,
                    positions: 2,
                    compute_seconds: 0.25,
                }),
                fail_second: mode == 1,
                ready_to_fail: None,
            };
            let options = BatchOptions {
                feature_set: FeatureSet::A,
                batch: 2,
                schedule: "constant:1".parse().unwrap(),
                batches_per_superbatch: 3.try_into().unwrap(),
                steps: 3,
                deadline: if mode == 2 {
                    instant_anchor()
                } else {
                    instant_anchor() + Duration::from_secs(60)
                },
            };
            let result = train_batches_inner(options, &mut backend, |buffers, _, sender| {
                for host in buffers {
                    if sender
                        .send(Prepared {
                            host,
                            targets: vec![0.5; 2],
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(())
            });
            assert!(backend.pending.is_none());
            match mode {
                0 => {
                    let result = result.unwrap().unwrap();
                    assert_eq!(result.steps, 3);
                    assert_eq!(result.positions, 6);
                    assert_eq!(result.loss, 6.0);
                    assert!((result.compute_seconds - 0.03).abs() < 1e-12);
                }
                1 => {
                    assert_eq!(backend.steps, 1);
                    assert!(matches!(
                        result.err().unwrap().downcast_ref::<Error>(),
                        Some(Error::Invalid("injected update failure"))
                    ));
                }
                _ => {
                    assert_eq!(backend.steps, 1);
                    assert!(result.unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn supply_stops_when_an_update_fails_with_workers_and_reader_blocked() {
        let workers = 2;
        let count = 40;
        // 3面と最初の更新が返す1面の先は、受け手が2更新目から戻るまで空かない。
        let before_failure = 3 + 1 + 2 * workers;
        let (ready, ready_to_fail) = sync_channel(1);
        let mut backend = Deferred {
            steps: 0,
            pending: None,
            fail_second: true,
            ready_to_fail: Some(ready_to_fail),
        };
        let options = BatchOptions {
            feature_set: FeatureSet::A,
            batch: 2,
            schedule: "constant:1".parse().unwrap(),
            batches_per_superbatch: (count as u64).try_into().unwrap(),
            steps: count as u64,
            deadline: instant_anchor() + Duration::from_secs(60),
        };
        let reads = AtomicUsize::new(0);
        let builds = AtomicUsize::new(0);
        let result = train_batches_inner(options, &mut backend, |buffers, recycled, sender| {
            Order {
                workers,
                deadline: Some(options.deadline),
            }
            .streamed(
                count,
                || Ok(Some(reads.fetch_add(1, Ordering::SeqCst))),
                |index| {
                    let batch = Batch {
                        slot: synthetic_batch(FeatureSet::A, 2, index as u64)?,
                        targets: vec![0.5; 2],
                    };
                    if builds.fetch_add(1, Ordering::SeqCst) + 1 == before_failure {
                        ready.send(()).unwrap();
                    }
                    Ok(batch)
                },
                |batches| stage(batches, buffers, recycled, sender),
            )?
        });
        assert!(matches!(
            result.err().unwrap().downcast_ref::<Error>(),
            Some(Error::Invalid("injected update failure"))
        ));
        assert_eq!(reads.load(Ordering::SeqCst), before_failure);
        assert_eq!(builds.load(Ordering::SeqCst), before_failure);
        assert_eq!(backend.steps, 1);
        assert!(backend.pending.is_none());
    }
}
