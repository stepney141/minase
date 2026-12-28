//! 先後入替ペアを観測単位とする棋力測定の統計処理。
//!
//! 候補側の2局の合計得点0、0.5、1、1.5、2を度数の添字0〜4へ対応させる。
//! 正規化したペア得点は`SCORES`の0、0.25、0.5、0.75、1である。
//! ペア内の2局は相関するため、局単位の3分類ではなく5分類で尤度を計算する。
//! 検定には一般化逐次確率比検定（GSPRT）を使う。
//! 対数尤度比（LLR）は、fishtestの`LLR_logistic`の`statistic="expectation"`と同じ最尤法で求める。
//! 度数0の分類には`REGULARIZATION = 1e-3`の擬似度数を与え、
//! Eloと期待得点はロジスティック写像`s = 1 / (1 + 10^(-elo / 400))`で結ぶ。
//! 呼び出し側はペア番号の順に度数を取り込み、1ペアごとに判定を再計算する。
//! 理由は`docs/adr/judge-adoption-by-pentanomial-gsprt.md`にある。
//! 測定手順は`docs/guides/sprt.md`を参照する。
//!
//! 対数尤度比の最尤推定の構成は、
//! <https://github.com/vdbergh/pentanomial> の`LLRcalc.py`に従う。
//!
//! Copyright 2019-2020 Michel Van den Bergh
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

/// 度数0の分類へ与える擬似度数。
const REGULARIZATION: f64 = 1e-3;
/// 永年方程式の探索区間を特異点から離す余白。
const SECULAR_MARGIN: f64 = 1e-9;
/// 永年方程式の二分法の停止幅。
const SECULAR_TOLERANCE: f64 = 1e-14;
/// ペンタノミアル5分類の正規化ペア得点。
const SCORES: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// 採否測定の既定の対立仮説H1のロジスティックElo。既定の帰無仮説H0は0である。
///
/// `match run`は、実行時の仮説を`manifest.json`の`mode`の`h0_elo`と`h1_elo`へ記録する。
/// 既定でない仮説は[`gsprt_llr_with_hypotheses`]へ渡す。
/// 既定の値の理由は`docs/adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md`に、既定でない仮説を使う場合は`docs/guides/sprt.md`にある。
pub const GSPRT_H1_ELO: f64 = 10.0;

/// 検査済みのロジスティックElo仮説と、その期待得点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GsprtHypotheses {
    elo: (f64, f64),
    expected: (f64, f64),
}

/// GSPRTの仮説の構築に失敗した理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GsprtHypothesesError {
    /// 仮説が有限の値ではない。
    NonFinite,
    /// 仮説の絶対値が600 Eloを超えている。
    OutOfRange,
    /// 期待得点でH0がH1より小さくない。
    NotIncreasing,
}

impl std::fmt::Display for GsprtHypothesesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "Elo must be finite",
            Self::OutOfRange => "Elo must be between -600 and 600",
            Self::NotIncreasing => "H0 Elo must be less than H1 Elo in expected score",
        })
    }
}

impl std::error::Error for GsprtHypothesesError {}

impl GsprtHypotheses {
    /// 有限で絶対値が600以下の2値を受け取り、期待得点でH0 < H1を検査する。
    pub fn new(h0_elo: f64, h1_elo: f64) -> Result<Self, GsprtHypothesesError> {
        if !h0_elo.is_finite() || !h1_elo.is_finite() {
            return Err(GsprtHypothesesError::NonFinite);
        }
        if h0_elo.abs() > 600.0 || h1_elo.abs() > 600.0 {
            return Err(GsprtHypothesesError::OutOfRange);
        }
        let expected = (logistic_score(h0_elo), logistic_score(h1_elo));
        if expected.0 >= expected.1 {
            return Err(GsprtHypothesesError::NotIncreasing);
        }
        Ok(Self {
            elo: (h0_elo, h1_elo),
            expected,
        })
    }

    /// 検査済みのEloを(H0, H1)の順に返す。
    pub const fn elo(self) -> (f64, f64) {
        self.elo
    }
}

/// (正規化ペア得点, 確率)の5分類分布。
type Pdf = [(f64, f64); 5];

/// GSPRTの判定。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GsprtDecision {
    /// 帰無仮説H0を採用する。
    AcceptH0,
    /// いずれの仮説も採用せず、標本を追加する。
    Continue,
    /// 対立仮説H1を採用する。
    AcceptH1,
}

