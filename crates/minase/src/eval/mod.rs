//! 中将棋の静的評価関数。

#[doc(hidden)]
pub mod features;
#[doc(hidden)]
pub mod handcrafted;
pub mod nnue;
#[doc(hidden)]
pub mod piece_values;
// 比較用PSTと、フィーチャなしでも差分更新の内部APIを保持する。
#[allow(dead_code)]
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

/// NNUEで局面を手番側の視点からセンチポーン評価する。
pub fn evaluate(
    network: &nnue::Network,
    position: &Position,
) -> Result<i32, nnue::input::AnchorError> {
    network.evaluate(position)
}
