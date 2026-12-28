//! CUDAまたはCPUで、指定したsuperbatch数だけNNUEを学習する。
//!
//! 1 superbatchは`--batches-per-superbatch`回の更新であり、教師の1周とは独立した単位である。
//! 間引き後の訓練局面数をM、`--batch`の局面数をmとすると、1周の更新回数は`U = floor(M/m)`となる。
//! 周ごとに訓練集合の全体を一様に並べ替える。
//! superbatchの境界は周の途中に来てよく、同じ周の順列を境界を越えて保持する。
//! 各更新はm局面で行い、周の末尾の端数はその周では学ばない。訓練局面が1バッチに満たなければエラーにする。
//! 局面が少ないほど勾配は不正確になり、AdamWはそれでも通常の大きさの1更新を行うためである。
//! 学習率の倍率は、`--lr-schedule`、完了した更新回数、`--batches-per-superbatch`だけで決まる。
//!
//! 新規実行では学習前に全検証集合を評価し、更新0回の行を`training.jsonl`に記録する。
//! 予定のsuperbatch数をN、`--validation-superbatches`の間隔をVとすると、k番目のsuperbatchの終了時に、kがVで割り切れるか`k = N`なら全検証集合を評価する。
//! 検証しなかったsuperbatchの検証損失は`null`とし、`--validation-patience`を指定すると、更新後の最小損失を採った重みを保存し、指定回数改善しなければ止まる。
//! superbatchの終了時は計算結果を回収して重みと最適化器の状態を取得し、必要な検証、ログの追記、`latest.npz`の保存の順に進む。
//! この保存を確定の時点とし、先読みしただけのバッチと、検証を含めて時間内に完了しなかったsuperbatchの更新は採用しない。
//!
//! | ファイル | 内容 |
//! | --- | --- |
//! | config.json | 引数、照合用の設定と入力、前処理、デバイス名、再開履歴。 |
//! | training.jsonl | 学習前の検証と、完了したsuperbatchごとの[`SuperbatchRecord`]。 |
//! | latest.npz | 確定した重み、最適化器の状態、superbatch数、更新数、累積時間。 |
//! | best.npz | 検証で選ぶ場合の最良の重みと最適化器の状態。 |
//! | nnue.bin | 選択した重みを量子化したtatara形式。 |
//! | summary.json | 予定と完了のsuperbatch数と更新数、停止理由、検証と量子化の結果、駒除去差分の符号反転。 |
//!
//! 新規実行の出力先は存在しないか空でなければならない。
//! 累積時間には前処理と検証、再開前の実行を含む。
//! 時間の上限で予定の更新を完了できなければ、`summary.json`の状態を`incomplete`とし、CLIは終了コード1を返す。
//! この場合は`nnue.bin`を書かず、確定済みの`latest.npz`があれば残して再開に用いる。
//! 学習前の検証も完了していなければ、チェックポイントは作らない。

mod args;
pub(crate) mod backend;
mod pipeline;
mod record;
mod store;
mod subsample;
pub(super) mod supply;
use crate::{
    data::{Dataset, epoch_permutation},
    nnue::data::{BatchSlot, FeatureSet},
};
pub use args::Args;
pub(crate) use backend::{TrainerBackend, Validation};
pub use record::SuperbatchRecord;
use record::{append_resume, append_superbatch, configuration, reconcile_log, write_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fmt,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use store::Store;
use supply::{Batch, Build, Order, Ordered};

/// 学習ループの確定済み進捗。構造固有の配列を含まない。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    /// 保存を確定したsuperbatch数。
    pub completed_superbatches: u64,
    /// 保存を確定した更新数。
    pub completed_steps: u64,
    /// 再開前を含む累積秒数。
    pub elapsed_seconds: f64,
    /// 再開時に照合する設定、入力と前処理。
    pub config: crate::nn::checkpoint::Configuration,
}
impl Progress {
    pub(crate) fn validate(&self) -> Result<()> {
        if !self.elapsed_seconds.is_finite() || self.elapsed_seconds < 0.0 {
            return Err(Error::Invalid("invalid checkpoint elapsed time").into());
        }
        Ok(())
    }
}

/// 学習を継続できない引数または停止条件。
#[derive(Debug)]
pub enum Error {
    /// 引数または保存状態が契約に違反する。
    Invalid(&'static str),
    /// 予定した更新回数に達する前に時間上限へ達した。
    Incomplete,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Incomplete => f.write_str(
                "time limit reached before completing the planned training; resume to continue",
            ),
        }
    }
}
impl std::error::Error for Error {}
/// 原因の型を保持する学習の処理結果。
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// 学習を停止した理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// 予定のsuperbatch数を完了した。
    Completed,
    /// 指定回数の検証で最小損失を更新しなかった。
    ValidationPatience,
    /// 再開前を含む時間の上限に達した。
    TimeLimit,
}

impl fmt::Display for StopReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Completed => "completed",
            Self::ValidationPatience => "validation_patience",
            Self::TimeLimit => "time_limit",
        })
    }
}

/// 予定と確定済みの進捗、および最終の検査結果。
/// candidateだけが終了コード0であり、それ以外は1で終了する。
#[derive(Debug, Serialize)]
pub struct Summary {
    /// candidate、incomplete、errorのいずれか。
    pub status: &'static str,
    /// 失敗または未完了の理由。
    pub reason: Option<String>,
    /// 停止の理由。
    pub stopped_by: StopReason,
    /// 予定したsuperbatch数。
    pub planned_superbatches: u64,
    /// 確定したsuperbatch数。
    pub completed_superbatches: u64,
    /// 予定した更新回数。
    pub planned_steps: u64,
    /// 確定した更新回数。
    pub completed_steps: u64,
    /// 更新回数を1周の更新回数で割った周回数。
    pub epochs: f64,
    /// 最後に確定した検証損失。初期検証も未完了ならnull。
    pub final_validation_loss: Option<f64>,
    /// 書き出した重みのsuperbatch。未完了ならnull。
    pub selected_superbatch: Option<u64>,
    /// 書き出した重みの全検証集合での平均損失。
    pub selected_validation_loss: Option<f64>,
    /// 再開前を含む累積秒数。
    pub elapsed_seconds: f64,
    /// 量子化誤差の検査結果。
    pub quantization: Option<Value>,
    /// 同じ検証標本の駒除去差分の符号反転。合否の判定には使わない。
    pub removal_sign: Option<crate::diagnostics::RemovalSignReport>,
}

