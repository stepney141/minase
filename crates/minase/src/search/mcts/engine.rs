//! 対局用PUCTのバッチ評価、時間管理、および探索木の持ち越し。

use std::collections::{HashMap, hash_map::Entry};
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use minase_core::{Move, Position};

use super::Error;
use super::driver::{
    DrawValue, Driver, EvaluationRequest, Step, probability_to_score, validate_scale,
};
use super::profile::{CollectionEnd, DuplicateHistory, SearchProfile};
use super::puct::PuctConfig;
use super::tree::{NodeState, SelectionRule, Tree};
use crate::nn::encoding::{allocate_input, encode_batch};
use crate::nn::output_cache::OutputCache;
use crate::nn::{Evaluator, ExecutionProvider, Network, NnError, OnnxEvaluator, Query};
use crate::search::budget::{TimeBudget, time_budget};
use crate::search::clock::{MonotonicClock, SearchClock};
use crate::search::inference::validate_output_shape;
use crate::search::{
    EvaluationError, PrepareError, PvLine, SearchEvent, SearchHandle, SearchJoinError,
    SearchLimits, SearchOption, SearchOptionKind, SearchOptionValue, SearchSnapshot, Searcher,
    SetOptionError, StartError, StartFailure, StopReason,
};

/// NN出力キャッシュに保存する項目の見積もりバイト数の上限（128 MiB）。
const NN_CACHE_BYTES: NonZeroUsize = NonZeroUsize::new(128 * 1024 * 1024).unwrap();

type SearchCache = OutputCache<Position, Move>;

pub(crate) fn new_cache() -> SearchCache {
    OutputCache::new(NN_CACHE_BYTES)
}

/// 推論器を作り直すまで対局をまたいで保持する。
///
/// 値はネットの出力だけで決まり、規則による合法手の違いは鍵に反映される。
/// 温度はキャッシュから取り出してから適用するため、`PolicyTemperature`や規則の
/// 変更、`usinewgame`ではキャッシュを捨てない。
struct PreparedEvaluator {
    inner: Box<dyn Evaluator + Send>,
    cache: SearchCache,
    // 同期探索は先頭の面だけを使う。入力は推論器と同時に作り直す。
    input_buffers: Option<[Vec<u8>; 2]>,
}

impl PreparedEvaluator {
    fn new(
        inner: Box<dyn Evaluator + Send>,
        encoded_batch_size: Option<NonZeroUsize>,
    ) -> Result<Box<Self>, NnError> {
        let input_buffers = if let Some(size) = encoded_batch_size {
            Some([allocate_input(size)?, allocate_input(size)?])
        } else {
            None
        };
        Ok(Box::new(Self {
            inner,
            cache: new_cache(),
            input_buffers,
        }))
    }
}

/// 勝率尺度に依存しない、対局と診断で共有するMCTSの探索設定。
#[derive(Clone, Copy, Debug)]
pub struct SearchConfig {
    /// 節点と辺に使える容量。単位はバイト。
    pub capacity_bytes: usize,
    /// 1回の推論に送る葉の数の上限。
    pub batch_size: NonZeroUsize,
    /// PUCTの係数。
    pub puct: PuctConfig,
    /// 方策の温度T。USIオプションでは100倍の整数で指定する。
    ///
    /// logitをTで割り、PUCTが使う事前確率だけを変える。
    /// Tは正なので、未訪問の辺を比較するときのlogitの大小は変わらない。
    pub policy_temperature: f32,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            capacity_bytes: 256 * 1024 * 1024,
            batch_size: NonZeroUsize::new(256).unwrap(),
            puct: PuctConfig::default(),
            policy_temperature: 1.4,
        }
    }
}

/// 対局用MCTSの設定。勝率尺度は探索の境界から値で受け取る。
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// 対局と診断で共有する探索設定。
    pub search: SearchConfig,
    /// 1ロジットあたりのcp。
    pub cp_per_logit: f32,
}

impl Config {
    /// 既定の探索設定と、指定した勝率尺度を使う。
    pub fn new(cp_per_logit: f32) -> Self {
        Self {
            search: SearchConfig::default(),
            cp_per_logit,
        }
    }
}

