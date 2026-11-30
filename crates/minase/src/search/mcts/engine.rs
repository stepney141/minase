// 対局用PUCTの探索ループ（`run`）を実装し、制限時間を管理して探索木を次の探索へ持ち越す。
// ニューラルネットワーク（NN）の評価を再利用しつつ、葉の収集と推論を並行して進める。
//
// 葉の収集は最初の衝突で打ち切る。
// NNキャッシュは局面（`Position`）と合法手の列の組を鍵とし、温度適用前の方策logitと勝率を保持する。
// キャッシュには容量の上限があり、推論器と寿命を共有する。
// キャッシュに当たった葉はその場で木に反映し、同じ収集で同じ鍵が現れても推論には一度だけ送る。
// キャッシュの当たりと重複はバッチの枠を消費せず、合計で1回の収集につきバッチ上限の2倍までとする。
//
// `std::thread::scope` で推論スレッドを立て、送受信にそれぞれ容量1のチャネルを使う。
// 2面の入力バッファを交互に使い、推論中と収集中のバッチをそれぞれ1つまで持つ。
// 時刻に応じてバッチを早送りせず、先のバッチを反映してから次のバッチを送る。
// 時間制限のない `bench` では、評価器の出力が同じなら探索結果はスレッドの実行順序に依存しない。
//
// soft期限に達したら次の送信をせず、推論中の葉の収集も打ち切る。
// hard期限までの残り時間と1葉あたりの所要時間からバッチ幅を制限し、1葉も収まらなければ停止する。
// 所要時間の見積もりは探索をまたいで持ち越し、根がキャッシュに当たった探索でも
// 最初に推論するバッチの幅を残り時間に合わせて抑える。
//
// 停止や根の確定などで正常に探索を終えるときは、送信済みの結果を待って木に反映する。
// エラー時は送信済みの未完了の依頼を取り消し、未送信の依頼はどの終了経路でも取り消す。
// 推論スレッドは戻る前にjoinし、`invariants` が有効なら正常時もエラー時も `assert_finished` を呼ぶ。
//
// 設計判断の理由は `docs/adr/search-mcts-games-by-puct-with-a-collection-side-nn-cache-and-overlapped-inference.md` にある。

use std::ffi::OsStr;
use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use minase_core::{Move, Position};

use super::Error;
use super::driver::{DrawValue, Driver, Step, probability_to_score, validate_scale};
use super::profile::{CollectionEnd, DuplicateHistory, SearchProfile};
use super::puct::PuctConfig;
use super::tree::{NodeState, SelectionRule, Tree};
use crate::nn::encoding::allocate_input;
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

mod batch;
use batch::{Batch, Pipeline};

// NN出力キャッシュに保存する項目の見積もりバイト数の上限（128 MiB）。
const NN_CACHE_BYTES: NonZeroUsize = NonZeroUsize::new(128 * 1024 * 1024).unwrap();

type SearchCache = OutputCache<Position, Move>;

pub(crate) fn new_cache() -> SearchCache {
    OutputCache::new(NN_CACHE_BYTES)
}

// 推論器を作り直すまで対局をまたいで保持する。
//
// 値はネットの出力だけで決まり、規則による合法手の違いは鍵に反映される。
// 温度はキャッシュから取り出してから適用するため、`PolicyTemperature`や規則の
// 変更、`usinewgame`ではキャッシュを捨てない。
struct PreparedEvaluator {
    inner: Box<dyn Evaluator + Send>,
    cache: SearchCache,
    time_per_leaf: Duration,
    // 収集と推論で1面ずつ使う。入力は推論器と同時に作り直す。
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
            time_per_leaf: Duration::ZERO,
            input_buffers,
        }))
    }
}

/// Scale-independent PV-MCTS search parameters shared between game play and diagnostics.
#[derive(Clone, Copy, Debug)]
pub struct SearchConfig {
    /// Memory budget for tree nodes and edges in bytes.
    pub capacity_bytes: usize,
    /// Maximum number of leaves collected into a single neural-network evaluation batch.
    pub batch_size: NonZeroUsize,
    /// PUCT exploration and first-play urgency coefficients.
    pub puct: PuctConfig,
    /// Policy temperature `T` (configured as `round(100 * T)` in the USI option).
    ///
    /// Raw policy logits are divided by `T` before softmax, altering PUCT priors without changing
    /// the relative order of unvisited edges because `T > 0`.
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

/// Game-play PV-MCTS configuration pairing [`SearchConfig`] with a centipawn-per-logit scale.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Core search parameters shared with diagnostics.
    pub search: SearchConfig,
    /// Centipawns per logit used to map between win probabilities and centipawn scores.
    pub cp_per_logit: f32,
}