// 前回までに保存した秒数と、今回の実行で経過した秒数の和を返す。
fn cumulative_elapsed_seconds(previous_seconds: f64, current: Duration) -> f64 {
    previous_seconds + current.as_secs_f64()
}

/// 検証の打ち切り、更新の完了、時間の上限の順に優先する。
fn stopping_condition(
    progress: &Progress,
    args: &Args,
    validation: &record::ValidationHistory,
) -> Option<StopReason> {
    if args
        .validation_patience
        .is_some_and(|p| validation.unimproved >= p.get())
    {
        Some(StopReason::ValidationPatience)
    } else if progress.completed_superbatches == args.superbatches.get() {
        Some(StopReason::Completed)
    } else if progress.elapsed_seconds >= args.time_limit_hours * 3600.0 {
        Some(StopReason::TimeLimit)
    } else {
        None
    }
}

/// 同じ周の並べ替えをsuperbatchの境界を越えて保持する。
enum Epoch<'a> {
    Memory(Vec<u64>),
    Spill(crate::data::EpochReader<'a>),
}

struct Session<B> {
    args: Args,
    workers: usize,
    dataset: Arc<Store>,
    selection: subsample::Selection,
    steps_per_epoch: u64,
    teacher_cp_per_logit: Vec<f64>,
    progress: Progress,
    backend: B,
    started: Instant,
    previous_elapsed: f64,
    validation: record::ValidationHistory,
    gpu_used_bytes: Option<usize>,
    gpu_total_bytes: Option<usize>,
}

