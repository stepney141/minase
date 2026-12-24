//! 固定次元のFactorization Machineの整数累算と2駒関係補正。

use super::features::{FEATURE_COUNT, active_features_for};
use super::{Error, PIECE_STATE_COUNT, Pst};
use minase_core::{Color, Position};

/// 埋め込むFMの潜在次元。FMを持つMNPTの次元はこの値と一致する。
pub const FM_RANK: usize = 32;

/// MNPT版3に保存するFM配列の借用。潜在次元は32に固定する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FmWeights<'a> {
    /// 特徴番号順の13,680行の量子化埋め込み。
    pub embeddings: &'a [[i16; FM_RANK]],
    /// 各潜在次元の符号。+1または−1。
    pub signs: &'a [i8; FM_RANK],
    /// 量子化尺度の2進指数。0以上30以下。
    pub exponent: u32,
}

impl Pst {
    /// 学習済みのPST、駒価値、勝率尺度（1ロジットあたりのcp）、規則名とFM配列を検査し、MNPT版3を作る。
    ///
    /// PST側は`from_weights`と同じ検査を行い、FMの行数、符号、指数は読み手の
    /// 契約で検査する。埋め込みはi16の全範囲を受け入れ、自己項と検査和を再計算する。
    pub fn from_weights_with_fm(
        weights: &[[i16; 2]],
        piece_values: [i32; PIECE_STATE_COUNT],
        cp_per_logit: f32,
        rule_set: &str,
        fm: FmWeights<'_>,
    ) -> Result<Self, Error> {
        if fm.embeddings.len() != FEATURE_COUNT {
            return Err(Error::UnexpectedFeatureCount {
                actual: fm.embeddings.len() as u32,
            });
        }
        let mut candidate = Self::from_weights(weights, piece_values, cp_per_logit, rule_set)?;
        candidate.fm = Some(Fm {
            embeddings: fm.embeddings.into(),
            // 自己項は保存しない。復号時に検査済みの整数表から求める。
            self_terms: Box::default(),
            signs: *fm.signs,
            exponent: fm.exponent,
        });
        Self::decode(&candidate.encode())
    }

    /// 保存されたFMの埋め込み、符号と指数を返す。FMの次元が0ならNone。
    pub fn fm_weights(&self) -> Option<FmWeights<'_>> {
        self.fm.as_ref().map(|fm| FmWeights {
            embeddings: &fm.embeddings,
            signs: &fm.signs,
            exponent: fm.exponent,
        })
    }
}

/// 量子化埋め込みと、その整数値から導出した自己相互作用項。
pub(super) struct Fm {
    /// 特徴番号順の量子化埋め込み。
    embeddings: Box<[[i16; FM_RANK]]>,
    /// 特徴ごとの符号付き二乗和。
    self_terms: Box<[i64]>,
    /// 各潜在次元の符号。
    signs: [i8; FM_RANK],
    /// 量子化尺度の2進指数。
    exponent: u32,
}

/// 1視点の埋め込み和Aと自己相互作用項の和C。
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct FmAccumulator {
    /// 有効特徴の埋め込み和。
    sums: [i32; FM_RANK],
    /// 有効特徴の自己相互作用項の和。
    self_sum: i64,
}