impl Config {
    /// Creates a [`Config`] with [`SearchConfig::default`] and the specified `cp_per_logit` scale.
    pub fn new(cp_per_logit: f32) -> Self {
        Self {
            search: SearchConfig::default(),
            cp_per_logit,
        }
    }
}

/// Persistent per-game PV-MCTS engine owning the neural-network evaluator, retained search tree,
/// and option configuration.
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
    /// Creates an unconfigured PV-MCTS engine whose model loading and session creation are
    /// deferred until [`Searcher::prepare`].
    ///
    /// Defaults to the `tensorrt` backend with its cache directory placed under `XDG_CACHE_HOME`
    /// when set and non-empty.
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

    // NnModelの未設定、NnCpPerLogitの未設定と値、ネットと推論器の順に検査する。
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

    // 準備済み推論器のチェックサム、実行プロバイダ名、およびバッチ上限を返す。
    pub(crate) fn evaluation_metadata(
        &self,
    ) -> Result<(&[u8; 32], &str, NonZeroUsize), EvaluationError> {
        if self.evaluator.is_none() {
            return Err(EvaluationError::NotPrepared);
        }
        let network = self.network.as_ref().ok_or(EvaluationError::NotPrepared)?;
        Ok((network.sha256(), &self.backend, self.config.batch_size))
    }

    // 生のlogitを、探索と同じ温度とsoftmaxで事前確率へ変換する。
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

    // 有効な場合だけ、正常終了した探索の根の統計と計測値を返す。
    //
    // 各欄の定義は`super::move_stats::lines`と`SearchProfile`を参照する。
    // `elapsed`には完了イベントの値を渡し、出力待ちの時間を含めない。
    // 先読みではsoftとhardをponderhitから測るため、elapsedの起点とは異なる。
    // USIは探索器の回収後、最後のinfoとstop行の間に1回だけ出す。
    // 保留結果の解放時と、gameover・quit・入力断による破棄時には呼ばない。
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
                    evaluator.input_buffers.as_mut(),
                    &self.config,
                    limits,
                    &mut evaluator.time_per_leaf,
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

// 探索終了後の木を読むだけで上位N本を組み立て、探索と木の再利用を変えない。
//
// 順位は最善手と同じく確定した勝ち、未確定、確定した負けの順とする。
// 確定値は大きい方、未確定同士は訪問回数、Q、未訪問なら方策のlogitで比べ、
// 同順位なら元の順を保つ。Nは設定値と根の候補手数の小さい方である。
// 1本目は従来の根の評価値を保ち、2本目以降は親から見た確定値、
// またはQを0.001〜0.999に丸めた対数オッズに勝率尺度を掛けたcpを使う。
// 2本目以降の未訪問の辺はdlshogiと同じく値を持たない。
// ふかうら王の勝率0.5は根拠のない値なので採らない。
// 理由は`docs/adr/rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md`にある。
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

// `inputs`の2面を収集と推論で交互に使う。局面だけを使う`bench`では符号化しない。
// `time_per_leaf`は探索間で持ち越し、推論を伴うバッチを反映するたびに更新する。
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    driver: &mut Driver,
    evaluator: &mut (dyn Evaluator + Send),
    cache: &mut SearchCache,
    inputs: Option<&mut [Vec<u8>; 2]>,
    config: &SearchConfig,
    limits: SearchLimits,
    time_per_leaf: &mut Duration,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    stop: &AtomicBool,
    profile: &mut SearchProfile,
    mut duplicates: Option<&mut DuplicateHistory>,
) -> Result<StopReason, SearchJoinError> {
    profile.reset(config.batch_size.get());
    profile.encode = inputs.as_ref().map(|_| Duration::ZERO);
    if let Some(history) = &mut duplicates {
        history.start_search();
    }
    driver.start_replay_timing();
    let result = std::thread::scope(|scope| {
        let (mut pipeline, worker) = Pipeline::spawn(scope, evaluator, inputs);
        let end = run_inner(
            driver,
            &mut pipeline,
            cache,
            config,
            limits,
            time_per_leaf,
            clock,
            hit_ns,
            stop,
            profile,
            duplicates.as_deref_mut(),
        );
        let end = end.and_then(|end| {
            // 停止では送信済みの結果を反映する。エラーなら反映せず両方の経路を取り消す。
            if pipeline.outstanding() != 0 {
                *time_per_leaf = pipeline.receive(
                    driver,
                    cache,
                    config.policy_temperature,
                    profile,
                    duplicates.as_deref_mut(),
                    clock,
                )?;
            }
            Ok(end)
        });
        let canceled = pipeline.cancel(driver);
        // 待受中の推論スレッドに終了を伝える。推論中でも応答の送信で待たせない。
        drop(pipeline);
        worker.join().map_err(SearchJoinError::Panic)?;
        end.and_then(|end| canceled.map(|()| end))
    });
    profile.replay = driver.finish_replay_timing();
    profile.duplicates = duplicates.map(|history| history.counts());
    #[cfg(feature = "invariants")]
    driver.assert_finished();
    let reason = match result? {
        SearchEnd::Stopped(reason) => reason,
        SearchEnd::Capacity if limits.is_infinite() => {
            // 容量不足を停止理由にせず、推論と未完了の選択を回収してから外部停止を待つ。
            while !stop.load(Ordering::Relaxed) {
                std::thread::park_timeout(Duration::from_millis(1));
            }
            StopReason::ExternalStop
        }
        SearchEnd::Capacity if stop.load(Ordering::Relaxed) => StopReason::ExternalStop,
        SearchEnd::Capacity => StopReason::NodeLimit,
    };
    profile.stop = Some(reason);
    Ok(reason)
}

