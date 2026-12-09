//! A型の第1層、QuarterPairwise、16→30→32→1の後段、およびPSQT。

use super::*;
use crate::eval::features::{self, FEATURE_COUNT, mirror_feature};
use crate::eval::nnue::input::A;
use crate::eval::nnue::transformer::FtAccumulator;
use minase_core::{Move, Square, position::Undo};

/// Unvalidated quantized parameters for constructing a [`LayerStackNetwork`].
///
/// Weight vectors are unpadded and stored in row-major order. All invariants (dimensions,
/// accumulator bounds, value ranges, and horizontal mirror sharing) are checked by
/// [`LayerStackNetwork::new`].
pub struct LayerStackParameters {
    /// First-layer width `H`, a multiple of 4 in `4..=1024`. The standard width is `256`.
    pub width: usize,
    /// Positive divisor converting integer network output to centipawns.
    pub fv_scale: i32,
    /// First-layer biases (`H` elements).
    pub ft_biases: Vec<i16>,
    /// First-layer row-major weights (`13_680 * H` elements).
    pub ft_weights: Vec<i16>,
    /// PSQT bias; only `0` is accepted.
    pub psqt_bias: i32,
    /// Per-feature PSQT weights (`13_680` elements).
    pub psqt_weights: Vec<i32>,
    /// L1 biases (`16` elements; the final element is the skip connection).
    pub l1_biases: Vec<i32>,
    /// L1 row-major weights (`16 * (H / 2)` elements) for the folded `QuarterPairwise` inputs.
    pub l1_weights: Vec<i8>,
    /// L2 biases (`32` elements).
    pub l2_biases: Vec<i32>,
    /// L2 row-major weights (`32 * 30` elements).
    pub l2_weights: Vec<i8>,
    /// Scalar output bias.
    pub output_bias: i32,
    /// Output weights (`32` elements).
    pub output_weights: Vec<i8>,
}

/// Validated [`FeatureSet::A`] LayerStack NNUE network with `QuarterPairwise`, a
/// `16 -> 30 -> 32 -> 1` dense head with skip connection, and a PSQT path.
/// Within each perspective, `QuarterPairwise` multiplies the first two quarters elementwise
/// and does the same for the last two quarters. It adds the mirror-related products and
/// concatenates the side-to-move and opponent results into `width / 2` L1 inputs.
pub struct LayerStackNetwork {
    ft: FeatureTransformer<A>,
    fv_scale: i32,
    psqt: Box<[i32]>,
    dense: LayerStackDense,
    pub(super) accumulator_stats: super::super::stats::SharedStats,
}

/// 後段の重みをファイル表現と積和用の配置で保持する。
/// 元の`Dense`がネットのファイル表現の正本である。
/// L1の複製は出力ごとに入力幅H/2個の重みを並べた行優先の`i16`配列であり、L2の複製は入力ごとに32出力の重みを並べた`i16`配列である。
/// 複製は検査を通った値から`LayerStackDense::new`でのみ作る。
pub(super) struct LayerStackDense {
    original: Dense,
    l1_weights: Box<[i16]>,
    l2_weights: Box<[[i16; 32]]>,
}

