use super::{
    AdamW, Error, OptimizerConfig, Parameter, Parameters, Result, SPEC, Scale,
    optimizer::{initial_marks, validate_marks},
};
use crate::nn::{
    AdamWGroup,
    checkpoint::{Reader, Writer},
};
use crate::nnue::train::Progress;
use minase_core::rules::{Rules, parse_rule_set};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FT_UPDATE_MARKS: &str = "ft_update_marks";

/// 学習の軌跡を定める設定。総superbatch数、時間上限、スレッド数は含めない。
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// 第1層の幅。
    pub width: usize,
    /// 教師尺度と出力の除数。
    pub scale: Scale,
    /// 教師生成と照合する規則セット。
    pub rules: Rules,
    /// 探索値と対局結果を混合する比率。
    pub lambda: f64,
    /// 初期化のシード。
    pub seed: u64,
    /// 最適化器の基準係数。
    pub optimizer: OptimizerConfig,
}
impl Settings {
    /// 教師混合比、規則の組合せ、および最適化器の係数を検査する。
    pub fn validate(&self) -> Result<()> {
        super::model::check_width(self.width)?;
        if !self.lambda.is_finite() || !(0.0..=1.0).contains(&self.lambda) {
            return Err(Error::Invalid("lambda"));
        }
        let codes = Vec::from(self.rules);
        Rules::from_codes(&codes).map_err(|_| Error::Invalid("rules"))?;
        self.optimizer.validate()
    }

    pub(super) fn check_compatible(&self, current: &Self) -> Result<()> {
        current.validate()?;
        if self != current {
            return Err(Error::SettingsMismatch);
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    architecture: String,
    feature_set: String,
    rules: String,
    progress: Progress,
}

/// HalfKP_vm Simpleの全パラメータ、最適化器の状態、および再開条件。
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    /// 自由パラメータ。
    pub parameters: Parameters,
    /// 両モーメントと完了した更新回数。
    pub optimizer: AdamW,
    /// 更新が必要な実の第1層の行。行番号順で、仮想行は含まない。
    pub ft_update_marks: Vec<bool>,
    /// 再開時に照合する設定。
    pub settings: Settings,
    /// 確定した学習進捗と入力の照合情報。
    pub progress: Progress,
}
impl Checkpoint {
    /// 新規学習のモーメントをゼロで初期化し、範囲外の第1層の重みに印を付ける。
    pub fn new(parameters: Parameters, settings: Settings, progress: Progress) -> Result<Self> {
        Self::validate_progress(&progress, 0)?;
        parameters.validate()?;
        settings.validate()?;
        if parameters.width() != settings.width {
            return Err(Error::SettingsMismatch);
        }
        Ok(Self {
            ft_update_marks: initial_marks(&parameters, None),
            parameters,
            optimizer: AdamW::new(settings.optimizer, settings.width)?,
            settings,
            progress,
        })
    }

