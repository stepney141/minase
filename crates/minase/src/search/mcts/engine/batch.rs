// 推論へ渡すデータと、探索側で回収する評価経路を管理する。
// `Batch` は推論に渡すデータと木への反映に使う評価経路をまとめ、`Pipeline` は収集中と送信済みのバッチを管理する。
// `Pipeline` は推論用データの所有権をチャネルで往復させ、受け渡しのためのコピーを作らない。
// 評価経路は常に探索側が持ち、結果の反映にも未完了の依頼の取り消しにも使う。

use std::collections::{HashMap, hash_map::Entry};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{Scope, ScopedJoinHandle};
use std::time::{Duration, Instant};

use minase_core::{Move, Position};

use super::{SearchCache, apply_policy_temperature, validate_inference_row};
use crate::nn::{Evaluator, INPUT_SIZE, NnError, Query, encode};
use crate::search::SearchJoinError;
use crate::search::clock::SearchClock;
use crate::search::inference::validate_output_shape;
use crate::search::mcts::profile::{DuplicateHistory, SearchProfile};
use crate::search::mcts::{Driver, Error, EvaluationRequest, tree::TreeError};

// 送信済みの1面と収集中の1面を交互に使う。評価経路は常に探索側が持つ。
pub(super) struct Pipeline<'a> {
    pub(super) collecting: Batch<'a>,
    in_flight: Batch<'a>,
    sent_at: Duration,
    requests: SyncSender<Work<'a>>,
    results: Receiver<Inferred<'a>>,
}

impl<'a> Pipeline<'a> {
    // 回収責任を呼び出し側に残す。joinの前にパイプラインを破棄して送受信端を閉じる。
    pub(super) fn spawn(
        scope: &'a Scope<'a, '_>,
        evaluator: &'a mut (dyn Evaluator + Send),
        inputs: Option<&'a mut [Vec<u8>; 2]>,
    ) -> (Self, ScopedJoinHandle<'a, ()>) {
        let (requests, incoming) = mpsc::sync_channel::<Work<'a>>(1);
        let (outgoing, results) = mpsc::sync_channel(1);
        let worker = scope.spawn(move || {
            while let Ok(work) = incoming.recv() {
                if outgoing.send(work.infer(evaluator)).is_err() {
                    break;
                }
            }
        });
        let [first, second] = inputs.map_or([None, None], |[first, second]| {
            [Some(first.as_mut_slice()), Some(second.as_mut_slice())]
        });
        (
            Self {
                collecting: Batch::new(first),
                in_flight: Batch::new(second),
                sent_at: Duration::ZERO,
                requests,
                results,
            },
            worker,
        )
    }

    pub(super) fn outstanding(&self) -> u64 {
        self.in_flight.pending_count()
    }

    pub(super) fn submit(&mut self, clock: &dyn SearchClock) -> Result<(), SearchJoinError> {
        debug_assert_eq!(self.outstanding(), 0);
        debug_assert_ne!(self.collecting.pending_count(), 0);
        let work = std::mem::take(&mut self.collecting.work);
        self.collecting.row_by_hash.clear();
        self.collecting.logits_len = 0;
        self.sent_at = clock.elapsed();
        self.requests
            .send(work)
            .map_err(|_| SearchJoinError::Mcts(Error::InferenceDisconnected))?;
        std::mem::swap(&mut self.collecting, &mut self.in_flight);
        Ok(())
    }

    // `profile.wait` は送信時ではなく受信を選んだ時点から数える。
    // 送信から受信を選ぶまでは次の葉の収集に使える時間であり、結果を待ってはいない。
    pub(super) fn begin_receive(&self, clock: &dyn SearchClock) -> Duration {
        debug_assert_ne!(self.outstanding(), 0);
        clock.elapsed()
    }