impl Fm {
    /// FM節を仕様順のリトルエンディアンで追記する。
    pub(super) fn encode_into(&self, bytes: &mut Vec<u8>) {
        bytes.extend_from_slice(&(FM_RANK as u32).to_le_bytes());
        bytes.extend_from_slice(&self.exponent.to_le_bytes());
        bytes.extend(self.signs.map(|sign| sign as u8));
        for row in &self.embeddings {
            for value in row {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }

    /// 長さと検査和をPst::decodeで検証済みのFM節を復号する。
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let rank = u32::from_le_bytes(bytes[..4].try_into().expect("validated FM length"));
        if rank != FM_RANK as u32 {
            return Err(Error::UnexpectedFmRank { actual: rank });
        }
        let exponent = u32::from_le_bytes(bytes[4..8].try_into().expect("validated FM length"));
        if exponent > 30 {
            return Err(Error::InvalidFmExponent { actual: exponent });
        }
        let mut signs = [0; FM_RANK];
        for (dimension, sign) in signs.iter_mut().enumerate() {
            *sign = bytes[8 + dimension] as i8;
            if !matches!(*sign, -1 | 1) {
                return Err(Error::InvalidFmSign {
                    dimension,
                    actual: *sign,
                });
            }
        }
        let embeddings = bytes[8 + FM_RANK..]
            .as_chunks::<{ FM_RANK * 2 }>()
            .0
            .iter()
            .map(|row| std::array::from_fn(|f| i16::from_le_bytes([row[2 * f], row[2 * f + 1]])))
            .collect::<Box<[[i16; FM_RANK]]>>();
        let self_terms = embeddings
            .iter()
            .map(|row| {
                row.iter()
                    .zip(signs)
                    .map(|(&u, d)| i64::from(d) * i64::from(u).pow(2))
                    .sum()
            })
            .collect();
        Ok(Self {
            embeddings,
            self_terms,
            signs,
            exponent,
        })
    }

    /// 指定視点の有効特徴から累算値を全再計算する。
    pub(super) fn refresh(&self, perspective: Color, position: &Position) -> FmAccumulator {
        let mut accumulator = FmAccumulator::default();
        active_features_for(perspective, position, |feature| {
            self.add(&mut accumulator, feature)
        });
        accumulator
    }

    /// 有効になった特徴を加える。
    pub(super) fn add(&self, accumulator: &mut FmAccumulator, feature: usize) {
        for (sum, &u) in accumulator.sums.iter_mut().zip(&self.embeddings[feature]) {
            *sum += i32::from(u);
        }
        accumulator.self_sum += self.self_terms[feature];
    }

    /// 無効になった特徴を除く。
    pub(super) fn remove(&self, accumulator: &mut FmAccumulator, feature: usize) {
        for (sum, &u) in accumulator.sums.iter_mut().zip(&self.embeddings[feature]) {
            *sum -= i32::from(u);
        }
        accumulator.self_sum -= self.self_terms[feature];
    }

    /// 親からの複写と移動元の減算、移動先の加算を1回の走査で行う。
    pub(super) fn replace(
        &self,
        before: &FmAccumulator,
        after: &mut FmAccumulator,
        removed: usize,
        added: usize,
    ) {
        let removed_row = &self.embeddings[removed];
        let added_row = &self.embeddings[added];
        for f in 0..FM_RANK {
            after.sums[f] = before.sums[f] - i32::from(removed_row[f]) + i32::from(added_row[f]);
        }
        after.self_sum = before.self_sum - self.self_terms[removed] + self.self_terms[added];
    }

    /// 2駒関係の補正をセンチポーンへ換算し、負値も0方向へ切り捨てる。
    pub(super) fn correction(&self, accumulator: &FmAccumulator) -> i64 {
        let numerator = self.numerator(accumulator);
        #[cfg(not(feature = "tuning"))]
        let correction = numerator / (1_i64 << (2 * self.exponent + 1));
        #[cfg(feature = "tuning")]
        let correction =
            scaled_correction(numerator, self.exponent, crate::search::params::fm_scale());
        correction
    }
    fn numerator(&self, accumulator: &FmAccumulator) -> i64 {
        // 最大145特徴でも|a|は4,751,360以下なので、符号は32ビットのまま掛けられる。
        let square_sum: i64 = accumulator
            .sums
            .iter()
            .zip(self.signs)
            .map(|(&a, d)| i64::from(a * i32::from(d)) * i64::from(a))
            .sum();
        square_sum - accumulator.self_sum
    }
}

#[cfg(feature = "tuning")]
fn scaled_correction(numerator: i64, exponent: u32, scale: i32) -> i64 {
    // 指数の上限30では分母が2^71となり、i64に収まらないのでi128で計算する。
    // scaleは0..=1024なので結果の絶対値は|numerator|以下となり、i64に収まる。
    (i128::from(numerator) * i128::from(scale) / (1024_i128 << (2 * exponent + 1))) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::test_util::{position_from_codes, sq};
    use minase_core::{PieceCode, PieceKind};

    /// 固定した整数値から仕様順のFM節を作る。
    fn encoded(
        exponent: u32,
        signs: [i8; FM_RANK],
        value: impl Fn(usize, usize) -> i16,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(FM_RANK as u32).to_le_bytes());
        bytes.extend_from_slice(&exponent.to_le_bytes());
        bytes.extend(signs.map(|d| d as u8));
        for i in 0..FEATURE_COUNT {
            for f in 0..FM_RANK {
                bytes.extend_from_slice(&value(i, f).to_le_bytes());
            }
        }
        bytes
    }

