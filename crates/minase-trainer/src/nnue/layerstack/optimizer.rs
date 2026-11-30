use super::{Error, Parameter, Parameters, Result};
use crate::nn::AdamWGroup;

/// 第1層と後段のAdamWの係数。バイアスは全て後段群に属する。
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct OptimizerConfig {
    /// 第1層の重みとPSQT。
    pub ft: AdamWGroup,
    /// 第1層バイアス、L1、共有L1、L2、およびL3。
    pub head: AdamWGroup,
}
impl Default for OptimizerConfig {
    fn default() -> Self {
        let group = AdamWGroup {
            lr: 0.001,
            weight_decay: 0.0,
        };
        Self {
            ft: group,
            head: group,
        }
    }
}
impl OptimizerConfig {
    /// 両群の学習率と重み減衰を検査する。
    pub fn validate(self) -> Result<()> {
        self.ft.validate()?;
        self.head.validate()?;
        Ok(())
    }
}

// CPU and CUDA use the same rounded step constants and f32 element arithmetic.
pub(super) struct Coefficients {
    pub correction1: f32,
    pub correction2: f32,
    pub lr: f32,
    pub decay: f32,
}
impl Coefficients {
    pub fn for_step(step: u64, config: OptimizerConfig, multiplier: f64) -> Result<[Self; 2]> {
        if !multiplier.is_finite() || multiplier <= 0.0 {
            return Err(Error::Invalid("learning rate multiplier"));
        }
        let correction1 = (1.0 - 0.9_f64.powf(step as f64)) as f32;
        let correction2 = (1.0 - 0.999_f64.powf(step as f64)) as f32;
        let positive_finite = |value: f32| value.is_finite() && value > 0.0;
        if !positive_finite(correction1) || !positive_finite(correction2) {
            return Err(Error::Invalid("AdamW bias correction"));
        }
        let for_group = |group: AdamWGroup| {
            let lr = group.lr * multiplier;
            let decay = 1.0 - lr * group.weight_decay;
            let lr = lr as f32;
            let max_decay = f64::from(f32::MAX);
            if !positive_finite(lr) || !(-max_decay..=max_decay).contains(&decay) {
                return Err(Error::Invalid(
                    "AdamW scaled learning rate or decay overflow",
                ));
            }
            Ok(Self {
                correction1,
                correction2,
                lr,
                decay: decay as f32,
            })
        };
        Ok([for_group(config.ft)?, for_group(config.head)?])
    }

    fn update(&self, value: &mut f32, g: f32, m: &mut f32, v: &mut f32) {
        *value *= self.decay;
        *m += (g - *m) * 0.1;
        *v = *v * 0.999 + (g * g) * 0.001;
        *value -= self.lr * (*m / self.correction1) / ((*v / self.correction2).sqrt() + 1e-8);
    }
}

/// 両モーメントと更新回数を保持するAdamW。β1=0.9、β2=0.999、ε=1e-8。
#[derive(Clone, Debug, PartialEq)]
pub struct AdamW {
    /// 各自由パラメータの1次モーメント。
    pub m: Parameters,
    /// 各自由パラメータの2次モーメント。
    pub v: Parameters,
    /// 完了した更新回数。
    pub step: u64,
    /// 予定による倍率を掛ける前の群の係数。
    pub config: OptimizerConfig,
}
impl AdamW {
    /// 群の係数を検査し、両モーメントを0で初期化する。
    pub fn new(config: OptimizerConfig) -> Result<Self> {
        config.validate()?;
        Ok(Self {
            m: Parameters::zeros(),
            v: Parameters::zeros(),
            step: 0,
            config,
        })
    }
    /// 有限性、非負の分散、および埋め草を検査する。
    pub fn validate(&self) -> Result<()> {
        self.config.validate()?;
        self.m.validate()?;
        self.v.validate()?;
        for p in Parameter::ALL {
            if self.v[p].iter().any(|v| *v < 0.0) {
                return Err(Error::Invalid("negative AdamW variance"));
            }
        }
        Ok(())
    }
    /// GPUと同じ順の単精度のAdamWで更新し、所定の配列だけを制限する。
    /// 制限はGPUと共通の[`Parameter::limit`]に従い、L1と共有L1の重みの和を
    /// 書き出し時に切り詰めず8ビットへ量子化できる範囲に保つ。
    /// 検査に失敗した場合は重みと最適化器を変更しない。倍率と、倍率を掛けて
    /// 単精度に丸めた学習率はどちらも正の有限数でなければならない。
    pub fn update(
        &mut self,
        weights: &mut Parameters,
        gradients: &Parameters,
        multiplier: f64,
    ) -> Result<()> {
        weights.validate()?;
        gradients.validate()?;
        self.validate()?;
        let step = self
            .step
            .checked_add(1)
            .ok_or(Error::Invalid("AdamW step overflow"))?;
        let [ft, head] = Coefficients::for_step(step, self.config, multiplier)?;
        // 全要素を先に試算してから書き込む。外部入力やオーバーフローで部分更新を残さない。
        for commit in [false, true] {
            for p in Parameter::ALL {
                let coeff = if matches!(p, Parameter::FtWeights | Parameter::Psqt) {
                    &ft
                } else {
                    &head
                };
                for i in 0..p.active_len() {
                    let (mut value, mut m, mut v) = (weights[p][i], self.m[p][i], self.v[p][i]);
                    coeff.update(&mut value, gradients[p][i], &mut m, &mut v);
                    if !value.is_finite() || !m.is_finite() || !v.is_finite() {
                        return Err(Error::NonFinite(p.name(), i));
                    }
                    if let Some(limit) = p.limit() {
                        value = value.clamp(-limit, limit);
                    }
                    if commit {
                        weights[p][i] = value;
                        self.m[p][i] = m;
                        self.v[p][i] = v;
                    }
                }
            }
        }
        self.step = step;
        Ok(())
    }
}