    fn validate_progress(progress: &Progress, step: u64) -> Result<()> {
        if !progress.elapsed_seconds.is_finite()
            || progress.elapsed_seconds < 0.0
            || progress.completed_steps != step
        {
            return Err(Error::Invalid("checkpoint progress"));
        }
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        Self::validate_progress(&self.progress, self.optimizer.step)?;
        self.parameters.validate()?;
        self.optimizer.validate()?;
        self.settings.validate()?;
        if self.optimizer.config != self.settings.optimizer
            || self.parameters.width() != self.settings.width
            || self.optimizer.m.width() != self.settings.width
        {
            return Err(Error::SettingsMismatch);
        }
        Ok(())
    }
    /// 名前、型、形状を固定した無圧縮NPZへ保存する。
    /// weights、m、vの各接頭辞でParameterの全配列をf32の行優先で記録する。
    /// ft_update_marksには実の第1層の行ごとに1バイトの真偽値を記録する。
    /// メタデータは構造、特徴集合、規則を持ち、残りの設定と更新数は数値配列に保存する。
    pub fn encode(&self, output: impl std::io::Write) -> Result<()> {
        self.validate()?;
        validate_marks(&self.parameters, &self.optimizer, &self.ft_update_marks)?;
        let s = &self.settings;
        let mut w = Writer::with_metadata(
            output,
            "simple",
            &Metadata {
                architecture: "Simple".into(),
                feature_set: super::SPEC.arch_name().into(),
                rules: s.rules.to_string(),
                progress: self.progress.clone(),
            },
        )?;
        w.scalar("width", s.width as u64)?;
        w.scalar("teacher_scale", s.scale.teacher())?;
        w.scalar("fv_scale", s.scale.divisor() as u64)?;
        w.scalar("lambda", s.lambda)?;
        w.scalar("seed", s.seed)?;
        w.scalar("step", self.optimizer.step)?;
        w.values(
            "optimizer_groups",
            &[2, 2],
            &[
                s.optimizer.ft.lr,
                s.optimizer.ft.weight_decay,
                s.optimizer.head.lr,
                s.optimizer.head.weight_decay,
            ],
        )?;
        w.mask(FT_UPDATE_MARKS, &self.ft_update_marks)?;
        for (prefix, params) in [
            ("weights", &self.parameters),
            ("m", &self.optimizer.m),
            ("v", &self.optimizer.v),
        ] {
            for p in Parameter::ALL {
                w.values(
                    &format!("{prefix}.{}", p.name()),
                    &p.dimensions(s.width),
                    &params[p],
                )?;
            }
        }
        Ok(w.finish()?)
    }
    /// 配列の集合、型、形状、数値、および設定の整合性を厳密に検査する。
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        Self::read_from(bytes)
    }
    fn read_from(input: impl std::io::Read) -> Result<Self> {
        let (mut r, meta): (_, Metadata) = Reader::with_metadata(input, "simple")?;
        let width = usize::try_from(r.scalar::<u64>("width")?)
            .map_err(|_| Error::Invalid("checkpoint width"))?;
        super::model::check_width(width)?;
        if meta.architecture != "Simple" || meta.feature_set != super::SPEC.arch_name() {
            return Err(Error::Invalid("checkpoint architecture, features or width"));
        }
        let scale = Scale::new(r.scalar("teacher_scale")?)?;
        if r.scalar::<u64>("fv_scale")? != scale.divisor() as u64 {
            return Err(Error::Invalid("checkpoint output divisor"));
        }
        let rules = Rules::from_codes(
            &parse_rule_set(&meta.rules).map_err(|_| Error::Invalid("checkpoint rules"))?,
        )
        .map_err(|_| Error::Invalid("checkpoint rules"))?;
        let lambda = r.scalar("lambda")?;
        let seed = r.scalar("seed")?;
        let step = r.scalar("step")?;
        let groups = r.values::<f64>("optimizer_groups", &[2, 2])?;
        let config = OptimizerConfig {
            ft: AdamWGroup {
                lr: groups[0],
                weight_decay: groups[1],
            },
            head: AdamWGroup {
                lr: groups[2],
                weight_decay: groups[3],
            },
        };
        let mut read = |prefix| -> Result<Parameters> {
            let mut params = Parameters::zeros(width)?;
            for p in Parameter::ALL {
                params[p].copy_from_slice(
                    &r.values::<f32>(&format!("{prefix}.{}", p.name()), &p.dimensions(width))?,
                );
            }
            Ok(params)
        };
        let parameters = read("weights")?;
        let m = read("m")?;
        let v = read("v")?;
        // Only absence denotes a checkpoint that predates the marks.
        let marks = match r.mask(FT_UPDATE_MARKS, SPEC.dimensions()) {
            Ok(marks) => Some(marks),
            Err(crate::nn::Error::Format("missing checkpoint array")) => None,
            Err(error) => return Err(error.into()),
        };
        r.finish()?;
        let mut checkpoint = Self {
            progress: meta.progress,
            parameters,
            optimizer: AdamW { m, v, step, config },
            ft_update_marks: Vec::new(),
            settings: Settings {
                width,
                scale,
                rules,
                lambda,
                seed,
                optimizer: config,
            },
        };
        checkpoint.validate()?;
        checkpoint.ft_update_marks = match marks {
            Some(marks) => {
                validate_marks(&checkpoint.parameters, &checkpoint.optimizer, &marks)?;
                marks
            }
            None => initial_marks(&checkpoint.parameters, Some(&checkpoint.optimizer)),
        };
        Ok(checkpoint)
    }
    /// 再開条件だけを比較する。実行予算はこの型の入力に含まれない。
    pub fn check_settings(&self, current: &Settings) -> Result<()> {
        self.settings.check_compatible(current)
    }
    /// 一時ファイルからの改名で原子的に書き込む。
    pub fn write(&self, path: impl AsRef<Path>) -> Result<()> {
        crate::nn::atomic_write_with(path.as_ref(), |output| self.encode(output))
    }
    /// ファイルを読み、decodeと同じ検査を行う。
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        Self::read_from(std::io::BufReader::new(std::fs::File::open(path)?))
    }
}