impl<B: TrainerBackend> Session<B> {
    fn new(
        args: Args,
        architecture: Value,
        initialize: impl FnOnce(&Args, Progress) -> Result<(B, Progress)>,
    ) -> Result<Self> {
        #[expect(
            clippy::disallowed_methods,
            reason = "NNUE学習の前処理とセッションを計時する"
        )]
        let started = Instant::now();
        #[expect(
            clippy::disallowed_methods,
            reason = "NNUE学習を再開した日時を記録する"
        )]
        let resumed_at = SystemTime::now();
        args.validate()?;
        let workers = args.workers()?;
        let mut dataset = Store::open(&args, workers)?;
        if dataset.training_count() == 0 || dataset.validation_count() == 0 {
            return Err(
                Error::Invalid("training and validation sets must both be nonempty").into(),
            );
        }
        dataset.check_rules(args.parsed_rules()?)?;
        let selection = subsample::Selection::new(&mut dataset, args.train_subsample)?;
        let steps_per_epoch = selection.positions / args.batch as u64;
        if steps_per_epoch == 0 {
            return Err(Error::Invalid(
                "training positions after subsampling are fewer than --batch",
            )
            .into());
        }
        let mut dataset_info = store::DatasetInfo::from(&dataset);
        dataset_info.subsample = selection.summary.as_ref();
        let teacher_cp_per_logit = vec![args.teacher_cp_per_logit; dataset_info.classes.len()];
        let mut config =
            configuration(&args, workers, dataset_info, architecture, steps_per_epoch)?;
        let expected = crate::nn::checkpoint::Configuration::from_document(&config)?;
        let initial_progress = Progress {
            completed_superbatches: 0,
            completed_steps: 0,
            elapsed_seconds: 0.0,
            config: expected.clone(),
        };
        let mut validation = record::ValidationHistory::default();
        let saved_config = if let Some(resume) = &args.resume {
            if resume.canonicalize()? != args.output_dir.canonicalize()? {
                return Err(Error::Invalid(
                    "--resume and --output-dir must identify the same directory",
                )
                .into());
            }
            let saved: Value = serde_json::from_slice(&std::fs::read(resume.join("config.json"))?)?;
            if saved.get("resumes").and_then(Value::as_array).is_none() {
                return Err(Error::Invalid("configuration resumes must be an array").into());
            }
            crate::nn::checkpoint::Configuration::from_document(&saved)?.check(&expected)?;
            Some(saved)
        } else {
            if args.output_dir.exists() && std::fs::read_dir(&args.output_dir)?.next().is_some() {
                return Err(Error::Invalid(
                    "output directory is not empty; use --resume to continue a run",
                )
                .into());
            }
            None
        };
        let (backend, progress) = initialize(&args, initial_progress)?;
        progress.validate()?;
        progress.config.check(&expected)?;
        if progress.completed_superbatches > args.superbatches.get()
            || progress
                .completed_superbatches
                .checked_mul(args.batches_per_superbatch.get())
                != Some(progress.completed_steps)
            || backend.step() != progress.completed_steps
        {
            return Err(
                Error::Invalid("checkpoint progress differs from requested updates").into(),
            );
        }
        let name = backend.name();
        if let Some(saved) = &saved_config {
            if saved.get("device_name") != Some(&json!(name)) {
                return Err(
                    Error::Invalid("resume device differs from the recorded device").into(),
                );
            }
        } else {
            std::fs::create_dir_all(&args.output_dir)?;
            config["device_name"] = json!(name);
            let memory = backend.memory()?;
            config["gpu_memory_used_bytes"] = json!(memory.map(|(used, _)| used));
            config["gpu_memory_total_bytes"] = json!(memory.map(|(_, total)| total));
            #[expect(clippy::disallowed_methods, reason = "NNUE学習の前処理時間を記録する")]
            let elapsed = started.elapsed();
            config["preprocessing_seconds"] = json!(elapsed.as_secs_f64());
            write_json(&args.output_dir.join("config.json"), &config)?;
        }
        if let Some(resume) = &args.resume {
            validation = reconcile_log(
                &resume.join("training.jsonl"),
                progress.completed_superbatches,
                args.validation_patience
                    .map(|_| args.validation_superbatches),
            )?;
        }
        let previous_elapsed = progress.elapsed_seconds;
        let memory = backend.memory()?;
        let mut session = Self {
            args,
            workers,
            dataset: Arc::new(dataset),
            selection,
            steps_per_epoch,
            teacher_cp_per_logit,
            progress,
            backend,
            started,
            previous_elapsed,
            validation,
            gpu_used_bytes: memory.map(|(used, _)| used),
            gpu_total_bytes: memory.map(|(_, total)| total),
        };
        if let Some(mut saved) = saved_config {
            session.persist_best_if_current()?;
            for name in ["nnue.bin", "summary.json"] {
                match std::fs::remove_file(session.args.output_dir.join(name)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
            }
            append_resume(
                &session.args.output_dir.join("config.json"),
                &mut saved,
                &session.args,
                session.workers,
                session.progress.completed_superbatches,
                resumed_at,
            )?;
        }
        if session.validation.last.is_none() && !session.expired() {
            #[expect(clippy::disallowed_methods, reason = "NNUE学習の初回検証を計時する")]
            let validation_started = Instant::now();
            if let Some(validation) = session.validate()? {
                session.validation.record(0, validation.loss());
                session.progress.elapsed_seconds = session.elapsed();
                #[expect(
                    clippy::disallowed_methods,
                    reason = "NNUE学習の初回検証時間を記録する"
                )]
                let elapsed = validation_started.elapsed();
                let record =
                    session.superbatch_record(Some((&validation, elapsed.as_secs_f64())), None)?;
                append_superbatch(&session.log_path(), &record)?;
                session.save_latest()?;
            }
        }
        Ok(session)
    }

    // latest.npzを先に確定する。最良時点で2ファイルの保存の間に中断しても再開時に復元できる。
    fn persist_best_if_current(&mut self) -> Result<()> {
        if self.args.validation_patience.is_some()
            && let Some((best, _)) = self.validation.best
        {
            let path = self.args.output_dir.join("best.npz");
            if best == self.progress.completed_superbatches {
                self.backend.save_checkpoint(&path, &self.progress)?;
            } else if !path.is_file() {
                return Err(Error::Invalid("missing best validation checkpoint").into());
            }
        }
        Ok(())
    }

    fn stopping_condition(&self) -> Option<StopReason> {
        stopping_condition(&self.progress, &self.args, &self.validation)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "NNUE学習の累計時間を記録し打ち切りを判定する"
    )]
    fn elapsed(&self) -> f64 {
        self.elapsed_at(Instant::now())
    }

    // 今回の実行の開始時刻から指定時刻までの経過を、累計の今回分とする。
    fn elapsed_at(&self, now: Instant) -> f64 {
        cumulative_elapsed_seconds(
            self.previous_elapsed,
            now.saturating_duration_since(self.started),
        )
    }
    fn expired(&self) -> bool {
        self.elapsed() >= self.args.time_limit_hours * 3600.0
    }
    fn deadline(&self) -> Instant {
        self.started
            + Duration::from_secs_f64(
                (self.args.time_limit_hours * 3600.0 - self.previous_elapsed).max(0.0),
            )
    }
    fn log_path(&self) -> std::path::PathBuf {
        self.args.output_dir.join("training.jsonl")
    }
    fn save_latest(&mut self) -> Result<()> {
        self.backend.flush_pending_loss()?;
        self.backend
            .save_checkpoint(&self.args.output_dir.join("latest.npz"), &self.progress)
    }
    fn memory(&mut self) -> Result<()> {
        if let Some((used, total)) = self.backend.memory()? {
            self.gpu_used_bytes = self.gpu_used_bytes.max(Some(used));
            self.gpu_total_bytes = Some(total);
        }
        Ok(())
    }

    fn validate(&mut self) -> Result<Option<Validation>> {
        self.backend.flush_pending_loss()?;
        let request = StoreValidation {
            store: &self.dataset,
            feature_set: self.backend.feature_set(),
            teacher_cp_per_logit: &self.teacher_cp_per_logit,
            batch: self.args.batch,
            workers: self.workers,
            deadline: self.deadline(),
        };
        let validation = request.evaluate(
            &mut self.backend,
            &mut self.gpu_used_bytes,
            &mut self.gpu_total_bytes,
        )?;
        self.memory()?;
        Ok(validation)
    }

    /// 各周の読み手を維持し、superbatchごとに確定する。
    fn train(&mut self) -> Result<()> {
        let dataset = Arc::clone(&self.dataset);
        let mut epoch = None;
        while self.advance(&dataset, &mut epoch)? {}
        Ok(())
    }

    fn advance<'a>(&mut self, dataset: &'a Store, epoch: &mut Option<Epoch<'a>>) -> Result<bool> {
        self.progress.elapsed_seconds = self.elapsed();
        if self.stopping_condition().is_some() {
            return Ok(false);
        }
        self.memory()?;
        #[expect(
            clippy::disallowed_methods,
            reason = "NNUE学習のスーパーバッチを計時する"
        )]
        let training_started = Instant::now();
        let deadline = self.deadline();
        let steps_per_epoch = self.steps_per_epoch;
        let mut remaining = self.args.batches_per_superbatch.get();
        let mut training = pipeline::Training::default();
        while remaining > 0 {
            if self.expired() {
                return Ok(false);
            }
            let offset = self.backend.step() % steps_per_epoch;
            let steps = remaining.min(steps_per_epoch - offset);
            if epoch.is_none() {
                let number = self.backend.step() / steps_per_epoch + 1;
                *epoch = Some(match dataset {
                    Store::Memory(dataset) => Epoch::Memory(epoch_permutation(
                        self.selection.indices(dataset),
                        self.args.seed,
                        number,
                    )),
                    Store::Spill(store) => {
                        let Some(mut reader) = store.epoch(self.args.seed, number, deadline)?
                        else {
                            return Ok(false);
                        };
                        // 再開時だけ同じ順列を作り直し、確定した更新の局面を読み飛ばす。
                        for _ in 0..offset {
                            if self.expired() {
                                return Ok(false);
                            }
                            if reader.next_chunk(self.args.batch)?.is_none() {
                                return Err(Error::Invalid(
                                    "checkpoint cursor exceeds training epoch",
                                )
                                .into());
                            }
                        }
                        Epoch::Spill(reader)
                    }
                });
            }
            let options = pipeline::BatchOptions {
                feature_set: self.backend.feature_set(),
                batch: self.args.batch,
                schedule: self.args.lr_schedule,
                batches_per_superbatch: self.args.batches_per_superbatch,
                steps,
                deadline,
            };
            let part = match (dataset, epoch.as_mut()) {
                (Store::Memory(dataset), Some(Epoch::Memory(indices))) => {
                    let start = usize::try_from(offset * self.args.batch as u64)?;
                    let end = usize::try_from((offset + steps) * self.args.batch as u64)?;
                    pipeline::train_batches(
                        pipeline::Supply {
                            dataset,
                            indices: &indices[start..end],
                            teacher_cp_per_logit: &self.teacher_cp_per_logit,
                            workers: self.workers,
                            options,
                        },
                        &mut self.backend,
                    )?
                }
                (Store::Spill(store), Some(Epoch::Spill(reader))) => pipeline::train_spill_batches(
                    store,
                    reader,
                    self.workers,
                    &self.teacher_cp_per_logit,
                    options,
                    &mut self.backend,
                )?,
                _ => return Err(Error::Invalid("training cursor does not match its store").into()),
            };
            let Some(part) = part else {
                return Ok(false);
            };
            training.append(part)?;
            remaining -= steps;
            if offset + steps == steps_per_epoch {
                *epoch = None;
            }
        }
        self.gpu_used_bytes = self.gpu_used_bytes.max(training.gpu_used_bytes);
        self.gpu_total_bytes = training.gpu_total_bytes;
        self.backend.flush_pending_loss()?;
        let mut candidate = self.progress.clone();
        candidate.completed_superbatches += 1;
        candidate.completed_steps = self.backend.step();
        #[expect(
            clippy::disallowed_methods,
            reason = "NNUE学習のスーパーバッチの所要時間を記録する"
        )]
        let training_seconds = training_started.elapsed().as_secs_f64();
        let k = candidate.completed_superbatches;
        let validation = if k.is_multiple_of(self.args.validation_superbatches.get())
            || k == self.args.superbatches.get()
        {
            #[expect(clippy::disallowed_methods, reason = "NNUE学習の定期検証を計時する")]
            let started = Instant::now();
            let Some(validation) = self.validate()? else {
                return Ok(false);
            };
            #[expect(
                clippy::disallowed_methods,
                reason = "NNUE学習の定期検証時間を記録する"
            )]
            let elapsed = started.elapsed();
            Some((validation, elapsed.as_secs_f64()))
        } else {
            None
        };
        if self.expired() {
            return Ok(false);
        }
        candidate.elapsed_seconds = self.elapsed();
        let previous = std::mem::replace(&mut self.progress, candidate);
        let saved = (|| {
            let record = self.superbatch_record(
                validation.as_ref().map(|(v, seconds)| (v, *seconds)),
                Some((&training, training_seconds)),
            )?;
            append_superbatch(&self.log_path(), &record)?;
            self.save_latest()
        })();
        if let Err(error) = saved {
            self.progress = previous;
            return Err(error);
        }
        if let Some((validation, _)) = &validation {
            self.validation.record(k, validation.loss());
            self.persist_best_if_current()?;
        }
        let validation_loss = match &validation {
            Some((validation, _)) => format!("{:.9}", validation.loss()),
            None => "-".to_owned(),
        };
        eprintln!(
            "superbatch {k}: updates={} train_loss={:.9} validation_loss={validation_loss}",
            self.progress.completed_steps,
            training.loss / training.positions as f64,
        );
        Ok(true)
    }

    fn superbatch_record(
        &mut self,
        validation: Option<(&Validation, f64)>,
        training: Option<(&pipeline::Training, f64)>,
    ) -> Result<SuperbatchRecord> {
        Ok(SuperbatchRecord {
            device: self.args.device,
            superbatch: self.progress.completed_superbatches,
            epochs: self.progress.completed_steps as f64 / self.steps_per_epoch as f64,
            train_loss: training.map(|(t, _)| t.loss / t.positions as f64),
            validation_loss: validation.map(|(v, _)| v.loss()),
            statistics: self.backend.statistics(validation.map(|(v, _)| v))?,
            validation_seconds: validation.map(|(_, seconds)| seconds),
            training_seconds: training.map(|(_, seconds)| seconds),
            training_positions_per_second: training
                .map(|(t, seconds)| t.positions as f64 / seconds),
            update_seconds: training.map(|(t, _)| t.compute_seconds / t.steps as f64),
            gpu_memory_used_bytes: self.gpu_used_bytes,
            gpu_memory_total_bytes: self.gpu_total_bytes,
            elapsed_seconds: self.progress.elapsed_seconds,
            steps: training.map_or(0, |(t, _)| t.steps),
            total_steps: self.progress.completed_steps,
            lr_multiplier_first: training.and_then(|(t, _)| t.first_multiplier),
            lr_multiplier_last: training.and_then(|(t, _)| t.last_multiplier),
        })
    }

    // 保存し直す累計の経過秒をテストが既知の時刻で確かめられるよう、時刻を返す `now` を受け取る。
    // 本番は `Instant::now` を渡す。
    // 停止理由を決める前、最終検証の結果を記録するとき、および再保存に先立つ進捗の更新時に時刻を読む。
    // チェックポイントを保存し直すのは、検証済みの進捗がある場合だけである。
    fn finish(mut self, now: impl Fn() -> Instant) -> Result<Summary> {
        self.backend.flush_pending_loss()?;
        self.progress.elapsed_seconds = self.elapsed_at(now());
        let mut stopped_by = self.stopping_condition().ok_or(Error::Invalid(
            "training stopped without a stopping condition",
        ))?;
        let completed = self.progress.completed_superbatches;
        // Nを保存済みkまで短縮した再開では、kの検証がまだ行われていないことがある。
        if stopped_by == StopReason::Completed
            && self.validation.last.map(|(k, _)| k) != Some(completed)
        {
            #[expect(clippy::disallowed_methods, reason = "NNUE学習の最終検証を計時する")]
            let started = Instant::now();
            if let Some(validation) = self.validate()? {
                record::complete_final_validation(
                    &self.log_path(),
                    &validation,
                    self.backend.statistics(Some(&validation))?,
                    {
                        #[expect(
                            clippy::disallowed_methods,
                            reason = "NNUE学習の最終検証時間を記録する"
                        )]
                        let elapsed = started.elapsed();
                        elapsed.as_secs_f64()
                    },
                    self.elapsed_at(now()),
                )?;
                self.validation.record(completed, validation.loss());
            } else {
                stopped_by = StopReason::TimeLimit;
            }
        }
        self.progress.elapsed_seconds = self.elapsed_at(now());
        // 未確定の更新は採用せず、費やした時間だけを保存する。
        if self.validation.last.is_some() {
            self.save_latest()?;
        }
        let mut summary = Summary {
            status: "error",
            reason: None,
            stopped_by,
            planned_superbatches: self.args.superbatches.get(),
            completed_superbatches: self.progress.completed_superbatches,
            planned_steps: self.args.planned_steps()?,
            completed_steps: self.progress.completed_steps,
            epochs: self.progress.completed_steps as f64 / self.steps_per_epoch as f64,
            final_validation_loss: self.validation.last.map(|(_, loss)| loss),
            selected_superbatch: None,
            selected_validation_loss: None,
            elapsed_seconds: self.progress.elapsed_seconds,
            quantization: None,
            removal_sign: None,
        };
        if stopped_by == StopReason::TimeLimit {
            summary.status = "incomplete";
            eprintln!(
                "superbatches: {completed}; updates: {}; stopped_by: {stopped_by}; status: incomplete",
                self.progress.completed_steps
            );
            summary.reason = Some(Error::Incomplete.to_string());
            write_json(&self.args.output_dir.join("summary.json"), &summary)?;
            return Err(Error::Incomplete.into());
        }
        let samples = self
            .dataset
            .validation_sample(self.args.validation_sample, self.args.seed)?;
        let path = self.args.output_dir.join("nnue.bin");
        let exported = (|| -> Result<()> {
            let selected = if self.args.validation_patience.is_some() {
                self.validation.best
            } else {
                self.validation.last
            }
            .ok_or(Error::Invalid("no validation result for export"))?;
            let best = self.args.output_dir.join("best.npz");
            let checkpoint = (selected.0 != completed).then_some((best.as_path(), selected.0));
            summary.quantization = Some(self.backend.export(&path, &samples, checkpoint)?);
            summary.selected_superbatch = Some(selected.0);
            summary.selected_validation_loss = Some(selected.1);
            summary.removal_sign = Some(crate::diagnostics::measure_removal_sign(&path, &samples)?);
            Ok(())
        })();
        match exported {
            Ok(()) => {
                summary.status = "candidate";
            }
            Err(error) => {
                summary.reason = Some(error.to_string());
                write_json(&self.args.output_dir.join("summary.json"), &summary)?;
                return Err(error);
            }
        }
        write_json(&self.args.output_dir.join("summary.json"), &summary)?;
        Ok(summary)
    }
}

