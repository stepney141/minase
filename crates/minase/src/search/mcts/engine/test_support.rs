//! 推論器と起動設定を用意する試験専用の補助。

use super::{Config, Engine, PreparedEvaluator};
use crate::nn::test_util::UniformEvaluator;
use crate::nn::{Evaluator, Network};
use crate::search::mcts::test_support::{CAPACITY, SCALE};
use std::path::PathBuf;

impl Engine {
    /// ONNX Runtimeを使わない試験でだけ推論器を注入する。
    pub(crate) fn with_evaluator(
        evaluator: Option<Box<dyn Evaluator + Send>>,
        config: Config,
    ) -> Self {
        let mut engine = Self::new();
        engine.config = config.search;
        engine.cp_per_logit = Some(config.cp_per_logit);
        engine.scale_text = config.cp_per_logit.to_string();
        engine
            .set_option(
                "NnModel",
                crate::search::SearchOptionValue::String("test.onnx".to_owned()),
            )
            .unwrap();
        engine.network = Some(Network::from_bytes(Vec::new()));
        engine.evaluator = evaluator.map(|inner| PreparedEvaluator::new(inner, None).unwrap());
        engine
    }

    /// 起動設定の試験用に、推論器を準備しキャッシュ先を空にする。
    pub(crate) fn ready_for_test() -> Self {
        let mut engine = Self::with_evaluator(
            Some(Box::new(UniformEvaluator)),
            Config {
                search: crate::search::mcts::SearchConfig {
                    capacity_bytes: CAPACITY,
                    ..crate::search::mcts::SearchConfig::default()
                },
                ..Config::new(SCALE)
            },
        );
        engine.cache_dir = PathBuf::new();
        engine.default_cache_dir = PathBuf::new();
        engine
    }

    #[cfg(feature = "tuning")]
    pub(crate) fn tuning_config_for_test(&self) -> super::SearchConfig {
        self.config
    }

    #[cfg(not(feature = "tuning"))]
    pub(crate) fn verbose_move_stats_for_test(&self) -> bool {
        self.verbose_move_stats
    }

    /// 推論器を保持したまま、試験で比較するキャッシュ先を設定する。
    pub(crate) fn set_cache_dir_for_test(&mut self, cache_dir: PathBuf) {
        self.cache_dir = cache_dir;
    }

    /// 推論器の準備が必要な状態を作る。
    pub(crate) fn clear_evaluator_for_test(&mut self) {
        self.evaluator = None;
    }
}
