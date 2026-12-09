use super::{Error, Result};
use crate::{
    data::Lookahead,
    nnue::{
        data::MAX_BATCH_SIZE,
        layerstack,
        options::{DeviceKind, TrainingOptions},
        schedule::LrSchedule,
    },
};
use serde::Serialize;
use std::{num::NonZeroU64, path::PathBuf};

/// 学習の入力、係数と実行条件。
#[derive(Clone, Debug, clap::Args, Serialize)]
pub struct Args {
    /// bucket数を1以上4096以下で指定する。1は全局面をメモリに保持する。
    #[arg(long, default_value_t = 1)]
    pub buckets: u32,
    /// Bが2以上のときに必須の、1つのbucketの局面数の上限。
    #[arg(long)]
    pub bucket_positions: Option<u64>,
    /// Bが2以上のときに必須の、実行専用の一時ファイルを置く既存ディレクトリ。
    #[arg(long)]
    pub scratch_dir: Option<PathBuf>,
    /// 実行デバイスを明示する。CUDAが使えない場合はエラーにする。
    #[arg(long, value_enum, default_value_t = DeviceKind::Cuda)]
    pub device: DeviceKind,
    /// 学習率、重み減衰と教師の混合比。
    /// 必須の`--lambda`の適用範囲は[`TrainingOptions::lambda`]に従う。
    #[command(flatten)]
    #[serde(flatten)]
    pub training: TrainingOptions,
    /// 更新ごとに学習率へ掛ける倍率。`constant:<c>`、`exponential:<半減期superbatch>:<下限>`、`cosine:<総長superbatch>:<下限>`。
    #[arg(long, value_parser = clap::value_parser!(LrSchedule))]
    pub lr_schedule: LrSchedule,
    /// MNSDファイルを、全体のレコード順に指定する。
    #[arg(long, required = true, num_args = 1..)]
    pub data: Vec<PathBuf>,
    /// 更新に使う訓練集合を`games:<k>:<r>`または`positions:<k>:<r>`で間引く。k >= 2、0 <= r < k。
    /// 省略時は全件を使う。前処理と検証集合には適用しない。
    #[arg(long, value_name = "SPEC")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub train_subsample: Option<crate::data::TrainSubsample>,
    /// 教師の勝率尺度を正の有限なcp/ロジットで指定する。
    #[arg(long)]
    pub teacher_cp_per_logit: f64,
    /// 全教師のヘッダと照合する規則セット名または規則コード列。
    #[arg(long)]
    pub rules: String,
    /// 設定、ログ、チェックポイント、学習済みネットワークの保存先を指定する。
    #[arg(long)]
    pub output_dir: PathBuf,
    /// 先読みの割引率を0より大きく1より小さい値で指定する。--lookahead-pliesも必要。
    #[arg(long, requires = "lookahead_plies")]
    pub lookahead_gamma: Option<f64>,
    /// 先読み幅を1以上4096以下の手数で指定する。--lookahead-gammaも必要。
    #[arg(long, requires = "lookahead_gamma")]
    pub lookahead_plies: Option<u16>,
    /// 1更新の訓練局面数を指定する。各周の端数は学ばず、訓練局面が1バッチに満たなければエラーにする。
    /// 局面が少ないほど勾配は不正確になり、AdamWはそれでも通常の大きさの1更新を行うためである。
    #[arg(long, default_value_t = 16_384)]
    pub batch: usize,
    /// 再開前の完了分を含むsuperbatch数を1以上で指定する。
    #[arg(long)]
    pub superbatches: NonZeroU64,
    /// 1 superbatchの更新回数を1以上で指定する。
    #[arg(long, default_value = "6104")]
    pub batches_per_superbatch: NonZeroU64,
    /// 全検証集合を評価するsuperbatchの間隔を1以上で指定する。学習の最後にも評価する。
    #[arg(long)]
    pub validation_superbatches: NonZeroU64,
    /// 検証損失が連続して改善しない検証回数。指定すると最小損失の重みを書き出す。
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation_patience: Option<NonZeroU64>,
    /// 初期化、順列作成、検証標本抽出の乱数シードを指定する。
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// 前処理、検証、再開前の実行を含む累積時間の上限を24時間以下で指定する。
    #[arg(long, default_value_t = 24.0)]
    pub time_limit_hours: f64,
    /// 量子化誤差の検査に使う検証局面数の上限を指定する。
    #[arg(long, default_value_t = 10_000)]
    pub validation_sample: usize,
    /// バッチ供給のスレッド数を指定する。省略時は物理コア数から2を引き、最小値を1とする。
    #[arg(long)]
    pub threads: Option<usize>,
    /// 指定ディレクトリの最新チェックポイントから再開する。--output-dirと同じ場所を指定する。
    #[arg(long)]
    pub resume: Option<PathBuf>,
}