enum SearchEnd {
    Stopped(StopReason),
    Capacity,
}

#[allow(clippy::too_many_arguments)]
fn run_inner(
    driver: &mut Driver,
    pipeline: &mut Pipeline<'_>,
    cache: &mut SearchCache,
    config: &SearchConfig,
    limits: SearchLimits,
    time_per_leaf: &mut Duration,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    stop: &AtomicBool,
    profile: &mut SearchProfile,
    mut duplicates: Option<&mut DuplicateHistory>,
) -> Result<SearchEnd, SearchJoinError> {
    let budget = time_budget(&limits);
    let rule = SelectionRule::Puct(&config.puct);
    let node_limit = limits.nodes();
    let temperature = config.policy_temperature;
    let Step::Evaluate(root) = select_leaf(driver, rule, profile)? else {
        return Err(SearchJoinError::Mcts(
            super::tree::TreeError::InvalidState.into(),
        ));
    };
    // 根が展開されるまでは次の葉を選べない。
    if pipeline
        .collecting
        .collect(root, driver, cache, temperature, profile)?
    {
        pipeline.collecting.encode(profile)?;
        pipeline.submit(clock)?;
        *time_per_leaf = pipeline.receive(
            driver,
            cache,
            temperature,
            profile,
            duplicates.as_deref_mut(),
            clock,
        )?;
    }
    loop {
        if let Some(reason) = stopping_reason(driver, node_limit, stop) {
            return Ok(SearchEnd::Stopped(reason));
        }
        let outstanding = pipeline.outstanding();
        let collection_limit = node_limit.map(|limit| limit.saturating_sub(outstanding));
        let remaining = collection_limit.map(|limit| limit.saturating_sub(driver.simulations()));
        let width = config.batch_size.get();
        let width = remaining.map_or(width, |left| (width as u64).min(left) as usize);
        if width == 0 {
            // 全ての枠が送信済みなら収集をせず、反映後にノード上限を判定する。
            *time_per_leaf = pipeline.receive(
                driver,
                cache,
                temperature,
                profile,
                duplicates.as_deref_mut(),
                clock,
            )?;
            continue;
        }
        let collect_size = if outstanding == 0 {
            match timed_batch_size(width, budget, *time_per_leaf, clock, hit_ns) {
                Ok(size) => size,
                Err(reason) => return Ok(SearchEnd::Stopped(reason)),
            }
        } else {
            // 収集幅を推論の完了や進捗に依存させない。送信幅は反映後に決める。
            width
        };
        let soft = budget
            .filter(|_| outstanding != 0)
            .map(|budget| budget.soft);
        let (end, stop_after_receive) = match collect_batch(
            driver,
            &mut pipeline.collecting,
            cache,
            temperature,
            rule,
            collect_size,
            collection_limit,
            stop,
            || {
                soft.is_some_and(|soft| {
                    elapsed_since_hit(clock, hit_ns).is_some_and(|elapsed| elapsed >= soft)
                })
            },
            profile,
        )? {
            ControlFlow::Continue(end) => (end, None),
            ControlFlow::Break(reason) => (CollectionEnd::Limit, Some(reason)),
        };
        if matches!(end, CollectionEnd::Capacity) {
            profile.record_collection(end, true);
            return Ok(SearchEnd::Capacity);
        }
        if let Some(reason) = stopping_reason(driver, node_limit, stop) {
            profile.record_collection(end, true);
            return Ok(SearchEnd::Stopped(reason));
        }

        let empty = pipeline.collecting.is_empty();
        if !empty && stop_after_receive.is_none() {
            pipeline.collecting.encode(profile)?;
        }
        if outstanding != 0 {
            *time_per_leaf = pipeline.receive(
                driver,
                cache,
                temperature,
                profile,
                duplicates.as_deref_mut(),
                clock,
            )?;
        }
        if let Some(reason) = stopping_reason(driver, node_limit, stop).or(stop_after_receive) {
            profile.record_collection(end, true);
            return Ok(SearchEnd::Stopped(reason));
        }
        if empty {
            profile.record_collection(end, true);
            profile.time_capped += u64::from(collect_size < width);
            continue;
        }
        let send_size = match timed_batch_size(collect_size, budget, *time_per_leaf, clock, hit_ns)
        {
            Ok(size) => size,
            Err(reason) => {
                // 探索を継続する場合だけ収集結果を送信する。
                profile.record_collection(end, true);
                return Ok(SearchEnd::Stopped(reason));
            }
        };
        pipeline.collecting.truncate(send_size, driver)?;
        profile.record_collection(end, false);
        profile.time_capped += u64::from(send_size < width);
        pipeline.submit(clock)?;
    }
}

