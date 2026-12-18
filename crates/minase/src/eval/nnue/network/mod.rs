//! Quantized NNUE networks and integer forward pass.
//!
//! The two tatara formats pair a fixed input [`FeatureSet`] with a dense head:
//! [`LayerStackNetwork`] uses [`FeatureSet::A`] (format version `0x7AF3_2F21`), and
//! [`SimpleNetwork`] uses [`FeatureSet::HalfKpVm`] (format version `0x7AF3_2F16`).
//! The first-layer width `H` must be an even integer in `2..=1024`, and all quantized parameters
//! are validated before being stored in private fields. First-layer outputs use scale `127`, dense
//! weights use scale `64`, and dense biases and Piece-Square Table (PSQT) weights use scale
//! `8_128`. The final integer output is divided by the positive `fv_scale` truncating toward zero
//! and clamped to `[-28_999, 28_999]` centipawns.
//!
//! [`DirectNetwork`] uses the A input with a direct SCReLU head and a separate, interpolated
//! linear term. Its DSA1 format, scaling and rounding are specified on [`DirectNetwork`].
//!
//! # Binary Format
//!
//! Tatara files are little-endian and begin with the 32-bit version, 32-bit network hash, 32-bit
//! architecture description byte length (`1..=16_384`), and UTF-8 architecture description.
//! [`LayerStackNetwork`] follows with a bucket count of `1`, the feature-transformer hash,
//! signed-LEB128-compressed biases and row-major weights, a zero PSQT bias, and `13_680` `i32`
//! PSQT weights. [`SimpleNetwork`] writes the feature-transformer hash followed by uncompressed
//! `i16` biases and weights. Both formats end with the dense-layer hash and the `L1`, `L2`, and
//! output layers, each storing `i32` biases and row-major `i8` weights whose rows are zero-padded
//! to multiples of 32 columns. Decoders strictly reject canonical-architecture mismatches, non-zero
//! padding, truncation, trailing bytes, out-of-range values, and mirror-sharing violations.

mod direct;
mod layer_stack;
mod leb128;
mod simple;
pub(in crate::eval) use direct::DirectAccumulator;
pub use direct::DirectNetwork;
pub(in crate::eval) use layer_stack::LayerStackAccumulator;
pub use layer_stack::{LayerStackNetwork, LayerStackParameters};
pub use simple::{SimpleNetwork, SimpleParameters};

#[cfg(feature = "test-util")]
#[doc(hidden)]
pub mod test_util;
#[cfg(test)]
mod tests;

use super::EVALUATION_LIMIT;
use super::input::{AnchorError, FeatureSet, Indexer};
use super::transformer::FeatureTransformer;
use minase_core::{Color, Position};
use std::fmt;