impl Args {
    /// ファイルやGPUに触れる前に値と引数の組合せを検査する。
    pub fn validate(&self) -> Result<()> {
        if !(1..=4096).contains(&self.buckets) {
            return Err(Error::Invalid("--buckets must be in 1..=4096").into());
        }
        if self.buckets == 1 {
            if self.bucket_positions.is_some() || self.scratch_dir.is_some() {
                return Err(Error::Invalid(
                    "--bucket-positions and --scratch-dir require --buckets >= 2",
                )
                .into());
            }
        } else {
            if !self.bucket_positions.is_some_and(|n| n > 0) {
                return Err(
                    Error::Invalid("--buckets >= 2 requires positive --bucket-positions").into(),
                );
            }
            if !self.scratch_dir.as_ref().is_some_and(|path| path.is_dir()) {
                return Err(Error::Invalid(
                    "--buckets >= 2 requires an existing --scratch-dir directory",
                )
                .into());
            }
        }
        self.training.validate()?;
        self.lr_schedule.validate()?;
        if !self.teacher_cp_per_logit.is_finite() || self.teacher_cp_per_logit <= 0.0 {
            return Err(layerstack::Error::TeacherScale(self.teacher_cp_per_logit).into());
        }
        self.parsed_rules()?;
        if self.data.is_empty() {
            return Err(Error::Invalid("--data requires at least one file").into());
        }
        if !(1..=MAX_BATCH_SIZE).contains(&self.batch) {
            return Err(
                Error::Invalid("--batch exceeds the reverse-index capacity or is zero").into(),
            );
        }
        self.planned_steps()?;
        if self.validation_patience.is_some()
            && !self
                .superbatches
                .get()
                .is_multiple_of(self.validation_superbatches.get())
        {
            return Err(Error::Invalid(
                "with validation patience the budget must end on a validation interval",
            )
            .into());
        }
        if self.validation_sample == 0 || self.threads == Some(0) {
            return Err(
                Error::Invalid("--validation-sample and --threads must be positive").into(),
            );
        }
        if !self.time_limit_hours.is_finite()
            || !(0.0 < self.time_limit_hours && self.time_limit_hours <= 24.0)
        {
            return Err(Error::Invalid("--time-limit-hours must be finite and in (0, 24]").into());
        }
        self.lookahead()?;
        Ok(())
    }

    /// 名前とコード列を同じ規則の値へ正規化する。
    pub fn parsed_rules(&self) -> Result<minase_core::rules::Rules> {
        let codes = minase_core::rules::parse_rule_set(&self.rules)?;
        Ok(minase_core::rules::Rules::from_codes(&codes)?)
    }

    /// 更新予算の積を、桁あふれを拒否して求める。
    pub fn planned_steps(&self) -> Result<u64> {
        self.superbatches
            .get()
            .checked_mul(self.batches_per_superbatch.get())
            .ok_or_else(|| {
                Error::Invalid("--superbatches times --batches-per-superbatch exceeds u64").into()
            })
    }

    pub(super) fn lookahead(&self) -> Result<Option<Lookahead>> {
        match (self.lookahead_gamma, self.lookahead_plies) {
            (None, None) => Ok(None),
            (Some(gamma), Some(plies)) => Ok(Some(Lookahead::new(gamma, plies)?)),
            _ => Err(Error::Invalid(
                "lookahead requires both --lookahead-gamma and --lookahead-plies",
            )
            .into()),
        }
    }

    pub(super) fn workers(&self) -> Result<usize> {
        crate::nnue::options::workers(self.threads)
    }
}

/// 共通の学習条件に加え、構造固有の引数も学習記録へ保存する。
pub(crate) trait RunArgs: Serialize {
    fn base(&self) -> &Args;
}

impl RunArgs for Args {
    fn base(&self) -> &Args {
        self
    }
}

#[cfg(test)]
mod tests;
