//! PSTの学習、エポック境界での保存、再開を管理する。
//! 新規実行の`--output-dir`は存在しないか空でなければならず、入力MNSDの規則名は初期MNPTと一致しなければならない。
//! 再開時は`--resume`と出力先が同じ場所を指し、`config.json`の`settings`、`inputs`、`preprocessing`が再計算値に一致することを要求する。
//! `latest.npz`の勝率尺度（1ロジットあたりのcp）、学習率、シード、設定も一致し、保存エポックが`--epochs`以下でなければならない。
//! 更新回数は`epoch * ceil(訓練局面数 / batch)`に等しいことを検査する。
//! チェックポイントは[`Checkpoint`]のNPZ形式である。
//! 各エポックは`training.jsonl`、`latest.npz`、改善時の`best.npz`の順に保存する。
//! 最良更新直後に中断した場合は、そのエポックを持つ`latest.npz`から`best.npz`を復旧する。
//!
//! `--output-dir`には次のファイルを保存する。
//!
//! | ファイル | 内容 |
//! | --- | --- |
//! | `config.json` | 引数、再開時に照合する設定、入力の識別情報、前処理結果、再開履歴を保存する。欄は[`configuration`]に定める。 |
//! | `training.jsonl` | 学習前のエポック0と、検証を終えた各エポックの[`EpochRecord`]を1行ずつ保存する。 |
//! | `latest.npz` | 最後に検証を終えたモデル、Adamの状態、進捗、累積秒数、照合用設定をNPZで保存する。 |
//! | `best.npz` | 最良エポックの同じ内容を保存する。 |
//! | `pst.bin` | 最良モデルをFMの次元0のMNPT版3で保存する。 |
//! | `pst-float.npz` | 量子化前の実数PSTを[`super::npz::encode_pst_npz`]の形式で保存する。 |
//! | `summary.json` | 停止理由、最良エポック、量子化検査、初期局面評価を[`Summary`]で保存する。 |
//!
//! 再開で変更できる引数は`--epochs`、`--patience`、`--threads`だけである。
//! `--output-dir`と`--resume`は同じディレクトリを指す。
//! `--data`と`--init`は`settings`から外すが、正規化したパスと識別情報を`inputs`で照合するため、入力ファイルを移動すると再開できない。
//! `fm train`と`joint train`も同じファイル構成を使う。
//! FM学習は重みを`fm.bin`と`fm-float.npz`へ、同時学習はMNPT版3の`pst.bin`と5配列の`pst-float.npz`へ保存する。
//! 各チェックポイントの配列は[`crate::fm::Checkpoint`]と[`crate::joint::Checkpoint`]に定める。

use super::{
    Adam, Args, Batch, Checkpoint, EpochRecord, Error, Model, Progress, RemovalReference,
    RemovalReferenceKind, Result, StopReason, Summary,
    base::{self, Base},
    compute, export,
    record::{append_epoch, configuration, reconcile_log, write_json},
};
use crate::error::ContractError;
use crate::{
    data::{Dataset, build_targets_from_arrays, epoch_permutation},
    nn::{patience_reached, pipeline, update_best, workers},
};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn initial_model(base: &Base) -> Result<Model> {
    let initial: Vec<_> = base
        .linear
        .iter()
        .map(|row| row.map(|v| f32::from(v) / 8.0))
        .collect();
    Model::initialize(&initial, base.cp_per_logit)
}

struct Session {
    args: Args,
    workers: usize,
    dataset: Dataset,
    base: Base,
    teacher_cp_per_logit: Vec<f64>,
    reference: Option<RemovalReference>,
    checkpoint: Checkpoint,
    started: Instant,
    previous_elapsed: f64,
    initial_validation_loss: f64,
}