    /// 各特徴・次元で異なる、小さな決定的擬似乱数。
    fn embedding(i: usize, f: usize) -> i16 {
        let state = ((i * FM_RANK + f) as u32)
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((state >> 16) % 201) as i16 - 100
    }

    fn correction_fixture(exponent: u32, signs: [i8; FM_RANK]) -> Fm {
        // 補正の入力は累算済みなので、埋め込みを符号化・復号しない。
        Fm {
            embeddings: Box::default(),
            self_terms: Box::default(),
            signs,
            exponent,
        }
    }

    #[test]
    fn fm_header_distinguishes_exponent_and_sign_errors() {
        let mut bytes = [1_u8; 40]; // 次元・指数・32符号だけ。
        bytes[..4].copy_from_slice(&32_u32.to_le_bytes());
        for exponent in [31, u32::MAX] {
            bytes[4..8].copy_from_slice(&exponent.to_le_bytes());
            assert_eq!(
                Fm::decode(&bytes).err(),
                Some(Error::InvalidFmExponent { actual: exponent })
            );
        }
        bytes[4..8].copy_from_slice(&30_u32.to_le_bytes());
        for dimension in 0..32 {
            for actual in [0_i8, 2, -2, i8::MIN, i8::MAX] {
                bytes[8 + dimension] = actual as u8;
                assert_eq!(
                    Fm::decode(&bytes).err(),
                    Some(Error::InvalidFmSign { dimension, actual })
                );
            }
            bytes[8 + dimension] = 255; // −1は拒否の対象ではない。
        }
    }

    #[test]
    fn fixed_accumulator_correction_truncates_signed_fractions_toward_zero() {
        let mut sums = [0; FM_RANK];
        sums[0] = 5;
        // 2と3の積を4または16で割る。
        for (exponent, sign, expected) in [(1, -1, -1), (1, 1, 1), (2, -1, 0), (2, 1, 0)] {
            let fm = correction_fixture(exponent, [sign; FM_RANK]);
            let accumulator = FmAccumulator {
                sums,
                self_sum: 13 * i64::from(sign),
            };
            assert_eq!(fm.correction(&accumulator), expected);
        }
    }

    #[test]
    fn fixed_accumulator_correction_subtracts_self_terms() {
        let mut sums = [0; FM_RANK];
        sums[0] = 5;
        let fm = correction_fixture(0, [1; FM_RANK]);
        // 1特徴が5だけなら0；2特徴が2と3なら積6だけが残る。
        assert_eq!(fm.correction(&FmAccumulator { sums, self_sum: 25 }), 0);
        assert_eq!(fm.correction(&FmAccumulator { sums, self_sum: 13 }), 6);
    }

    #[test]
    fn fixed_accumulator_correction_applies_each_dimension_sign() {
        let mut signs = [1; FM_RANK];
        signs[1] = -1;
        let mut sums = [0; FM_RANK];
        sums[..2].copy_from_slice(&[5, 7]);
        // 2×3 − 3×4 = −6。自己項は (2²+3²) − (3²+4²) = −12。
        let fm = correction_fixture(0, signs);
        assert_eq!(
            fm.correction(&FmAccumulator {
                sums,
                self_sum: -12
            }),
            -6
        );
    }
    /// 固定の分子を使い、最大の指数から1ずつ減らすたびに商が4倍になることを確かめる。
    #[test]
    fn fixed_accumulator_correction_obeys_all_exponents() {
        let mut expected = 3_i64;
        for exponent in (0..=30).rev() {
            let fm = correction_fixture(exponent, [1; FM_RANK]);
            for sign in [-1, 1] {
                let accumulator = FmAccumulator {
                    self_sum: sign * -(3_i64 << 61),
                    ..FmAccumulator::default()
                };
                assert_eq!(
                    fm.correction(&accumulator),
                    sign * expected,
                    "exponent={exponent}"
                );
            }
            if exponent > 0 {
                expected *= 4;
            }
        }
    }

