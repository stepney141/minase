//! A型の第1層、要素積、16→30→32→1の後段、およびPSQT。

use super::*;
use crate::eval::features::{self, FEATURE_COUNT, mirror_feature};
use crate::eval::nnue::input::A;
use crate::eval::nnue::transformer::FtAccumulator;
use minase_core::{Move, Square, position::Undo};

#[cfg(test)]
mod tests;

pub(crate) const LAYER_STACK_BUCKETS: usize = 4;

pub(crate) fn piece_count_bucket(occupied_count: u32) -> usize {
    (occupied_count.saturating_sub(1) as usize / 25).min(LAYER_STACK_BUCKETS - 1)
}

/// Unvalidated quantized parameters for constructing a [`LayerStackNetwork`].
///
/// Weight vectors are unpadded and stored in row-major order. All invariants (dimensions,
/// accumulator bounds, value ranges, and horizontal mirror sharing) are checked by
/// [`LayerStackNetwork::new`].
pub struct LayerStackParameters {
    /// First-layer width `H`, an even integer in `2..=1024`.
    pub width: usize,
    /// Positive divisor converting integer network output to centipawns.
    pub fv_scale: i32,
    /// First-layer biases (`H` elements).
    pub ft_biases: Vec<i16>,
    /// First-layer row-major weights (`13_680 * H` elements).
    pub ft_weights: Vec<i16>,
    /// PSQT bias for each piece-count bucket. All biases must be zero.
    pub psqt_biases: [i32; LAYER_STACK_BUCKETS],
    /// PSQT weights in feature-major order (`13_680 * 4` elements).
    pub psqt_weights: Vec<i32>,
    /// Dense parameters by piece-count bucket. The layers have shapes `16 × H`, `32 × 30`,
    /// and `1 × 32`. The last L1 output is the skip connection.
    pub dense: [DenseParameters; LAYER_STACK_BUCKETS],
}

/// Validated [`FeatureSet::A`] LayerStack NNUE network with pairwise multiplication, a
/// `16 -> 30 -> 32 -> 1` dense head with skip connection, and a PSQT path in each of four buckets.
pub struct LayerStackNetwork {
    ft: FeatureTransformer<A>,
    fv_scale: i32,
    psqt: Box<[i32]>,
    dense: Box<[LayerStackDense; LAYER_STACK_BUCKETS]>,
    pub(super) accumulator_stats: super::super::stats::SharedStats,
}

/// 後段の重みをファイル表現と積和用の配置で保持する。
/// 元の`DenseParameters`がネットのファイル表現の正本である。
/// L1の複製は出力ごとに入力幅H個の重みを並べた行優先の`i16`配列であり、L2の複製は入力ごとに32出力の重みを並べた`i16`配列である。
/// 複製は検査を通った値から`LayerStackDense::new`でのみ作る。
pub(super) struct LayerStackDense {
    original: DenseParameters,
    l1_weights: Box<[i16]>,
    l2_weights: Box<[[i16; 32]]>,
}

/// A型の第1層、現在の駒数区分、および視点と区分ごとのPSQTの和。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerStackAccumulator {
    ft: FtAccumulator<A>,
    bucket: u8,
    psqt: [[i32; LAYER_STACK_BUCKETS]; 2],
}

/// 手番側の評価値と、整数の尺度を保った各経路の寄与。
pub(crate) struct LayerStackBreakdown {
    /// センチポーンでの評価値。
    pub(crate) value: i32,
    /// 出力の除数。
    pub(crate) fv_scale: i32,
    /// 後段とskipの和。
    pub(crate) dense: i32,
    /// PSQTの両視点の差を2で割った値。
    pub(crate) psqt: i32,
    /// 升ごとのQ[手番側]−Q[相手側]。dense_index順で、空升は0。
    pub(crate) squares: [i32; 144],
    /// 先獅子のQ[手番側]−Q[相手側]。
    pub(crate) lion: i32,
}