impl Session {
    fn new(args: Args) -> Result<Self> {
        #[expect(
            clippy::disallowed_methods,
            reason = "PST学習の前処理とセッションを計時する"
        )]
        let started = Instant::now();
        args.validate()?;
        let workers = workers::workers(args.threads)?;
        let base = base::read(&args.init)?;
        let model = initial_model(&base)?;
        let reference = if args.removal_penalty == 0.0 {
            None
        } else {
            Some(match args.removal_reference {
                RemovalReferenceKind::V0 => RemovalReference::v0(),
                RemovalReferenceKind::Init => RemovalReference::new(&base.linear)?,
            })
        };
        // このセッションもDatasetを破棄するまで入力を書き換えない。
        let dataset = Dataset::open(
            &args.data,
            args.lookahead()?,
            std::num::NonZeroUsize::new(workers)
                .ok_or(crate::nn::Error::Invalid("worker count must be positive"))?,
        )?
        .with_lambda(args.lambda)?;
        if dataset.training_indices().is_empty() || dataset.validation_indices().is_empty() {
            return Err(Error::Invalid(
                "training and validation sets must both be nonempty",
            ));
        }
        if dataset
            .headers()
            .any(|header| header.rule_set() != base.rule_set)
        {
            return Err(Error::Invalid("MNSD rule set differs from initial MNPT"));
        }
        let calibration = args
            .teacher_cp_per_logit
            .resolve(&dataset, base.cp_per_logit)?;
        let teacher_cp_per_logit = calibration.target_values();
        let mut config = configuration(&args, workers, &dataset, &calibration, base.cp_per_logit)?;
        let mut checkpoint = Checkpoint {
            optimizer: Adam::new(args.lr)?,
            model,
            progress: Progress {
                epoch: 0,
                best: None,
                elapsed_seconds: 0.0,
                seed: args.seed,
                config: crate::nn::checkpoint::Configuration::from_document(&config.document)?,
            },
        };
        let mut initial_loss = None;
        if let Some(resume) = &args.resume {
            if resume.canonicalize()? != args.output_dir.canonicalize()? {
                return Err(Error::Invalid(
                    "--resume and --output-dir must identify the same directory",
                ));
            }
            let mut saved: Value =
                serde_json::from_slice(&std::fs::read(resume.join("config.json"))?)?;
            crate::nn::checkpoint::Configuration::from_document(&saved)?.check(
                &crate::nn::checkpoint::Configuration::from_document(&config.document)?,
            )?;
            let restored = Checkpoint::read(resume.join("latest.npz"))?;
            restored.progress.check_config(
                &crate::nn::checkpoint::Configuration::from_document(&config.document)?,
            )?;
            if restored.model.cp_per_logit().to_bits() != base.cp_per_logit.to_bits()
                || restored.optimizer.lr() != args.lr
                || restored.progress.seed != args.seed
                || restored.progress.epoch > args.epochs
                || restored.optimizer.step()
                    != restored.progress.epoch
                        * dataset.training_indices().len().div_ceil(args.batch) as u64
            {
                return Err(Error::Invalid(
                    "checkpoint state differs from configuration or progress",
                ));
            }
            checkpoint = restored;
            if checkpoint.progress.best.is_some() {
                recover_best(&args.output_dir, &checkpoint)?;
            }
            initial_loss = Some(reconcile_log(
                &resume.join("training.jsonl"),
                checkpoint.progress.epoch,
            )?);
            saved.get_mut("resumes").and_then(Value::as_array_mut).ok_or(Error::Invalid("configuration resumes must be an array"))?.push(json!({
                "resumed_at_unix_seconds": resumed_at_unix_seconds()?,
                "epochs":args.epochs, "patience":args.patience, "workers":workers, "epoch":checkpoint.progress.epoch}));
            write_json(&args.output_dir.join("config.json"), &saved)?;
        } else {
            if args.output_dir.exists() && std::fs::read_dir(&args.output_dir)?.next().is_some() {
                return Err(Error::Contract(ContractError::OutputNotEmpty));
            }
            std::fs::create_dir_all(&args.output_dir)?;
            #[expect(clippy::disallowed_methods, reason = "PST学習の前処理時間を記録する")]
            let elapsed = started.elapsed();
            config.document["preprocessing_seconds"] = json!(elapsed.as_secs_f64());
            write_json(&args.output_dir.join("config.json"), &config.document)?;
        }
        let previous_elapsed = checkpoint.progress.elapsed_seconds;
        let mut session = Self {
            args,
            workers,
            dataset,
            base,
            teacher_cp_per_logit,
            reference,
            checkpoint,
            started,
            previous_elapsed,
            initial_validation_loss: 0.0,
        };
        if let Some(loss) = initial_loss {
            session.initial_validation_loss = loss;
        } else {
            #[expect(clippy::disallowed_methods, reason = "PST学習の初回検証を計時する")]
            let start = Instant::now();
            let loss = session.validate()?;
            session.initial_validation_loss = loss;
            session.checkpoint.progress.elapsed_seconds = session.elapsed();
            #[expect(clippy::disallowed_methods, reason = "PST学習の初回検証時間を記録する")]
            let record = session.epoch_record(loss, None, start.elapsed().as_secs_f64());
            append_epoch(&session.args.output_dir.join("training.jsonl"), &record)?;
            session.save_latest()?;
        }
        Ok(session)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "PST学習の再開をまたいだ累計時間を記録する"
    )]
    fn elapsed(&self) -> f64 {
        self.previous_elapsed + self.started.elapsed().as_secs_f64()
    }
    fn save_latest(&self) -> Result<()> {
        self.checkpoint
            .write(self.args.output_dir.join("latest.npz"))
    }

    fn validate(&self) -> Result<f64> {
        let mut total = 0.0;
        let chunks: Vec<_> = self
            .dataset
            .validation_indices()
            .chunks(self.args.batch)
            .collect();
        pipeline::ordered::<_, Error>(
            chunks.len(),
            self.workers,
            |index| {
                let batch = Batch::from_indices(&self.dataset, chunks[index])?;
                let targets = targets(
                    &batch,
                    &self.teacher_cp_per_logit,
                    self.dataset.teacher_lambdas(),
                )?;
                compute::validation_sum(&self.checkpoint.model, &batch, &targets)
            },
            |_, loss| {
                total += loss;
                Ok(())
            },
        )?;
        let loss = total / self.dataset.validation_indices().len() as f64;
        if !loss.is_finite() || loss < 0.0 {
            return Err(Error::Invalid("non-finite or negative validation loss"));
        }
        Ok(loss)
    }

    fn train_epoch(&mut self, indices: &[u64]) -> Result<Training> {
        #[expect(clippy::disallowed_methods, reason = "PST学習のエポックを計時する")]
        let started = Instant::now();
        let mut training = Training::default();
        let chunks: Vec<_> = indices.chunks(self.args.batch).collect();
        let dataset = &self.dataset;
        let teacher_cp_per_logit = &self.teacher_cp_per_logit;
        pipeline::ordered::<_, Error>(
            chunks.len(),
            self.workers,
            |index| {
                let batch = Batch::from_indices(dataset, chunks[index])?;
                let targets = targets(&batch, teacher_cp_per_logit, dataset.teacher_lambdas())?;
                Ok((batch, targets))
            },
            |_, (batch, targets)| {
                #[expect(clippy::disallowed_methods, reason = "PST学習の重み更新を計時する")]
                let update = Instant::now();
                let gradients = compute::gradients(
                    &self.checkpoint.model,
                    &batch,
                    &targets,
                    self.reference.as_ref(),
                    self.args.removal_penalty,
                    self.workers,
                )?;
                self.checkpoint
                    .optimizer
                    .update(&mut self.checkpoint.model, &gradients.weights)?;
                #[expect(clippy::disallowed_methods, reason = "PST学習の重み更新時間を集計する")]
                let elapsed = update.elapsed();
                training.update_seconds += elapsed.as_secs_f64();
                training.bce += gradients.losses.bce * batch.len() as f64;
                training.removal += gradients.losses.removal * batch.len() as f64;
                training.positions += batch.len();
                training.steps += 1;
                Ok(())
            },
        )?;
        #[expect(
            clippy::disallowed_methods,
            reason = "PST学習のエポックの所要時間を記録する"
        )]
        let elapsed = started.elapsed();
        training.seconds = elapsed.as_secs_f64();
        Ok(training)
    }

    fn advance(&mut self) -> Result<bool> {
        if epoch_stop_reason(
            &self.checkpoint.progress,
            self.args.epochs,
            self.args.patience,
        )
        .is_some()
        {
            return Ok(false);
        }
        let epoch = self.checkpoint.progress.epoch + 1;
        let indices = epoch_permutation(self.dataset.training_indices(), self.args.seed, epoch);
        let training = self.train_epoch(&indices)?;
        #[expect(
            clippy::disallowed_methods,
            reason = "PST学習のエポック後の検証を計時する"
        )]
        let started = Instant::now();
        let loss = self.validate()?;
        #[expect(
            clippy::disallowed_methods,
            reason = "PST学習のエポック後の検証時間を記録する"
        )]
        let seconds = started.elapsed().as_secs_f64();
        let improved = update_best(&mut self.checkpoint.progress.best, epoch, loss)?;
        self.checkpoint.progress.epoch = epoch;
        self.checkpoint.progress.elapsed_seconds = self.elapsed();
        let record = self.epoch_record(loss, Some(&training), seconds);
        append_epoch(&self.args.output_dir.join("training.jsonl"), &record)?;
        // latestを永続化した後、best公開直前の中断は再開時に復旧する。
        self.save_latest()?;
        if improved {
            self.checkpoint
                .write(self.args.output_dir.join("best.npz"))?;
        }
        eprintln!(
            "epoch {epoch}: train_loss={:.9} removal_loss={:.9} validation_loss={loss:.9}",
            training.bce / training.positions as f64,
            training.removal / training.positions as f64
        );
        Ok(true)
    }

    fn epoch_record(
        &self,
        loss: f64,
        training: Option<&Training>,
        validation_seconds: f64,
    ) -> EpochRecord {
        let train_loss = training.map(|t| t.bce / t.positions as f64);
        let removal_loss = training.map(|t| t.removal / t.positions as f64);
        EpochRecord {
            device: "cpu",
            epoch: self.checkpoint.progress.epoch,
            train_loss,
            removal_loss,
            total_loss: train_loss
                .zip(removal_loss)
                .map(|(bce, removal)| bce + self.args.removal_penalty * removal),
            validation_loss: loss,
            samples: self.dataset.validation_indices().len(),
            training_seconds: training.map(|t| t.seconds),
            validation_seconds,
            training_positions_per_second: training.map(|t| t.positions as f64 / t.seconds),
            update_seconds: training.map(|t| t.update_seconds / t.steps as f64),
            elapsed_seconds: self.checkpoint.progress.elapsed_seconds,
            steps: training.map_or(0, |t| t.steps),
            total_steps: self.checkpoint.optimizer.step(),
        }
    }

    fn finish(mut self) -> Result<Summary> {
        let stopped_by = epoch_stop_reason(
            &self.checkpoint.progress,
            self.args.epochs,
            self.args.patience,
        )
        .ok_or(Error::Invalid(
            "training stopped without a stopping condition",
        ))?;
        self.checkpoint.progress.elapsed_seconds = self.elapsed();
        self.save_latest()?;
        let best = self
            .checkpoint
            .progress
            .best
            .ok_or(Error::Invalid("training has no best epoch"))?;
        let mut summary = Summary {
            status: "error",
            reason: None,
            stopped_by,
            convergence: None,
            last_epoch: self.checkpoint.progress.epoch,
            best_epoch: Some(best.epoch),
            best_validation_loss: Some(best.validation_loss),
            initial_validation_loss: Some(self.initial_validation_loss),
            improved_over_epoch_zero: Some(best.validation_loss < self.initial_validation_loss),
            total_steps: self.checkpoint.optimizer.step(),
            elapsed_seconds: self.checkpoint.progress.elapsed_seconds,
            quantization: None,
            initial_position_score: None,
        };
        let result = (|| {
            let checkpoint = read_best(&self.args.output_dir, &self.checkpoint)?;
            export::write_best(
                &self.dataset,
                &checkpoint,
                &self.args.output_dir,
                &self.base,
                self.args.validation_sample,
            )
        })();
        let (report, initial_score) = match result {
            Ok(report) => report,
            Err(error) => {
                summary.reason = Some(error.to_string());
                write_json(&self.args.output_dir.join("summary.json"), &summary)?;
                return Err(error);
            }
        };
        let passed = report.passed;
        summary.status = if passed {
            "candidate"
        } else {
            "quantization_error"
        };
        summary.quantization = Some(report);
        summary.initial_position_score = Some(initial_score);
        let failure = Error::Contract(ContractError::Quantization);
        if !passed {
            summary.reason = Some(failure.to_string());
        }
        write_json(&self.args.output_dir.join("summary.json"), &summary)?;
        if !passed {
            return Err(failure);
        }
        Ok(summary)
    }
}

