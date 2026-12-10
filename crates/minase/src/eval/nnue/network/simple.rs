//! HalfKP_vmの第1層と、32→32→1の後段。

use super::*;
use crate::eval::nnue::{input::HalfKpVm, transformer::FtAccumulator};
use minase_core::{Square, position::Undo};

/// Unvalidated quantized parameters for constructing a [`SimpleNetwork`].
///
/// Weight vectors are unpadded and stored in row-major order. All invariants (dimensions,
/// per-bucket accumulator bounds, and dense bias ranges) are checked by [`SimpleNetwork::new`].
pub struct SimpleParameters {
    /// First-layer width `H`, an even integer in `2..=1024`.
    pub width: usize,
    /// Positive divisor converting integer network output to centipawns.
    pub fv_scale: i32,
    /// First-layer biases (`H` elements).
    pub ft_biases: Vec<i16>,
    /// First-layer row-major weights (`964_224 * H` elements across 72 king buckets).
    pub ft_weights: Vec<i16>,
    /// L1 biases (`32` elements).
    pub l1_biases: Vec<i32>,
    /// L1 row-major weights (`32 * 2H` elements).
    pub l1_weights: Vec<i8>,
    /// L2 biases (`32` elements).
    pub l2_biases: Vec<i32>,
    /// L2 row-major weights (`32 * 32` elements).
    pub l2_weights: Vec<i8>,
    /// Scalar output bias.
    pub output_bias: i32,
    /// Output weights (`32` elements).
    pub output_weights: Vec<i8>,
}

/// Validated [`FeatureSet::HalfKpVm`] Simple NNUE network with a 72-bucket feature transformer
/// and a `32 -> 32 -> 1` dense head.
pub struct SimpleNetwork {
    ft: FeatureTransformer<HalfKpVm>,
    fv_scale: i32,
    dense: DenseParameters,
    pub(super) accumulator_stats: super::super::stats::SharedStats,
}

/// 手番側の評価値と、除算前の整数の出力。
pub(crate) struct SimpleBreakdown {
    /// センチポーンでの評価値。
    pub(crate) value: i32,
    /// 出力の除数。
    pub(crate) fv_scale: i32,
    /// 除算前の整数の出力。
    pub(crate) out: i32,
}