/// 対局内で持ち越す推論器、探索木、および設定。
pub struct Engine {
    model_path: String,
    network: Option<Network>,
    backend: String,
    cache_dir: PathBuf,
    default_cache_dir: PathBuf,
    evaluator: Option<Box<PreparedEvaluator>>,
    driver: Option<Box<Driver>>,
    config: SearchConfig,
    scale_text: String,
    cp_per_logit: Option<f32>,
    verbose_move_stats: bool,
    budget: Option<TimeBudget>,
    profile: Option<Box<SearchProfile>>,
    duplicate_history: DuplicateHistory,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// ネットを未設定で作り、読み込みと推論器の作成は`prepare`まで遅延する。
    /// TensorRTを既定とし、キャッシュ先は空でない`XDG_CACHE_HOME`の下に置く。
    pub fn new() -> Self {
        let cache_dir = default_cache_dir(std::env::var_os("XDG_CACHE_HOME").as_deref());
        Self {
            model_path: String::new(),
            network: None,
            backend: "tensorrt".to_owned(),
            default_cache_dir: cache_dir.clone(),
            cache_dir,
            evaluator: None,
            driver: None,
            config: SearchConfig::default(),
            scale_text: String::new(),
            cp_per_logit: None,
            verbose_move_stats: false,
            budget: None,
            profile: None,
            duplicate_history: DuplicateHistory::default(),
        }
    }

    pub(in crate::search) fn options(&self) -> Vec<SearchOption> {
        vec![
            SearchOption {
                name: "USI_Hash",
                kind: SearchOptionKind::Spin {
                    default: 256,
                    min: 1,
                    max: 65_536,
                },
            },
            SearchOption {
                name: "Threads",
                kind: SearchOptionKind::Spin {
                    default: 1,
                    min: 1,
                    max: 1,
                },
            },
            SearchOption {
                name: "NnModel",
                kind: SearchOptionKind::String {
                    default: String::new(),
                },
            },
            SearchOption {
                name: "NnCpPerLogit",
                kind: SearchOptionKind::String {
                    default: String::new(),
                },
            },
            SearchOption {
                name: "NnBackend",
                kind: SearchOptionKind::Combo {
                    default: "tensorrt",
                    choices: &["tensorrt", "cuda", "cpu"],
                },
            },
            SearchOption {
                name: "NnCacheDir",
                kind: SearchOptionKind::String {
                    default: self.default_cache_dir.to_string_lossy().into_owned(),
                },
            },
            SearchOption {
                name: "NnBatchSize",
                kind: SearchOptionKind::Spin {
                    default: 256,
                    min: 1,
                    max: 1024,
                },
            },
            SearchOption {
                name: "PolicyTemperature",
                kind: SearchOptionKind::Spin {
                    // 固定ノードの対局で1.0、1.4、1.74を比べ、1.4を選んだ
                    // （測定名: mcts-royal-capture-temperature-t140-ladder）。
                    default: 140,
                    min: 10,
                    max: 1000,
                },
            },
            SearchOption {
                name: "VerboseMoveStats",
                kind: SearchOptionKind::Check { default: false },
            },
        ]
    }

    pub(in crate::search) fn set_option(
        &mut self,
        name: &str,
        value: SearchOptionValue,
    ) -> Result<(), SetOptionError> {
        let option = self
            .options()
            .into_iter()
            .find(|option| option.name == name)
            .ok_or_else(|| SetOptionError::UnknownOption {
                name: name.to_owned(),
            })?;
        option.validate(&value)?;
        match (option.name, value) {
            ("USI_Hash", SearchOptionValue::Spin(value)) => {
                let capacity_bytes =
                    value
                        .checked_mul(1024 * 1024)
                        .ok_or(SetOptionError::OutOfRange {
                            name: option.name,
                            value,
                            min: 1,
                            max: 65_536,
                        })?;
                if self.config.capacity_bytes != capacity_bytes {
                    self.clear();
                    self.config.capacity_bytes = capacity_bytes;
                }
            }
            ("VerboseMoveStats", SearchOptionValue::Check(value)) => {
                self.verbose_move_stats = value;
            }
            ("Threads", SearchOptionValue::Spin(_)) => {}
            ("NnModel", SearchOptionValue::String(value)) => {
                if self.model_path != value {
                    self.model_path = value;
                    self.network = None;
                    self.evaluator = None;
                    self.clear();
                }
            }
            ("NnCpPerLogit", SearchOptionValue::String(value)) => {
                if self.scale_text != value {
                    self.scale_text = value;
                    self.cp_per_logit = None;
                    self.clear();
                }
            }
            ("NnBackend", SearchOptionValue::Combo(value)) => {
                let backend = value.to_ascii_lowercase();
                if self.backend != backend {
                    self.backend = backend;
                    self.evaluator = None;
                }
            }
            ("NnCacheDir", SearchOptionValue::String(value)) => {
                let cache_dir = PathBuf::from(value);
                if self.cache_dir != cache_dir {
                    self.cache_dir = cache_dir;
                    self.evaluator = None;
                }
            }
            ("NnBatchSize", SearchOptionValue::Spin(value)) => {
                let batch_size = NonZeroUsize::new(value).expect("validated non-zero batch size");
                if self.config.batch_size != batch_size {
                    self.config.batch_size = batch_size;
                    self.evaluator = None;
                }
            }
            ("PolicyTemperature", SearchOptionValue::Spin(value)) => {
                let temperature = value as f32 / 100.0;
                if self.config.policy_temperature != temperature {
                    self.clear();
                    self.config.policy_temperature = temperature;
                }
            }
            _ => unreachable!("all validated MCTS options are handled"),
        }
        Ok(())
    }

