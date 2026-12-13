//! Quantized NNUE (Efficiently Updatable Neural Network) decoding, incremental updates, and
//! integer evaluation.
//!
//! Minase evaluates positions with quantized NNUE networks in three fixed
//! feature-set and architecture pairs:
//!
//! - [`LayerStackNetwork`] with [`input::FeatureSet::A`], pairing a single-bucket feature
//!   transformer with a Piece-Square Table (PSQT) path and LEB128-compressed first-layer weights.
//! - [`SimpleNetwork`] with [`input::FeatureSet::HalfKpVm`], pairing a 72-bucket king-anchored
//!   feature transformer with uncompressed `i16` first-layer weights.
//! - [`DirectNetwork`] with [`input::FeatureSet::A`], a direct SCReLU output and piece-count
//!   interpolation of linear weights.
//!
//! All three architectures are unified by [`Network`]. External network files can be decoded and
//! identified by their SHA-256 digest using [`decode_network_file`] or [`read_network_file`].
//! Static evaluations are clamped to `[-28_999, 28_999]` centipawns so that they stay below
//! [`crate::search::MATE_THRESHOLD`].
//!
//! # Examples
//!
//! Construct a minimal [`LayerStackNetwork`] in memory without an external file and evaluate the
//! initial position:
//!
//! ```
//! use minase::eval::{
//!     self,
//!     nnue::{LayerStackNetwork, LayerStackParameters, Network, input::FeatureSet},
//! };
//! use minase_core::Position;
//!
//! let width = 2;
//! let features = FeatureSet::A.spec().dimensions();
//! let params = LayerStackParameters {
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
//!     output_bias: 160,
//!     output_weights: vec![0; 32],
//! };
//! let network = Network::LayerStack(LayerStackNetwork::new(params)?);
//! let score = eval::evaluate(&network, &Position::initial())?;
//! assert_eq!(score, 10);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Load an external NNUE file from disk or decode it from an in-memory buffer:
//!
//! ```no_run
//! use std::path::Path;
//! use minase::eval::{
//!     self,
//!     nnue::{decode_network_file, read_network_file},
//! };
//! use minase_core::Position;
//!
//! let file = read_network_file(Path::new("network.bin"))?;
//! let _digest: &[u8; 32] = file.sha256();
//! let _score = eval::evaluate(file.network(), &Position::initial())?;
//!
//! let raw_bytes = std::fs::read("network.bin")?;
//! let decoded = decode_network_file(&raw_bytes)?;
//! assert_eq!(decoded.sha256(), file.sha256());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod file;
pub mod input;
pub mod network;
pub(super) mod stats;
pub(crate) mod transformer;

pub use file::{NetworkFile, NetworkFileError, decode_network_file, read_network_file};
#[cfg(feature = "test-util")]
#[doc(hidden)]
pub use network::test_util;
pub(super) use network::{DirectAccumulator, LayerStackAccumulator};
pub use network::{
    DirectNetwork, FormatError, LayerStackNetwork, LayerStackParameters, Network, SimpleNetwork,
    SimpleParameters,
};
pub use stats::AccumulatorStats;

/// 静的評価の絶対値の上限。単位はセンチポーンである。
/// [`crate::search::MATE_THRESHOLD`]未満に保ち、詰み帯と区別する。
pub(crate) const EVALUATION_LIMIT: i32 = 28_999;
