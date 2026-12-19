//! A型の直接出力SCReLUと、駒数で中盤・終盤の重みを補間する線形の項。

use super::*;
use crate::eval::features::{self, FEATURE_COUNT};
use crate::eval::nnue::input::A;
use crate::eval::nnue::transformer::FtAccumulator;
use minase_core::{Move, Square, position::Undo};

pub(super) const VERSION: u32 = u32::from_le_bytes(*b"DSA1");

/// A validated, inference-only A network with a direct squared clipped ReLU (SCReLU) head.
///
/// # DSA1 binary format
///
/// All integers are little-endian. The four bytes `DSA1` are followed by the per-perspective
/// width `H` (even `u32` in `2..=1024`), positive output multiplier (`i32`), and the A feature
/// hash XOR `2 * H` (`u32`). Four signed LEB128 sections use the same framing as
/// [`LayerStackNetwork`]. In order, they contain `H` biases, `13_680 * H` row-major first-layer
/// weights, `13_680` pairs of middle- and endgame weights, and `2 * H` output weights (own
/// perspective first), all `i16`. A final `i32` stores the output bias. Horizontal mirroring
/// swaps the halves of each perspective's first layer and preserves its output and linear
/// weights.
///
/// # Scoring
///
/// Clamp each first-layer sum to `0..=127` and multiply its squared value shifted right by 7
/// by the corresponding output weight. Add the bias to the sum of both dot products, multiply
/// by the output multiplier and divide by 65,536, rounding ties toward positive infinity.
/// With `q = clamp(piece_count - 2, 0, 90)`, the linear contribution from the requested
/// perspective alone is `(q * mg + (90 - q) * eg) / 720`, truncated toward zero. Clamp only
/// the sum of these two terms to `-28_999..=28_999` centipawns.
pub struct DirectNetwork {
    ft: FeatureTransformer<A>,
    linear: Box<[[i16; 2]]>,
    output: Box<[i16]>,
    bias: i32,
    multiplier: i32,
    pub(super) accumulator_stats: super::super::stats::SharedStats,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DirectAccumulator {
    ft: FtAccumulator<A>,
    sums: [[i32; 2]; 2],
    pieces: u32,
}

pub(crate) struct DirectBreakdown {
    pub(crate) linear: i64,
    pub(crate) nonlinear: i64,
    pub(crate) value: i32,
}

/// 駒数による補間の分子。手の順序を決めるときは1点未満の差を残す。
pub(super) fn interpolate(pieces: u32, [mg, eg]: [i32; 2]) -> i64 {
    let q = i64::from(pieces.saturating_sub(2).min(90));
    q * i64::from(mg) + (90 - q) * i64::from(eg)
}

impl DirectNetwork {
    /// Adds signed eighths of a centipawn to the midgame column in A feature order.
    /// Endgame weights, the feature transformer and the direct head are unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] for an out-of-range sum or an asymmetric table.
    pub fn with_midgame_deltas(
        mut self,
        delta: &[i32; FEATURE_COUNT],
    ) -> Result<Self, FormatError> {
        for (row, ([mg, _], &change)) in self.linear.iter_mut().zip(delta).enumerate() {
            *mg = i16::try_from(i64::from(*mg) + i64::from(change))
                .map_err(|_| FormatError::TableOverflow { row })?;
        }
        check_a_mirror(
            self.width(),
            self.ft.biases(),
            self.ft.weights(),
            &self.linear,
        )?;
        Ok(self)
    }

    /// 版の番号を読み終えた位置からDSA1の残りを検査する。
    pub(super) fn decode(mut r: Reader<'_>) -> Result<Self, FormatError> {
        let width = r.u32("width")? as usize;
        check_width(width)?;
        let multiplier = r.u32("multiplier")? as i32;
        if multiplier <= 0 {
            return Err(FormatError::DirectMultiplier { value: multiplier });
        }
        check_hash("ft_hash", ft_hash(FeatureSet::A, width), r.u32("ft_hash")?)?;
        let biases = leb128::decode(&mut r, width, "FT biases")?;
        let weights = leb128::decode(&mut r, FEATURE_COUNT * width, "FT weights")?;
        let linear = leb128::decode(&mut r, 2 * FEATURE_COUNT, "linear weights")?;
        let linear = linear.as_chunks::<2>().0;
        let output = leb128::decode(&mut r, 2 * width, "output weights")?;
        let bias = r.u32("output bias")? as i32;
        r.finish()?;

        validate_ft(FeatureSet::A, width, &biases, &weights)?;
        check_a_mirror(width, &biases, &weights, linear)?;
        // 2 × 1024 × 126 × 8192 + 4,161,536 = 2,118,090,752。積和はi32に収まる。
        if bias.unsigned_abs() > 4_161_536 {
            return Err(FormatError::DirectBias { value: bias });
        }
        for (index, &value) in output.iter().enumerate() {
            if value.unsigned_abs() > 8192 {
                return Err(FormatError::DirectWeight { index, value });
            }
        }
        for (view, row) in output.chunks_exact(width).enumerate() {
            let (left, right) = row.split_at(width / 2);
            if left != right {
                return Err(FormatError::MirrorOutput { view });
            }
        }
        Ok(Self {
            ft: transformer(width, biases, weights),
            linear: linear.into(),
            output: output.into_boxed_slice(),
            bias,
            multiplier,
            accumulator_stats: Default::default(),
        })
    }