impl LayerStackNetwork {
    /// Validates dimensions, accumulator bounds, dense and PSQT value ranges, and
    /// [`FeatureSet::A`] horizontal mirror sharing, then constructs a [`LayerStackNetwork`].
    ///
    /// Horizontal mirror pairs must satisfy half-width-rotated first-layer weights, equal first
    /// and second halves in `ft_biases`, and equal `psqt_weights`. Ownership of the first-layer
    /// weight buffer is transferred without copying.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if any parameter length, range, accumulator bound, or mirror
    /// constraint is violated.
    pub fn new(p: LayerStackParameters) -> Result<Self, FormatError> {
        check_scale(p.fv_scale)?;
        validate_ft(FeatureSet::A, p.width, &p.ft_biases, &p.ft_weights)?;
        check_len(
            "psqt_weights",
            FEATURE_COUNT * LAYER_STACK_BUCKETS,
            p.psqt_weights.len(),
        )?;
        for (bucket, value) in p.psqt_biases.into_iter().enumerate() {
            if value != 0 {
                return Err(FormatError::PsqtBias { bucket, value });
            }
        }
        let (psqt, _) = p.psqt_weights.as_chunks::<LAYER_STACK_BUCKETS>();
        for (row, values) in psqt.iter().enumerate() {
            for (bucket, &value) in values.iter().enumerate() {
                if value.unsigned_abs() > 1 << 22 {
                    return Err(FormatError::PsqtRange { row, bucket, value });
                }
            }
        }
        for component in 0..p.width / 2 {
            if p.ft_biases[component] != p.ft_biases[component + p.width / 2] {
                return Err(FormatError::MirrorBias { component });
            }
        }
        for row in 0..FEATURE_COUNT {
            let mirror = mirror_feature(row);
            for component in 0..p.width {
                if p.ft_weights[mirror * p.width + component]
                    != p.ft_weights[row * p.width + (component + p.width / 2) % p.width]
                {
                    return Err(FormatError::MirrorWeight { row, component });
                }
            }
            if let Some(bucket) = psqt[row]
                .iter()
                .zip(&psqt[mirror])
                .position(|(a, b)| a != b)
            {
                return Err(FormatError::MirrorPsqt { row, bucket });
            }
        }
        for dense in &p.dense {
            dense.validate(p.width, 16, 30)?;
        }
        Ok(Self {
            ft: transformer(p.width, p.ft_biases, p.ft_weights),
            fv_scale: p.fv_scale,
            psqt: p.psqt_weights.into_boxed_slice(),
            dense: Box::new(p.dense.map(LayerStackDense::new)),
            accumulator_stats: Default::default(),
        })
    }
    /// Returns the first-layer width `H`.
    pub fn width(&self) -> usize {
        self.ft.width()
    }
    /// Returns the positive divisor converting integer network output to centipawns.
    pub fn fv_scale(&self) -> i32 {
        self.fv_scale
    }
    /// Encodes the shared LEB128 feature transformer, feature-major PSQT, and four dense heads.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = header(FeatureSet::A, self.width(), self.fv_scale);
        bytes.extend((LAYER_STACK_BUCKETS as u32).to_le_bytes());
        bytes.extend(ft_hash(FeatureSet::A, self.width()).to_le_bytes());
        leb128::encode(&mut bytes, self.ft.biases());
        leb128::encode(&mut bytes, self.ft.weights());
        write_i32(&mut bytes, &[0; LAYER_STACK_BUCKETS]);
        write_i32(&mut bytes, &self.psqt);
        for dense in self.dense.iter() {
            bytes.extend(fc_hash(FeatureSet::A, self.width()).to_le_bytes());
            dense.original.encode(&mut bytes, self.width(), 30);
        }
        bytes
    }
    /// Decodes a tatara LayerStack network from `bytes` and applies all checks enforced by
    /// [`Self::new`].
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if `bytes` fails header, hash, bucket-count, LEB128, padding,
    /// trailing-byte, or parameter validation.
    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(bytes);
        let (width, fv_scale) = read_header(&mut r, FeatureSet::A)?;
        let buckets = r.u32("buckets")?;
        if buckets != LAYER_STACK_BUCKETS as u32 {
            return Err(FormatError::Buckets { actual: buckets });
        }
        check_hash("ft_hash", ft_hash(FeatureSet::A, width), r.u32("ft_hash")?)?;
        let ft_biases = leb128::decode(&mut r, width, "FT biases")?;
        let ft_weights = leb128::decode(&mut r, FEATURE_COUNT * width, "FT weights")?;
        let psqt_biases = r
            .i32s(LAYER_STACK_BUCKETS, "PSQT biases")?
            .try_into()
            .unwrap();
        let psqt_weights = r.i32s(FEATURE_COUNT * LAYER_STACK_BUCKETS, "PSQT weights")?;
        let mut dense = Vec::with_capacity(LAYER_STACK_BUCKETS);
        for _ in 0..LAYER_STACK_BUCKETS {
            check_hash("fc_hash", fc_hash(FeatureSet::A, width), r.u32("fc_hash")?)?;
            dense.push(DenseParameters::decode(&mut r, width, 16, 30)?);
        }
        r.finish()?;
        Self::new(LayerStackParameters {
            width,
            fv_scale,
            ft_biases,
            ft_weights,
            psqt_biases,
            psqt_weights,
            dense: dense.try_into().unwrap(),
        })
    }
    /// Evaluates `position` from the side to move's perspective in centipawns by full
    /// recomputation.
    ///
    /// Because [`FeatureSet::A`] does not require a royal anchor, this evaluation is infallible.
    pub fn evaluate(&self, position: &Position) -> i32 {
        self.evaluate_accumulator(&self.refresh(position), position.side_to_move())
    }
    /// 探索の差分更新先として、空の累算器を確保する。
    pub(crate) fn new_accumulator(&self) -> LayerStackAccumulator {
        LayerStackAccumulator {
            ft: FtAccumulator::new(self.width()),
            bucket: 0,
            psqt: [[0; LAYER_STACK_BUCKETS]; 2],
        }
    }
    /// 第1層とPSQTの両視点の和を全再計算する。
    pub(crate) fn refresh(&self, position: &Position) -> LayerStackAccumulator {
        let mut psqt = [[0; LAYER_STACK_BUCKETS]; 2];
        for side in Color::ALL {
            features::active_features_for(side, position, |row| {
                self.add_psqt(&mut psqt[side.index()], row, 1);
            });
        }
        LayerStackAccumulator {
            ft: self.ft.refresh(position),
            bucket: piece_count_bucket(position.occupied().popcount()) as u8,
            psqt,
        }
    }
    /// 着手による第1層とPSQTの差分を更新する。A型の文脈は変わらないので偽を返す。
    pub(crate) fn update_after_move(
        &self,
        before: &LayerStackAccumulator,
        after: &mut LayerStackAccumulator,
        position_after: &Position,
        undo: &Undo,
    ) -> bool {
        let refreshed = self
            .ft
            .update_after_move(&before.ft, &mut after.ft, position_after, undo);
        after.bucket = piece_count_bucket(position_after.occupied().popcount()) as u8;
        after.psqt = before.psqt;
        for side in Color::ALL {
            features::for_each_move_change(side, position_after, undo, |row, sign| {
                self.add_psqt(&mut after.psqt[side.index()], row, sign);
            });
        }
        refreshed
    }
    /// 親の累算値を写し、null moveで消える先獅子だけを引く。
    pub(crate) fn update_after_null(
        &self,
        before: &LayerStackAccumulator,
        after: &mut LayerStackAccumulator,
        lion_before: Option<Square>,
    ) {
        self.ft
            .update_after_null(&before.ft, &mut after.ft, lion_before);
        after.bucket = before.bucket;
        after.psqt = before.psqt;
        for side in Color::ALL {
            features::for_each_null_change(side, lion_before, |row, sign| {
                self.add_psqt(&mut after.psqt[side.index()], row, sign);
            });
        }
    }
    fn psqt_row(&self, row: usize) -> &[i32; LAYER_STACK_BUCKETS] {
        &self.psqt.as_chunks::<LAYER_STACK_BUCKETS>().0[row]
    }
    fn add_psqt(&self, sum: &mut [i32; LAYER_STACK_BUCKETS], row: usize, sign: i32) {
        for (value, &weight) in sum.iter_mut().zip(self.psqt_row(row)) {
            *value += sign * weight;
        }
    }
    /// 各視点の前後半を0〜127へ制限し、その積を7ビット右シフトして連結する。
    /// L1の最後の出力はskipとし、先頭15個を`clamp(y² >> 19, 0, 127)`と
    /// `clamp(y >> 6, 0, 127)`の順に30成分へ展開する。2乗はi64で計算する。
    /// L2の32成分を6ビット右シフトして制限し、出力層の積和とskipを足す。
    ///
    /// 後段の各ループは、LLVMの自動ベクトル化によって複数の要素を一度に処理するSIMD命令になることを前提とする。
    /// rustcまたはLLVMの版が変わったとき、および後段の型、ループ、またはビルド設定を変えたときは、サイクル数の対比較で速さを確かめ直す。
    /// 理由と手順は`docs/adr/compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md`にある。
    fn dense(&self, acc: &LayerStackAccumulator, side: Color) -> i32 {
        let [us, them] = [side, side.opposite()]
            .map(|perspective| acc.ft.row(perspective).expect("A always has a context"));
        self.dense[acc.bucket as usize].evaluate(us, them)
    }
    /// PSQTの両視点の差を0方向に2で割り、後段に足してから`fv_scale`で割る。
    /// 最後の加算と除算はi64とし、評価値を±28,999に制限する。
    pub(crate) fn evaluate_accumulator(
        &self,
        acc: &LayerStackAccumulator,
        side_to_move: Color,
    ) -> i32 {
        let bucket = acc.bucket as usize;
        score(
            i64::from(self.dense(acc, side_to_move))
                + i64::from(psqt_half(
                    acc.psqt[side_to_move.index()][bucket],
                    acc.psqt[side_to_move.opposite().index()][bucket],
                )),
            self.fv_scale,
        )
    }
    /// 静かな手の駒移動と成りによる`ΔS_stm−ΔS_nstm`を整数のまま返す。
    /// 先獅子の変化は含めない。探索から合法な静かな手だけを渡す。
    pub(crate) fn quiet_move_psqt_delta(&self, position: &Position, mv: Move) -> i64 {
        let bucket = piece_count_bucket(position.occupied().popcount());
        let piece = position
            .piece_at(mv.from)
            .expect("legal quiet move has a source piece");
        let moved = if mv.promote {
            piece.promote().expect("legal promotion")
        } else {
            piece
        };
        let delta = |side| {
            i64::from(self.psqt_row(features::feature_index(side, moved, mv.to))[bucket])
                - i64::from(self.psqt_row(features::feature_index(side, piece, mv.from))[bucket])
        };
        delta(position.side_to_move()) - delta(position.side_to_move().opposite())
    }
    /// 手番側の評価値、後段、PSQT、および各升と先獅子の両視点の差を返す。
    pub(crate) fn breakdown(&self, position: &Position) -> LayerStackBreakdown {
        let acc = self.refresh(position);
        let bucket = acc.bucket as usize;
        let side = position.side_to_move();
        let dense = self.dense(&acc, side);
        let psqt = psqt_half(
            acc.psqt[side.index()][bucket],
            acc.psqt[side.opposite().index()][bucket],
        );
        let mut squares = [0; 144];
        for square in position.occupied() {
            let piece = position
                .piece_at(square)
                .expect("occupied square contains a piece");
            squares[square.dense_index()] = self
                .psqt_row(features::feature_index(side, piece, square))[bucket]
                - self.psqt_row(features::feature_index(side.opposite(), piece, square))[bucket];
        }
        let lion = match position.lion_capture_square() {
            Some(lion_square) => {
                self.psqt_row(features::lion_feature_index(side, lion_square))[bucket]
                    - self.psqt_row(features::lion_feature_index(side.opposite(), lion_square))
                        [bucket]
            }
            None => 0,
        };
        LayerStackBreakdown {
            value: score(i64::from(dense) + i64::from(psqt), self.fv_scale),
            fv_scale: self.fv_scale,
            dense,
            psqt,
            squares,
            lion,
        }
    }
}

