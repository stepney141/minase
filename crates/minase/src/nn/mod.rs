//! Neural network input encoding, policy labeling, and inference for PV-MCTS.
//!
//! This module defines the input/output contract shared by policy-value Monte Carlo tree search
//! (PV-MCTS) and ONNX models:
//!
//! - **Input**: 159 binary `u8` planes over the 12x12 board ([`INPUT_PLANES`], [`INPUT_SIZE`]),
//!   encoded from the side-to-move perspective by [`encode`].
//! - **Policy**: 249 planes per origin square ([`POLICY_PLANES`], [`POLICY_SIZE`], `35,856` labels
//!   in total), mapped from canonical legal moves by [`policy_label`]. ONNX models output packed
//!   `f16` logits indexed by a `policy_labels` metadata table (containing the `16,108` geometrically
//!   reachable labels in standard models); evaluators look up only the requested legal moves,
//!   convert their logits to `f32`, and callers normalize them into move priors with [`softmax`].
//! - **Value**: a single `f32` win probability in `[0.0, 1.0]` for the side to move.
//!
//! Batch inference is abstracted behind [`Evaluator`] and [`Query`], with an ONNX Runtime
//! implementation in [`OnnxEvaluator`] configured by [`Network`] and [`ExecutionProvider`].

// 内部メモ:
// - AlphaZero型探索のMCTS、自己対局生成器、およびPythonの学習器が共有するネットの入出力契約を定める。
// - `test-util` フィーチャでは、各着手に同じ方策logitを返す試験用の評価器も `#[doc(hidden)]` で公開する。
// - ハッシュの評価器 (`hash_evaluator`) は通常のビルドにも含め、PV-MCTSの `bench` だけが使う。
// - プロジェクト内では `minase_core` と駒の状態番号を得るための `crate::eval::features` にだけ依存し、
//   `search` を参照しない。
// - 設計判断は `docs/adr/` の次の8本に記録している:
//   - `docs/adr/encode-zero-network-inputs-as-159-planes-with-pseudo-control-from-the-side-to-move.md`
//   - `docs/adr/encode-the-zero-policy-as-249-planes-per-from-square.md`
//   - `docs/adr/predict-a-single-win-probability-in-the-zero-network.md`
//   - `docs/adr/run-zero-network-inference-through-ort-load-dynamic.md`
//   - `docs/adr/select-zero-networks-by-the-usi-option-nnmodel.md`
//   - `docs/adr/key-tensorrt-engine-caches-by-network-checksum-gpu-and-max-batch.md`
//   - `docs/adr/shape-the-zero-network-as-the-alphazero-resnet-with-a-two-layer-policy-head-and-a-one-channel-value-head.md`
//   - `docs/adr/exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md`
// - 出力の照合の手順は `docs/guides/alphazero-network-check.md` にある。

use minase_core::{BOARD_SQUARE_COUNT, Color, Square};

#[doc(hidden)]
pub mod control;
pub mod encoding;
mod error;
pub mod evaluator;
pub(crate) mod hash_evaluator;
pub mod onnx;
pub(crate) mod output_cache;
pub mod policy;
mod policy_map;
pub mod tensorrt_cache;
#[cfg(any(test, feature = "test-util"))]
#[doc(hidden)]
pub mod test_util;

pub use encoding::{INPUT_PLANES, INPUT_SIZE, encode};
pub use error::NnError;
pub use evaluator::{Evaluator, Query};
pub use onnx::{ExecutionProvider, Network, OnnxEvaluator};
pub use policy::{POLICY_PLANES, POLICY_SIZE, policy_label, softmax};

/// 後手視点では盤を180度回転し、手番側から見た升番号を返す。
fn relative_square(square: Square, side: Color) -> usize {
    match side {
        Color::Black => square.dense_index(),
        Color::White => BOARD_SQUARE_COUNT - 1 - square.dense_index(),
    }
}

#[cfg(test)]
mod test_support;