    fn execution_provider(&self) -> Result<ExecutionProvider, PrepareError> {
        match self.backend.as_str() {
            "tensorrt" if self.cache_dir.as_os_str().is_empty() => {
                Err(PrepareError::MissingCacheDir)
            }
            "tensorrt" => Ok(ExecutionProvider::TensorRt {
                cache_root: self.cache_dir.clone(),
                device_id: 0,
            }),
            "cuda" => Ok(ExecutionProvider::Cuda { device_id: 0 }),
            "cpu" => Ok(ExecutionProvider::Cpu),
            _ => unreachable!("the backend was validated when set"),
        }
    }

    /// NnModelの未設定、NnCpPerLogitの未設定と値、ネットと推論器の順に検査する。
    pub(in crate::search) fn prepare(&mut self) -> Result<(), PrepareError> {
        if self.model_path.is_empty() {
            return Err(PrepareError::MissingModel);
        }
        if self.scale_text.is_empty() {
            return Err(PrepareError::MissingScale);
        }
        let scale = self
            .scale_text
            .parse::<f32>()
            .ok()
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .ok_or_else(|| PrepareError::InvalidScale(self.scale_text.clone()))?;
        self.cp_per_logit = Some(scale);
        if self.evaluator.is_none() {
            if self.network.is_none() {
                self.network = Some(
                    Network::read(std::path::Path::new(&self.model_path))
                        .map_err(PrepareError::Network)?,
                );
            }
            let provider = self.execution_provider()?;
            let network = self.network.as_ref().ok_or(PrepareError::MissingModel)?;
            let evaluator = OnnxEvaluator::new(network, &provider, self.config.batch_size)
                .map_err(PrepareError::Network)?;
            self.evaluator = Some(
                PreparedEvaluator::new(Box::new(evaluator), Some(self.config.batch_size))
                    .map_err(PrepareError::Network)?,
            );
        }
        Ok(())
    }

    pub(in crate::search) fn network_sha256(&self) -> Option<&[u8; 32]> {
        self.network.as_ref().map(Network::sha256)
    }

    /// 準備済み推論器のチェックサム、実行プロバイダ名、およびバッチ上限を返す。
    pub(crate) fn evaluation_metadata(
        &self,
    ) -> Result<(&[u8; 32], &str, NonZeroUsize), EvaluationError> {
        if self.evaluator.is_none() {
            return Err(EvaluationError::NotPrepared);
        }
        let network = self.network.as_ref().ok_or(EvaluationError::NotPrepared)?;
        Ok((network.sha256(), &self.backend, self.config.batch_size))
    }

    /// 生のlogitを、探索と同じ温度とsoftmaxで事前確率へ変換する。
    pub(crate) fn policy_priors(&self, logits: &[f32]) -> Vec<f32> {
        let mut priors = logits.to_vec();
        apply_policy_temperature(&mut priors, self.config.policy_temperature);
        crate::nn::softmax(&mut priors);
        priors
    }