    /// 除算を再実装せず、商の絶対値の上下限と符号から切り捨てを検査する。
    #[cfg(feature = "tuning")]
    fn assert_scaled_truncation(numerator: i64, exponent: u32, scale: i32) {
        let quotient = i128::from(scaled_correction(numerator, exponent, scale));
        let product = i128::from(numerator) * i128::from(scale);
        let denominator = 1024 * 2_i128.pow(2 * exponent + 1);
        assert!(
            quotient.abs() * denominator <= product.abs()
                && product.abs() < (quotient.abs() + 1) * denominator,
            "numerator={numerator}, exponent={exponent}, scale={scale}, quotient={quotient}"
        );
        if quotient != 0 {
            assert_eq!(quotient.signum(), product.signum());
        }
    }

    /// 倍率0、1/2、3/4は、正負の分子と全指数で定義の不等式を満たす。
    #[cfg(feature = "tuning")]
    #[test]
    fn fractional_scales_truncate_toward_zero() {
        for exponent in 0..=30 {
            let denominator = 1_i64 << (2 * exponent + 1);
            for numerator in [
                -3 * denominator,
                -3 * (denominator / 2),
                -denominator,
                -denominator / 2,
                -3,
                -1,
                0,
                1,
                3,
                denominator / 2,
                denominator,
                3 * (denominator / 2),
                3 * denominator,
            ] {
                for scale in [0, 512, 768] {
                    assert_scaled_truncation(numerator, exponent, scale);
                }
            }
        }
    }

    /// 指数26と30では分母がi64を超えるが、分子の両端でも定義を満たす。
    #[cfg(feature = "tuning")]
    #[test]
    fn scaled_extreme_numerators_do_not_overflow() {
        for exponent in [26, 30] {
            for numerator in [i64::MIN, i64::MAX] {
                for scale in [0, 512, 768, 1024] {
                    assert_scaled_truncation(numerator, exponent, scale);
                }
            }
        }
    }

