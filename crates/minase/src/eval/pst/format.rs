//! MNPT版4のバイト配置と検証を定める。
//! 多バイト数値はリトルエンディアンで、ヘッダは80バイトである。
//! ヘッダの`0..4`は識別子`MNPT`、`4..8`は版u32の4、`8..12`は特徴数u32の13,680である。
//! `12..16`は勝率尺度（1ロジットあたりのcp）の正の有限なf32である。
//! `16..48`は排他群4バイト、修飾ビット1バイト、予約27バイト（全0）である。
//! `48..80`はFM節を含む本体全体（オフセット80から末尾まで）のSHA-256の32バイトである。
//!
//! 本体は序中盤のPST重み`i16[13680]`、終盤のPST重み`i16[13680]`、
//! 探索用駒価値`i32[47]`、FM節の順に並ぶ。
//! 本体先頭からの位置は順に0、27,360、54,720、54,908であり、ファイル先頭からは80を足す。
//! PST重みは特徴番号順、単位は1/8センチポーンで、i16の全範囲を受理する。
//! 駒価値は駒状態番号順、単位はセンチポーンで、0〜28,999とする。
//! 盤上に現れ得る非王駒の値は正で、王と太子の値は最大非王駒価値と歩価値の和に一致しなければならない。
//!
//! FM節の`0..4`は次元Dのu32で0または32、`4..8`は量子化尺度の2進指数のu32である。
//! Dが0なら指数も0とし、FM節はこの8バイトだけで終わる。復号後のFMはNoneとなる。
//! Dが32なら指数は0〜30とし、続けて各次元の符号`i8[32]`（+1または−1）、
//! 特徴番号ごとに32個を連続して置く埋め込み`i16[13680][32]`を格納する。
//! 埋め込みはi16の全範囲を受理し、自己相互作用項は復号時に導出する。
//! FM節の長さは`8 + D + 13,680×D×2`バイトである。
//! 読み手は次元の欄まで読めることを確認してからDを検査し、
//! ファイル長が`80 + 13,680×4 + 47×4 + 8 + D + 13,680×D×2`と一致することを確かめる。
//! 版4以外、未定義の次元・指数・符号、切り詰め、余分なバイト、検査和の不一致は拒否する。

use core::fmt;

use sha2::{Digest, Sha256};

use super::features::{FEATURE_COUNT, piece_state};
use super::fm::{FM_RANK, Fm};
use super::{EVALUATION_LIMIT, PIECE_STATE_COUNT, Pst};
use crate::binary_rules;
use minase_core::rules::RuleGroup;
use minase_core::{Color, PieceCode, PieceKind, Rules};

/// MNPTヘッダのバイト数。
pub(super) const HEADER_LENGTH: usize = 80;
/// 対応するMNPT形式の版。
const FORMAT_VERSION: u32 = 4;

impl Pst {
    /// Constructs a PST without FM from feature-indexed middlegame and endgame weights
    /// in eighths of a centipawn.
    ///
    /// Validates the weights' length, piece values, and positive finite scale.
    /// Mirror symmetry is not required.
    pub fn from_weights(
        weights: &[[i16; 2]],
        piece_values: [i32; PIECE_STATE_COUNT],
        cp_per_logit: f32,
        rules: Rules,
    ) -> Result<Self, Error> {
        let weights = weights
            .try_into()
            .map_err(|_| Error::UnexpectedFeatureCount {
                actual: weights.len() as u32,
            })?;
        let candidate = Self {
            weights,
            fm: None,
            rules,
            piece_values,
            max_promotion_gain: 0,
            cp_per_logit,
            checksum: [0; 32],
        };
        Self::decode(&candidate.encode())
    }