    pub(in crate::search) fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), EvaluationError> {
        let evaluator = self
            .evaluator
            .as_mut()
            .ok_or(EvaluationError::NotPrepared)?;
        let mut batch_logits = Vec::new();
        let mut batch_values = Vec::new();
        for batch in queries.chunks(self.config.batch_size.get()) {
            evaluator
                .inner
                .evaluate(batch, &mut batch_logits, &mut batch_values)
                .map_err(EvaluationError::Inference)?;
            validate_output_shape(batch, &batch_logits, &batch_values)
                .map_err(EvaluationError::Inference)?;
            let mut remaining = batch_logits.as_slice();
            for (index, (query, &value)) in batch.iter().zip(&batch_values).enumerate() {
                let query_index = values.len() + index;
                let (current, rest) = remaining.split_at(query.moves.len());
                validate_inference_row(query_index, current, value)
                    .map_err(EvaluationError::Inference)?;
                remaining = rest;
            }
            logits.extend_from_slice(&batch_logits);
            values.extend_from_slice(&batch_values);
        }
        Ok(())
    }

    /// 有効な場合だけ、正常終了した探索の根の統計と計測値を返す。
    ///
    /// 各欄の定義は[`super::move_stats::lines`]と[`SearchProfile`]を参照する。
    /// `elapsed`には完了イベントの値を渡し、出力待ちの時間を含めない。
    /// 先読みではsoftとhardをponderhitから測るため、elapsedの起点とは異なる。
    /// USIは探索器の回収後、最後のinfoとstop行の間に1回だけ出す。
    /// 保留結果の解放時と、gameover・quit・入力断による破棄時には呼ばない。
    pub(crate) fn move_stats(
        &self,
        root_position: &minase_core::Position,
        elapsed: Duration,
    ) -> Option<Vec<String>> {
        if !self.verbose_move_stats {
            return None;
        }
        let driver = self
            .driver
            .as_ref()
            .expect("a finished search has a driver");
        let mut lines = super::move_stats::lines(
            root_position,
            driver.tree(),
            driver.simulations(),
            elapsed,
            self.budget.map(|budget| (budget.soft, budget.hard)),
        );
        let profile = self
            .profile
            .as_ref()
            .expect("a finished search has a profile");
        lines.push(profile.line());
        Some(lines)
    }

    pub(in crate::search) fn clear(&mut self) {
        self.driver = None;
        self.budget = None;
        self.profile = None;
        self.duplicate_history.clear();
    }

    #[allow(clippy::result_large_err)]
    pub(in crate::search) fn start(
        self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
    ) -> Result<SearchHandle, StartFailure> {
        self.start_with_clock(
            snapshot,
            limits,
            search_id,
            ponder,
            Arc::new(MonotonicClock::new()),
        )
    }

    #[allow(clippy::result_large_err)]
    fn start_with_clock(
        mut self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
        clock: Arc<dyn SearchClock>,
    ) -> Result<SearchHandle, StartFailure> {
        let multi_pv = snapshot.multi_pv().get().min(snapshot.root_moves().len());
        let prepare_started = Instant::now();
        let cp_per_logit = match self.prepare_driver(snapshot, limits) {
            Ok(scale) => scale,
            Err(error) => {
                return Err(StartFailure {
                    searcher: Searcher::Mcts(self),
                    error: StartError::Mcts(error),
                });
            }
        };
        let prepare = prepare_started.elapsed();
        // runも同じlimitsにtime_budgetを適用する。表示用の保持は探索を変更しない。
        self.budget = time_budget(&limits);
        Ok(SearchHandle::spawn(
            clock,
            ponder,
            move |clock, hit_ns, stop, sender| {
                let driver = self
                    .driver
                    .as_mut()
                    .expect("the driver was prepared before spawning");
                let evaluator = self
                    .evaluator
                    .as_mut()
                    .expect("the evaluator was checked before spawning");
                let profile = self.profile.get_or_insert_with(Box::default);
                let stop_reason = run(
                    driver,
                    evaluator.inner.as_mut(),
                    &mut evaluator.cache,
                    evaluator
                        .input_buffers
                        .as_mut()
                        .map(|[input, _]| input.as_mut_slice()),
                    &self.config,
                    limits,
                    clock.as_ref(),
                    &hit_ns,
                    &stop,
                    profile,
                    self.verbose_move_stats
                        .then_some(&mut self.duplicate_history),
                )?;
                profile.prepare = prepare;
                let finish_started = Instant::now();
                let score = driver.score(cp_per_logit).map_err(SearchJoinError::Mcts)?;
                let lines = pv_lines(driver.tree(), multi_pv, score, cp_per_logit);
                let best_move = driver
                    .tree()
                    .best_move()
                    .expect("an evaluated root has candidates");
                profile.finish = finish_started.elapsed();
                let _ = sender.send(SearchEvent::Finished {
                    partial_score: None,
                    search_id,
                    best_move,
                    score,
                    depth: lines[0].depth,
                    nodes: driver.simulations(),
                    elapsed: clock.elapsed(),
                    lines,
                    stop_reason,
                });
                Ok(Searcher::Mcts(self))
            },
        ))
    }

    fn prepare_driver(
        &mut self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
    ) -> Result<f32, Error> {
        if self.evaluator.is_none() {
            return Err(Error::MissingEvaluator);
        }
        if limits.depth().is_some() {
            return Err(Error::DepthLimitUnsupported);
        }
        let cp_per_logit = self.cp_per_logit.ok_or(Error::MissingEvaluator)?;
        validate_scale(cp_per_logit)?;
        self.config.puct.validate()?;
        let draw = DrawValue::Game { cp_per_logit };
        // nodes 1は過去の訪問回数によらず、今回のネットの最大logitの手を返す。
        let reused = limits.nodes() != Some(1)
            && match &mut self.driver {
                Some(driver) => driver.reuse(&snapshot, draw)?,
                None => false,
            };
        if !reused {
            self.driver = Some(Box::new(Driver::new(
                snapshot,
                self.config.capacity_bytes,
                draw,
            )?));
        }
        Ok(cp_per_logit)
    }
}