/// A型の第1層と、視点ごとのPSQTの和。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerStackAccumulator {
    ft: FtAccumulator<A>,
    psqt: [i32; 2],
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
    /// The first-layer width must be a multiple of 4 in `4..=1024`. Horizontal mirror pairs
    /// must satisfy half-width-rotated first-layer weights, equal first and second halves in
    /// `ft_biases`, and equal `psqt_weights`. Ownership of the first-layer weight buffer is
    /// transferred without copying.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if any parameter length, range, accumulator bound, or mirror
    /// constraint is violated.
    pub fn new(p: LayerStackParameters) -> Result<Self, FormatError> {
        check_scale(p.fv_scale)?;
        validate_ft(FeatureSet::A, p.width, &p.ft_biases, &p.ft_weights)?;
        check_len("psqt_weights", FEATURE_COUNT, p.psqt_weights.len())?;
        if p.psqt_bias != 0 {
            return Err(FormatError::PsqtBias { value: p.psqt_bias });
        }
        for (row, &value) in p.psqt_weights.iter().enumerate() {
            if value.unsigned_abs() > 1 << 22 {
                return Err(FormatError::PsqtRange { row, value });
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
            if p.psqt_weights[row] != p.psqt_weights[mirror] {
                return Err(FormatError::MirrorPsqt { row });
            }
        }
        let dense = Dense {
            l1_biases: p.l1_biases,
            l1_weights: p.l1_weights,
            l2_biases: p.l2_biases,
            l2_weights: p.l2_weights,
            output_bias: p.output_bias,
            output_weights: p.output_weights,
        };
        dense.validate(p.width / 2, 16, 30)?;
        Ok(Self {
            ft: transformer(p.width, p.ft_biases, p.ft_weights),
            fv_scale: p.fv_scale,
            psqt: p.psqt_weights.into_boxed_slice(),
            dense: LayerStackDense::new(dense),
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
    /// Encodes this single-bucket LayerStack network with a LEB128 feature transformer and PSQT.
    /// Each L1 weight row stores `width / 2` input weights padded to a multiple of 32 bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = header(FeatureSet::A, self.width(), self.fv_scale);
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(ft_hash(FeatureSet::A, self.width()).to_le_bytes());
        leb128::encode(&mut bytes, self.ft.biases());
        leb128::encode(&mut bytes, self.ft.weights());
        write_i32(&mut bytes, &[0]);
        write_i32(&mut bytes, &self.psqt);
        bytes.extend(fc_hash(FeatureSet::A, self.width()).to_le_bytes());
        self.dense.original.encode(&mut bytes, self.width() / 2, 30);
        bytes
    }
    /// Decodes a `QuarterPairwise` LayerStack network from `bytes` and applies all checks enforced by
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
        if buckets != 1 {
            return Err(FormatError::Buckets { actual: buckets });
        }
        check_hash("ft_hash", ft_hash(FeatureSet::A, width), r.u32("ft_hash")?)?;
        let ft_biases = leb128::decode(&mut r, width, "FT biases")?;
        let ft_weights = leb128::decode(&mut r, FEATURE_COUNT * width, "FT weights")?;
        let psqt_bias = r.i32s(1, "PSQT bias")?[0];
        let psqt_weights = r.i32s(FEATURE_COUNT, "PSQT weights")?;
        check_hash("fc_hash", fc_hash(FeatureSet::A, width), r.u32("fc_hash")?)?;
        let dense = Dense::decode(&mut r, width / 2, 16, 30)?;
        r.finish()?;
        Self::new(LayerStackParameters {
            width,
            fv_scale,
            ft_biases,
            ft_weights,
            psqt_bias,
            psqt_weights,
            l1_biases: dense.l1_biases,
            l1_weights: dense.l1_weights,
            l2_biases: dense.l2_biases,
            l2_weights: dense.l2_weights,
            output_bias: dense.output_bias,
            output_weights: dense.output_weights,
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
            psqt: [0; 2],
        }
    }
    /// 第1層とPSQTの両視点の和を全再計算する。
    pub(crate) fn refresh(&self, position: &Position) -> LayerStackAccumulator {
        let mut psqt = [0; 2];
        for side in Color::ALL {
            features::active_features_for(side, position, |row| {
                psqt[side.index()] += self.psqt[row]
            });
        }
        LayerStackAccumulator {
            ft: self.ft.refresh(position),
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
        after.psqt = before.psqt;
        for side in Color::ALL {
            features::for_each_move_change(side, position_after, undo, |row, sign| {
                after.psqt[side.index()] += sign * self.psqt[row]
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
        after.psqt = before.psqt;
        for side in Color::ALL {
            features::for_each_null_change(side, lion_before, |row, sign| {
                after.psqt[side.index()] += sign * self.psqt[row]
            });
        }
    }
    fn dense(&self, acc: &LayerStackAccumulator, side: Color) -> i32 {
        let [us, them] = [side, side.opposite()]
            .map(|perspective| acc.ft.row(perspective).expect("A always has a context"));
        self.dense.evaluate(us, them)
    }
    /// PSQTの両視点の差を0方向に2で割り、後段に足してから`fv_scale`で割る。
    /// 最後の加算と除算はi64とし、評価値を±28,999に制限する。
    pub(crate) fn evaluate_accumulator(
        &self,
        acc: &LayerStackAccumulator,
        side_to_move: Color,
    ) -> i32 {
        score(
            i64::from(self.dense(acc, side_to_move))
                + i64::from(psqt_half(
                    acc.psqt[side_to_move.index()],
                    acc.psqt[side_to_move.opposite().index()],
                )),
            self.fv_scale,
        )
    }
    /// 静かな手の駒移動と成りによる`ΔS_stm−ΔS_nstm`を整数のまま返す。
    /// 先獅子の変化は含めない。探索から合法な静かな手だけを渡す。
    pub(crate) fn quiet_move_psqt_delta(&self, position: &Position, mv: Move) -> i64 {
        let piece = position
            .piece_at(mv.from)
            .expect("legal quiet move has a source piece");
        let moved = if mv.promote {
            piece.promote().expect("legal promotion")
        } else {
            piece
        };
        let delta = |side| {
            i64::from(self.psqt[features::feature_index(side, moved, mv.to)])
                - i64::from(self.psqt[features::feature_index(side, piece, mv.from)])
        };
        delta(position.side_to_move()) - delta(position.side_to_move().opposite())
    }
    /// 手番側の評価値、後段、PSQT、および各升と先獅子の両視点の差を返す。
    pub(crate) fn breakdown(&self, position: &Position) -> LayerStackBreakdown {
        let acc = self.refresh(position);
        let side = position.side_to_move();
        let dense = self.dense(&acc, side);
        let psqt = psqt_half(acc.psqt[side.index()], acc.psqt[side.opposite().index()]);
        let mut squares = [0; 144];
        for square in position.occupied() {
            let piece = position
                .piece_at(square)
                .expect("occupied square contains a piece");
            squares[square.dense_index()] = self.psqt[features::feature_index(side, piece, square)]
                - self.psqt[features::feature_index(side.opposite(), piece, square)];
        }
        let lion = match position.lion_capture_square() {
            Some(lion_square) => {
                self.psqt[features::lion_feature_index(side, lion_square)]
                    - self.psqt[features::lion_feature_index(side.opposite(), lion_square)]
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

const FOLDED_MAX: i32 = 2 * ((PAIR_INPUT_MAX as i32 * PAIR_INPUT_MAX as i32) >> 7);
const _: () = assert!(
    FOLDED_MAX * i8::MIN as i32 >= i16::MIN as i32
        && FOLDED_MAX * i8::MAX as i32 <= i16::MAX as i32
);
const L2_PAIR: usize = 2;
const _: () = assert!(
    ACTIVATION_MAX * (i8::MIN as i32) * (L2_PAIR as i32) >= i16::MIN as i32
        && ACTIVATION_MAX * (i8::MAX as i32) * (L2_PAIR as i32) <= i16::MAX as i32
);

impl LayerStackDense {
    /// 検査済みの後段の重みからL1とL2の積和用の配列を作る。
    pub(super) fn new(original: Dense) -> Self {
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

    /// 同じ幅Hの手番側と相手側の累算値を受け取り、各半分の中で隣り合う四半分を要素ごとに掛ける。
    /// 各積を7ビット右シフトしてから鏡映対で足し、上限252の値を手番側から順にH/2個並べる。
    /// L1は積を`i16`で求め、`i32`で累算する。幅1,024でもバイアス込みの最大絶対値は33,292,288である。
    /// L1の最後の出力はskipとし、先頭15個を`clamp(y² >> 19, 0, 127)`と
    /// `clamp(y >> 6, 0, 127)`の順に30成分へ展開する。2乗はi64で計算する。
    /// L2は入力2つ分の積の和を`i16`のまま求め、`i32`の累算値へ足す。
    /// 2つの積の和の範囲は−32,512〜32,258であり、`i16`に収まることをコンパイル時の表明で保証する。
    /// L2の32成分を6ビット右シフトして制限し、出力層の積和とskipを足す。
    /// ループはLLVMの自動ベクトル化でSIMD命令になることを前提とする。
    /// 計測手順は`docs/adr/compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md`を参照する。
    pub(super) fn evaluate(&self, us: &[i16], them: &[i16]) -> i32 {
        let half = us.len() / 2;
        let quarter = half / 2;
        let mut storage = [0_i16; 512];
        let input = &mut storage[..half];
        let (us_input, them_input) = input.split_at_mut(quarter);
        for (row, folded) in [(us, us_input), (them, them_input)] {
            let (lo, hi) = row.split_at(half);
            let (a, b) = lo.split_at(quarter);
            let (c, d) = hi.split_at(quarter);
            for ((x, (&a, &b)), (&c, &d)) in
                folded.iter_mut().zip(a.iter().zip(b)).zip(c.iter().zip(d))
            {
                *x = pair(a, b) + pair(c, d);
            }
        }

        let d = &self.original;
        let l1 = |i: usize| {
            d.l1_biases[i]
                + self.l1_weights[i * half..(i + 1) * half]
                    .iter()
                    .zip(input.iter())
                    .map(|(&w, &x)| i32::from(w * x))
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