/// 固定局数で推定したEloと95%信頼区間。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EloEstimate {
    /// Eloの点推定値。
    pub elo: f64,
    /// 95%信頼区間の下端。
    pub lower: f64,
    /// 95%信頼区間の上端。
    pub upper: f64,
}

/// ロジスティックEloを期待スコアへ変換する。
fn logistic_score(elo: f64) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf(-elo / 400.0))
}

/// 永年方程式を二分法で解く。
fn secular(pdf: &Pdf, expected: f64) -> f64 {
    let min = SCORES[0] - expected;
    let max = SCORES[4] - expected;
    let mut lower = -1.0 / max + SECULAR_MARGIN;
    let mut upper = -1.0 / min - SECULAR_MARGIN;

    while upper - lower > SECULAR_TOLERANCE {
        let middle = lower.midpoint(upper);
        let value = pdf
            .iter()
            .map(|&(score, probability)| {
                let shifted = score - expected;
                probability * shifted / (1.0 + middle * shifted)
            })
            .sum::<f64>();
        if value > 0.0 {
            lower = middle;
        } else if value < 0.0 {
            upper = middle;
        } else {
            return middle;
        }
    }
    lower.midpoint(upper)
}

/// 観測分布から、指定した期待値を持つ最尤分布を求める。
fn mle_expected(pdf: &Pdf, expected: f64) -> Pdf {
    let multiplier = secular(pdf, expected);
    std::array::from_fn(|index| {
        let (score, probability) = pdf[index];
        (score, probability / (1.0 + multiplier * (score - expected)))
    })
}

/// ペンタノミアル度数を正則化して確率分布へ変換する。
fn results_to_pdf(results: &[u64; 5]) -> (f64, Pdf) {
    let frequencies = results.map(|count| {
        if count == 0 {
            REGULARIZATION
        } else {
            count as f64
        }
    });
    let count = frequencies.iter().sum::<f64>();
    let pdf = std::array::from_fn(|index| (SCORES[index], frequencies[index] / count));
    (count, pdf)
}

/// 指定したH0とH1によるペンタノミアルGSPRTの対数尤度比を返す。
///
/// `results`は候補側のペア得点0、0.5、1、1.5、2の度数をこの順に持つ。
/// 観測分布を各仮説の期待値に制約した最尤分布を、永年方程式の二分法で求める。
/// 戻り値は、H1とH0の最尤分布の対数比を観測分布で重み付けした和に、
/// 度数0の分類を正則化した総数を掛けた値である。
pub fn gsprt_llr_with_hypotheses(results: &[u64; 5], hypotheses: GsprtHypotheses) -> f64 {
    let (count, observed) = results_to_pdf(results);
    let (h0, h1) = hypotheses.expected;
    let null_pdf = mle_expected(&observed, h0);
    let alternative_pdf = mle_expected(&observed, h1);
    count
        * observed
            .iter()
            .zip(null_pdf.iter().zip(alternative_pdf.iter()))
            .map(|((_, probability), ((_, null), (_, alternative)))| {
                probability * (alternative.ln() - null.ln())
            })
            .sum::<f64>()
}

/// H0を0 Elo、H1を[`GSPRT_H1_ELO`]とする対数尤度比を返す。
///
/// `results`の並びと計算法は[`gsprt_llr_with_hypotheses`]に従う。
pub fn gsprt_llr(results: &[u64; 5]) -> f64 {
    let hypotheses = GsprtHypotheses::new(0.0, GSPRT_H1_ELO).expect("valid default hypotheses");
    gsprt_llr_with_hypotheses(results, hypotheses)
}

/// LLRを上側境界`ln((1 - β) / α)`、下側境界`ln(β / (1 - α))`と比較する。
/// 呼び出し側は0 < α, β < 1かつα + β < 1を保証する。
pub fn gsprt_decision(llr: f64, alpha: f64, beta: f64) -> GsprtDecision {
    if llr >= ((1.0 - beta) / alpha).ln() {
        GsprtDecision::AcceptH1
    } else if llr <= (beta / (1.0 - alpha)).ln() {
        GsprtDecision::AcceptH0
    } else {
        GsprtDecision::Continue
    }
}

/// 期待スコアをロジスティックEloへ変換する。
fn score_to_elo(score: f64) -> f64 {
    if score <= 0.0 {
        f64::NEG_INFINITY
    } else if score >= 1.0 {
        f64::INFINITY
    } else {
        -400.0 * (1.0 / score - 1.0).log10()
    }
}