/// 探索終了後の木を読むだけで上位N本を組み立て、探索と木の再利用を変えない。
///
/// 順位は最善手と同じく確定した勝ち、未確定、確定した負けの順とする。
/// 確定値は大きい方、未確定同士は訪問回数、Q、未訪問なら方策のlogitで比べ、
/// 同順位なら元の順を保つ。Nは設定値と根の候補手数の小さい方である。
/// 1本目は従来の根の評価値を保ち、2本目以降は親から見た確定値、
/// またはQを0.001〜0.999に丸めた対数オッズに勝率尺度を掛けたcpを使う。
/// 2本目以降の未訪問の辺はdlshogiと同じく値を持たない。
/// ふかうら王の勝率0.5は根拠のない値なので採らない。
/// 理由は`docs/adr/rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md`にある。
pub(super) fn pv_lines(tree: &Tree, count: usize, score: i32, cp_per_logit: f32) -> Vec<PvLine> {
    tree.root()
        .ranked_edges()
        .into_iter()
        .take(count)
        .enumerate()
        .map(|(rank, index)| {
            let edge = &tree.root().edges[index];
            let moves = tree.variation_from_edge(index);
            let score = if rank == 0 {
                Some(score)
            } else if let Some(proof) = edge.parent_proof() {
                Some(proof.score())
            } else {
                edge.q().map(|q| probability_to_score(q, cp_per_logit))
            };
            PvLine {
                depth: moves.len() as u32,
                score,
                moves,
            }
        })
        .collect()
}

fn default_cache_dir(xdg_cache_home: Option<&OsStr>) -> PathBuf {
    match crate::nn::tensorrt_cache::cache_root(xdg_cache_home) {
        Some(path) => path,
        None => PathBuf::new(),
    }
}