    // 推論を受け取り、キャッシュと木に反映し、送信から反映完了までの1依頼あたりの時間を返す。
    #[expect(
        clippy::too_many_arguments,
        reason = "推論結果の反映先である木・キャッシュ・重複履歴と、往復時間の計測に使う時計を別々に借りる"
    )]
    pub(super) fn receive(
        &mut self,
        driver: &mut Driver,
        cache: &mut SearchCache,
        temperature: f32,
        profile: &mut SearchProfile,
        duplicates: Option<&mut DuplicateHistory>,
        clock: &dyn SearchClock,
        started: Duration,
    ) -> Result<Duration, SearchJoinError> {
        let reply = self.results.recv();
        profile.wait += clock.elapsed().saturating_sub(started);
        let Inferred {
            work,
            result,
            evaluate,
            infer,
        } = reply.map_err(|_| SearchJoinError::Mcts(Error::InferenceDisconnected))?;
        let size = work.requests.len();
        self.in_flight.work = work;
        profile.evaluate += evaluate;
        result.map_err(SearchJoinError::Inference)?;
        self.in_flight
            .backup(driver, cache, temperature, profile, duplicates)?;
        let time_per_leaf = clock.elapsed().saturating_sub(self.sent_at) / size as u32;
        profile.record_batch(size, infer);
        Ok(time_per_leaf)
    }

    // 完了していない経路を全て取り消す。推論スレッドが切断しても経路は失われない。
    pub(super) fn cancel(&mut self, driver: &mut Driver) -> Result<(), SearchJoinError> {
        self.in_flight
            .cancel_rows_from(0, driver)
            .and(self.collecting.cancel_rows_from(0, driver))
    }
}

struct BatchRequest {
    position: Box<Position>,
    moves: Vec<Move>,
    hash: u64,
    previous_with_hash: Option<usize>,
    logits_start: usize,
}

struct PendingBackup {
    path: Vec<usize>,
    row: usize,
    logits: std::ops::Range<usize>,
}

// 推論する鍵は一意にし、木への反映は重複も含めて降下順に行う。
#[derive(Default)]
pub(super) struct Batch<'a> {
    work: Work<'a>,
    pending: Vec<PendingBackup>,
    row_by_hash: HashMap<u64, usize>,
    logits_len: usize,
}

impl<'a> Batch<'a> {
    fn new(input: Option<&'a mut [u8]>) -> Self {
        Self {
            work: Work {
                input,
                ..Work::default()
            },
            ..Self::default()
        }
    }

    pub(super) fn pending_count(&self) -> u64 {
        self.pending.len() as u64
    }

    pub(super) fn is_empty(&self) -> bool {
        self.work.requests.is_empty()
    }