/// Format or parameter validation error returned when decoding or constructing an NNUE network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// Input ended before completing the named section.
    Truncated {
        /// Name of the truncated section.
        section: &'static str,
    },
    /// Unused bytes remained after the end of the encoded network.
    TrailingBytes {
        /// Number of unread trailing bytes.
        count: usize,
    },
    /// Format version is not supported by the requested decoder.
    Version {
        /// Version number read from the header.
        actual: u32,
    },
    /// Architecture description byte length is outside `1..=16_384`.
    ArchLength {
        /// Byte length read from the header.
        actual: u32,
    },
    /// Architecture description bytes are not valid UTF-8.
    ArchUtf8,
    /// Feature-set name in the architecture description does not match the target architecture.
    FeatureName {
        /// Feature-set name parsed from the header.
        actual: String,
    },
    /// First-layer width is not an even integer in `2..=1024`, or failed to parse as an integer.
    Width {
        /// Raw width string or numeric representation.
        value: String,
    },
    /// Output divisor `fv_scale` is outside `1..=i32::MAX`, or failed to parse as an integer.
    FvScale {
        /// Raw `fv_scale` string or numeric representation.
        value: String,
    },
    /// Architecture description does not match the canonical string for the parsed parameters.
    Architecture {
        /// Expected canonical description or grammar.
        expected: String,
        /// Actual architecture description read from the header.
        actual: String,
    },
    /// Section hash does not match the value computed from the architecture.
    Hash {
        /// Section name (`"network_hash"`, `"ft_hash"`, or `"fc_hash"`).
        section: &'static str,
        /// Expected hash derived from the architecture.
        expected: u32,
        /// Hash read from the file.
        actual: u32,
    },
    /// [`LayerStackNetwork`] bucket count is not `1`.
    Buckets {
        /// Bucket count read from the file.
        actual: u32,
    },
    /// LEB128 section magic marker is invalid.
    LebMagic {
        /// Name of the LEB128 section.
        section: &'static str,
    },
    /// LEB128 compressed byte count is outside `count..=3 * count`.
    LebSize {
        /// Name of the LEB128 section.
        section: &'static str,
        /// Compressed byte count read from the section header.
        actual: usize,
        /// Number of `i16` values required.
        count: usize,
    },
    /// A signed LEB128 integer overflowed `i64` or exceeded 10 bytes.
    LebOverflow {
        /// Name of the LEB128 section.
        section: &'static str,
    },
    /// A decoded LEB128 value fell outside `i16::MIN..=i16::MAX`.
    LebRange {
        /// Name of the LEB128 section.
        section: &'static str,
        /// Out-of-range decoded value.
        value: i64,
    },
    /// LEB128 payload ended before yielding the expected number of values.
    LebCount {
        /// Name of the LEB128 section.
        section: &'static str,
        /// Number of values expected.
        expected: usize,
        /// Number of values decoded before end-of-section.
        actual: usize,
    },
    /// Unused bytes remained inside a LEB128 payload after decoding all expected values.
    LebTrailing {
        /// Name of the LEB128 section.
        section: &'static str,
        /// Number of unused bytes remaining in the section.
        count: usize,
    },
    /// PSQT bias is non-zero.
    PsqtBias {
        /// Non-zero bias value encountered.
        value: i32,
    },
    /// A dense weight row contains a non-zero padding byte beyond the logical column width.
    Padding {
        /// Name of the dense layer.
        layer: &'static str,
        /// Zero-based row index.
        row: usize,
        /// Zero-based column index inside the padded row.
        column: usize,
    },
    /// Worst-case first-layer accumulator magnitude exceeds `32_767` (`i16::MAX`).
    AccumulatorBound {
        /// Zero-based royal-anchor bucket index.
        bucket: usize,
        /// Zero-based accumulator component index.
        component: usize,
        /// Computed upper bound on the accumulator magnitude.
        bound: i32,
    },
    /// A dense-layer bias exceeds the allowed magnitude limit of `2^24`.
    BiasRange {
        /// Name of the dense layer (`"L1"`, `"L2"`, or `"output"`).
        layer: &'static str,
        /// Out-of-range bias value.
        value: i32,
    },
    /// A DSA1 multiplier is not positive.
    DirectMultiplier {
        /// Invalid multiplier.
        value: i32,
    },
    /// A direct SCReLU output bias exceeds the magnitude limit of 4,161,536.
    DirectBias {
        /// Out-of-range bias.
        value: i32,
    },
    /// A direct SCReLU output weight exceeds the magnitude limit of 8,192.
    DirectWeight {
        /// Zero-based index in the two concatenated output rows.
        index: usize,
        /// Out-of-range weight.
        value: i16,
    },
    /// A direct SCReLU output row does not share weights between its halves.
    MirrorOutput {
        /// Row 0 is the requested perspective, row 1 is the opposite perspective.
        view: usize,
    },
    /// Adding a delta would overflow the stored piece-square weight.
    TableOverflow {
        /// Zero-based feature row index.
        row: usize,
    },
    /// A PSQT weight exceeds the allowed magnitude limit of `2^22`.
    PsqtRange {
        /// Zero-based feature row index.
        row: usize,
        /// Out-of-range PSQT weight.
        value: i32,
    },
    /// A [`FeatureSet::A`] first-layer weight violates half-width-rotated horizontal mirror
    /// sharing.
    MirrorWeight {
        /// Zero-based feature row index.
        row: usize,
        /// Zero-based component index.
        component: usize,
    },
    /// A [`FeatureSet::A`] first-layer bias differs between the first and second halves.
    MirrorBias {
        /// Zero-based component index in the first half (`0..width / 2`).
        component: usize,
    },
    /// A [`FeatureSet::A`] weight differs from its horizontally mirrored feature pair.
    /// This applies to LayerStack PSQT weights and both phase weights in DSA1.
    MirrorPsqt {
        /// Zero-based feature row index.
        row: usize,
    },
    /// A parameter slice in [`LayerStackParameters`] or [`SimpleParameters`] has an unexpected
    /// length.
    ParameterLength {
        /// Name of the parameter field.
        field: &'static str,
        /// Expected number of elements.
        expected: usize,
        /// Actual number of elements supplied.
        actual: usize,
    },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { section } => write!(f, "truncated {section}"),
            Self::TrailingBytes { count } => write!(f, "{count} trailing bytes"),
            Self::Version { actual } => write!(f, "unsupported version {actual:#010x}"),
            Self::ArchLength { actual } => {
                write!(f, "architecture length outside 1..=16384: {actual}")
            }
            Self::ArchUtf8 => write!(f, "architecture is not UTF-8"),
            Self::FeatureName { actual } => {
                write!(f, "unsupported feature set for this architecture: {actual}")
            }
            Self::Width { value } => write!(f, "width must be even and in 2..=1024: {value}"),
            Self::FvScale { value } => write!(f, "fv_scale must be in 1..=i32::MAX: {value}"),
            Self::Architecture { expected, actual } => write!(
                f,
                "architecture mismatch: expected {expected}, got {actual}"
            ),
            Self::Hash {
                section,
                expected,
                actual,
            } => write!(
                f,
                "{section}: expected {expected:#010x}, got {actual:#010x}"
            ),
            Self::Buckets { actual } => write!(f, "expected one bucket, got {actual}"),
            Self::LebMagic { section } => write!(f, "invalid LEB128 marker in {section}"),
            Self::LebSize {
                section,
                actual,
                count,
            } => write!(
                f,
                "{section}: {actual} compressed bytes cannot encode {count} i16 values"
            ),
            Self::LebOverflow { section } => write!(f, "LEB128 i64 overflow in {section}"),
            Self::LebRange { section, value } => {
                write!(f, "LEB128 value outside i16 in {section}: {value}")
            }
            Self::LebCount {
                section,
                expected,
                actual,
            } => write!(
                f,
                "{section}: expected {expected} LEB128 values, got {actual}"
            ),
            Self::LebTrailing { section, count } => {
                write!(f, "{section}: {count} trailing LEB128 bytes")
            }
            Self::PsqtBias { value } => write!(f, "PSQT bias must be zero: {value}"),
            Self::Padding { layer, row, column } => {
                write!(f, "nonzero {layer} padding at ({row}, {column})")
            }
            Self::AccumulatorBound {
                bucket,
                component,
                bound,
            } => write!(
                f,
                "accumulator bound {bound} exceeds 32767 at bucket {bucket}, component {component}"
            ),
            Self::BiasRange { layer, value } => {
                write!(f, "{layer} bias exceeds absolute limit 2^24: {value}")
            }
            Self::DirectMultiplier { value } => {
                write!(f, "DSA1 multiplier must be positive: {value}")
            }
            Self::DirectBias { value } => write!(
                f,
                "DSA1 output bias exceeds absolute limit 4161536: {value}"
            ),
            Self::DirectWeight { index, value } => write!(
                f,
                "DSA1 output weight {index} exceeds absolute limit 8192: {value}"
            ),
            Self::MirrorOutput { view } => write!(f, "DSA1 output mirror mismatch in row {view}"),
            Self::TableOverflow { row } => {
                write!(f, "piece-square addition overflows at row {row}")
            }
            Self::PsqtRange { row, value } => {
                write!(f, "PSQT row {row} exceeds absolute limit 2^22: {value}")
            }
            Self::MirrorWeight { row, component } => {
                write!(f, "FT mirror mismatch at row {row}, component {component}")
            }
            Self::MirrorBias { component } => {
                write!(f, "FT bias mirror mismatch at component {component}")
            }
            Self::MirrorPsqt { row } => write!(f, "PSQT mirror mismatch at row {row}"),
            Self::ParameterLength {
                field,
                expected,
                actual,
            } => write!(f, "{field}: expected {expected} parameters, got {actual}"),
        }
    }
}
impl std::error::Error for FormatError {}