/// `input`は対局用の符号化領域。局面だけを使う`bench`などでは符号化しない。
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    driver: &mut Driver,
    evaluator: &mut dyn Evaluator,
    cache: &mut SearchCache,
    input: Option<&mut [u8]>,
    config: &SearchConfig,
    limits: SearchLimits,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    stop: &AtomicBool,
    profile: &mut SearchProfile,
    mut duplicates: Option<&mut DuplicateHistory>,
) -> Result<StopReason, SearchJoinError> {
    profile.reset(config.batch_size.get());
    profile.encode = input.as_ref().map(|_| Duration::ZERO);
    if let Some(history) = &mut duplicates {
        history.start_search();
    }
    driver.start_replay_timing();
    let result = run_inner(
        driver,
        evaluator,
        cache,
        input,
        config,
        limits,
        clock,
        hit_ns,
        stop,
        profile,
        duplicates.as_deref_mut(),
    );
    driver.release_collisions();
    profile.replay = driver.finish_replay_timing();
    profile.duplicates = duplicates.map(|history| history.counts());
    if let Ok(reason) = result {
        profile.stop = Some(reason);
    }
    #[cfg(feature = "invariants")]
    if result.is_ok() {
        driver.assert_finished();
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn run_inner(
    driver: &mut Driver,
    evaluator: &mut dyn Evaluator,
    cache: &mut SearchCache,
    mut input: Option<&mut [u8]>,
    config: &SearchConfig,
    limits: SearchLimits,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    stop: &AtomicBool,
    profile: &mut SearchProfile,
    mut duplicates: Option<&mut DuplicateHistory>,
) -> Result<StopReason, SearchJoinError> {
    let budget = time_budget(&limits);
    let rule = SelectionRule::Puct(&config.puct);
    let mut batch = Batch::default();
    let started = clock.elapsed();
    let Step::Evaluate(root) = select_leaf(driver, rule, profile)? else {
        return Err(SearchJoinError::Mcts(
            super::tree::TreeError::InvalidState.into(),
        ));
    };
    let mut time_per_leaf = Duration::ZERO;
    if batch.collect(root, driver, cache, config.policy_temperature, profile)? {
        let inferred_at = batch.evaluate(
            driver,
            evaluator,
            cache,
            input.as_deref_mut(),
            config.policy_temperature,
            profile,
            duplicates.as_deref_mut(),
            clock,
        )?;
        time_per_leaf = inferred_at.saturating_sub(started);
    }
    let mut capacity_exhausted = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(StopReason::ExternalStop);
        }
        if !limits.is_infinite()
            && (capacity_exhausted
                || limits
                    .nodes()
                    .is_some_and(|limit| driver.simulations() >= limit))
        {
            return Ok(StopReason::NodeLimit);
        }
        if matches!(driver.tree().root().state, NodeState::Proven(_)) {
            return Ok(StopReason::DepthCompleted);
        }
        let remaining = limits
            .nodes()
            .map(|limit| limit.saturating_sub(driver.simulations()));
        let batch_size = config.batch_size.get();
        let batch_size =
            remaining.map_or(batch_size, |left| (batch_size as u64).min(left) as usize);
        let timed_size = match timed_batch_size(batch_size, budget, time_per_leaf, clock, hit_ns) {
            Ok(size) => size,
            Err(reason) => return Ok(reason),
        };
        profile.time_capped += u64::from(timed_size < batch_size);
        if capacity_exhausted {
            // 無期限探索では容量不足を停止理由にせず、外部停止を待つ。
            std::thread::park_timeout(Duration::from_millis(1));
            continue;
        }
        let root_visits: u64 = driver
            .tree()
            .root()
            .edges
            .iter()
            .map(|edge| u64::from(edge.visits))
            .sum();
        let mut collisions_left =
            collision_budget(remaining.map_or(root_visits, |left| root_visits.min(left)));
        let started = clock.elapsed();
        let mut used_slots = 0;
        let mut out_of_order = 0;
        let mut end = CollectionEnd::Full;
        while used_slots < timed_size && out_of_order < timed_size.saturating_mul(2) {
            if stop.load(Ordering::Relaxed)
                || limits
                    .nodes()
                    .is_some_and(|limit| driver.simulations() + batch.pending.len() as u64 >= limit)
                || matches!(driver.tree().root().state, NodeState::Proven(_))
            {
                end = CollectionEnd::Limit;
                break;
            }
            match select_leaf(driver, rule, profile)? {
                Step::Evaluate(request) => {
                    if batch.collect(request, driver, cache, config.policy_temperature, profile)? {
                        used_slots += 1;
                    } else {
                        out_of_order += 1;
                    }
                }
                Step::BackedUp => {
                    used_slots += 1;
                    profile.backed_up += 1;
                }
                Step::Collision => {
                    profile.collisions += 1;
                    collisions_left -= 1;
                    if collisions_left == 0 {
                        end = CollectionEnd::Collision;
                        break;
                    }
                }
                Step::Capacity => {
                    capacity_exhausted = true;
                    end = CollectionEnd::Capacity;
                    break;
                }
            }
        }
        let size = batch.requests.len();
        profile.record_collection(end, size == 0);
        if size != 0 {
            let inferred_at = batch.evaluate(
                driver,
                evaluator,
                cache,
                input.as_deref_mut(),
                config.policy_temperature,
                profile,
                duplicates.as_deref_mut(),
                clock,
            )?;
            time_per_leaf = inferred_at.saturating_sub(started) / size as u32;
        }
        driver.release_collisions();
    }
}

