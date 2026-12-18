//! 先後の切片と手数ごとの尺度を訓練局で定め、局内を等重みとする。

use super::{
    Error, Result,
    input::{Game, Point},
    solver::{Row, newton},
};
use crate::nn::bce_with_logits;
use serde::Serialize;

#[derive(Serialize)]
struct SideIntercept {
    black: f64,
    white: f64,
}

#[derive(Serialize)]
pub(super) struct Calibration {
    cp_per_logit: [f64; 5],
    side_intercept: SideIntercept,
}

impl Calibration {
    fn logit(&self, p: &Point, eval: f64) -> f64 {
        eval / self.cp_per_logit[p.band()]
            + if p.side() == 0 {
                self.side_intercept.black
            } else {
                self.side_intercept.white
            }
    }
}

fn check_scale(band: usize, k: f64) -> Result<()> {
    if !k.is_finite() || k <= 50. || k >= 4000. {
        return Err(Error::Calibration(band, k));
    }
    Ok(())
}

pub(super) fn calibrate(games: &[Game]) -> Result<Calibration> {
    // 数値計算では評価を1000点単位にし、推定した傾きを点単位の尺度に戻す。
    let mut rows = Vec::new();
    for game in games {
        for p in game {
            rows.push(Row {
                terms: Box::new([
                    (p.band(), f64::from(p.evaluation) / 1000.0),
                    (5 + p.side(), 1.0),
                ]),
                offset: 0.0,
                target: p.target(),
                weight: 1.0 / game.len() as f64,
            });
        }
    }
    let theta = newton(&rows, 7, 0.0, "calibration")?;
    let mut cp_per_logit = [0.; 5];
    for (t, k) in cp_per_logit.iter_mut().enumerate() {
        *k = 1.0 / (theta[t] / 1000.);
        check_scale(t, *k)?;
    }
    Ok(Calibration {
        cp_per_logit,
        side_intercept: SideIntercept {
            black: theta[5],
            white: theta[6],
        },
    })
}

// 以後、訓練局では盤面を使わない。係数ごとの項をそのまま回帰の行に移す。
pub(super) fn fit_rows(games: Vec<Game>, c: &Calibration) -> Vec<Row> {
    let mut rows = Vec::with_capacity(games.iter().map(|g| g.len()).sum());
    for game in games {
        let weight = 1.0 / game.len() as f64;
        for mut p in game.into_vec() {
            let scale = p.features.q / (90.0 * c.cp_per_logit[p.band()]);
            for (_, count) in &mut p.features.counts {
                *count *= scale;
            }
            rows.push(Row {
                offset: c.logit(&p, f64::from(p.evaluation)),
                target: p.target(),
                terms: p.features.counts,
                weight,
            });
        }
    }
    rows
}

pub(super) fn mean_loss(
    games: &[Game],
    c: &Calibration,
    mut evaluate: impl FnMut(&Point) -> Result<f64>,
) -> Result<f64> {
    let mut total = 0.0;
    for game in games {
        let mut sum = 0.0;
        for p in game {
            sum += bce_with_logits(c.logit(p, evaluate(p)?), p.target());
        }
        total += sum / game.len() as f64;
    }
    let mean = total / games.len() as f64;
    if !mean.is_finite() {
        return Err(Error::Loss);
    }
    Ok(mean)
}
#[cfg(test)]
mod tests;