/// Supported NNUE network variant selected by file format version.
pub enum Network {
    /// [`FeatureSet::A`] paired with a PSQT-enabled [`LayerStackNetwork`].
    LayerStack(LayerStackNetwork),
    /// [`FeatureSet::HalfKpVm`] paired with a [`SimpleNetwork`].
    Simple(SimpleNetwork),
    /// [`FeatureSet::A`] paired with a direct SCReLU head and interpolated linear weights.
    Direct(DirectNetwork),
}

impl Network {
    /// Verifies that `position` is a valid search root whose non-terminal descendants maintain a
    /// unique indexing context for this network.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if this is a [`Self::Simple`] network and `position` violates
    /// [`super::input::HalfKpVm`]'s search-root royal invariants. Always returns `Ok(())` for
    /// [`Self::LayerStack`] and [`Self::Direct`].
    pub fn check_search_root(&self, position: &Position) -> Result<(), AnchorError> {
        match self {
            Self::LayerStack(_) | Self::Direct(_) => Ok(()),
            Self::Simple(_) => super::input::HalfKpVm::check_search_root(position),
        }
    }
    /// Returns a PSQT tie-breaking delta for ordering quiet moves with equal history scores.
    ///
    /// For [`Self::Direct`], uses the requested move's side only and returns the change in
    /// the interpolated numerator before division by 720, including promotion.
    /// Returns `0` for [`Self::Simple`] to preserve move-generation order.
    pub fn quiet_move_delta(&self, position: &Position, mv: minase_core::Move) -> i64 {
        match self {
            Self::LayerStack(net) => net.quiet_move_psqt_delta(position, mv),
            Self::Simple(_) => 0,
            Self::Direct(net) => net.quiet_move_delta(position, mv),
        }
    }
    pub(in crate::eval) fn accumulator_stats(&self) -> &super::stats::SharedStats {
        match self {
            Self::LayerStack(net) => &net.accumulator_stats,
            Self::Simple(net) => &net.accumulator_stats,
            Self::Direct(net) => &net.accumulator_stats,
        }
    }
    /// Collects and resets the accumulated [`super::AccumulatorStats`] recorded for this network
    /// after search workers have finished.
    pub fn take_accumulator_stats(&self) -> super::AccumulatorStats {
        super::stats::take(self.accumulator_stats())
    }