/// lc0の`search.cc`の`CalculateCollisionsLeft`（PR #1540）に従い、収集1回の衝突予算を求める。
///
/// 根の訪問数と残りの探索回数の小さい方を`x`とする。28までは予算1、145,000以上は
/// 上限80,000とし、間は区間内の割合を1.25乗して最小と最大の予算の間を補間する。
fn collision_budget(x: u64) -> u64 {
    const START: u64 = 28;
    const END: u64 = 145_000;
    const MAX: u64 = 80_000;
    match x {
        ..=START => 1,
        END.. => MAX,
        x => {
            let fraction = (x - START) as f64 / (END - START) as f64;
            (1.0 + (MAX - 1) as f64 * fraction.powf(1.25)).round() as u64
        }
    }
}

fn select_leaf(
    driver: &mut Driver,
    rule: SelectionRule<'_>,
    profile: &mut SearchProfile,
) -> Result<Step, SearchJoinError> {
    let started = Instant::now();
    let step = driver.select_leaf(rule);
    profile.select += started.elapsed();
    step.map_err(SearchJoinError::Mcts)
}

/// 直前の空でないバッチの収集と推論にかかった1葉あたりの時間で、次の葉数を制限する。
///
/// GPUの推論時間はバッチの葉数に対して線形より緩く増えるため、小さなバッチから
/// 大きなバッチを予測すると所要時間を過大に見積もり、hardを超えない側に倒れる。
/// 計測時間が0なら時間による葉数の制限はかけず、softの経過判定だけを行う。
fn timed_batch_size(
    batch_size: usize,
    budget: Option<TimeBudget>,
    time_per_leaf: Duration,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
) -> Result<usize, StopReason> {
    let Some(budget) = budget else {
        return Ok(batch_size);
    };
    let hit = hit_ns.load(Ordering::Relaxed);
    if hit == u64::MAX {
        return Ok(batch_size);
    }
    let elapsed = clock.elapsed().saturating_sub(Duration::from_nanos(hit));
    if elapsed >= budget.soft {
        return Err(StopReason::SoftLimit);
    }
    if time_per_leaf.is_zero() {
        return Ok(batch_size);
    }
    let remaining = budget.hard.saturating_sub(elapsed);
    let size = (batch_size as u128).min(remaining.as_nanos() / time_per_leaf.as_nanos()) as usize;
    if size == 0 {
        return Err(StopReason::HardLimit);
    }
    Ok(size)
}

struct BatchRequest {
    position: Box<Position>,
    moves: Vec<Move>,
    hash: u64,
    previous_with_hash: Option<usize>,
    logits_start: usize,
}

struct PendingBackup {
    path: Vec<usize>,
    row: usize,
    logits: std::ops::Range<usize>,
}

/// 推論する鍵は一意にし、木への反映は重複も含めて降下順に行う。
#[derive(Default)]
struct Batch {
    requests: Vec<BatchRequest>,
    row_by_hash: HashMap<u64, usize>,
    pending: Vec<PendingBackup>,
    logits_len: usize,
    logits: Vec<f32>,
    values: Vec<f32>,
}

impl Batch {
    /// キャッシュの当たりは直ちに反映し、新たに推論の枠を使ったときだけ`true`を返す。
    fn collect(
        &mut self,
        request: EvaluationRequest,
        driver: &mut Driver,
        cache: &SearchCache,
        temperature: f32,
        profile: &mut SearchProfile,
    ) -> Result<bool, SearchJoinError> {
        let started = Instant::now();
        let query = request.query();
        let hash = query_hash(&query);
        if let Some(hit) = cache.find(hash, query.position, query.moves) {
            profile.select += started.elapsed();
            let backup_started = Instant::now();
            let (logits, value) = cache.output(hit);
            self.logits.clear();
            self.logits
                .extend(logits.iter().map(|logit| logit / temperature));
            driver
                .evaluate(&request, &self.logits, value)
                .map_err(SearchJoinError::Mcts)?;
            profile.backup += backup_started.elapsed();
            profile.cache_hits += 1;
            return Ok(false);
        }
        let unique = self.queue(request, hash);
        profile.select += started.elapsed();
        profile.batch_duplicates += u64::from(!unique);
        Ok(unique)
    }