    // キャッシュの当たりは直ちに反映し、新たに推論の枠を使ったときだけ`true`を返す。
    pub(super) fn collect(
        &mut self,
        request: EvaluationRequest,
        driver: &mut Driver,
        cache: &SearchCache,
        temperature: f32,
        profile: &mut SearchProfile,
    ) -> Result<bool, SearchJoinError> {
        #[expect(clippy::disallowed_methods, reason = "PV-MCTSの葉の収集を計時する")]
        let started = Instant::now();
        let query = request.query();
        let hash = query_hash(&query);
        if let Some(hit) = cache.find(hash, query.position, query.moves) {
            #[expect(clippy::disallowed_methods, reason = "重複時の葉の収集時間を集計する")]
            let elapsed = started.elapsed();
            profile.select += elapsed;
            #[expect(clippy::disallowed_methods, reason = "重複時のPV-MCTSの伝播を計時する")]
            let backup_started = Instant::now();
            let (logits, value) = cache.output(hit);
            self.work.logits.clear();
            self.work
                .logits
                .extend(logits.iter().map(|logit| logit / temperature));
            if let Err(error) = driver.evaluate(&request, &self.work.logits, value) {
                driver.cancel(&request).map_err(SearchJoinError::Mcts)?;
                return Err(SearchJoinError::Mcts(error));
            }
            #[expect(
                clippy::disallowed_methods,
                reason = "重複時のPV-MCTSの伝播時間を集計する"
            )]
            let elapsed = backup_started.elapsed();
            profile.backup += elapsed;
            profile.cache_hits += 1;
            return Ok(false);
        }
        let unique = self.queue(request, hash);
        #[expect(clippy::disallowed_methods, reason = "PV-MCTSの葉の収集時間を集計する")]
        let elapsed = started.elapsed();
        profile.select += elapsed;
        Ok(unique)
    }

    fn queue(&mut self, request: EvaluationRequest, hash: u64) -> bool {
        let (path, position, moves) = request.into_parts();
        let row = self.work.requests.len();
        let previous_with_hash = match self.row_by_hash.entry(hash) {
            Entry::Vacant(index) => {
                index.insert(row);
                None
            }
            Entry::Occupied(mut index) => {
                let newest = *index.get();
                let mut previous = newest;
                loop {
                    let earlier = &self.work.requests[previous];
                    if earlier.moves == moves && earlier.position == position {
                        let start = earlier.logits_start;
                        self.pending.push(PendingBackup {
                            path,
                            row: previous,
                            logits: start..start + moves.len(),
                        });
                        return false;
                    }
                    let Some(next) = earlier.previous_with_hash else {
                        break;
                    };
                    previous = next;
                }
                index.insert(row);
                Some(newest)
            }
        };
        let start = self.logits_len;
        self.logits_len += moves.len();
        self.work.requests.push(BatchRequest {
            position,
            moves,
            hash,
            previous_with_hash,
            logits_start: start,
        });
        self.pending.push(PendingBackup {
            path,
            row,
            logits: start..self.logits_len,
        });
        true
    }

    pub(super) fn encode(&mut self, profile: &mut SearchProfile) -> Result<(), SearchJoinError> {
        let Some(input) = self.work.input.as_deref_mut() else {
            return Ok(());
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "PV-MCTSの推論入力の符号化を計時する"
        )]
        let started = Instant::now();
        let bytes = input.len();
        let queries = self.work.requests.len();
        let rows = input
            .as_chunks_mut::<INPUT_SIZE>()
            .0
            .get_mut(..queries)
            .ok_or(SearchJoinError::Inference(NnError::EncodedInputLength {
                queries,
                bytes,
            }))?;
        for (row, request) in rows.iter_mut().zip(&self.work.requests) {
            encode(&request.position, row);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "PV-MCTSの推論入力の符号化時間を記録する"
        )]
        let elapsed = started.elapsed();
        *profile.encode.get_or_insert(Duration::ZERO) += elapsed;
        profile.evaluate += elapsed;
        Ok(())
    }

    // 時間の再見積もりで送れなくなった行と、その行を待つ重複だけを取り消す。
    pub(super) fn truncate(
        &mut self,
        size: usize,
        driver: &mut Driver,
    ) -> Result<(), SearchJoinError> {
        if self.work.requests.len() > size {
            self.cancel_rows_from(size, driver)?;
            self.work.requests.truncate(size);
        }
        Ok(())
    }

    fn cancel_rows_from(
        &mut self,
        first: usize,
        driver: &mut Driver,
    ) -> Result<(), SearchJoinError> {
        let mut result = Ok(());
        self.pending.retain(|backup| {
            if backup.row < first {
                return true;
            }
            if let Err(error) = driver.cancel_path(&backup.path)
                && result.is_ok()
            {
                result = Err(error);
            }
            false
        });
        result.map_err(SearchJoinError::Mcts)
    }

    fn backup(
        &mut self,
        driver: &mut Driver,
        cache: &mut SearchCache,
        temperature: f32,
        profile: &mut SearchProfile,
        duplicates: Option<&mut DuplicateHistory>,
    ) -> Result<(), SearchJoinError> {
        #[expect(
            clippy::disallowed_methods,
            reason = "PV-MCTSの推論結果の伝播を計時する"
        )]
        let started = Instant::now();
        let work = &mut self.work;
        // 生の出力が有限でも、温度が1未満なら除算であふれる。部分的に反映する前に拒否する。
        if temperature < 1.0
            && work
                .logits
                .iter()
                .any(|logit| !(logit / temperature).is_finite())
        {
            return Err(SearchJoinError::Mcts(TreeError::InvalidEvaluation.into()));
        }
        if let Some(history) = duplicates {
            history.record_batch(work.requests.iter().map(|request| request.hash));
        }
        let duplicates = self.pending.len() - work.requests.len();
        for (request, &value) in work.requests.drain(..).zip(&work.values) {
            let start = request.logits_start;
            let end = start + request.moves.len();
            cache.insert(
                request.hash,
                request.position,
                request.moves,
                &work.logits[start..end],
                value,
            );
        }
        apply_policy_temperature(&mut work.logits, temperature);
        for (index, backup) in self.pending.iter().enumerate() {
            let result = driver.evaluate_path(
                &backup.path,
                &work.logits[backup.logits.clone()],
                work.values[backup.row],
            );
            if let Err(error) = result {
                // 失敗した経路以降は保持し、終了処理が取り消す。
                drop(self.pending.drain(..index));
                return Err(SearchJoinError::Mcts(error));
            }
        }
        self.pending.clear();
        profile.batch_duplicates += duplicates as u64;
        #[expect(
            clippy::disallowed_methods,
            reason = "PV-MCTSの推論結果の伝播時間を集計する"
        )]
        let elapsed = started.elapsed();
        profile.backup += elapsed;
        Ok(())
    }
}