/// ペンタノミアル度数からロジスティックEloと95%信頼区間を推定する。
///
/// 度数の並びは[`gsprt_llr_with_hypotheses`]と同じである。
/// 正規化ペア得点の平均と母分散から`mean ± 1.96 * sqrt(var / n)`を求め、
/// 両端を[0, 1]へ切り詰めてからEloへ写す。
/// 全勝では点推定と区間の両端が正の無限大、全敗では負の無限大になる。
/// ペア数0ではパニックするため、呼び出し側が1ペア以上を保証する。
pub fn estimate_elo(results: &[u64; 5]) -> EloEstimate {
    let count = results.iter().sum::<u64>();
    assert!(count > 0, "Elo estimation requires at least one pair");
    let count_f64 = count as f64;
    let mean = results
        .iter()
        .zip(SCORES)
        .map(|(&frequency, score)| frequency as f64 * score)
        .sum::<f64>()
        / count_f64;
    let variance = results
        .iter()
        .zip(SCORES)
        .map(|(&frequency, score)| frequency as f64 * (score - mean).powi(2))
        .sum::<f64>()
        / count_f64;
    let margin = 1.96 * (variance / count_f64).sqrt();

    EloEstimate {
        elo: score_to_elo(mean),
        lower: score_to_elo((mean - margin).max(0.0)),
        upper: score_to_elo((mean + margin).min(1.0)),
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU64;

    use super::*;
    use minase_core::rng::XorShift64;

    #[test]
    fn hypotheses_accept_both_elo_endpoints() {
        assert_eq!(
            GsprtHypotheses::new(-600.0, 600.0).map(GsprtHypotheses::elo),
            Ok((-600.0, 600.0))
        );
    }

    #[test]
    fn hypotheses_reject_out_of_range_nonfinite_and_nonincreasing_scores() {
        use GsprtHypothesesError::{NonFinite, NotIncreasing, OutOfRange};
        for (h0, h1, expected) in [
            (-601.0, 0.0, OutOfRange),
            (601.0, 0.0, OutOfRange),
            (0.0, -601.0, OutOfRange),
            (0.0, 601.0, OutOfRange),
            (0.0, 0.0, NotIncreasing),
            (5.0, 0.0, NotIncreasing),
            (0.0, 1e-15, NotIncreasing),
            (f64::NAN, 0.0, NonFinite),
            (0.0, f64::NAN, NonFinite),
            (f64::NEG_INFINITY, 0.0, NonFinite),
            (0.0, f64::NEG_INFINITY, NonFinite),
            (0.0, f64::INFINITY, NonFinite),
        ] {
            assert_eq!(
                GsprtHypotheses::new(h0, h1),
                Err(expected),
                "H0={h0} H1={h1}"
            );
        }
    }

    // docs/guides/sprt.md統計的手続き節に従い、fishtest本家LLRcalc.pyで事前計算した
    // 参照値5件との1e-6以内の一致が外部契約である。この5組は旧テストから
    // 引き継ぐ再取得困難な資産であり、絶対に失ってはならない。
    #[test]
    fn fishtest_reference_values_match_within_1e_6() {
        let references: [([u64; 5], f64); 5] = [
            ([10, 25, 45, 25, 10], -0.042_124_179_9),
            ([30, 120, 240, 180, 30], 1.622_809_170_6),
            // 度数0のセルを含み、fishtestと同一の正則化経路との一致を検証する
            ([0, 3, 65, 4, 2], 0.675_550_992_5),
            ([50, 150, 400, 200, 60], 1.799_329_087_7),
            ([141, 593, 1112, 666, 158], 2.146_607_391_5),
        ];
        for (results, expected) in references {
            let actual =
                gsprt_llr_with_hypotheses(&results, GsprtHypotheses::new(0.0, 5.0).unwrap());
            assert!(
                (actual - expected).abs() <= 1e-6,
                "pentanomial {results:?}: expected {expected}, got {actual}"
            );
        }
    }

    // docs/guides/sprt.md統計的手続き節に従い、fishtest本家のコミット
    // b8eecff220b562a0dc2c4e68d1fa02521e06d72cにあるserver/fishtest/stats/
    // LLRcalc.pyのLLR_logistic(0, 10, results)で事前計算した参照値5件と、
    // 公開関数が1e-6以内で一致することを検証する。
    #[test]
    fn public_gsprt_llr_matches_h1_10_fishtest_reference_values_within_1e_6() {
        let references: [([u64; 5], f64); 5] = [
            ([10, 25, 45, 25, 10], -0.168_331_555_1),
            ([30, 120, 240, 180, 30], 2.709_124_660_1),
            ([0, 3, 65, 4, 2], 0.968_334_818_5),
            ([50, 150, 400, 200, 60], 2.831_151_919_2),
            ([141, 593, 1112, 666, 158], 1.887_843_808_0),
        ];
        for (results, expected) in references {
            let actual = gsprt_llr(&results);
            assert!(
                (actual - expected).abs() <= 1e-6,
                "pentanomial {results:?}: expected {expected}, got {actual}"
            );
        }
    }

    // 判定は3値(H1/H0/継続)で網羅的・排他的。上側境界超過でH1、
    // 下側境界超過でH0、境界内は継続。境界同値の比較演算は規範文書に明記されていないため検証しない。
    #[test]
    fn gsprt_decision_is_three_way_and_exhaustive() {
        // docs/guides/sprt.mdのα=β=0.05から求め、実装の境界定数を期待側に使わない。
        let upper = (0.95_f64 / 0.05).ln();
        let lower = (0.05_f64 / 0.95).ln();
        for (llr, expected) in [
            (lower - 1e-9, GsprtDecision::AcceptH0),
            (lower + 1e-9, GsprtDecision::Continue),
            (0.0, GsprtDecision::Continue),
            (upper - 1e-9, GsprtDecision::Continue),
            (upper + 1e-9, GsprtDecision::AcceptH1),
        ] {
            assert_eq!(gsprt_decision(llr, 0.05, 0.05), expected, "LLR={llr}");
        }
        // α=0.1、β=0.2では下側ln(2/9)、上側ln(8)。
        for (llr, expected) in [
            (-1.504_077_396_776_274 - 1e-9, GsprtDecision::AcceptH0),
            (-1.504_077_396_776_274 + 1e-9, GsprtDecision::Continue),
            (2.079_441_541_679_836 - 1e-9, GsprtDecision::Continue),
            (2.079_441_541_679_836 + 1e-9, GsprtDecision::AcceptH1),
        ] {
            assert_eq!(gsprt_decision(llr, 0.1, 0.2), expected, "LLR={llr}");
        }
    }

    // docs/guides/sprt-reference.md「固定局数Eloの推定」: 95%信頼区間は、ペンタノミアル度数の平均と分散による
    // 正規近似 mean ± 1.96·sqrt(var/n) をロジスティック写像でEloへ写した区間である。
    // 期待値は度数[10,25,45,25,10](n=115、平均0.5)から式で独立に導出した。
    // 正規近似の係数1.96を独立の期待値で検査する。
    #[test]
    fn elo_confidence_interval_uses_the_95_percent_normal_margin() {
        let estimate = estimate_elo(&[10, 25, 45, 25, 10]);
        // 平均1/2、分散13/184、n=115。95%得点区間を±1.96標準誤差で求め、
        // 400*log10(s/(1-s))で独立計算したElo区間は±33.864642936575。
        assert!(estimate.elo.abs() < 1e-12);
        assert!((estimate.lower + 33.864_642_936_575).abs() < 1e-9);
        assert!((estimate.upper - 33.864_642_936_575).abs() < 1e-9);
    }

    // 点推定はロジスティック写像の逆写像に一致する。
    // 平均正規化ペア得点0.75の度数に対し、elo = -400*log10(1/0.75-1)
    // = 400*log10(3) = 190.8485018879…(式から独立に導出)。
    #[test]
    fn elo_point_estimate_inverts_the_logistic_mapping() {
        let estimate = estimate_elo(&[0, 0, 1, 0, 1]);
        assert!((estimate.elo - 190.848_501_887_864_98).abs() < 1e-9);
    }

    // 同一分布のスケーリング(度数の定数倍)で点推定は不変、
    // 信頼区間は狭くなる(観測単位はペアであり、ペア数増で分散推定が締まる)。
    #[test]
    fn frequency_reflection_and_scaling_preserve_elo_properties() {
        let small = estimate_elo(&[1, 2, 4, 3, 1]);
        let mirrored = estimate_elo(&[1, 3, 4, 2, 1]);
        assert!((small.elo + mirrored.elo).abs() < 1e-9);
        let large = estimate_elo(&[10, 20, 40, 30, 10]);
        assert!((small.elo - large.elo).abs() < 1e-9);
        assert!(large.upper - large.lower < small.upper - small.lower);
        assert!(small.lower <= small.elo && small.elo <= small.upper);
    }

    // estimate_eloの契約: 全勝・全敗では点推定も区間の両端も同符号の無限大になる。
    #[test]
    fn perfect_and_zero_scores_yield_infinite_estimates() {
        for (results, expected) in [
            ([0, 0, 0, 0, 50], f64::INFINITY),
            ([50, 0, 0, 0, 0], f64::NEG_INFINITY),
        ] {
            let EloEstimate { elo, lower, upper } = estimate_elo(&results);
            assert_eq!([elo, lower, upper], [expected; 3]);
        }
    }

    /// 合成した5分類分布から1分類を抽出する(モンテカルロ用の検定入力生成器)。
    fn sample(pdf: &Pdf, rng: &mut XorShift64) -> usize {
        let draw = (rng.next() >> 11) as f64 / (1_u64 << 53) as f64;
        let mut cumulative = 0.0;
        for (index, &(_, probability)) in pdf.iter().enumerate() {
            cumulative += probability;
            if draw < cumulative {
                return index;
            }
        }
        4
    }

    /// 指定分布について上限つきGSPRTを反復し、[H0, 継続, H1]の件数を返す。
    fn simulate(pdf: &Pdf, repetitions: usize, max_pairs: usize, seed: u64) -> [usize; 3] {
        let mut rng =
            XorShift64::new(NonZeroU64::new(seed).expect("simulation tests use non-zero seeds"));
        let mut decisions = [0; 3];
        for _ in 0..repetitions {
            let mut results = [0; 5];
            let mut decision = GsprtDecision::Continue;
            // docs/guides/sprt.md: 1ペア取り込むごとにLLRを再計算し、境界交差で停止する
            for _ in 0..max_pairs {
                results[sample(pdf, &mut rng)] += 1;
                decision = gsprt_decision(gsprt_llr(&results), 0.05, 0.05);
                if decision != GsprtDecision::Continue {
                    break;
                }
            }
            let index = match decision {
                GsprtDecision::AcceptH0 => 0,
                GsprtDecision::Continue => 1,
                GsprtDecision::AcceptH1 => 2,
            };
            decisions[index] += 1;
        }
        decisions
    }

    // 合成結果のモンテカルロで検定の健全性を検査する。
    // 理由は`docs/adr/judge-adoption-by-pentanomial-gsprt.md`にある。
    // 既知の分布から得た合成結果で検定全体を3,000反復する。
    // 真のelo=0ではH1誤採用率8%以下、真のelo=10では検出率90%以上を要求する。
    // これらは名目α=0.05および1-β=0.95と整合する閾値である。
    // 固定シードにより決定的である。
    #[test]
    #[ignore = "run when the GSPRT formula, regularization, or stopping rule changes; see docs/guides/sprt-reference.md#モンテカルロ検証"]
    fn gsprt_monte_carlo_error_rates_match_documented_thresholds() {
        const REPETITIONS: usize = 3000;
        // 得点0.5のセルから隣接セルへ移す確率質量。真のelo=10の分布は平均
        // 正規化ペア得点がs(10)になるよう、docs/guides/sprt.mdの写像式
        // s(10)=1/(1+10^(-10/400))=0.5143871841659987から独立に導出した
        // 4*(s(10)-0.5)=0.05754873666399485を0.75のセルへ移して構成する。
        const SHIFT: f64 = 0.057_548_736_663_994_85;
        // 真のelo=0: 平均0.5の対称分布
        let null_pdf: Pdf = [
            (0.0, 0.0),
            (0.25, SHIFT / 2.0),
            (0.5, 1.0 - SHIFT),
            (0.75, SHIFT / 2.0),
            (1.0, 0.0),
        ];
        // 真のelo=10: 平均 0.5 + 0.25*SHIFT = s(10)
        let alternative_pdf: Pdf = [
            (0.0, 0.0),
            (0.25, 0.0),
            (0.5, 1.0 - SHIFT),
            (0.75, SHIFT),
            (1.0, 0.0),
        ];

        let null_decisions = simulate(&null_pdf, REPETITIONS, 5000, 0x38D4_0A61_D7A2_7E5B);
        let alternative_decisions =
            simulate(&alternative_pdf, REPETITIONS, 5000, 0xA593_82C4_2F16_D8E1);

        assert!(
            null_decisions[2] * 100 <= REPETITIONS * 8,
            "H0でのH1誤採用が多すぎる: {null_decisions:?}"
        );
        assert!(
            alternative_decisions[2] * 100 >= REPETITIONS * 90,
            "H1の検出率が低すぎる: {alternative_decisions:?}"
        );
    }
}