    fn queue(&mut self, request: EvaluationRequest, hash: u64) -> bool {
        let (path, position, moves) = request.into_parts();
        let row = self.requests.len();
        let previous_with_hash = match self.row_by_hash.entry(hash) {
            Entry::Vacant(index) => {
                index.insert(row);
                None
            }
            Entry::Occupied(mut index) => {
                let newest = *index.get();
                let mut previous = newest;
                loop {
                    let earlier = &self.requests[previous];
                    if earlier.moves == moves && earlier.position == position {
                        let start = earlier.logits_start;
                        self.pending.push(PendingBackup {
                            path,
                            row: previous,
                            logits: start..start + moves.len(),
                        });
                        return false;
                    }
                    let Some(next) = earlier.previous_with_hash else {
                        break;
                    };
                    previous = next;
                }
                index.insert(row);
                Some(newest)
            }
        };
        let start = self.logits_len;
        self.logits_len += moves.len();
        self.requests.push(BatchRequest {
            position,
            moves,
            hash,
            previous_with_hash,
            logits_start: start,
        });
        self.pending.push(PendingBackup {
            path,
            row,
            logits: start..self.logits_len,
        });
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate(
        &mut self,
        driver: &mut Driver,
        evaluator: &mut dyn Evaluator,
        cache: &mut SearchCache,
        input: Option<&mut [u8]>,
        temperature: f32,
        profile: &mut SearchProfile,
        duplicates: Option<&mut DuplicateHistory>,
        clock: &dyn SearchClock,
    ) -> Result<Duration, SearchJoinError> {
        let queries: Vec<_> = self
            .requests
            .iter()
            .map(|request| Query {
                position: &request.position,
                moves: &request.moves,
            })
            .collect();
        let evaluate_started = Instant::now();
        let evaluated = if let Some(buffer) = input {
            let encoded = encode_batch(&queries, buffer);
            *profile.encode.get_or_insert(Duration::ZERO) += evaluate_started.elapsed();
            encoded.and_then(|input| {
                evaluator.evaluate_encoded(&queries, input, &mut self.logits, &mut self.values)
            })
        } else {
            evaluator.evaluate(&queries, &mut self.logits, &mut self.values)
        };
        let evaluated = evaluated
            .and_then(|()| validate_output_shape(&queries, &self.logits, &self.values))
            .and_then(|()| {
                for (row, (request, &value)) in self.requests.iter().zip(&self.values).enumerate() {
                    let start = request.logits_start;
                    validate_inference_row(
                        row,
                        &self.logits[start..start + request.moves.len()],
                        value,
                    )?;
                }
                Ok(())
            });
        profile.evaluate += evaluate_started.elapsed();
        let inferred_at = clock.elapsed();
        profile.record_batch(self.requests.len(), evaluator.last_inference_time());
        evaluated.map_err(SearchJoinError::Inference)?;
        if let Some(history) = duplicates {
            history.record_batch(self.requests.iter().map(|request| request.hash));
        }
        let backup_started = Instant::now();
        for (request, &value) in self.requests.drain(..).zip(&self.values) {
            let start = request.logits_start;
            let end = start + request.moves.len();
            cache.insert(
                request.hash,
                request.position,
                request.moves,
                &self.logits[start..end],
                value,
            );
        }
        apply_policy_temperature(&mut self.logits, temperature);
        for backup in self.pending.drain(..) {
            driver
                .evaluate_path(
                    &backup.path,
                    &self.logits[backup.logits],
                    self.values[backup.row],
                )
                .map_err(SearchJoinError::Mcts)?;
        }
        self.row_by_hash.clear();
        self.logits_len = 0;
        profile.backup += backup_started.elapsed();
        Ok(inferred_at)
    }
}

/// 索引と重複計数に共用する。キャッシュとバッチは当たりの候補を鍵全体で照合する。
fn query_hash(query: &Query<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    query.position.zobrist().hash(&mut hasher);
    query.moves.hash(&mut hasher);
    hasher.finish()
}

fn validate_inference_row(query: usize, logits: &[f32], value: f32) -> Result<(), NnError> {
    if !value.is_finite() || logits.iter().any(|logit| !logit.is_finite()) {
        return Err(NnError::NonFiniteOutput { query });
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(NnError::ValueOutOfRange { query, value });
    }
    Ok(())
}

/// 方策の温度を適用する。探索木に渡すlogitと診断の事前確率で共有する。
fn apply_policy_temperature(logits: &mut [f32], temperature: f32) {
    for logit in logits {
        *logit /= temperature;
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