/// 供給元に応じて検証バッチを読み、共通の順序で集計する。
struct StoreValidation<'a> {
    store: &'a Store,
    feature_set: FeatureSet,
    teacher_cp_per_logit: &'a [f64],
    batch: usize,
    workers: usize,
    deadline: Instant,
}
impl StoreValidation<'_> {
    /// 各バッチの前後で期限を確認し、時間切れなら未完了として返す。
    fn evaluate(
        &self,
        backend: &mut impl TrainerBackend,
        gpu_used_bytes: &mut Option<usize>,
        gpu_total_bytes: &mut Option<usize>,
    ) -> Result<Option<Validation>> {
        match self.store {
            Store::Memory(dataset) => ValidationSet {
                dataset,
                feature_set: self.feature_set,
                indices: dataset.validation_indices(),
                teacher_cp_per_logit: self.teacher_cp_per_logit,
                batch: self.batch,
                workers: self.workers,
                deadline: self.deadline,
            }
            .evaluate(backend, gpu_used_bytes, gpu_total_bytes),
            Store::Spill(store) => {
                if deadline_now() >= self.deadline {
                    return Ok(None);
                }
                if let Some((used, total)) = backend.memory()? {
                    *gpu_used_bytes = (*gpu_used_bytes).max(Some(used));
                    *gpu_total_bytes = Some(total);
                }
                let batch = std::num::NonZeroUsize::new(self.batch)
                    .ok_or(Error::Invalid("batch size must be positive"))?;
                let count = usize::try_from(store.validation_count().div_ceil(batch.get() as u64))?;
                let build = Build {
                    feature_set: self.feature_set,
                    batch: self.batch,
                    scales: self.teacher_cp_per_logit,
                };
                let order = Order {
                    workers: self.workers,
                    deadline: Some(self.deadline),
                };
                let mut chunks = store.validation_chunks(self.batch);
                let mut remaining = count;
                build
                    .spill(
                        count,
                        store.teacher_lambdas(),
                        order,
                        move || {
                            let chunk = chunks.next().transpose()?;
                            remaining -= 1;
                            // 満杯の最終バッチの後ろにある空ファイルも、長さを検査する。
                            if remaining == 0
                                && chunk.is_some()
                                && deadline_now() < self.deadline
                                && chunks.next().transpose()?.is_some()
                            {
                                return Err(crate::data::Error::Invalid(
                                    "validation stream exceeded its batch count",
                                ));
                            }
                            Ok(chunk)
                        },
                        |batches| {
                            validate_supplied(
                                batches,
                                |batch, values| backend.validate_step(batch, values),
                                || deadline_now() >= self.deadline,
                            )
                        },
                    )
                    .map_err(supply::caller_error)?
            }
        }
    }
}