    /// Decodes an NNUE network from `bytes`, selecting the variant by the leading
    /// version number and validating all format, range, and mirror-sharing constraints.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if `bytes` has an unsupported version, invalid header or hashes,
    /// malformed compression, truncation, trailing bytes, or out-of-range parameters.
    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        let mut reader = Reader::new(bytes);
        match reader.u32("version")? {
            direct::VERSION => DirectNetwork::decode(reader).map(Self::Direct),
            0x7AF3_2F21 => LayerStackNetwork::decode(bytes).map(Self::LayerStack),
            0x7AF3_2F16 => SimpleNetwork::decode(bytes).map(Self::Simple),
            actual => Err(FormatError::Version { actual }),
        }
    }
    /// Encodes this network into its architecture-specific binary format.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::LayerStack(n) => n.encode(),
            Self::Simple(n) => n.encode(),
            Self::Direct(n) => n.encode(),
        }
    }
    /// Returns the input [`FeatureSet`] used by this network.
    pub fn feature_set(&self) -> FeatureSet {
        match self {
            Self::LayerStack(_) | Self::Direct(_) => FeatureSet::A,
            Self::Simple(_) => FeatureSet::HalfKpVm,
        }
    }
    /// Returns the first-layer width `H`.
    pub fn width(&self) -> usize {
        match self {
            Self::LayerStack(n) => n.width(),
            Self::Simple(n) => n.width(),
            Self::Direct(n) => n.width(),
        }
    }
    /// Returns the positive final divisor converting integer output to centipawns.
    /// [`Self::Direct`] returns 1 because both terms are already in centipawns before summation.
    pub fn fv_scale(&self) -> i32 {
        match self {
            Self::LayerStack(n) => n.fv_scale(),
            Self::Simple(n) => n.fv_scale(),
            Self::Direct(_) => 1,
        }
    }
    /// Evaluates `position` from the side to move's perspective by full recomputation.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if this is a [`Self::Simple`] network and either perspective lacks
    /// a unique royal anchor.
    pub fn evaluate(&self, position: &Position) -> Result<i32, AnchorError> {
        self.evaluate_for(position, position.side_to_move())
    }
    /// Evaluates `position` from `side`'s perspective by full recomputation.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if this is a [`Self::Simple`] network and either perspective lacks
    /// a unique royal anchor.
    pub fn evaluate_for(&self, position: &Position, side: Color) -> Result<i32, AnchorError> {
        match self {
            Self::LayerStack(n) => Ok(n.evaluate_accumulator(&n.refresh(position), side)),
            Self::Simple(n) => n.evaluate_for(position, side),
            Self::Direct(n) => Ok(n.evaluate_accumulator(&n.refresh(position), side)),
        }
    }
}