#[derive(Default)]
struct Training {
    bce: f64,
    removal: f64,
    positions: usize,
    steps: u64,
    seconds: f64,
    update_seconds: f64,
}

fn read_best(directory: &Path, latest: &Checkpoint) -> Result<Checkpoint> {
    let saved = Checkpoint::read(directory.join("best.npz"))?;
    saved.progress.check_config(&latest.progress.config)?;
    if saved.progress.best != latest.progress.best
        || saved
            .progress
            .best
            .is_none_or(|best| best.epoch != saved.progress.epoch)
    {
        return Err(Error::Invalid(
            "best checkpoint disagrees with latest checkpoint",
        ));
    }
    Ok(saved)
}

fn recover_best(directory: &Path, latest: &Checkpoint) -> Result<()> {
    let best = latest
        .progress
        .best
        .ok_or(Error::Invalid("checkpoint has no best epoch"))?;
    let path = directory.join("best.npz");
    if path.exists() {
        let saved = Checkpoint::read(&path)?;
        saved.progress.check_config(&latest.progress.config)?;
        if saved.progress.best == Some(best) && saved.progress.epoch == best.epoch {
            return Ok(());
        }
        if saved.progress.epoch >= best.epoch {
            return Err(Error::Invalid(
                "best checkpoint disagrees with latest checkpoint",
            ));
        }
    }
    if latest.progress.epoch != best.epoch {
        return Err(Error::Invalid("best checkpoint is missing or inconsistent"));
    }
    latest.write(&path)
}