/// 全検証集合への借用と評価条件。
struct ValidationSet<'a> {
    dataset: &'a Dataset,
    feature_set: FeatureSet,
    indices: &'a [u64],
    teacher_cp_per_logit: &'a [f64],
    batch: usize,
    workers: usize,
    deadline: Instant,
}

impl ValidationSet<'_> {
    /// 学習状態を共有借用して評価器を作り、各検証バッチの前後に同じ期限を検査する。
    /// 時間切れなら`None`を返し、呼び手は検証結果を記録しない。
    fn evaluate(
        &self,
        backend: &mut impl TrainerBackend,
        gpu_used_bytes: &mut Option<usize>,
        gpu_total_bytes: &mut Option<usize>,
    ) -> Result<Option<Validation>> {
        if deadline_now() >= self.deadline {
            return Ok(None);
        }
        if let Some((used, total)) = backend.memory()? {
            *gpu_used_bytes = (*gpu_used_bytes).max(Some(used));
            *gpu_total_bytes = Some(total);
        }
        let build = Build {
            feature_set: self.feature_set,
            batch: self.batch,
            scales: self.teacher_cp_per_logit,
        };
        let order = Order {
            workers: self.workers,
            deadline: Some(self.deadline),
        };
        build
            .memory(self.dataset, self.indices, order, |batches| {
                validate_supplied(
                    batches,
                    |batch, values| backend.validate_step(batch, values),
                    || deadline_now() >= self.deadline,
                )
            })
            .map_err(supply::caller_error)?
    }
}