fn stopping_reason(
    driver: &Driver,
    node_limit: Option<u64>,
    stop: &AtomicBool,
) -> Option<StopReason> {
    if stop.load(Ordering::Relaxed) {
        Some(StopReason::ExternalStop)
    } else if node_limit.is_some_and(|limit| driver.simulations() >= limit) {
        Some(StopReason::NodeLimit)
    } else if matches!(driver.tree().root().state, NodeState::Proven(_)) {
        Some(StopReason::DepthCompleted)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_batch(
    driver: &mut Driver,
    batch: &mut Batch<'_>,
    cache: &SearchCache,
    temperature: f32,
    rule: SelectionRule<'_>,
    size: usize,
    collection_limit: Option<u64>,
    stop: &AtomicBool,
    soft_expired: impl Fn() -> bool,
    profile: &mut SearchProfile,
) -> Result<ControlFlow<StopReason, CollectionEnd>, SearchJoinError> {
    let mut used_slots = 0;
    let mut out_of_order = 0;
    while used_slots < size && out_of_order < size.saturating_mul(2) {
        let node_limit = collection_limit.map(|limit| limit.saturating_sub(batch.pending_count()));
        if stopping_reason(driver, node_limit, stop).is_some() {
            return Ok(ControlFlow::Continue(CollectionEnd::Limit));
        }
        if soft_expired() {
            return Ok(ControlFlow::Break(StopReason::SoftLimit));
        }
        match select_leaf(driver, rule, profile)? {
            Step::Evaluate(request) => {
                if batch.collect(request, driver, cache, temperature, profile)? {
                    used_slots += 1;
                } else {
                    out_of_order += 1;
                }
            }
            Step::BackedUp => {
                used_slots += 1;
                profile.backed_up += 1;
            }
            Step::Collision => return Ok(ControlFlow::Continue(CollectionEnd::Collision)),
            Step::Capacity => return Ok(ControlFlow::Continue(CollectionEnd::Capacity)),
        }
    }
    Ok(ControlFlow::Continue(CollectionEnd::Full))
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

// 直前の送信から木への反映完了までにかかった1葉あたりの時間で、次の葉数を制限する。
//
// GPUの推論時間はバッチの葉数に対して線形より緩く増えるため、小さなバッチから
// 大きなバッチを予測すると所要時間を過大に見積もり、hardを超えない側に倒れる。
// 推論器を作った直後はキャッシュも空なので、通常は未計測のまま根が当たることはない。
// 計測時間が0なら時間による葉数の制限はかけず、softの経過判定だけを行う。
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
    let Some(elapsed) = elapsed_since_hit(clock, hit_ns) else {
        return Ok(batch_size);
    };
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

fn elapsed_since_hit(clock: &dyn SearchClock, hit_ns: &AtomicU64) -> Option<Duration> {
    let hit = hit_ns.load(Ordering::Relaxed);
    (hit != u64::MAX).then(|| clock.elapsed().saturating_sub(Duration::from_nanos(hit)))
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

// 方策の温度を適用する。探索木に渡すlogitと診断の事前確率で共有する。
fn apply_policy_temperature(logits: &mut [f32], temperature: f32) {
    for logit in logits {
        *logit /= temperature;
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
