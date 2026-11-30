//! tatara形式のLayerStackとSimpleの復号、差分更新、および整数評価。

mod file;
pub mod input;
pub mod network;
pub(super) mod stats;
pub(crate) mod transformer;

pub use file::{NetworkFile, NetworkFileError, decode_network_file, read_network_file};
pub(super) use network::LayerStackAccumulator;
#[cfg(feature = "test-util")]
#[doc(hidden)]
pub use network::test_util;
pub use network::{
    FormatError, LayerStackNetwork, LayerStackParameters, Network, SimpleNetwork, SimpleParameters,
};
pub use stats::AccumulatorStats;

/// 静的評価の絶対値の上限。単位はセンチポーンである。
/// [`crate::search::MATE_THRESHOLD`]未満に保ち、詰み帯と区別する。
pub(crate) const EVALUATION_LIMIT: i32 = 28_999;