fn validate_supplied(
    batches: &mut Ordered<'_, Batch>,
    mut evaluate: impl FnMut(&BatchSlot, &[f32]) -> Result<Validation>,
    expired: impl Fn() -> bool,
) -> Result<Option<Validation>> {
    validate_batches(
        0..batches.len(),
        |_| {
            batches
                .use_next(|Batch { slot, targets }| evaluate(&slot, &targets))
                .map_err(supply::caller_error)?
                .transpose()
        },
        expired,
    )
}

/// 全検証バッチを集計し、各バッチの前後に期限を検査する。
/// 最終バッチの後も検査し、期限を過ぎたら`None`を返す。
/// 呼び手はそのsuperbatchのログ追記とチェックポイント保存を行わない。
fn validate_batches<T>(
    batches: impl IntoIterator<Item = T>,
    mut evaluate: impl FnMut(T) -> Result<Option<Validation>>,
    expired: impl Fn() -> bool,
) -> Result<Option<Validation>> {
    let mut total: Option<Validation> = None;
    for batch in batches {
        if expired() {
            return Ok(None);
        }
        let Some(statistics) = evaluate(batch)? else {
            if expired() {
                return Ok(None);
            }
            return Err(Error::Invalid(
                "batch worker stopped before completing the requested validation",
            )
            .into());
        };
        statistics.validate()?;
        if let Some(total) = &mut total {
            total.append(statistics);
        } else {
            total = Some(statistics);
        }
        // 最終バッチの後も期限を確認し、検証完了が期限を越えたsuperbatchを採用しない。
        if expired() {
            return Ok(None);
        }
    }
    if total.is_none() && expired() {
        return Ok(None);
    }
    let total = total.ok_or(Error::Invalid("empty validation set"))?;
    total.validate()?;
    Ok(Some(total))
}

/// 指定デバイスで検証と更新を行い、停止条件に達したら採用する重みを書き出す。
/// 学習ループ中のエラーでは、最後に確定したsuperbatch数と更新回数を報告する。
pub(crate) fn run_with<B: TrainerBackend>(
    args: Args,
    architecture: Value,
    initialize: impl FnOnce(&Args, Progress) -> Result<(B, Progress)>,
) -> Result<Summary> {
    let mut session = Session::new(args, architecture, initialize)?;
    if let Err(error) = session.train() {
        write_json(
            &session.args.output_dir.join("summary.json"),
            &json!({
                "status": "error", "reason": error.to_string(),
                "completed_superbatches": session.progress.completed_superbatches,
                "completed_steps": session.progress.completed_steps, "elapsed_seconds": session.elapsed(),
            }),
        )?;
        return Err(error);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "NNUE学習の終了処理に実時間の時計を渡す"
    )]
    let now = Instant::now;
    session.finish(now)
}

