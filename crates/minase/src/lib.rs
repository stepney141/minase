//! Chu shogi search, evaluation, and protocol engine.
//!
//! `minase` is both a standalone chu shogi game-playing engine executable (supporting USI and
//! CECP) and a Rust library providing protocol state machines, search algorithms, and neural
//! network evaluation.
//!
//! Board representation, piece types, legal-move generation, rule sets, game adjudication, and
//! notation parsers live in [`minase_core`]. This crate depends on [`minase_core`] directly and
//! does not re-export its types.
//!
//! # Quick Start
//!
//! Drive the protocol-independent state machine ([`protocol::Engine`]) and evaluate a position
//! statically with a minimal quantized NNUE (Efficiently Updatable Neural Network) via
//! [`eval::evaluate`]:
//!
//! ```
//! use minase::eval::{
//!     self,
//!     nnue::{LayerStackNetwork, LayerStackParameters, Network, input::FeatureSet},
//! };
//! use minase::protocol::{Engine, EngineCommand, EngineLifecycle, EngineReply};
//! use minase_core::{Position, Rules, notation::sfen::SetupPosition};
//!
//! let mut engine = Engine::new(Rules::JCSA);
//! let setup = SetupPosition::new(Position::initial(), None, 1)?;
//! let reply = engine.handle(EngineCommand::SetPosition {
//!     setup,
//!     moves: Vec::new(),
//! });
//! assert!(matches!(reply, EngineReply::Accepted { .. }));
//! assert_eq!(engine.lifecycle(), EngineLifecycle::InGame);
//!
//! let width = 2;
//! let features = FeatureSet::A.spec().dimensions();
//! let network = Network::LayerStack(LayerStackNetwork::new(LayerStackParameters {
//!     width,
//!     fv_scale: 16,
//!     ft_biases: vec![0; width],
//!     ft_weights: vec![0; features * width],
//!     psqt_bias: 0,
//!     psqt_weights: vec![0; features],
//!     l1_biases: vec![0; 16],
//!     l1_weights: vec![0; 16 * width],
//!     l2_biases: vec![0; 32],
//!     l2_weights: vec![0; 32 * 30],
//!     output_bias: 0,
//!     output_weights: vec![0; 32],
//! })?);
//! let score = eval::evaluate(&network, engine.game().position())?;
//! assert_eq!(score, 0);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Module Overview
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`protocol`] | Protocol-independent game state machine ([`protocol::Engine`]), USI adapter ([`protocol::UsiProtocol`]), threadless local USI session ([`protocol::usi::local`]), and CECP adapter (`protocol::cecp`, requires `native`). |
//! | [`search`] | Search controller ([`search::Searcher`]), asynchronous control handle ([`search::SearchHandle`]), transposition table ([`search::TranspositionTable`]), alpha-beta search ([`search::alphabeta`]), check-only mate solver ([`search::mate`]), mate-in-three solver ([`search::mate_in_three`]), and PV-MCTS (`search::mcts`, requires `native`). |
//! | [`eval`] | Static position evaluation ([`eval::evaluate`]), NNUE decoding and integer forward pass ([`eval::nnue`]), and MNPT format error reporting ([`eval::pst::Error`]). |
//! | `nn` | Policy-value neural network input encoding, policy labels, and ONNX Runtime evaluation for PV-MCTS (requires `native`). |
//!
//! # Cargo Features
//!
//! - `native` (enabled by default): Enables host-dependent dependencies, the `minase` executable,
//!   CECP (`protocol::cecp`), PV-MCTS (`search::mcts` and `nn`), and internal host tools. Building
//!   with `default-features = false` omits host dependencies and supports `wasm32-unknown-unknown`
//!   for alpha-beta search, [`search::mate`], and [`protocol::usi::local`] including `go mate`.
//! - `embedded-pst-search` (disabled by default): Allows the browser-oriented local USI session
//!   ([`protocol::usi::local`]) to explicitly select the embedded Piece-Square Table plus
//!   Factorization Machine (PST+FM) evaluator. It does not change the `EvalFile` requirement of
//!   the standalone executable.
//! - `search-stats` (disabled by default): Enables per-worker search statistics counters reported
//!   by the USI `bench` command and exposed as `search::SearchStats`.
//!
//! Three additional development features are disabled by default and omitted from docs.rs builds:
//! `invariants` verifies incremental evaluation accumulators against full recomputation and
//! enables `minase-core/invariants`; `tuning` exposes bounded `Tune_*` USI options for alpha-beta
//! search and time management or for PV-MCTS, depending on the selected search mode; and
//! `test-util` exposes hidden test helpers used by integration tests.

#![cfg_attr(docsrs, feature(doc_cfg))]

// 探索と評価の依存は `search` から `eval`、さらに `minase_core` への一方向である。
// `nn` はモンテカルロ木探索（MCTS）のネットの入出力として、入力平面の符号化、方策のラベル、および評価器の抽象を持つ。
// `nn` は `minase_core` と `eval::features` の駒の状態番号だけに依存し、`search` から参照されることはあっても `search` を参照しない。
// `training` は MNSD の交換形式を持ち、プロジェクト内では `minase_core` だけに依存する。
// `search` と `eval` は `training` を参照しない。
// `datagen` はデータ生成と棋譜取り込みの共有処理を持ち、`training` と `minase_core` に依存し、探索と評価には依存しない。
//
// 探索として再利用できるコードは、実行ファイルのソースではなく `search` の下に置く。
// たとえば自己対局生成器が呼ぶ王手限定の3手以内の勝ちの判定は `search::mate_in_three` にある。
// `src/bin/minase/` は、起動引数、入出力、および開発者向けのサブコマンドの層である。
// 試験専用のコードは本番の型と関数の中に置かず、試験用の子モジュールへ分ける。
// 別の実行ファイルの試験から使う補助は、`test-util` フィーチャの `nn::test_util` のように公開する。
// 理由は `docs/adr/keep-test-only-code-out-of-production-types-and-functions.md` にある。
//
// `datagen`、`diagnostics`、`harness`、`rules_file`、`stats`、`training` は実行ファイル・学習器向けの内部層として `#[doc(hidden)]` で公開する。
// 規則ライブラリの型は `minase_core::` から参照し、本 crate から再公開しない。
// 理由は `docs/adr/do-not-re-export-moved-items-at-old-paths.md` にある。
// `native` フィーチャによるホスト依存の分離は `docs/adr/gate-host-dependent-code-behind-the-default-native-feature.md`、
// `embedded-pst-search` によるブラウザ向け埋め込み PST+FM の限定許可は
// `docs/adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md` にある。

#[cfg(feature = "native")]
#[doc(hidden)]
pub mod datagen;
#[cfg(feature = "native")]
#[doc(hidden)]
pub mod diagnostics;
pub mod eval;

mod binary_rules;
#[cfg(feature = "native")]
#[doc(hidden)]
pub mod harness;
#[cfg(feature = "native")]
pub mod nn;
pub mod protocol;
#[cfg(feature = "native")]
#[doc(hidden)]
pub mod rules_file;
pub mod search;
#[cfg(feature = "native")]
#[doc(hidden)]
pub mod stats;
#[cfg(any(test, feature = "test-util"))]
#[doc(hidden)]
pub mod test_util;
#[doc(hidden)]
pub mod training;