/// 初期検証、CPU学習、チェックポイント保存、最良PSTの書き出しを行う。
pub fn run(args: Args) -> Result<Summary> {
    let mut session = Session::new(args)?;
    loop {
        match session.advance() {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                write_json(
                    &session.args.output_dir.join("summary.json"),
                    &json!({"status":"error", "reason":error.to_string(), "last_epoch":session.checkpoint.progress.epoch, "elapsed_seconds":session.elapsed()}),
                )?;
                return Err(error);
            }
        }
    }
    session.finish()
}

fn targets(batch: &Batch, teacher_cp_per_logit: &[f64], lambdas: &[f64]) -> Result<Vec<f32>> {
    Ok(build_targets_from_arrays(
        batch.teacher_scores(),
        batch.teacher_classes(),
        batch.outcomes(),
        teacher_cp_per_logit,
        lambdas,
    )?)
}

fn epoch_stop_reason(progress: &Progress, epochs: u64, patience: u64) -> Option<StopReason> {
    if patience_reached(progress.best, progress.epoch, patience) {
        Some(StopReason::EarlyStopping)
    } else if progress.epoch >= epochs {
        Some(StopReason::MaxEpochs)
    } else {
        None
    }
}

#[expect(clippy::disallowed_methods, reason = "PST学習を再開した日時を記録する")]
fn resumed_at_unix_seconds() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

#[cfg(test)]
mod tests;