    /// Encodes this PST as MNPT version 4.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"MNPT");
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(FEATURE_COUNT as u32).to_le_bytes());
        bytes.extend_from_slice(&self.cp_per_logit.to_le_bytes());
        bytes.extend_from_slice(&binary_rules::encode(self.rules));
        bytes.extend_from_slice(&[0; 32]);
        for endpoint in 0..2 {
            for pair in &self.weights {
                bytes.extend_from_slice(&pair[endpoint].to_le_bytes());
            }
        }
        for value in self.piece_values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        if let Some(fm) = &self.fm {
            fm.encode_into(&mut bytes);
        } else {
            bytes.extend_from_slice(&[0; 8]);
        }
        let checksum = Sha256::digest(&bytes[HEADER_LENGTH..]);
        bytes[48..80].copy_from_slice(&checksum);
        bytes
    }

    /// Validates and decodes MNPT version-4 bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let fm_offset = HEADER_LENGTH + FEATURE_COUNT * 4 + PIECE_STATE_COUNT * 4;
        if bytes.len() < HEADER_LENGTH {
            return Err(Error::InvalidLength {
                expected: HEADER_LENGTH,
                actual: bytes.len(),
            });
        }
        let magic = bytes[0..4].try_into().expect("slice length is fixed");
        if magic != *b"MNPT" {
            return Err(Error::InvalidMagic { actual: magic });
        }
        let version = read_u32(bytes, 4);
        if version != FORMAT_VERSION {
            return Err(Error::UnsupportedVersion { actual: version });
        }
        if bytes.len() < fm_offset + 4 {
            return Err(Error::InvalidLength {
                expected: fm_offset + 4,
                actual: bytes.len(),
            });
        }
        let rank = read_u32(bytes, fm_offset);
        if rank != 0 && rank != FM_RANK as u32 {
            return Err(Error::UnexpectedFmRank { actual: rank });
        }
        let expected_length = fm_offset + 8 + rank as usize * (1 + FEATURE_COUNT * 2);
        if bytes.len() != expected_length {
            return Err(Error::InvalidLength {
                expected: expected_length,
                actual: bytes.len(),
            });
        }
        let feature_count = read_u32(bytes, 8);
        if feature_count != FEATURE_COUNT as u32 {
            return Err(Error::UnexpectedFeatureCount {
                actual: feature_count,
            });
        }
        let cp_per_logit =
            f32::from_le_bytes(bytes[12..16].try_into().expect("slice length is fixed"));
        if !cp_per_logit.is_finite() || cp_per_logit <= 0.0 {
            return Err(Error::InvalidCpPerLogit {
                actual: cp_per_logit,
            });
        }
        let rules = binary_rules::decode(bytes[16..48].try_into().expect("fixed rule field"))
            .map_err(|error| match error {
                binary_rules::Error::Group(group, value) => Error::InvalidRuleGroup(group, value),
                binary_rules::Error::Modifiers(value) => Error::InvalidRuleModifiers(value),
                binary_rules::Error::Reserved(index, value) => {
                    Error::NonzeroReservedRuleByte(index, value)
                }
            })?;
        let body = &bytes[HEADER_LENGTH..];
        let checksum: [u8; 32] = bytes[48..80].try_into().expect("slice length is fixed");
        let actual_checksum: [u8; 32] = Sha256::digest(body).into();
        if actual_checksum != checksum {
            return Err(Error::ChecksumMismatch);
        }

        let mut weights = [[0_i16; 2]; FEATURE_COUNT];
        for (feature, pair) in weights.iter_mut().enumerate() {
            for (endpoint, weight) in pair.iter_mut().enumerate() {
                let offset = (endpoint * FEATURE_COUNT + feature) * 2;
                *weight = i16::from_le_bytes(
                    body[offset..offset + 2]
                        .try_into()
                        .expect("slice length is fixed"),
                );
            }
        }
        let mut piece_values = [0_i32; PIECE_STATE_COUNT];
        for (state, value) in piece_values.iter_mut().enumerate() {
            let offset = FEATURE_COUNT * 4 + state * 4;
            *value = i32::from_le_bytes(
                body[offset..offset + 4]
                    .try_into()
                    .expect("slice length is fixed"),
            );
        }
        validate_piece_values(&piece_values)?;
        let max_promotion_gain = PieceKind::ALL
            .into_iter()
            .filter_map(|kind| PieceCode::new(Color::Black, kind))
            .filter_map(|piece| {
                piece.promote().map(|promoted| {
                    piece_values[piece_state(promoted)] - piece_values[piece_state(piece)]
                })
            })
            .fold(0, i32::max);
        Ok(Self {
            fm: if rank != 0 {
                Some(Fm::decode(
                    &body[FEATURE_COUNT * 4 + PIECE_STATE_COUNT * 4..],
                )?)
            } else {
                let exponent = read_u32(bytes, fm_offset + 4);
                if exponent != 0 {
                    return Err(Error::InvalidFmExponent { actual: exponent });
                }
                None
            },
            rules,
            max_promotion_gain,
            weights,
            piece_values,
            cp_per_logit,
            checksum,
        })
    }
}