// バッファを含めてチャネルで往復する。仮想損失を管理する経路は持たない。
#[derive(Default)]
struct Work<'a> {
    requests: Vec<BatchRequest>,
    input: Option<&'a mut [u8]>,
    logits: Vec<f32>,
    values: Vec<f32>,
}

struct Inferred<'a> {
    work: Work<'a>,
    result: Result<(), NnError>,
    evaluate: Duration,
    infer: Option<Duration>,
}

impl<'a> Work<'a> {
    fn infer(mut self, evaluator: &mut dyn Evaluator) -> Inferred<'a> {
        let queries: Vec<_> = self
            .requests
            .iter()
            .map(|request| Query {
                position: &request.position,
                moves: &request.moves,
            })
            .collect();
        #[expect(clippy::disallowed_methods, reason = "PV-MCTSのバッチ評価を計時する")]
        let started = Instant::now();
        let result = if let Some(input) = self.input.as_deref() {
            // 収集側で容量を検査して符号化済み。送信前の幅の制限では先頭の行だけを残す。
            let input = input.as_chunks::<INPUT_SIZE>().0[..queries.len()].as_flattened();
            evaluator.evaluate_encoded(&queries, input, &mut self.logits, &mut self.values)
        } else {
            evaluator.evaluate(&queries, &mut self.logits, &mut self.values)
        };
        let result = result
            .and_then(|()| validate_output_shape(&queries, &self.logits, &self.values))
            .and_then(|()| {
                for (row, (request, &value)) in self.requests.iter().zip(&self.values).enumerate() {
                    let start = request.logits_start;
                    validate_inference_row(
                        row,
                        &self.logits[start..start + request.moves.len()],
                        value,
                    )?;
                }
                Ok(())
            });
        Inferred {
            work: self,
            result,
            evaluate: {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "PV-MCTSのバッチ評価時間を記録する"
                )]
                let elapsed = started.elapsed();
                elapsed
            },
            infer: evaluator.last_inference_time(),
        }
    }
}

// 索引と重複計数に共用する。キャッシュとバッチは当たりの候補を鍵全体で照合する。
fn query_hash(query: &Query<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    query.position.zobrist().hash(&mut hasher);
    query.moves.hash(&mut hasher);
    hasher.finish()
}