const L2_PAIR: usize = 2;
const _: () = assert!(
    ACTIVATION_MAX * (i8::MIN as i32) * (L2_PAIR as i32) >= i16::MIN as i32
        && ACTIVATION_MAX * (i8::MAX as i32) * (L2_PAIR as i32) <= i16::MAX as i32
);

impl LayerStackDense {
    /// 検査済みの後段の重みからL1とL2の積和用の配列を作る。
    pub(super) fn new(original: DenseParameters) -> Self {
        let l1_weights = original.l1_weights.iter().copied().map(i16::from).collect();
        let l2_weights = (0..30)
            .map(|i| std::array::from_fn(|o| i16::from(original.l2_weights[o * 30 + i])))
            .collect();
        Self {
            original,
            l1_weights,
            l2_weights,
        }
    }

    /// 同じ幅Hの手番側と相手側の累算値を受け取り、前後半を0〜127へ制限して
    /// 掛け、7ビット右シフトした要素積を手番側から順に連結する。
    /// 要素積は上限126の`i16`であり、入力用に最大幅1,024の`i16`配列を0で初期化して使う。
    /// L1の最後の出力はskipとし、先頭15個を`clamp(y² >> 19, 0, 127)`と
    /// `clamp(y >> 6, 0, 127)`の順に30成分へ展開する。2乗はi64で計算する。
    /// L2は入力2つ分の積の和を`i16`のまま求め、`i32`の累算値へ足す。
    /// 2つの積の和の範囲は−32,512〜32,258であり、`i16`に収まることをコンパイル時の表明で保証する。
    /// L2の32成分を6ビット右シフトして制限し、出力層の積和とskipを足す。
    pub(super) fn evaluate(&self, us: &[i16], them: &[i16]) -> i32 {
        let width = us.len();
        let half = width / 2;
        let mut storage = [0_i16; 1024];
        let input = &mut storage[..width];
        let (us_input, them_input) = input.split_at_mut(half);
        for (row, product) in [(us, us_input), (them, them_input)] {
            let (lo, hi) = row.split_at(half);
            for (x, (&a, &b)) in product.iter_mut().zip(lo.iter().zip(hi)) {
                *x = pair(a, b);
            }
        }

        let d = &self.original;
        let l1 = |i: usize| {
            d.l1_biases[i]
                + self.l1_weights[i * width..(i + 1) * width]
                    .iter()
                    .zip(input.iter())
                    .map(|(&w, &x)| i32::from(w) * i32::from(x))
                    .sum::<i32>()
        };
        let mut z = [0_i16; 30];
        for i in 0..15 {
            let y = l1(i);
            z[i] = i16::from(square_activation(y));
            z[15 + i] = i16::from(activation(y));
        }
        let skip = l1(15);
        let mut h: [i32; 32] = d.l2_biases.as_slice().try_into().unwrap();
        for (&[z0, z1], [w0, w1]) in z
            .as_chunks::<L2_PAIR>()
            .0
            .iter()
            .zip(self.l2_weights.as_chunks::<L2_PAIR>().0)
        {
            for ((sum, &w0), &w1) in h.iter_mut().zip(w0).zip(w1) {
                *sum += i32::from(z0 * w0 + z1 * w1);
            }
        }
        d.output_bias
            + h.iter()
                .zip(&d.output_weights)
                .map(|(&sum, &w)| i32::from(activation(sum)) * i32::from(w))
                .sum::<i32>()
            + skip
    }
}