    /// 構築済みのFMにも子プロセス内で変更した調整倍率が反映される。
    #[cfg(feature = "tuning")]
    #[test]
    fn tuning_correction_uses_current_scale() {
        const CHILD: &str = "MINASE_FM_SCALE_TEST_CHILD";
        const COMPLETE: &str = "minase FM scale checks completed";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "--nocapture",
                    "eval::pst::fm::tests::tuning_correction_uses_current_scale",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success(),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(stdout.lines().any(|line| line == COMPLETE), "{stdout}");
            return;
        }
        let fm = correction_fixture(1, [1; FM_RANK]);
        // 2行の値は7と5で、成分の和は12、自己項は49 + 25 = 74。
        let mut accumulator = FmAccumulator {
            self_sum: 74,
            ..FmAccumulator::default()
        };
        accumulator.sums[0] = 12;
        // 2行の積35を4で割ってからではなく、倍率を掛けてから0方向へ切り捨てる。
        for (scale, expected) in [(1024, 8), (0, 0), (250, 2), (1024, 8)] {
            crate::search::params::set("FmScale", scale).unwrap();
            assert_eq!(fm.correction(&accumulator), expected, "scale={scale}");
        }
        println!("\n{COMPLETE}");
    }

    /// v3の特徴番号優先配置を復号し、整数表からの再符号化で全バイトを保存する。
    #[test]
    fn section_round_trip_preserves_every_embedding_and_signed_self_term() {
        use sha2::{Digest, Sha256};

        let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
        let pieces = [(sq(3, 4), pawn), (sq(4, 5), pawn)];
        let left = crate::eval::features::feature_index(Color::Black, pawn, pieces[0].0);
        let right = crate::eval::features::feature_index(Color::Black, pawn, pieces[1].0);
        let value = |feature, dimension| match (feature, dimension) {
            (i, 0) if i == left => 7,
            (i, 0) if i == right => 9,
            (i, _) if i == left || i == right => 0,
            _ => embedding(feature, dimension),
        };
        let signs = std::array::from_fn(|f| if f % 3 == 0 { -1 } else { 1 });
        let mut bytes = include_bytes!("../../../nets/pst-init.bin").to_vec();
        bytes.truncate(80 + FEATURE_COUNT * 4 + PIECE_STATE_COUNT * 4);
        bytes[80..80 + FEATURE_COUNT * 4].fill(0);
        bytes.extend(encoded(1, signs, value));
        let checksum = Sha256::digest(&bytes[80..]);
        bytes[48..80].copy_from_slice(&checksum);

        let pst = Pst::decode(&bytes).unwrap();
        let weights = pst.fm_weights().unwrap();
        assert_eq!(weights.exponent, 1);
        assert_eq!(weights.signs, &signs);
        assert_eq!(weights.embeddings.len(), FEATURE_COUNT);
        for (i, row) in weights.embeddings.iter().enumerate() {
            assert_eq!(*row, std::array::from_fn(|f| value(i, f)), "row {i}");
        }
        assert_eq!(pst.encode(), bytes);
        // 1特徴には相互作用がなく、2特徴では符号付き積 -63 / 4 だけが残る。
        for (board, expected) in [(&pieces[..1], 0), (&pieces[..], -15)] {
            let position = position_from_codes(Color::Black, board);
            assert_eq!(super::super::evaluate(&pst, &position), expected);
        }
    }

    /// 2特徴の組を直接列挙した値を、両視点の全再計算と特徴の加除で再現する。
    #[test]
    fn pairs_full_refresh_and_incremental_updates_agree() {
        let signs = std::array::from_fn(|f| if f % 3 == 0 { -1 } else { 1 });
        let pieces: Vec<_> = (0..8)
            .map(|i| {
                (
                    sq(i, i),
                    PieceCode::new(Color::ALL[i as usize % 2], PieceKind::Pawn).unwrap(),
                )
            })
            .collect();
        let mut position = position_from_codes(Color::Black, &pieces);
        position.set_lion_capture(Some(sq(4, 5))).unwrap();
        for exponent in [0, 1, 7, 30] {
            let fm = Fm::decode(&encoded(exponent, signs, embedding)).unwrap();
            for perspective in Color::ALL {
                let mut features = Vec::new();
                active_features_for(perspective, &position, |i| features.push(i));
                let mut pairs = 0_i64;
                for (offset, &i) in features.iter().enumerate() {
                    for &j in &features[..offset] {
                        for (f, &d) in signs.iter().enumerate() {
                            pairs += i64::from(d)
                                * i64::from(embedding(i, f))
                                * i64::from(embedding(j, f));
                        }
                    }
                }
                let full = fm.refresh(perspective, &position);
                assert_eq!(fm.correction(&full), pairs / (1_i64 << (2 * exponent)));
                let mut incremental = FmAccumulator::default();
                for &i in &features {
                    fm.add(&mut incremental, i);
                }
                assert_eq!(incremental, full);
                for &i in features.iter().rev() {
                    fm.remove(&mut incremental, i);
                }
                assert_eq!(incremental, FmAccumulator::default());
            }
        }
    }

    /// 最大145特徴とi16の両端でも、累算と補正は指定した整数型に収まる。
    #[test]
    fn extreme_inputs_do_not_overflow() {
        for u in [i16::MIN, -i16::MAX, i16::MAX] {
            for sign in [-1, 1] {
                let fm = Fm::decode(&encoded(0, [sign; FM_RANK], |_, _| u)).unwrap();
                let mut accumulator = FmAccumulator::default();
                for i in 0..145 {
                    fm.add(&mut accumulator, i);
                }
                assert_eq!(accumulator.sums, [145 * i32::from(u); FM_RANK]);
                let expected =
                    i64::from(sign) * FM_RANK as i64 * (145 * 144 / 2) * i64::from(u).pow(2);
                assert_eq!(fm.correction(&accumulator), expected);
                assert!(expected.abs() > i64::from(i32::MAX));
                for i in 0..145 {
                    fm.remove(&mut accumulator, i);
                }
                assert_eq!(accumulator, FmAccumulator::default());
            }
        }
    }
}