    pub(super) fn encode(&self) -> Vec<u8> {
        let mut bytes = VERSION.to_le_bytes().to_vec();
        bytes.extend((self.width() as u32).to_le_bytes());
        bytes.extend(self.multiplier.to_le_bytes());
        bytes.extend(ft_hash(FeatureSet::A, self.width()).to_le_bytes());
        leb128::encode(&mut bytes, self.ft.biases());
        leb128::encode(&mut bytes, self.ft.weights());
        leb128::encode(&mut bytes, self.linear.as_flattened());
        leb128::encode(&mut bytes, &self.output);
        bytes.extend(self.bias.to_le_bytes());
        bytes
    }

    pub(super) fn width(&self) -> usize {
        self.ft.width()
    }

    pub(crate) fn new_accumulator(&self) -> DirectAccumulator {
        DirectAccumulator {
            ft: FtAccumulator::new(self.width()),
            sums: [[0; 2]; 2],
            pieces: 0,
        }
    }

    // 各視点で最大145特徴のi16の和。差分更新中もi32に収まる。
    fn add(&self, sums: &mut [i32; 2], row: usize, sign: i32) {
        let [mg, eg] = self.linear[row];
        sums[0] += sign * i32::from(mg);
        sums[1] += sign * i32::from(eg);
    }

    pub(crate) fn refresh(&self, position: &Position) -> DirectAccumulator {
        let mut sums = [[0; 2]; 2];
        for side in Color::ALL {
            features::active_features_for(side, position, |row| {
                self.add(&mut sums[side.index()], row, 1)
            });
        }
        DirectAccumulator {
            ft: self.ft.refresh(position),
            sums,
            pieces: position.occupied().popcount(),
        }
    }

    pub(crate) fn update_after_move(
        &self,
        before: &DirectAccumulator,
        after: &mut DirectAccumulator,
        position_after: &Position,
        undo: &Undo,
    ) -> bool {
        after.pieces = position_after.occupied().popcount();
        after.sums = before.sums;
        for side in Color::ALL {
            features::for_each_move_change(side, position_after, undo, |row, sign| {
                self.add(&mut after.sums[side.index()], row, sign)
            });
        }
        self.ft
            .update_after_move(&before.ft, &mut after.ft, position_after, undo)
    }

    pub(crate) fn update_after_null(
        &self,
        before: &DirectAccumulator,
        after: &mut DirectAccumulator,
        lion_before: Option<Square>,
    ) {
        after.pieces = before.pieces;
        after.sums = before.sums;
        for side in Color::ALL {
            features::for_each_null_change(side, lion_before, |row, sign| {
                self.add(&mut after.sums[side.index()], row, sign)
            });
        }
        self.ft
            .update_after_null(&before.ft, &mut after.ft, lion_before);
    }

    pub(super) fn quiet_move_delta(&self, position: &Position, mv: Move) -> i64 {
        let side = position.side_to_move();
        let piece = position
            .piece_at(mv.from)
            .expect("legal quiet move has a source piece");
        let moved = if mv.promote {
            piece.promote().expect("legal promotion")
        } else {
            piece
        };
        let from = self.linear[features::feature_index(side, piece, mv.from)];
        let to = self.linear[features::feature_index(side, moved, mv.to)];
        let delta = std::array::from_fn(|i| i32::from(to[i]) - i32::from(from[i]));
        interpolate(position.occupied().popcount(), delta)
    }

    pub(crate) fn breakdown(&self, acc: &DirectAccumulator, side: Color) -> DirectBreakdown {
        let mut out = self.bias;
        for (perspective, weights) in [side, side.opposite()]
            .into_iter()
            .zip(self.output.chunks_exact(self.width()))
        {
            let row = acc.ft.row(perspective).expect("A always has a context");
            for (&value, &weight) in row.iter().zip(weights) {
                out += i32::from(pair(value, value)) * i32::from(weight);
            }
        }
        let nonlinear = (i64::from(out) * i64::from(self.multiplier) + 32_768) >> 16;
        let linear = interpolate(acc.pieces, acc.sums[side.index()]) / 720;
        DirectBreakdown {
            linear,
            nonlinear,
            value: score(linear + nonlinear, 1),
        }
    }

    pub(crate) fn evaluate_accumulator(&self, acc: &DirectAccumulator, side: Color) -> i32 {
        self.breakdown(acc, side).value
    }
}
