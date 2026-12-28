//! 連続するバッチ番号を剰余で分担し、ワーカーごとのチャネルから番号順に受け取る。
//! 返却済みの番号の直後から幅2Wの窓だけを開く。後続の仕事で窓が埋まっても、
//! 受け手が次に待つ番号は必ず窓の中にある。一時ファイルの読み手も読む前に窓を取り、
//! 各ワーカーへの入力は窓の中に最大2件なので、容量2の入力チャネルは読み手を止めない。
//! 受け手は終了時に窓を停止し、出力チャネルを閉じる。これで窓待ちと送信待ちが
//! 解け、読み手が入力チャネルを閉じると入力待ちも解ける。供給側の失敗時も窓を停止する。

use crate::{
    data::{Dataset, SpillRecord, epoch_permutation},
    nnue::{
        bench::measure_interval,
        data::{self, BatchSlot, FeatureSet, build_targets},
    },
};
use std::{
    fmt,
    sync::{
        Condvar, Mutex,
        mpsc::{Receiver, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) type ThreadError = Box<dyn std::error::Error + Send + Sync>;
pub(super) type ThreadResult<T> = std::result::Result<T, ThreadError>;

pub(super) fn caller_error(error: ThreadError) -> Box<dyn std::error::Error> {
    error
}

pub(crate) struct Batch {
    pub(crate) slot: BatchSlot,
    pub(crate) targets: Vec<f32>,
}

impl Batch {
    fn new(slot: BatchSlot, scales: &[f64], lambdas: &[f64]) -> data::Result<Self> {
        let targets = build_targets(&slot, scales, lambdas)?;
        Ok(Self { slot, targets })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Build<'a> {
    pub(crate) feature_set: FeatureSet,
    pub(crate) batch: usize,
    pub(crate) scales: &'a [f64],
}

impl Build<'_> {
    pub(crate) fn one(self, dataset: &Dataset, indices: &[u64]) -> data::Result<Batch> {
        let slot = BatchSlot::build(dataset, self.feature_set, indices)?;
        Batch::new(slot, self.scales, dataset.teacher_lambdas())
    }

    pub(super) fn memory<R>(
        self,
        dataset: &Dataset,
        indices: &[u64],
        order: Order,
        consume: impl FnOnce(&mut Ordered<'_, Batch>) -> R,
    ) -> ThreadResult<R> {
        if self.batch == 0 {
            return Err(super::Error::Invalid("batch size must be positive").into());
        }
        order.indexed(
            indices.len().div_ceil(self.batch),
            |index| {
                let start = index * self.batch;
                let end = start + self.batch.min(indices.len() - start);
                &indices[start..end]
            },
            |indices| Ok(self.one(dataset, indices)?),
            consume,
        )
    }

    pub(super) fn spill<R>(
        self,
        count: usize,
        lambdas: &[f64],
        order: Order,
        mut read: impl FnMut() -> crate::data::Result<Option<Vec<SpillRecord>>> + Send,
        consume: impl FnOnce(&mut Ordered<'_, Batch>) -> R,
    ) -> ThreadResult<R> {
        order.streamed(
            count,
            move || Ok(read()?),
            |records| {
                let slot = BatchSlot::from_spill_records(self.feature_set, &records)?;
                drop(records);
                Ok(Batch::new(slot, self.scales, lambdas)?)
            },
            consume,
        )
    }

    /// 全バッチを先に構築し、並べ替えと更新を供給時間に含めない。
    pub(crate) fn measure(
        self,
        dataset: &Dataset,
        workers: usize,
        seed: u64,
        steps: usize,
        now: &impl Fn() -> Instant,
        update: impl FnMut(Batch) -> super::Result<()>,
    ) -> super::Result<(Duration, Duration)> {
        if steps == 0 {
            return Ok((Duration::ZERO, Duration::ZERO));
        }
        let training = dataset.training_indices();
        let full_batches = training
            .len()
            .checked_div(self.batch)
            .filter(|&n| n > 0)
            .ok_or(super::Error::Invalid(
                "bench requires at least one full training batch",
            ))?;
        let epochs = steps.div_ceil(full_batches);
        let mut permutations = Vec::new();
        permutations.try_reserve_exact(epochs)?;
        permutations.push(epoch_permutation(training, seed, 1));
        let started = now();
        for epoch in 2..=epochs {
            permutations.push(epoch_permutation(training, seed, epoch as u64));
        }

        let order = Order {
            workers,
            deadline: None,
        };
        measure_batches(
            started,
            now,
            permutations,
            |permutations| {
                order
                    .indexed(
                        steps,
                        |index| {
                            let start = (index % full_batches) * self.batch;
                            &permutations[index / full_batches][start..start + self.batch]
                        },
                        |indices| Ok(self.one(dataset, indices)?),
                        |batches| {
                            let mut prepared = Vec::new();
                            prepared.try_reserve_exact(steps)?;
                            for _ in 0..steps {
                                if batches.use_next(|batch| prepared.push(batch))?.is_none() {
                                    return Err(super::Error::Invalid(
                                        "batch worker stopped before completing the benchmark",
                                    )
                                    .into());
                                }
                            }
                            Ok(prepared)
                        },
                    )
                    .and_then(|batches| batches)
                    .map_err(caller_error)
            },
            update,
        )
    }
}

fn measure_batches(
    started: Instant,
    now: &impl Fn() -> Instant,
    permutations: Vec<Vec<u64>>,
    build: impl FnOnce(&[Vec<u64>]) -> super::Result<Vec<Batch>>,
    mut update: impl FnMut(Batch) -> super::Result<()>,
) -> super::Result<(Duration, Duration)> {
    let (batches, supply) = measure_interval(now, || build(&permutations));
    let batches = batches?;
    drop(permutations);
    for batch in batches {
        update(batch)?;
    }
    Ok((supply, now().duration_since(started)))
}

#[derive(Clone, Copy)]
pub(super) struct Order {
    pub(super) workers: usize,
    pub(super) deadline: Option<Instant>,
}

enum Input<Indexed, Read> {
    Indexed(Indexed),
    Streamed(Read),
}

enum Lane<Indexed, I> {
    Indexed(Indexed),
    Streamed(Receiver<I>),
}

impl Order {
    pub(super) fn indexed<I: Send, T: Send, R>(
        self,
        count: usize,
        indexed: impl Fn(usize) -> I + Sync,
        build: impl Fn(I) -> ThreadResult<T> + Sync,
        consume: impl FnOnce(&mut Ordered<'_, T>) -> R,
    ) -> ThreadResult<R> {
        self.run(
            count,
            Input::<_, fn() -> ThreadResult<Option<I>>>::Indexed(indexed),
            build,
            consume,
        )
    }

    pub(super) fn streamed<I: Send, T: Send, R>(
        self,
        count: usize,
        read: impl FnMut() -> ThreadResult<Option<I>> + Send,
        build: impl Fn(I) -> ThreadResult<T> + Sync,
        consume: impl FnOnce(&mut Ordered<'_, T>) -> R,
    ) -> ThreadResult<R> {
        self.run(
            count,
            Input::<fn(usize) -> I, _>::Streamed(read),
            build,
            consume,
        )
    }

    fn run<I: Send, T: Send, R>(
        self,
        count: usize,
        input: Input<impl Fn(usize) -> I + Sync, impl FnMut() -> ThreadResult<Option<I>> + Send>,
        build: impl Fn(I) -> ThreadResult<T> + Sync,
        consume: impl FnOnce(&mut Ordered<'_, T>) -> R,
    ) -> ThreadResult<R> {
        let workers = self.workers.min(count);
        if count != 0 && workers == 0 {
            return Err(super::Error::Invalid("worker count must be positive").into());
        }
        let window = Window {
            limit: workers
                .checked_mul(2)
                .ok_or(super::Error::Invalid("batch window size overflow"))?,
            deadline: self.deadline,
            state: Mutex::default(),
            ready: Condvar::new(),
        };
        let (indexed, read) = match input {
            Input::Indexed(indexed) => (Some(indexed), None),
            Input::Streamed(read) => (None, Some(read)),
        };
        let (window, indexed, build) = (&window, indexed.as_ref(), &build);
        thread::scope(|scope| {
            let mut ordered = Ordered {
                next: 0,
                count,
                window,
                outputs: Vec::with_capacity(workers),
            };
            let mut handles = Vec::with_capacity(workers + usize::from(read.is_some()));
            let started = (|| -> ThreadResult<()> {
                let mut inputs = Vec::with_capacity(if read.is_some() { workers } else { 0 });
                for worker in 0..workers {
                    let (send, recv) = sync_channel(1);
                    ordered.outputs.push(recv);
                    let lane = match indexed {
                        Some(indexed) => Lane::Indexed(indexed),
                        None => {
                            let (send, recv) = sync_channel(2);
                            inputs.push(send);
                            Lane::Streamed(recv)
                        }
                    };
                    handles.push(
                        thread::Builder::new()
                            .spawn_scoped(scope, move || {
                                stop_on_failure(window, || {
                                    for index in (worker..count).step_by(workers) {
                                        let input = match &lane {
                                            Lane::Indexed(indexed) => {
                                                if !window.admit(index)? {
                                                    break;
                                                }
                                                indexed(index)
                                            }
                                            Lane::Streamed(recv) => {
                                                let Ok(input) = recv.recv() else { break };
                                                if !window.running()? {
                                                    break;
                                                }
                                                input
                                            }
                                        };
                                        if send.send(build(input)?).is_err() {
                                            break;
                                        }
                                    }
                                    Ok(())
                                })
                            })
                            .map_err(data::Error::Io)?,
                    );
                }
                if let Some(mut read) = read
                    && count > 0
                {
                    handles.push(
                        thread::Builder::new()
                            .name("nnue-spill-reader".into())
                            .spawn_scoped(scope, move || {
                                stop_on_failure(window, || {
                                    for index in 0..count {
                                        if !window.admit(index)? {
                                            break;
                                        }
                                        let Some(chunk) = read()? else { break };
                                        if inputs[index % workers].send(chunk).is_err() {
                                            break;
                                        }
                                    }
                                    Ok(())
                                })
                            })
                            .map_err(data::Error::Io)?,
                    );
                }
                Ok(())
            })();
            let consumed = started.map(|()| consume(&mut ordered));
            drop(ordered);
            let mut supplied = Ok(());
            for handle in handles {
                let result = handle
                    .join()
                    .map_err(|_| data::Error::WorkerPanicked.into())
                    .and_then(|result| result);
                supplied = supplied.and(result);
            }
            supplied?;
            consumed
        })
    }
}

pub(super) struct Ordered<'a, T> {
    next: usize,
    count: usize,
    window: &'a Window,
    outputs: Vec<Receiver<T>>,
}

impl<T> Ordered<'_, T> {
    pub(super) fn len(&self) -> usize {
        self.count
    }

    /// `use_item`が戻ってから枠を返す。切断の原因はワーカーを回収した後に返す。
    pub(super) fn use_next<R>(&mut self, use_item: impl FnOnce(T) -> R) -> ThreadResult<Option<R>> {
        if self.next == self.count || self.window.expired() {
            return Ok(None);
        }
        let Ok(item) = self.outputs[self.next % self.outputs.len()].recv() else {
            return Ok(None);
        };
        if self.window.expired() {
            return Ok(None);
        }
        let used = use_item(item);
        self.next += 1;
        self.window.release(self.next)?;
        Ok(Some(used))
    }
}

impl<T> Drop for Ordered<'_, T> {
    fn drop(&mut self) {
        // scopeがパニックの経路でjoinする前にも、窓とチャネルの待ちを解除する。
        self.window.stop();
    }
}

#[derive(Debug)]
struct WindowPoisoned;

impl fmt::Display for WindowPoisoned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("batch window mutex poisoned")
    }
}

impl std::error::Error for WindowPoisoned {}

#[derive(Default)]
struct State {
    released: usize,
    stopped: bool,
}

struct Window {
    limit: usize,
    deadline: Option<Instant>,
    state: Mutex<State>,
    ready: Condvar,
}

/// 仕事の受付判定。`Stopped`と`Expired`は受付を終え、`Wait`は空きを待ち、`Admitted`は仕事を許可する。
#[derive(Debug, PartialEq, Eq)]
enum Admission {
    Stopped,
    Wait,
    Expired,
    Admitted,
}

impl Window {
    fn expired(&self) -> bool {
        self.deadline
            .is_some_and(|deadline| super::deadline_now() >= deadline)
    }

    // `state`のロックを持つ呼び出し元が使う非ブロッキングの判定。
    // 停止の要求を先に見て、仕事番号と返却済みの数の差が上限以上なら空きを待つ。
    // 枠が空いている場合にだけ学習の時間予算を確かめ、予算が残っていれば許可する。
    fn admission(&self, state: &State, index: usize) -> Admission {
        if state.stopped {
            Admission::Stopped
        } else if index.saturating_sub(state.released) >= self.limit {
            Admission::Wait
        } else if self.expired() {
            Admission::Expired
        } else {
            Admission::Admitted
        }
    }

    // 空きを待って起きたら、ロックを取り直した状態で同じ判定を繰り返す。
    fn admit(&self, index: usize) -> Result<bool, WindowPoisoned> {
        let mut state = self.state.lock().map_err(|_| WindowPoisoned)?;
        loop {
            match self.admission(&state, index) {
                Admission::Stopped | Admission::Expired => return Ok(false),
                Admission::Wait => state = self.ready.wait(state).map_err(|_| WindowPoisoned)?,
                Admission::Admitted => return Ok(true),
            }
        }
    }

    fn running(&self) -> Result<bool, WindowPoisoned> {
        let state = self.state.lock().map_err(|_| WindowPoisoned)?;
        Ok(!state.stopped && !self.expired())
    }

    fn release(&self, count: usize) -> Result<(), WindowPoisoned> {
        self.state.lock().map_err(|_| WindowPoisoned)?.released = count;
        self.ready.notify_all();
        Ok(())
    }

    fn stop(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.stopped = true;
        }
        self.ready.notify_all();
    }
}

fn stop_on_failure(window: &Window, work: impl FnOnce() -> ThreadResult<()>) -> ThreadResult<()> {
    struct Stop<'a>(Option<&'a Window>);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            if let Some(window) = self.0 {
                window.stop();
            }
        }
    }
    let mut stop = Stop(Some(window));
    let result = work();
    if result.is_ok() {
        stop.0 = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{instant_anchor, receive};
    use std::{
        panic::{AssertUnwindSafe, catch_unwind},
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
        time::Duration,
    };

    #[test]
    fn bench_supply_counts_batch_construction_but_not_updates() {
        use crate::nnue::data::synthetic::synthetic_batch;
        use std::cell::Cell;

        let started = instant_anchor();
        let clock = Cell::new(started + Duration::from_millis(3));
        let advance = |ms| clock.set(clock.get() + Duration::from_millis(ms));
        let (supply, elapsed) = measure_batches(
            started,
            &|| clock.get(),
            Vec::new(),
            |_| {
                let slot = synthetic_batch(FeatureSet::A, 1, 1)?;
                advance(5);
                Ok(vec![Batch {
                    slot,
                    targets: vec![0.5],
                }])
            },
            |_| {
                advance(9);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(supply, Duration::from_millis(5));
        assert_eq!(elapsed, Duration::from_millis(17));
    }

    fn order(workers: usize) -> Order {
        Order {
            workers,
            deadline: None,
        }
    }

    fn required<T>(item: Option<T>) -> ThreadResult<T> {
        item.ok_or_else(|| super::super::Error::Invalid("stopped before all test batches").into())
    }

    #[test]
    fn receives_in_number_order_with_fixed_workers_even_when_completion_differs() {
        for (count, workers) in [(0, 4), (2, 5), (10, 4), (12, 4)] {
            let (finished_second, second_finished) = sync_channel(1);
            let second_finished = Mutex::new(second_finished);
            let finished = Mutex::new(Vec::new());
            let mut seen = Vec::new();
            order(workers)
                .indexed(
                    count,
                    |i| i,
                    |i| {
                        if i == 0 {
                            receive(&second_finished.lock().unwrap(), Duration::from_secs(5))
                                .unwrap();
                        }
                        finished.lock().unwrap().push(i);
                        if i == 1 {
                            finished_second.send(()).unwrap();
                        }
                        Ok((i, thread::current().id()))
                    },
                    |batches| -> ThreadResult<()> {
                        for _ in 0..count {
                            required(batches.use_next(|item| seen.push(item))?)?;
                        }
                        assert!(batches.use_next(|_| panic!("extra batch"))?.is_none());
                        Ok(())
                    },
                )
                .unwrap()
                .unwrap();
            assert!(seen.iter().map(|&(i, _)| i).eq(0..count));
            let actual_workers = count.min(workers);
            assert_eq!(
                seen.iter()
                    .map(|&(_, worker)| worker)
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                actual_workers
            );
            for (i, worker) in seen.iter().copied() {
                assert_eq!(worker, seen[i % actual_workers].1);
            }
            if count > 1 {
                let finished = finished.into_inner().unwrap();
                assert!(
                    finished.iter().position(|&i| i == 1).unwrap()
                        < finished.iter().position(|&i| i == 0).unwrap()
                );
            }
        }
    }

    #[test]
    fn bounds_work_started_before_the_consumer_returns_a_slot() {
        // With three workers, indices 0 through 5 fit in the initial window.
        order(3)
            .indexed(
                7,
                |i| i,
                Ok,
                |batches| {
                    let window = batches.window;
                    let admission = |index| window.admission(&window.state.lock().unwrap(), index);
                    assert_eq!(admission(5), Admission::Admitted);
                    let batch = batches
                        .use_next(|i| {
                            assert_eq!(admission(6), Admission::Wait);
                            i
                        })
                        .unwrap();
                    assert_eq!(admission(6), Admission::Admitted);
                    assert_eq!(batch, Some(0));
                },
            )
            .unwrap();
    }

    #[test]
    fn admission_prioritizes_stop_then_capacity_then_deadline() {
        let window = Window {
            limit: 1,
            deadline: Some(instant_anchor()),
            state: Mutex::default(),
            ready: Condvar::new(),
        };
        let mut state = window.state.lock().unwrap();
        assert_eq!(window.admission(&state, 1), Admission::Wait);
        assert_eq!(window.admission(&state, 0), Admission::Expired);

        state.stopped = true;
        assert_eq!(window.admission(&state, 1), Admission::Stopped);
        assert_eq!(window.admission(&state, 0), Admission::Stopped);
    }

    struct Live<'a>(&'a AtomicUsize);

    impl<'a> Live<'a> {
        fn new(active: &'a AtomicUsize) -> Self {
            active.fetch_add(1, SeqCst);
            Self(active)
        }
    }

    impl Drop for Live<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, SeqCst);
        }
    }

    fn drain<T>(batches: &mut Ordered<'_, T>) -> ThreadResult<()> {
        for _ in 0..batches.len() {
            required(batches.use_next(drop)?)?;
        }
        Ok(())
    }

    #[test]
    fn worker_errors_and_panics_outrank_a_short_supply() {
        for panic in [false, true] {
            let active = AtomicUsize::new(0);
            let error = order(3)
                .indexed(
                    40,
                    |i| i,
                    |i| {
                        let item = Live::new(&active);
                        if i == 5 {
                            assert!(!panic, "injected worker panic");
                            return Err(data::Error::PackedOccurrence.into());
                        }
                        Ok(item)
                    },
                    drain,
                )
                .and_then(|consumed| consumed)
                .unwrap_err();
            match error.downcast_ref::<data::Error>() {
                Some(data::Error::WorkerPanicked) => assert!(panic),
                Some(data::Error::PackedOccurrence) => assert!(!panic),
                other => panic!("unexpected error {other:?}"),
            }
            assert_eq!(active.load(SeqCst), 0);
        }
    }

    #[test]
    fn spill_read_error_is_reported_and_end_of_input_is_not_retried() {
        for fail in [false, true] {
            let mut reads = 0;
            let active = AtomicUsize::new(0);
            let result = order(3)
                .streamed(
                    40,
                    || {
                        reads += 1;
                        match reads {
                            1..=4 => Ok(Some(Live::new(&active))),
                            5 if fail => Err(crate::data::Error::Invalid("injected read").into()),
                            5 => Ok(None),
                            _ => panic!("read again after end of input"),
                        }
                    },
                    Ok,
                    drain,
                )
                .and_then(|consumed| consumed);
            let error = result.unwrap_err();
            if fail {
                assert!(matches!(
                    error.downcast_ref::<crate::data::Error>(),
                    Some(crate::data::Error::Invalid("injected read"))
                ));
            } else {
                assert!(matches!(
                    error.downcast_ref::<super::super::Error>(),
                    Some(super::super::Error::Invalid(
                        "stopped before all test batches"
                    ))
                ));
            }
            assert_eq!(reads, 5);
            assert_eq!(active.load(SeqCst), 0);
        }
    }

    #[test]
    fn expired_supply_does_not_read_or_build() {
        let expired = Order {
            deadline: Some(instant_anchor()),
            ..order(3)
        };
        let consume = |batches: &mut Ordered<'_, ()>| batches.use_next(drop);
        assert!(
            expired
                .indexed(15, |i| i, |_| panic!("built after deadline"), consume)
                .unwrap()
                .unwrap()
                .is_none()
        );
        assert!(
            expired
                .streamed(
                    15,
                    || -> ThreadResult<Option<()>> { panic!("read after deadline") },
                    Ok,
                    consume,
                )
                .unwrap()
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn consumer_panic_releases_all_queued_and_blocked_work() {
        let active = AtomicUsize::new(0);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _ = order(3).indexed(
                40,
                |_| (),
                |()| Ok(Live::new(&active)),
                |batches| batches.use_next(|_| panic!("injected consumer panic")),
            );
        }));
        assert!(result.is_err());
        assert_eq!(active.load(SeqCst), 0);
    }
}