fn check_width(width: usize) -> Result<(), FormatError> {
    if !(2..=1024).contains(&width) || !width.is_multiple_of(2) {
        return Err(FormatError::Width {
            value: width.to_string(),
        });
    }
    Ok(())
}
fn check_scale(scale: i32) -> Result<(), FormatError> {
    if scale < 1 {
        return Err(FormatError::FvScale {
            value: scale.to_string(),
        });
    }
    Ok(())
}
fn check_len(field: &'static str, expected: usize, actual: usize) -> Result<(), FormatError> {
    if expected != actual {
        return Err(FormatError::ParameterLength {
            field,
            expected,
            actual,
        });
    }
    Ok(())
}

/// 各升には駒が1枚、先獅子は1つだけなので、バイアスの絶対値、升ごとの
/// 重みの絶対値の最大値144個、先獅子の最大値の和は最終累算値の絶対値の上限になる。
/// 区分と成分ごとにこの和を32,767以下に制限すれば、i16剰余演算の最終値は真の和と一致する。
fn validate_ft(
    set: FeatureSet,
    width: usize,
    biases: &[i16],
    weights: &[i16],
) -> Result<(), FormatError> {
    check_width(width)?;
    let spec = set.spec();
    check_len("ft_biases", width, biases.len())?;
    check_len("ft_weights", spec.dimensions() * width, weights.len())?;
    let rows = spec.piece_inputs();
    for bucket in 0..spec.king_buckets() {
        let mut maxima = vec![0_i32; 145 * width];
        for row in 0..rows {
            let square = if row < rows - 144 { row % 144 } else { 144 };
            for (component, &weight) in weights
                [(bucket * rows + row) * width..(bucket * rows + row + 1) * width]
                .iter()
                .enumerate()
            {
                let cell = &mut maxima[square * width + component];
                *cell = (*cell).max(i32::from(weight).abs());
            }
        }
        for (component, &bias) in biases.iter().enumerate() {
            let bound = i32::from(bias).abs()
                + (0..145)
                    .map(|square| maxima[square * width + component])
                    .sum::<i32>();
            if bound > 32767 {
                return Err(FormatError::AccumulatorBound {
                    bucket,
                    component,
                    bound,
                });
            }
        }
    }
    Ok(())
}
/// 検査済みのA型の配列について、左右鏡映で第1層の前後半が入れ替わり、
/// 線形の重み（1値または中盤・終盤の組）が不変であることを確かめる。
fn check_a_mirror<T: PartialEq>(
    width: usize,
    biases: &[i16],
    weights: &[i16],
    psqt: &[T],
) -> Result<(), FormatError> {
    for component in 0..width / 2 {
        if biases[component] != biases[component + width / 2] {
            return Err(FormatError::MirrorBias { component });
        }
    }
    for row in 0..psqt.len() {
        let mirror = crate::eval::features::mirror_feature(row);
        for component in 0..width {
            if weights[mirror * width + component]
                != weights[row * width + (component + width / 2) % width]
            {
                return Err(FormatError::MirrorWeight { row, component });
            }
        }
        if psqt[row] != psqt[mirror] {
            return Err(FormatError::MirrorPsqt { row });
        }
    }
    Ok(())
}

