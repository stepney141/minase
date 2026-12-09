//! Static position evaluation for chu shogi.
//!
//! [`evaluate`] scores a [`minase_core::Position`] from the side to move's perspective in
//! centipawns using a quantized NNUE (Efficiently Updatable Neural Network) from [`nnue`].
//! [`pst`] exposes [`pst::Error`] for format errors reported when decoding embedded PST+FM
//! evaluation data.

#[doc(hidden)]
pub mod features;
#[doc(hidden)]
pub mod handcrafted;
pub mod nnue;
#[doc(hidden)]
pub mod piece_values;
#[expect(
    dead_code,
    reason = "比較用PSTと、フィーチャなしでも差分更新の内部APIを保持する。"
)]
pub mod pst;
pub(crate) mod search;

use minase_core::{PieceCode, Position};

/// 駒種と現在の成り可否を区別した駒状態の総数。
#[doc(hidden)]
pub const PIECE_STATE_COUNT: usize = features::PIECE_STATE_COUNT;

/// 駒コードを駒状態の番号へ変換する。
///
/// # Panics
/// 空升または盤外の番兵ではパニックする。
#[doc(hidden)]
pub fn piece_state_of(piece: PieceCode) -> usize {
    features::piece_state(piece)
}

/// Evaluates `position` statically from the side to move's perspective in centipawns using
/// `network`.
///
/// The returned score is clamped to `[-28_999, 28_999]` so that static evaluations stay strictly
/// below [`crate::search::MATE_THRESHOLD`].
///
/// # Errors
///
/// Returns [`nnue::input::AnchorError`] if `network` uses a king-anchored feature set
/// ([`nnue::input::FeatureSet::HalfKpVm`]) and either side lacks a unique royal anchor.
pub fn evaluate(
    network: &nnue::Network,
    position: &Position,
) -> Result<i32, nnue::input::AnchorError> {
    network.evaluate(position)
}