#[expect(
    clippy::disallowed_methods,
    reason = "学習や検証を指定された期限で打ち切る"
)]
fn deadline_now() -> Instant {
    Instant::now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{SpillStore, is_validation},
        nnue::{
            data::build_targets,
            layerstack::{Checkpoint, trainer::Trainer},
            options::{DeviceKind, TrainingOptions},
            schedule::LrSchedule,
        },
        test_support::nnue_args as valid_args,
    };
    use minase::training::records::{
        Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind,
        Value as TeacherValue, Writer,
    };
    use minase_core::{Color, GameResult, Position, WinReason};
    use std::{
        cell::Cell,
        fs,
        num::NonZeroU64,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct ValidationFixture(PathBuf);

    impl ValidationFixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "nnue-ordered-validation-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn write(&self) -> PathBuf {
            let path = self.0.join("validation.mnsd");
            let seed = 11;
            let header = Header::new(
                minase_core::Rules::JCSA,
                "1".repeat(40),
                [1; 32],
                TeacherKind::AlphaBeta,
                200,
                seed,
            )
            .unwrap();
            let mut writer = Writer::new(fs::File::create(&path).unwrap(), header).unwrap();
            let mut games: Vec<_> = (0..)
                .filter(|&game| is_validation(seed, game))
                .take(7)
                .collect();
            games.push((0..).find(|&game| !is_validation(seed, game)).unwrap());
            games.sort_unstable();
            for game in games {
                let record = GameRecord::new(
                    game,
                    Origin::RandomSelfplay,
                    Outcome::Game(GameResult::Win {
                        winner: Color::Black,
                        reason: WinReason::Resignation,
                    }),
                    0,
                    Position::initial(),
                    vec![
                        Entry::new(
                            None,
                            TeacherValue::AlphaBeta(20 + game as i16),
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
            path
        }
    }

    impl Drop for ValidationFixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn cpu_session(fixture: &ValidationFixture) -> Session<Trainer> {
        let args = Args {
            buckets: 1,
            bucket_positions: None,
            scratch_dir: None,
            device: DeviceKind::Cpu,
            training: TrainingOptions::new(0.75),
            lr_schedule: LrSchedule::Constant { multiplier: 1.0 },
            data: vec![fixture.write()],
            train_subsample: None,
            teacher_cp_per_logit: 1072.65,
            rules: "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard".into(),
            output_dir: fixture.0.join("output"),
            lookahead_gamma: None,
            lookahead_plies: None,
            batch: 1,
            superbatches: NonZeroU64::new(2).unwrap(),
            batches_per_superbatch: NonZeroU64::MIN,
            validation_superbatches: NonZeroU64::MIN,
            validation_patience: None,
            seed: 11,
            time_limit_hours: 1.0,
            validation_sample: 1,
            threads: Some(1),
            resume: None,
        };
        Session::new(args, json!({"kind": "LayerStack"}), Trainer::new).unwrap()
    }

    #[test]
    fn superbatch_record_reports_positions_per_training_second() {
        let fixture = ValidationFixture::new();
        let mut session = cpu_session(&fixture);
        let validation = session.validate().unwrap().unwrap();
        let training = pipeline::Training {
            loss: 6.0,
            compute_seconds: 0.5,
            steps: 2,
            positions: 12,
            ..Default::default()
        };
        let record = session
            .superbatch_record(Some((&validation, 2.0)), Some((&training, 3.0)))
            .unwrap();
        assert_eq!(record.training_seconds, Some(3.0));
        assert_eq!(record.training_positions_per_second, Some(4.0));
        assert_eq!(record.validation_seconds, Some(2.0));
        assert_eq!(record.update_seconds, Some(0.25));
        assert_eq!(record.train_loss, Some(0.5));
        assert_eq!(record.steps, 2);
    }

    #[test]
    fn expired_session_saves_cumulative_time_without_changing_committed_weights() {
        let fixture = ValidationFixture::new();
        let mut session = cpu_session(&fixture);
        let dataset = Arc::clone(&session.dataset);
        assert!(session.advance(&dataset, &mut None).unwrap());

        session.previous_elapsed = 7_200.0;
        session.progress.elapsed_seconds = 7_200.0;
        session.save_latest().unwrap();
        let path = session.args.output_dir.join("latest.npz");
        let committed = Checkpoint::read(&path).unwrap();
        assert_eq!(committed.progress.completed_steps, 1);

        let now = session.started + Duration::from_secs(3);
        let error = session.finish(|| now).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<Error>(),
            Some(Error::Incomplete)
        ));
        let saved = Checkpoint::read(path).unwrap();
        assert_eq!(saved.progress.elapsed_seconds, 7_203.0);
        assert_eq!(saved.progress.completed_steps, 1);
        assert!(
            saved.parameters == committed.parameters,
            "committed weights changed"
        );
    }

    #[test]
    fn validation_patience_stops_at_the_configured_count() {
        let mut args = valid_args();
        args.superbatches = 3.try_into().unwrap();
        args.validation_patience = Some(2.try_into().unwrap());
        args.time_limit_hours = 1.0;
        let mut progress = Progress {
            completed_superbatches: 2,
            completed_steps: 2,
            elapsed_seconds: 3599.0,
            config: crate::nn::checkpoint::Configuration::from_document(
                &json!({"settings": {}, "inputs": {}, "preprocessing": {}}),
            )
            .unwrap(),
        };
        let mut history = record::ValidationHistory::default();
        for k in 1..=2 {
            history.record(k, 0.5);
        }
        assert_eq!(stopping_condition(&progress, &args, &history), None);
        progress.elapsed_seconds = 3600.0;
        assert_eq!(
            stopping_condition(&progress, &args, &history),
            Some(StopReason::TimeLimit)
        );
        progress.completed_superbatches = 3;
        progress.completed_steps = 3;
        assert_eq!(
            stopping_condition(&progress, &args, &history),
            Some(StopReason::Completed)
        );
        history.record(3, 0.5);
        assert_eq!(
            stopping_condition(&progress, &args, &history),
            Some(StopReason::ValidationPatience)
        );

        args.superbatches = 8.try_into().unwrap();
        progress.elapsed_seconds = 3599.0;
        let mut history = record::ValidationHistory::default();
        for (step, loss, expected) in [
            (1, 0.5, None),
            (2, 0.5, None),
            (3, 0.25, None),
            (4, 0.25, None),
            (5, 0.25, Some(StopReason::ValidationPatience)),
        ] {
            progress.completed_superbatches = step;
            progress.completed_steps = step;
            history.record(step, loss);
            assert_eq!(
                stopping_condition(&progress, &args, &history),
                expected,
                "superbatch {step}"
            );
        }
    }

    #[test]
    fn resume_without_patience_can_change_validation_interval() {
        use super::backend::{Buffer, Queue, StepMetrics};
        use std::path::Path;

        struct CountingBackend(u64);

        impl TrainerBackend for CountingBackend {
            fn name(&self) -> &str {
                "counting backend"
            }

            fn feature_set(&self) -> FeatureSet {
                FeatureSet::A
            }

            fn step(&self) -> u64 {
                self.0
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
                self.0 += 1;
                Ok(Some(StepMetrics {
                    loss_sum: targets.len() as f64,
                    positions: targets.len(),
                    compute_seconds: 0.0,
                }))
            }

            fn flush_pending_loss(&mut self) -> Result<Option<StepMetrics>> {
                Ok(None)
            }

            fn validate_step(&mut self, _: &BatchSlot, targets: &[f32]) -> Result<Validation> {
                Ok(Validation {
                    loss_sum: targets.len() as f64,
                    positions: targets.len(),
                    sums: Default::default(),
                })
            }

            fn statistics(&mut self, _: Option<&Validation>) -> Result<Value> {
                Ok(json!({}))
            }

            fn save_checkpoint(&mut self, path: &Path, progress: &Progress) -> Result<()> {
                write_json(path, progress)
            }

            fn export(
                &mut self,
                _: &Path,
                _: &[(Position, Color)],
                _: Option<(&Path, u64)>,
            ) -> Result<Value> {
                panic!("this test stops at the committed checkpoint")
            }
        }

        let fixture = ValidationFixture::new();
        let mut args = valid_args();
        args.data = vec![fixture.write()];
        args.output_dir = fixture.0.join("run");
        args.superbatches = NonZeroU64::new(3).unwrap();
        args.validation_superbatches = NonZeroU64::new(4).unwrap();
        let architecture = json!({"kind": "Counting"});
        let mut session = Session::new(args, architecture.clone(), |_, progress| {
            Ok((CountingBackend(0), progress))
        })
        .unwrap();
        let store = Arc::clone(&session.dataset);
        let mut epoch = None;
        for _ in 0..3 {
            assert!(session.advance(&store, &mut epoch).unwrap());
        }
        let rows = fs::read_to_string(session.log_path()).unwrap();
        let recorded: Vec<_> = rows
            .lines()
            .map(|line| {
                let row: SuperbatchRecord = serde_json::from_str(line).unwrap();
                (row.superbatch, row.validation_loss)
            })
            .collect();
        assert_eq!(
            recorded,
            [(0, Some(1.0)), (1, None), (2, None), (3, Some(1.0))]
        );

        let mut args = session.args;
        args.resume = Some(args.output_dir.clone());
        args.superbatches = NonZeroU64::new(5).unwrap();
        args.validation_superbatches = NonZeroU64::new(2).unwrap();
        let mut resumed = Session::new(args, architecture, |args, _| {
            let progress: Progress =
                serde_json::from_slice(&fs::read(args.output_dir.join("latest.npz"))?)?;
            Ok((CountingBackend(progress.completed_steps), progress))
        })
        .expect("validation frequency can change when resuming without patience");
        let store = Arc::clone(&resumed.dataset);
        assert!(resumed.advance(&store, &mut None).unwrap());
        let rows = fs::read_to_string(resumed.log_path()).unwrap();
        let last: SuperbatchRecord = serde_json::from_str(rows.lines().last().unwrap()).unwrap();
        assert_eq!(
            (last.superbatch, last.total_steps, last.validation_loss),
            (4, 4, Some(1.0))
        );
    }

    #[test]
    fn completed_superbatch_is_recoverable_before_finish() {
        use crate::nnue::simple::{Checkpoint, trainer::Trainer};

        let fixture = ValidationFixture::new();
        let mut args = valid_args();
        args.data = vec![fixture.write()];
        args.output_dir = fixture.0.join("run");
        let mut session = Session::new(args, json!({"kind": "Simple", "H": 2}), |args, p| {
            Trainer::create(args, p, 2)
        })
        .unwrap();
        let store = Arc::clone(&session.dataset);
        assert!(session.advance(&store, &mut None).unwrap());
        let checkpoint = Checkpoint::read(session.args.output_dir.join("latest.npz")).unwrap();
        let rows = fs::read_to_string(session.log_path()).unwrap();
        let last: SuperbatchRecord = serde_json::from_str(rows.lines().last().unwrap()).unwrap();
        assert_eq!((last.superbatch, last.total_steps), (1, 1));
        assert_eq!(
            (
                checkpoint.progress.completed_superbatches,
                checkpoint.optimizer.step
            ),
            (1, 1)
        );
    }

    #[test]
    fn supply_validation_matches_serial_bits_including_tail_and_final_deadline() {
        let fixture = ValidationFixture::new();
        let path = [fixture.write()];
        let workers = 2.try_into().unwrap();
        let dataset = Dataset::open(&path, None, workers)
            .unwrap()
            .with_lambda(0.75)
            .unwrap();
        let spill = SpillStore::create(&path, None, workers, &fixture.0, 2, 100)
            .unwrap()
            .with_lambda(0.75)
            .unwrap();
        let indices = dataset.validation_indices();
        assert_eq!(indices.len(), 7);
        let build = Build {
            feature_set: FeatureSet::A,
            batch: 2,
            scales: &[200.0],
        };
        let reference: Vec<_> = indices
            .chunks(2)
            .map(|indices| {
                let slot = BatchSlot::build(&dataset, FeatureSet::A, indices).unwrap();
                let targets = build_targets(&slot, &[200.0], dataset.teacher_lambdas()).unwrap();
                (slot, targets)
            })
            .collect();
        // The first sum loses small terms; the signed statistic cancels after the third batch.
        let loss = [1e16_f64, 1.0, 1.0, 1.0];
        let signed = [1e16_f64, 1.0, -1e16, 1.0];
        let order = Order {
            workers: 3,
            deadline: None,
        };
        let caller = std::thread::current().id();
        for from_spill in [false, true] {
            for expire_at_end in [false, true] {
                let mut next = 0;
                let expired = Cell::new(false);
                let consume = |batches: &mut Ordered<'_, Batch>| {
                    validate_supplied(
                        batches,
                        |slot, targets| {
                            assert_eq!(std::thread::current().id(), caller);
                            let (expected_slot, expected_targets) = &reference[next];
                            assert_eq!(slot, expected_slot);
                            assert!(
                                targets
                                    .iter()
                                    .map(|x| x.to_bits())
                                    .eq(expected_targets.iter().map(|x| x.to_bits()))
                            );
                            let result = Validation {
                                loss_sum: loss[next],
                                positions: slot.len(),
                                sums: [("signed".into(), signed[next])].into(),
                            };
                            next += 1;
                            expired.set(expire_at_end && next == reference.len());
                            Ok(result)
                        },
                        || expired.get(),
                    )
                };
                let result = if from_spill {
                    let mut chunks = spill.validation_chunks(2);
                    build.spill(
                        reference.len(),
                        spill.teacher_lambdas(),
                        order,
                        || chunks.next().transpose(),
                        consume,
                    )
                } else {
                    build.memory(&dataset, indices, order, consume)
                }
                .unwrap()
                .unwrap();
                assert_eq!(next, 4);
                if expire_at_end {
                    assert!(result.is_none());
                } else {
                    let result = result.unwrap();
                    assert_eq!(result.positions, 7);
                    assert_eq!(result.loss_sum.to_bits(), 1e16_f64.to_bits());
                    assert_eq!(result.sums["signed"].to_bits(), 1.0_f64.to_bits());
                }
            }
        }
    }

    #[test]
    fn validation_weights_each_position_and_rejects_nonfinite_loss() {
        let total = validate_batches(
            [(2, 0.0), (1, 0.75)],
            |(positions, loss_sum)| {
                Ok(Some(Validation {
                    loss_sum,
                    positions,
                    sums: Default::default(),
                }))
            },
            || false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(total.positions, 3);
        assert_eq!(total.loss(), 0.25);
        assert!(
            validate_batches(
                [1],
                |_| Ok(Some(Validation {
                    loss_sum: f64::NAN,
                    positions: 1,
                    sums: Default::default(),
                })),
                || false
            )
            .is_err()
        );
    }
}