impl SimpleNetwork {
    /// Validates dimensions, per-bucket accumulator bounds, and dense bias ranges, then
    /// constructs a [`SimpleNetwork`].
    ///
    /// Ownership of the first-layer weight buffer is transferred without copying.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if any parameter length, accumulator bound, or value range
    /// constraint is violated.
    pub fn new(p: SimpleParameters) -> Result<Self, FormatError> {
        check_scale(p.fv_scale)?;
        validate_ft(FeatureSet::HalfKpVm, p.width, &p.ft_biases, &p.ft_weights)?;
        let dense = DenseParameters {
            l1_biases: p.l1_biases,
            l1_weights: p.l1_weights,
            l2_biases: p.l2_biases,
            l2_weights: p.l2_weights,
            output_bias: p.output_bias,
            output_weights: p.output_weights,
        };
        dense.validate(2 * p.width, 32, 32)?;
        Ok(Self {
            ft: transformer(p.width, p.ft_biases, p.ft_weights),
            fv_scale: p.fv_scale,
            dense,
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
    /// Encodes this network in tatara Simple format with uncompressed `i16` first-layer weights.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = header(FeatureSet::HalfKpVm, self.width(), self.fv_scale);
        bytes.extend(ft_hash(FeatureSet::HalfKpVm, self.width()).to_le_bytes());
        for &value in self.ft.biases().iter().chain(self.ft.weights()) {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(fc_hash(FeatureSet::HalfKpVm, self.width()).to_le_bytes());
        self.dense.encode(&mut bytes, 2 * self.width(), 32);
        bytes
    }
    /// Decodes a tatara Simple network from `bytes` and applies all checks enforced by
    /// [`Self::new`].
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if `bytes` fails header, hash, padding, trailing-byte, or
    /// parameter validation.
    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(bytes);
        let (width, fv_scale) = read_header(&mut r, FeatureSet::HalfKpVm)?;
        check_hash(
            "ft_hash",
            ft_hash(FeatureSet::HalfKpVm, width),
            r.u32("ft_hash")?,
        )?;
        let ft_biases = r.i16s(width, "FT biases")?;
        let ft_weights = r.i16s(
            FeatureSet::HalfKpVm.spec().dimensions() * width,
            "FT weights",
        )?;
        check_hash(
            "fc_hash",
            fc_hash(FeatureSet::HalfKpVm, width),
            r.u32("fc_hash")?,
        )?;
        let dense = DenseParameters::decode(&mut r, 2 * width, 32, 32)?;
        r.finish()?;
        Self::new(SimpleParameters {
            width,
            fv_scale,
            ft_biases,
            ft_weights,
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
    /// # Errors
    ///
    /// Returns [`AnchorError`] if either side lacks a unique royal anchor.
    pub fn evaluate(&self, position: &Position) -> Result<i32, AnchorError> {
        self.evaluate_for(position, position.side_to_move())
    }
    /// Evaluates `position` from `side`'s perspective in centipawns by full recomputation.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if either side lacks a unique royal anchor.
    pub fn evaluate_for(&self, position: &Position, side: Color) -> Result<i32, AnchorError> {
        for perspective in Color::ALL {
            HalfKpVm::context(position, perspective)?;
        }
        Ok(self.evaluate_accumulator(&self.refresh(position), side))
    }
    /// 探索の差分更新先として、文脈のない空の累算器を確保する。
    pub(crate) fn new_accumulator(&self) -> FtAccumulator<HalfKpVm> {
        FtAccumulator::new(self.width())
    }
    /// 両視点を全再計算する。王駒の文脈が不正な視点は文脈なしとする。
    pub(crate) fn refresh(&self, position: &Position) -> FtAccumulator<HalfKpVm> {
        self.ft.refresh(position)
    }
    /// 着手の差分を更新し、王駒の文脈が変わった視点だけ全再計算する。
    pub(crate) fn update_after_move(
        &self,
        before: &FtAccumulator<HalfKpVm>,
        after: &mut FtAccumulator<HalfKpVm>,
        position_after: &Position,
        undo: &Undo,
    ) -> bool {
        self.ft
            .update_after_move(before, after, position_after, undo)
    }
    /// 親の累算値を写し、null moveで消える先獅子を引く。
    pub(crate) fn update_after_null(
        &self,
        before: &FtAccumulator<HalfKpVm>,
        after: &mut FtAccumulator<HalfKpVm>,
        lion_before: Option<Square>,
    ) {
        self.ft.update_after_null(before, after, lion_before);
    }
    /// 両視点の累算値を0〜127へ制限し、手番側、相手側の順で2H成分に連結する。
    /// L1とL2は積和を6ビット算術右シフトして0〜127へ制限し、最後は出力層の積和を返す。
    fn out(&self, acc: &FtAccumulator<HalfKpVm>, side: Color) -> i32 {
        let mut storage = [0; 2048];
        let input = &mut storage[..2 * self.width()];
        for (part, perspective) in [side, side.opposite()].into_iter().enumerate() {
            let row = acc.row(perspective).expect("search checks check_search_root and scores capture of the last royal as mate without evaluation");
            for (dst, &x) in input[part * self.width()..(part + 1) * self.width()]
                .iter_mut()
                .zip(row)
            {
                *dst = x.clamp(0, 127) as u8;
            }
        }
        let d = &self.dense;
        let columns = 2 * self.width();
        let h1: [u8; 32] = std::array::from_fn(|j| {
            activation(affine(
                d.l1_biases[j],
                &d.l1_weights[j * columns..(j + 1) * columns],
                input,
            ))
        });
        let h2: [u8; 32] = std::array::from_fn(|k| {
            activation(affine(
                d.l2_biases[k],
                &d.l2_weights[k * 32..(k + 1) * 32],
                &h1,
            ))
        });
        affine(d.output_bias, &d.output_weights, &h2)
    }
    /// 出力を`fv_scale`で0方向に除算し、±28,999へ制限する。
    /// 探索は根を検査し、最後の王駒の捕獲を評価せず詰みとして扱うため、両視点の文脈を必須とする。
    pub(crate) fn evaluate_accumulator(
        &self,
        acc: &FtAccumulator<HalfKpVm>,
        side_to_move: Color,
    ) -> i32 {
        score(i64::from(self.out(acc, side_to_move)), self.fv_scale)
    }
    /// 手番側の評価値と除算前の出力を返す。王駒の文脈が不正なら拒否する。
    pub(crate) fn breakdown(&self, position: &Position) -> Result<SimpleBreakdown, AnchorError> {
        for side in Color::ALL {
            HalfKpVm::context(position, side)?;
        }
        let out = self.out(&self.refresh(position), position.side_to_move());
        Ok(SimpleBreakdown {
            value: score(i64::from(out), self.fv_scale),
            fv_scale: self.fv_scale,
            out,
        })
    }
}