/// Format or validation error returned when decoding MNPT (Minase Piece-Square Table) data.
#[derive(Clone, PartialEq, Debug)]
pub enum Error {
    /// Total byte length does not match the size derived from the header and FM rank.
    InvalidLength {
        /// Expected file length in bytes.
        expected: usize,
        /// Actual file length in bytes.
        actual: usize,
    },
    /// Leading magic bytes are not `b"MNPT"`.
    InvalidMagic {
        /// Magic bytes read from the input.
        actual: [u8; 4],
    },
    /// Format version is not supported by this decoder.
    UnsupportedVersion {
        /// Format version read from the header.
        actual: u32,
    },
    /// Feature count in the header does not match the expected count (`13_680`).
    UnexpectedFeatureCount {
        /// Feature count read from the input.
        actual: u32,
    },
    /// Factorization Machine (FM) latent rank is neither `0` nor `32`.
    UnexpectedFmRank {
        /// Latent rank read from the FM section.
        actual: u32,
    },
    /// FM quantization exponent violates the allowed range (`0` when rank is `0`, or `0..=30` when
    /// rank is `32`).
    InvalidFmExponent {
        /// Quantization exponent read from the FM section.
        actual: u32,
    },
    /// An FM latent-dimension sign is neither `+1` nor `-1`.
    InvalidFmSign {
        /// Zero-based index of the latent dimension.
        dimension: usize,
        /// Sign value read from the FM section.
        actual: i8,
    },
    /// An exclusive rule group has an undefined value.
    InvalidRuleGroup(RuleGroup, u8),
    /// The modifier byte contains an undefined bit.
    InvalidRuleModifiers(u8),
    /// A reserved rule byte is nonzero (section offset and value).
    NonzeroReservedRuleByte(usize, u8),
    /// Win-probability scale (`cp_per_logit`) is not a positive finite floating-point number.
    InvalidCpPerLogit {
        /// Value read from the header.
        actual: f32,
    },
    /// SHA-256 digest of the payload body does not match the checksum stored in the header.
    ChecksumMismatch,
    /// A non-royal piece that can appear on the board has a non-positive piece value.
    NonPositivePieceValue {
        /// Piece kind whose stored value is non-positive.
        kind: PieceKind,
        /// Whether the stored entry represents the promoted state.
        promoted: bool,
        /// Stored piece value in centipawns.
        value: i32,
    },
    /// Stored value of a king or crown prince does not equal the sum of the maximum non-royal
    /// piece value and the pawn value.
    InconsistentRoyalValue {
        /// Royal piece kind ([`PieceKind::King`] or [`PieceKind::CrownPrince`]).
        kind: PieceKind,
        /// Expected royal value in centipawns.
        expected: i32,
        /// Stored royal value in centipawns.
        actual: i32,
    },
    /// Stored piece value falls outside the valid evaluation range (`0..=28_999`).
    PieceValueOutOfRange {
        /// Zero-based piece state index.
        state: usize,
        /// Stored piece value in centipawns.
        value: i32,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(
                    formatter,
                    "invalid MNPT length: expected {expected}, got {actual}"
                )
            }
            Self::InvalidMagic { actual } => write!(formatter, "invalid MNPT magic: {actual:?}"),
            Self::UnsupportedVersion { actual } => {
                write!(formatter, "unsupported MNPT version: {actual}")
            }
            Self::UnexpectedFeatureCount { actual } => write!(
                formatter,
                "invalid MNPT feature count: expected {FEATURE_COUNT}, got {actual}"
            ),
            Self::UnexpectedFmRank { actual } => write!(
                formatter,
                "invalid MNPT FM rank: expected 0 or {FM_RANK}, got {actual}"
            ),
            Self::InvalidFmExponent { actual } => {
                write!(formatter, "invalid MNPT FM exponent: {actual}")
            }
            Self::InvalidFmSign { dimension, actual } => write!(
                formatter,
                "invalid MNPT FM sign at dimension {dimension}: {actual}"
            ),
            Self::InvalidRuleGroup(group, value) => {
                write!(
                    formatter,
                    "invalid rule group {}: {value}",
                    binary_rules::group_label(*group)
                )
            }
            Self::InvalidRuleModifiers(value) => {
                write!(formatter, "invalid rule modifiers: {value:#04x}")
            }
            Self::NonzeroReservedRuleByte(index, value) => {
                write!(formatter, "nonzero reserved rule byte at {index}: {value}")
            }
            Self::InvalidCpPerLogit { actual } => {
                write!(formatter, "invalid MNPT cp_per_logit: {actual}")
            }
            Self::ChecksumMismatch => formatter.write_str("MNPT weight checksum mismatch"),
            Self::NonPositivePieceValue {
                kind,
                promoted,
                value,
            } => write!(
                formatter,
                "non-positive MNPT piece value: kind={kind:?}, promoted={promoted}, value={value}"
            ),
            Self::InconsistentRoyalValue {
                kind,
                expected,
                actual,
            } => write!(
                formatter,
                "inconsistent MNPT royal value: kind={kind:?}, expected {expected}, got {actual}"
            ),
            Self::PieceValueOutOfRange { state, value } => write!(
                formatter,
                "MNPT piece value out of range: state={state}, value={value}"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// 格納された駒価値を検査する。
fn validate_piece_values(values: &[i32; PIECE_STATE_COUNT]) -> Result<(), Error> {
    for (state, &value) in values.iter().enumerate() {
        if !(0..=EVALUATION_LIMIT).contains(&value) {
            return Err(Error::PieceValueOutOfRange { state, value });
        }
    }

    let mut max_non_royal = 0;
    for kind in PieceKind::ALL {
        if kind.can_promote() {
            let piece = PieceCode::new(Color::Black, kind)
                .expect("promotable kind must have an unpromoted code");
            validate_piece_value(values, piece_state(piece), kind, false, &mut max_non_royal)?;
            if kind.unpromoted().is_some() {
                validate_piece_value(values, kind.index(), kind, true, &mut max_non_royal)?;
            }
        } else if !matches!(kind, PieceKind::King | PieceKind::CrownPrince) {
            let promoted = PieceCode::new(Color::Black, kind).is_none();
            validate_piece_value(values, kind.index(), kind, promoted, &mut max_non_royal)?;
        }
    }

    let pawn =
        PieceCode::new(Color::Black, PieceKind::Pawn).expect("pawn must have an unpromoted code");
    let pawn_value = values[piece_state(pawn)];
    let royal_value = max_non_royal + pawn_value;
    for kind in [PieceKind::King, PieceKind::CrownPrince] {
        let actual = values[kind.index()];
        if actual != royal_value {
            return Err(Error::InconsistentRoyalValue {
                kind,
                expected: royal_value,
                actual,
            });
        }
    }
    Ok(())
}

/// 盤上に現れ得る非王駒の値を検査し、最大値を更新する。
fn validate_piece_value(
    values: &[i32; PIECE_STATE_COUNT],
    state: usize,
    kind: PieceKind,
    promoted: bool,
    max_non_royal: &mut i32,
) -> Result<(), Error> {
    let value = values[state];
    if value <= 0 {
        return Err(Error::NonPositivePieceValue {
            kind,
            promoted,
            value,
        });
    }
    *max_non_royal = (*max_non_royal).max(value);
    Ok(())
}

/// リトルエンディアンのu32を指定位置から読む。
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("slice length is fixed"),
    )
}

#[cfg(test)]
mod tests;