fn transformer<I: Indexer>(
    width: usize,
    biases: Vec<i16>,
    weights: Vec<i16>,
) -> FeatureTransformer<I> {
    FeatureTransformer::new(width, biases.into_boxed_slice(), weights.into_boxed_slice())
        .expect("network constructor has checked transformer dimensions")
}

/// 後段の最大積和は2^24 + 2×1024×128×127でありi32に収まる。
/// LayerStackのskipの加算もこの範囲に収まり、2乗だけはi64で計算する。
/// PSQTは145×2^22の和と両視点の差までi32に収まる。
fn check_biases(layer: &'static str, values: &[i32]) -> Result<(), FormatError> {
    for &value in values {
        if value.unsigned_abs() > 1 << 24 {
            return Err(FormatError::BiasRange { layer, value });
        }
    }
    Ok(())
}

const PAIR_INPUT_MAX: i16 = 127;
const _: () = assert!(PAIR_INPUT_MAX as i32 * PAIR_INPUT_MAX as i32 <= i16::MAX as i32);

/// 両因子を0〜127へ制限し、積を7ビット右シフトして上限126の`i16`を返す。
/// 因子の上限127の2乗が`i16`に収まることをコンパイル時の表明で保証する。
fn pair(a: i16, b: i16) -> i16 {
    (a.clamp(0, PAIR_INPUT_MAX) * b.clamp(0, PAIR_INPUT_MAX)) >> 7
}

const ACTIVATION_MAX: i32 = 127;

/// i64で2乗して19ビット右シフトし、0〜127へ制限する。負の入力も2乗する。
fn square_activation(y: i32) -> u8 {
    ((i64::from(y) * i64::from(y)) >> 19).clamp(0, i64::from(ACTIVATION_MAX)) as u8
}
/// 6ビットの算術右シフト後に0〜127へ制限する。
fn activation(y: i32) -> u8 {
    (y >> 6).clamp(0, ACTIVATION_MAX) as u8
}
/// 正の除数で0方向に切り捨て、詰み値と重ならない±28,999へ制限する。
fn score(out: i64, scale: i32) -> i32 {
    (out / i64::from(scale)).clamp(-i64::from(EVALUATION_LIMIT), i64::from(EVALUATION_LIMIT)) as i32
}
/// 両視点の差を2で割り、負の奇数も0方向に切り捨てる。
fn psqt_half(us: i32, them: i32) -> i32 {
    (us - them) / 2
}
fn affine(bias: i32, weights: &[i8], input: &[u8]) -> i32 {
    bias + weights
        .iter()
        .zip(input)
        .map(|(&w, &x)| i32::from(w) * i32::from(x))
        .sum::<i32>()
}

struct Dense {
    l1_biases: Vec<i32>,
    l1_weights: Vec<i8>,
    l2_biases: Vec<i32>,
    l2_weights: Vec<i8>,
    output_bias: i32,
    output_weights: Vec<i8>,
}
impl Dense {
    fn validate(&self, input: usize, l1: usize, l2_input: usize) -> Result<(), FormatError> {
        for (field, expected, actual) in [
            ("l1_biases", l1, self.l1_biases.len()),
            ("l1_weights", l1 * input, self.l1_weights.len()),
            ("l2_biases", 32, self.l2_biases.len()),
            ("l2_weights", 32 * l2_input, self.l2_weights.len()),
            ("output_weights", 32, self.output_weights.len()),
        ] {
            check_len(field, expected, actual)?;
        }
        check_biases("L1", &self.l1_biases)?;
        check_biases("L2", &self.l2_biases)?;
        check_biases("output", &[self.output_bias])
    }
    fn encode(&self, bytes: &mut Vec<u8>, input: usize, l2_input: usize) {
        write_i32(bytes, &self.l1_biases);
        write_weights(bytes, &self.l1_weights, input);
        write_i32(bytes, &self.l2_biases);
        write_weights(bytes, &self.l2_weights, l2_input);
        write_i32(bytes, &[self.output_bias]);
        write_weights(bytes, &self.output_weights, 32);
    }
    fn decode(
        reader: &mut Reader<'_>,
        input: usize,
        l1: usize,
        l2_input: usize,
    ) -> Result<Self, FormatError> {
        Ok(Self {
            l1_biases: reader.i32s(l1, "L1 biases")?,
            l1_weights: reader.weights(l1, input, "L1 weights")?,
            l2_biases: reader.i32s(32, "L2 biases")?,
            l2_weights: reader.weights(32, l2_input, "L2 weights")?,
            output_bias: reader.i32s(1, "output bias")?[0],
            output_weights: reader.weights(1, 32, "output weights")?,
        })
    }
}
fn version(set: FeatureSet) -> u32 {
    match set {
        FeatureSet::A => 0x7AF3_2F21,
        FeatureSet::HalfKpVm => 0x7AF3_2F16,
    }
}
fn arch(set: FeatureSet, width: usize, scale: i32) -> String {
    let spec = set.spec();
    let features = format!(
        "Features={}(Friend)[{}->{width}x2]",
        spec.arch_name(),
        spec.dimensions()
    );
    let combined = 2 * width;
    match set {
        FeatureSet::A => format!(
            "{features},PSQT=1,Network=AffineTransform[1<-32](ClippedReLU[32](AffineTransform[32<-30](SqrClippedReLU[30](AffineTransform[16<-{combined}](InputSlice[{combined}(0:{combined})]))))),fv_scale={scale}"
        ),
        FeatureSet::HalfKpVm => format!(
            "{features},Network=AffineTransform[1<-32](ClippedReLU[32](AffineTransform[32<-32](ClippedReLU[32](AffineTransformSparseInput[32<-{combined}](InputSlice[{combined}(0:{combined})]))))),fv_scale={scale}"
        ),
    }
}
fn ft_hash(set: FeatureSet, width: usize) -> u32 {
    set.spec().feature_hash() ^ (2 * width) as u32
}
fn fc_hash(set: FeatureSet, width: usize) -> u32 {
    let first = match set {
        FeatureSet::A => width,
        FeatureSet::HalfKpVm => 32,
    };
    let mut prev = 0xEC42_E90D ^ (2 * width) as u32;
    for (out, relu) in [(first, true), (32, true), (1, false)] {
        let mut h = 0xCC03_DAE4_u32.wrapping_add(out as u32);
        h ^= prev >> 1;
        h ^= prev << 31;
        if relu {
            h = h.wrapping_add(0x538D_24C7);
        }
        prev = h;
    }
    prev
}
fn header(set: FeatureSet, width: usize, scale: i32) -> Vec<u8> {
    let arch = arch(set, width, scale);
    let mut bytes = Vec::new();
    for value in [
        version(set),
        ft_hash(set, width) ^ fc_hash(set, width),
        arch.len() as u32,
    ] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(arch.as_bytes());
    bytes
}
fn read_header(reader: &mut Reader<'_>, set: FeatureSet) -> Result<(usize, i32), FormatError> {
    let actual = reader.u32("version")?;
    if actual != version(set) {
        return Err(FormatError::Version { actual });
    }
    let hash = reader.u32("network_hash")?;
    let length = reader.u32("architecture length")?;
    if !(1..=16384).contains(&length) {
        return Err(FormatError::ArchLength { actual: length });
    }
    let actual = std::str::from_utf8(reader.take(length as usize, "architecture")?)
        .map_err(|_| FormatError::ArchUtf8)?;
    let syntax = || FormatError::Architecture {
        expected: "Features=<name>(Friend)[<dimension>-><H>x2],<network>,fv_scale=<m>".into(),
        actual: actual.into(),
    };
    let rest = actual.strip_prefix("Features=").ok_or_else(syntax)?;
    let (name, rest) = rest.split_once("(Friend)[").ok_or_else(syntax)?;
    if name != set.spec().arch_name() {
        return Err(FormatError::FeatureName {
            actual: name.into(),
        });
    }
    let (feature, _) = rest.split_once(']').ok_or_else(syntax)?;
    let (_, width) = feature.split_once("->").ok_or_else(syntax)?;
    let width = width.strip_suffix("x2").ok_or_else(syntax)?;
    let width: usize = width.parse().map_err(|_| FormatError::Width {
        value: width.into(),
    })?;
    check_width(width)?;
    let (_, scale) = actual.rsplit_once(",fv_scale=").ok_or_else(syntax)?;
    let scale: i32 = scale.parse().map_err(|_| FormatError::FvScale {
        value: scale.into(),
    })?;
    check_scale(scale)?;
    let expected = arch(set, width, scale);
    if actual != expected {
        return Err(FormatError::Architecture {
            expected,
            actual: actual.into(),
        });
    }
    check_hash(
        "network_hash",
        ft_hash(set, width) ^ fc_hash(set, width),
        hash,
    )?;
    Ok((width, scale))
}
fn check_hash(section: &'static str, expected: u32, actual: u32) -> Result<(), FormatError> {
    if actual != expected {
        return Err(FormatError::Hash {
            section,
            expected,
            actual,
        });
    }
    Ok(())
}
fn write_i32(bytes: &mut Vec<u8>, values: &[i32]) {
    for value in values {
        bytes.extend(value.to_le_bytes());
    }
}
fn write_weights(bytes: &mut Vec<u8>, weights: &[i8], columns: usize) {
    for row in weights.chunks_exact(columns) {
        bytes.extend(row.iter().map(|&w| w as u8));
        bytes.resize(bytes.len() + columns.next_multiple_of(32) - columns, 0);
    }
}
struct Reader<'a> {
    bytes: &'a [u8],
}
impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }
    fn take(&mut self, count: usize, section: &'static str) -> Result<&'a [u8], FormatError> {
        if self.bytes.len() < count {
            return Err(FormatError::Truncated { section });
        }
        let (head, tail) = self.bytes.split_at(count);
        self.bytes = tail;
        Ok(head)
    }
    fn u32(&mut self, section: &'static str) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(
            self.take(4, section)?
                .try_into()
                .expect("four bytes checked"),
        ))
    }
    fn i16s(&mut self, count: usize, section: &'static str) -> Result<Vec<i16>, FormatError> {
        Ok(self
            .take(count * 2, section)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect())
    }
    fn i32s(&mut self, count: usize, section: &'static str) -> Result<Vec<i32>, FormatError> {
        Ok(self
            .take(count * 4, section)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect())
    }
    fn weights(
        &mut self,
        rows: usize,
        columns: usize,
        layer: &'static str,
    ) -> Result<Vec<i8>, FormatError> {
        let padded = columns.next_multiple_of(32);
        let bytes = self.take(rows * padded, layer)?;
        let mut weights = Vec::with_capacity(rows * columns);
        for (row, values) in bytes.chunks_exact(padded).enumerate() {
            for (column, &value) in values.iter().enumerate().skip(columns) {
                if value != 0 {
                    return Err(FormatError::Padding { layer, row, column });
                }
            }
            weights.extend(values[..columns].iter().map(|&v| v as i8));
        }
        Ok(weights)
    }
    fn finish(self) -> Result<(), FormatError> {
        if !self.bytes.is_empty() {
            return Err(FormatError::TrailingBytes {
                count: self.bytes.len(),
            });
        }
        Ok(())
    }
}
