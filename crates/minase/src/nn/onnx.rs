//! Dynamic ONNX Runtime loading and batched neural network inference.

use std::collections::{HashMap, hash_map::Entry};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use half::f16;
use ort::environment::Environment;
use ort::ep;
use ort::logging::LogLevel;
use ort::memory::{AllocationDevice, AllocatorType, MemoryInfo, MemoryType};
use ort::session::{IoBinding, Session, SessionOutputs};
use ort::value::{PrimitiveTensorElementType, TensorElementType, TensorRef, ValueType};
use sha2::{Digest, Sha256};

use super::encoding::{allocate_input, batch_input_len, encode_batch};
use super::evaluator::validate_encoded_input_len;
use super::output_cache::{CacheHit, OutputCache, hash_input, hash_key};
use super::policy_map::PolicyMap;
use super::tensorrt_cache::{TensorRtCacheKey, query_gpus, validate_cuda_visible_devices};
use super::{Evaluator, INPUT_PLANES, INPUT_SIZE, NnError, Query, encode, policy_label};

// 内部メモ: 検査和はTensorRTエンジンのキャッシュの鍵と、自己対局生成器が教師データ（MNSD）の
// ヘッダに書く「教師の重みの検査和」に使う。

/// In-memory ONNX model bytes paired with their SHA-256 digest.
///
/// The SHA-256 digest uniquely identifies the model weights (used in TensorRT engine cache keys
/// and training-data provenance), and the same raw byte buffer is passed directly to ONNX Runtime
/// when creating a session.
pub struct Network {
    bytes: Vec<u8>,
    sha256: [u8; 32],
}

impl Network {
    /// Reads an ONNX model file from `path` and computes its SHA-256 digest.
    ///
    /// # Errors
    ///
    /// Returns [`NnError::ReadNetwork`] if the file cannot be read.
    pub fn read(path: &Path) -> Result<Self, NnError> {
        let bytes = fs::read(path).map_err(|source| NnError::ReadNetwork {
            path: path.to_owned(),
            source,
        })?;
        Ok(Self::from_bytes(bytes))
    }

    /// Creates a [`Network`] from already-loaded ONNX bytes, such as embedded weights.
    ///
    /// Model validity and tensor signature compliance are validated by [`OnnxEvaluator::new`].
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        let sha256 = Sha256::digest(&bytes).into();
        Self { bytes, sha256 }
    }

    /// Returns the SHA-256 digest of the ONNX bytes.
    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }

    /// Returns the raw ONNX bytes passed to ONNX Runtime session construction.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Execution provider used for ONNX Runtime inference.
///
/// Initialization fails fast if the selected provider cannot be created; [`OnnxEvaluator::new`]
/// never falls back silently to another provider.
pub enum ExecutionProvider {
    /// TensorRT FP16 execution provider with on-disk engine caching under `cache_root`.
    TensorRt {
        /// Parent directory under which per-configuration engine cache directories are created.
        cache_root: PathBuf,
        /// Zero-based CUDA device index.
        device_id: usize,
    },
    /// CUDA execution provider.
    Cuda {
        /// Zero-based CUDA device index.
        device_id: usize,
    },
    /// CPU execution provider.
    Cpu,
}

impl ExecutionProvider {
    /// Returns the provider name (`"tensorrt"`, `"cuda"`, or `"cpu"`), matching the USI
    /// `NnBackend` option.
    pub fn name(&self) -> &'static str {
        match self {
            Self::TensorRt { .. } => "tensorrt",
            Self::Cuda { .. } => "cuda",
            Self::Cpu => "cpu",
        }
    }
}

// プロセスに1つだけ作るONNX Runtimeの環境。作成を直列化し、作った環境はプロセスの終了まで保持して解放しない。
//
// ortは、環境を1回作ったプロセスでは2回目の作成を拒む。推論器を破棄して作り直す呼び出し元があるので、
// 環境は推論器の寿命に結び付けず、ここに保持する。
// 終了処理で環境を解放すると、ONNX RuntimeのCUDAの実行プロバイダが静的デストラクタで解放した登録表を
// もう一度手放してヒープを壊すので、終了時にも解放しない。
// 理由は`docs/adr/hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md`にある。
// 作成に失敗したときは空のままにし、次の呼び出しで再試行できるようにする。
static RUNTIME: Mutex<Option<Environment>> = Mutex::new(None);

// 保持している環境を返す。まだなければ、`ORT_DYLIB_PATH`の共有ライブラリを読み込んで環境を作る。
//
// 作った環境は、返す前に`RUNTIME`へ入れる。呼び出し元の後続の処理が失敗しても、環境は失われない。
fn initialize_runtime() -> Result<Environment, NnError> {
    let mut runtime = RUNTIME
        .lock()
        .map_err(|_| NnError::RuntimeInitializationPoisoned)?;
    if let Some(environment) = runtime.as_ref() {
        return Ok(environment.clone());
    }
    let path = env::var_os("ORT_DYLIB_PATH")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or(NnError::RuntimeLibraryPathUnset)?;
    let metadata = fs::metadata(&path).map_err(|source| NnError::RuntimeLibraryPath {
        path: path.clone(),
        source,
    })?;
    if !metadata.is_file() {
        return Err(NnError::RuntimeLibraryNotFile { path });
    }
    // ortは相対パスを実行ファイルの位置からも探す。絶対パスで指定したファイルに限定する。
    let path = std::path::absolute(&path)
        .map_err(|source| NnError::RuntimeLibraryPath { path, source })?;
    let environment = ort::init_from(path)
        .map_err(NnError::RuntimeInitialization)?
        .with_logger(Arc::new(|level, _category, _id, location, message| {
            if level >= LogLevel::Warning {
                // FFIから呼ばれるロガーなので、標準エラーの書き込み失敗でもパニックしない。
                let _ = writeln!(io::stderr().lock(), "[{level:?}] {location}: {message}");
            }
        }))
        .build()?;
    Ok(runtime.insert(environment).clone())
}

// 内部メモ: 出力の結び付けを保持するとONNX Runtime 1.31.1が2回目の呼び出しで同じ領域への転送を
// 拒むため、呼び出しごとに出力の結び付けを消して結び付け直す。

/// Batched [`Evaluator`] backed by an ONNX Runtime session.
///
/// Inputs reside in ordinary host memory. Under [`ExecutionProvider::TensorRt`] and
/// [`ExecutionProvider::Cuda`], a reusable [`IoBinding`] transfers outputs into CUDA pinned host
/// memory, with the outputs rebound for each inference. [`ExecutionProvider::Cpu`] runs directly
/// on ordinary host memory.
///
/// [`Evaluator::evaluate`] allocates a reusable input buffer for up to `max_batch` positions when
/// it first receives a nonempty batch. [`Evaluator::evaluate_encoded`] borrows the caller's input
/// instead. Calling [`Self::with_output_cache`] enables evaluator-local output caching and
/// deduplication of identical encoded inputs within a batch. In that mode, `evaluate_encoded`
/// returns [`NnError::EncodedInputWithOutputCache`].
///
/// # Examples
///
/// ```no_run
/// use std::num::NonZeroUsize;
/// use std::path::Path;
/// use minase::nn::{Evaluator, ExecutionProvider, Network, NnError, OnnxEvaluator, Query};
/// use minase_core::{MoveGenerator, Position};
///
/// // Requires ORT_DYLIB_PATH to point to the ONNX Runtime shared library.
/// let network = Network::read(Path::new("model.onnx"))?;
/// let max_batch = NonZeroUsize::new(32).unwrap();
/// let mut evaluator = OnnxEvaluator::new(&network, &ExecutionProvider::Cpu, max_batch)?;
///
/// let pos = Position::initial();
/// let mut moves = Vec::new();
/// MoveGenerator::standard().generate_moves(&pos, &mut moves);
///
/// let mut logits = Vec::new();
/// let mut values = Vec::new();
/// evaluator.evaluate(
///     &[Query {
///         position: &pos,
///         moves: &moves,
///     }],
///     &mut logits,
///     &mut values,
/// )?;
/// # Ok::<(), NnError>(())
/// ```
pub struct OnnxEvaluator {
    session: Session,
    // CUDAのピン留めメモリの情報を保持し、出力を結び付け直すたびに再利用する。
    output_binding: Option<(IoBinding, MemoryInfo<'static>)>,
    policy_map: PolicyMap,
    input: Vec<u8>,
    max_batch: NonZeroUsize,
    output_cache: Option<CachedEvaluation>,
    last_inference_time: Option<Duration>,
}

impl OnnxEvaluator {
    /// Builds an ONNX Runtime session from `network` on `provider` and validates its contract.
    ///
    /// Dynamically loads the ONNX Runtime shared library referenced by the `ORT_DYLIB_PATH`
    /// environment variable once per process. Under GPU providers ([`ExecutionProvider::TensorRt`]
    /// and [`ExecutionProvider::Cuda`]), partial CPU fallback is disabled and initialization is
    /// rejected if `CUDA_VISIBLE_DEVICES` is set (even to an empty value).
    ///
    /// The model must satisfy the following contract:
    ///
    /// - Single input `input`: `u8` tensor of shape `[-1, 159, 12, 12]` (`-1` is the dynamic batch
    ///   dimension).
    /// - Two outputs: `policy` (`f16` tensor of shape `[-1, width]` with fixed `width > 0`) and
    ///   `value` (`f32` tensor of shape `[-1, 1]`).
    /// - Custom metadata `policy_labels`: comma-separated base-10 unpacked policy labels in
    ///   strictly ascending order, each strictly less than [`POLICY_SIZE`](super::POLICY_SIZE)
    ///   (`35,856`), with count equal to `width`.
    ///
    /// # Errors
    ///
    /// Returns [`NnError`] if the runtime library fails to load, the GPU environment or TensorRT
    /// cache configuration is invalid, provider initialization fails, `max_batch` overflows the
    /// input buffer length, or the model signature or `policy_labels` metadata is invalid. Never
    /// falls back to another provider or network.
    pub fn new(
        network: &Network,
        provider: &ExecutionProvider,
        max_batch: NonZeroUsize,
    ) -> Result<Self, NnError> {
        if !matches!(provider, ExecutionProvider::Cpu) {
            validate_cuda_visible_devices(env::var_os("CUDA_VISIBLE_DEVICES").as_deref())?;
        }
        batch_input_len(max_batch)?;
        let environment = initialize_runtime()?;
        let mut builder = Session::builder(&environment)?
            .with_log_level(LogLevel::Warning)
            .map_err(ort::Error::from)?;
        if !matches!(provider, ExecutionProvider::Cpu) {
            builder = builder
                .with_disable_cpu_fallback()
                .map_err(ort::Error::from)?;
        }
        let (provider, output_device_id) = match provider {
            ExecutionProvider::TensorRt {
                cache_root,
                device_id,
            } => {
                let device_id = ort_device_id(*device_id)?;
                let key = TensorRtCacheKey::new(*network.sha256(), query_gpus()?.gpu, max_batch);
                let path = cache_root.join(key.directory_name());
                let cache_path = path
                    .to_str()
                    .ok_or_else(|| NnError::CachePathNotUtf8 { path: path.clone() })?;
                fs::create_dir_all(&path).map_err(|source| NnError::CreateCacheDir {
                    path: path.clone(),
                    source,
                })?;
                let profile = format!("input:{}x{INPUT_PLANES}x12x12", max_batch.get());
                (
                    ep::TensorRT::default()
                        .with_device_id(device_id)
                        .with_profile_min_shapes(format!("input:1x{INPUT_PLANES}x12x12"))
                        .with_profile_opt_shapes(&profile)
                        .with_profile_max_shapes(&profile)
                        .with_fp16(true)
                        .with_engine_cache(true)
                        .with_engine_cache_path(cache_path)
                        .with_timing_cache(false)
                        .build(),
                    Some(device_id),
                )
            }
            ExecutionProvider::Cuda { device_id } => {
                let device_id = ort_device_id(*device_id)?;
                (
                    ep::CUDA::default().with_device_id(device_id).build(),
                    Some(device_id),
                )
            }
            ExecutionProvider::Cpu => (ep::CPU::default().build(), None),
        };
        let session = builder
            .with_execution_providers([provider.error_on_failure()])
            .map_err(ort::Error::from)?
            .commit_from_memory(network.bytes())?;
        let policy_width = validate_signature(
            session
                .inputs()
                .iter()
                .map(|port| (port.name().to_owned(), port.dtype().clone()))
                .collect(),
            session
                .outputs()
                .iter()
                .map(|port| (port.name().to_owned(), port.dtype().clone()))
                .collect(),
        )?;
        let labels = session.metadata()?.custom("policy_labels");
        let policy_map = PolicyMap::from_metadata(labels.as_deref(), policy_width)?;
        let output_binding = match output_device_id {
            Some(device_id) => Some((
                session.create_binding()?,
                MemoryInfo::new(
                    AllocationDevice::CUDA_PINNED,
                    device_id,
                    AllocatorType::Device,
                    MemoryType::CPUOutput,
                )?,
            )),
            None => None,
        };
        Ok(Self {
            session,
            output_binding,
            policy_map,
            input: Vec::new(),
            max_batch,
            output_cache: None,
            last_inference_time: None,
        })
    }

    /// Enables an evaluator-local output cache and deduplicates identical encoded inputs within
    /// each batch.
    ///
    /// `capacity_bytes` bounds the estimated byte size of stored cache entries. When the evaluator
    /// is dropped, a summary line reporting total queries, cache hits, batch duplicates, and
    /// inferred count is written to standard error.
    pub fn with_output_cache(mut self, capacity_bytes: NonZeroUsize) -> Self {
        self.output_cache = Some(CachedEvaluation::new(capacity_bytes));
        self
    }

    fn begin_batch(
        &mut self,
        len: usize,
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<Option<NonZeroUsize>, NnError> {
        logits.clear();
        values.clear();
        self.last_inference_time = Some(Duration::ZERO);
        if len > self.max_batch.get() {
            return Err(NnError::BatchTooLarge {
                len,
                max: self.max_batch.get(),
            });
        }
        Ok(NonZeroUsize::new(len))
    }

    fn evaluate_uncached(
        &mut self,
        queries: &[Query<'_>],
        input: &[u8],
        batch: NonZeroUsize,
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        #[expect(clippy::disallowed_methods, reason = "ONNXの推論処理だけを計時する")]
        let started = Instant::now();
        let outputs = run_inference(&mut self.session, &mut self.output_binding, input, batch)?;
        let outputs = PackedOutputs::from_session(&outputs, &self.policy_map, batch)?;
        #[expect(clippy::disallowed_methods, reason = "ONNXの推論時間を記録する")]
        let elapsed = started.elapsed();
        self.last_inference_time = Some(elapsed);
        collect_outputs(queries, &self.policy_map, outputs, logits, values)
    }
}

impl Drop for OnnxEvaluator {
    fn drop(&mut self) {
        if let Some(cache) = &self.output_cache {
            let _ = writeln!(
                io::stderr().lock(),
                "nn output cache: queries={} hits={} batch_duplicates={} inferred={} capacity_bytes={}",
                cache.queries,
                cache.hits,
                cache.batch_duplicates,
                cache.inferred,
                cache.cache.capacity_bytes()
            );
        }
    }
}

fn ort_device_id(device_id: usize) -> Result<i32, NnError> {
    i32::try_from(device_id).map_err(|_| NnError::InvalidDeviceId { device_id })
}

fn validate_signature(
    inputs: Vec<(String, ValueType)>,
    outputs: Vec<(String, ValueType)>,
) -> Result<usize, NnError> {
    let matches = |ports: &[(String, ValueType)], name: &str, element_type, expected: &[i64]| {
        ports.iter().any(|(actual_name, dtype)| {
            actual_name == name
                && matches!(
                    dtype,
                    ValueType::Tensor { ty, shape, .. }
                        if *ty == element_type && &shape[..] == expected
                )
        })
    };
    let policy_width = outputs.iter().find_map(|(name, dtype)| {
        if name == "policy"
            && let ValueType::Tensor {
                ty: TensorElementType::Float16,
                shape,
                ..
            } = dtype
            && let [-1, width] = &shape[..]
        {
            usize::try_from(*width).ok().filter(|&width| width > 0)
        } else {
            None
        }
    });
    if inputs.len() == 1
        && outputs.len() == 2
        && matches(
            &inputs,
            "input",
            TensorElementType::Uint8,
            &[-1, INPUT_PLANES as i64, 12, 12],
        )
        && matches(&outputs, "value", TensorElementType::Float32, &[-1, 1])
        && let Some(width) = policy_width
    {
        return Ok(width);
    }
    Err(NnError::ModelSignature {
        expected: "input u8 [-1, 159, 12, 12]; policy f16 [-1, width] (fixed width > 0), value f32 [-1, 1]",
        inputs,
        outputs,
    })
}

fn output_tensor<'a, T: PrimitiveTensorElementType>(
    outputs: &'a SessionOutputs<'_>,
    name: &'static str,
    expected: [usize; 2],
) -> Result<&'a [T], NnError> {
    let output = outputs.get(name).ok_or(NnError::MissingOutput { name })?;
    let (shape, values) = output.try_extract_tensor::<T>()?;
    if **shape != expected.map(|dimension| dimension as i64) {
        return Err(NnError::OutputShape {
            name,
            expected,
            actual: shape.to_vec(),
        });
    }
    Ok(values)
}

fn run_inference<'a>(
    session: &'a mut Session,
    output_binding: &'a mut Option<(IoBinding, MemoryInfo<'static>)>,
    input: &[u8],
    batch: NonZeroUsize,
) -> Result<SessionOutputs<'a>, NnError> {
    let tensor = TensorRef::from_array_view(([batch.get(), INPUT_PLANES, 12, 12], input))?;
    if let Some((binding, memory)) = output_binding {
        binding.bind_input("input", &tensor)?;
        binding.clear_outputs();
        binding.bind_output_to_device("policy", memory)?;
        binding.bind_output_to_device("value", memory)?;
        binding.synchronize_inputs()?;
        let outputs = session.run_binding(binding)?;
        binding.synchronize_outputs()?;
        Ok(outputs)
    } else {
        Ok(session.run(ort::inputs!["input" => tensor])?)
    }
}

impl Evaluator for OnnxEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        let Some(batch) = self.begin_batch(queries.len(), logits, values)? else {
            return Ok(());
        };
        if self.input.is_empty() {
            self.input = allocate_input(self.max_batch)?;
        }
        if let Some(cache) = &mut self.output_cache {
            let input_rows = &mut self.input.as_chunks_mut::<INPUT_SIZE>().0[..batch.get()];
            let batch = cache.prepare(queries, input_rows);
            let session_outputs;
            let outputs = if let Some(batch) = batch {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "ONNXのバッチ推論処理だけを計時する"
                )]
                let infer_started = Instant::now();
                session_outputs = run_inference(
                    &mut self.session,
                    &mut self.output_binding,
                    input_rows[..batch.get()].as_flattened(),
                    batch,
                )?;
                let outputs =
                    PackedOutputs::from_session(&session_outputs, &self.policy_map, batch);
                #[expect(clippy::disallowed_methods, reason = "ONNXのバッチ推論時間を記録する")]
                let elapsed = infer_started.elapsed();
                self.last_inference_time = Some(elapsed);
                cache.inferred += batch.get() as u64;
                outputs?
            } else {
                PackedOutputs::EMPTY
            };
            return cache.collect(input_rows, &self.policy_map, outputs, logits, values);
        }
        let mut buffer = std::mem::take(&mut self.input);
        let result = encode_batch(queries, &mut buffer)
            .and_then(|input| self.evaluate_uncached(queries, input, batch, logits, values));
        self.input = buffer;
        result
    }

    fn evaluate_encoded(
        &mut self,
        queries: &[Query<'_>],
        input: &[u8],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        let batch = self.begin_batch(queries.len(), logits, values)?;
        validate_encoded_input_len(queries.len(), input.len())?;
        if self.output_cache.is_some() {
            return Err(NnError::EncodedInputWithOutputCache);
        }
        let Some(batch) = batch else {
            return Ok(());
        };
        self.evaluate_uncached(queries, input, batch, logits, values)
    }

    fn last_inference_time(&self) -> Option<Duration> {
        self.last_inference_time
    }
}

/// 形を検査済みの推論の出力。キャッシュのみで答える場合は行を持たない。
struct PackedOutputs<'a> {
    policy: &'a [f16],
    value: &'a [f32],
}

impl<'a> PackedOutputs<'a> {
    const EMPTY: Self = Self {
        policy: &[],
        value: &[],
    };

    fn from_session(
        outputs: &'a SessionOutputs<'_>,
        policy_map: &PolicyMap,
        batch: NonZeroUsize,
    ) -> Result<Self, NnError> {
        let n = batch.get();
        Ok(Self {
            policy: output_tensor(outputs, "policy", [n, policy_map.width()])?,
            value: output_tensor(outputs, "value", [n, 1])?,
        })
    }

    fn append_query(
        &self,
        index: usize,
        row: usize,
        policy_map: &PolicyMap,
        labels: impl IntoIterator<Item = usize>,
        logits: &mut Vec<f32>,
    ) -> Result<f32, NnError> {
        let value = self.value[row];
        if !value.is_finite() {
            return Err(NnError::NonFiniteOutput { query: index });
        }
        if !(0.0..=1.0).contains(&value) {
            return Err(NnError::ValueOutOfRange {
                query: index,
                value,
            });
        }
        let offset = row * policy_map.width();
        for label in labels {
            let packed = policy_map
                .packed_index(label)
                .ok_or(NnError::MissingPolicyLabel {
                    query: index,
                    label,
                })?;
            let logit = self.policy[offset + packed].to_f32();
            if !logit.is_finite() {
                return Err(NnError::NonFiniteOutput { query: index });
            }
            logits.push(logit);
        }
        Ok(value)
    }
}

/// 形を検査済みの出力から、依頼された合法手のlogitだけをf32へ変換し、価値とともに検査して取り出す。
fn collect_outputs(
    queries: &[Query<'_>],
    policy_map: &PolicyMap,
    outputs: PackedOutputs<'_>,
    logits: &mut Vec<f32>,
    values: &mut Vec<f32>,
) -> Result<(), NnError> {
    for (index, query) in queries.iter().enumerate() {
        let labels = query
            .moves
            .iter()
            .map(|&mv| policy_label(mv, query.position.side_to_move()));
        values.push(outputs.append_query(index, index, policy_map, labels, logits)?);
    }
    Ok(())
}

enum QueryOutput {
    Hit(CacheHit),
    Miss { hash: u64, row: usize },
}

struct PreparedQuery {
    labels_end: usize,
    output: QueryOutput,
}

struct CachedEvaluation {
    cache: OutputCache<[u8], usize>,
    labels: Vec<usize>,
    prepared: Vec<PreparedQuery>,
    row_by_hash: HashMap<u64, usize>,
    previous_with_hash: Vec<Option<usize>>,
    queries: u64,
    hits: u64,
    batch_duplicates: u64,
    inferred: u64,
}

impl CachedEvaluation {
    fn new(capacity_bytes: NonZeroUsize) -> Self {
        Self {
            cache: OutputCache::new(capacity_bytes),
            labels: Vec::new(),
            prepared: Vec::new(),
            row_by_hash: HashMap::new(),
            previous_with_hash: Vec::new(),
            queries: 0,
            hits: 0,
            batch_duplicates: 0,
            inferred: 0,
        }
    }

    /// 推論が必要な入力だけをバッファの先頭から連続した行に詰める。
    fn prepare(
        &mut self,
        queries: &[Query<'_>],
        input: &mut [[u8; INPUT_SIZE]],
    ) -> Option<NonZeroUsize> {
        self.labels.clear();
        self.prepared.clear();
        self.prepared.reserve(queries.len());
        self.row_by_hash.clear();
        self.previous_with_hash.clear();
        self.queries += queries.len() as u64;
        for query in queries {
            // 当たりや重複であれば、次の依頼で同じ空き行を上書きする。
            let (earlier, remaining) = input.split_at_mut(self.previous_with_hash.len());
            let encoded = &mut remaining[0];
            encode(query.position, encoded);
            let start = self.labels.len();
            self.labels.extend(
                query
                    .moves
                    .iter()
                    .map(|&mv| policy_label(mv, query.position.side_to_move())),
            );
            let input_hash = hash_input(encoded);
            let labels = &self.labels[start..];
            let hash = hash_key(input_hash, labels);
            let output = if let Some(hit) = self.cache.find(hash, encoded, labels) {
                self.hits += 1;
                QueryOutput::Hit(hit)
            } else {
                QueryOutput::Miss {
                    hash,
                    row: self.row_for_input(input_hash, earlier, encoded),
                }
            };
            self.prepared.push(PreparedQuery {
                labels_end: self.labels.len(),
                output,
            });
        }
        NonZeroUsize::new(self.previous_with_hash.len())
    }

    fn row_for_input(
        &mut self,
        hash: u64,
        earlier: &[[u8; INPUT_SIZE]],
        input: &[u8; INPUT_SIZE],
    ) -> usize {
        let new_row = earlier.len();
        match self.row_by_hash.entry(hash) {
            Entry::Vacant(entry) => {
                entry.insert(new_row);
                self.previous_with_hash.push(None);
            }
            Entry::Occupied(mut entry) => {
                let newest = *entry.get();
                let mut row = newest;
                loop {
                    if &earlier[row] == input {
                        self.batch_duplicates += 1;
                        return row;
                    }
                    let Some(previous) = self.previous_with_hash[row] else {
                        break;
                    };
                    row = previous;
                }
                entry.insert(new_row);
                self.previous_with_hash.push(Some(newest));
            }
        }
        new_row
    }

    fn collect(
        &mut self,
        input: &[[u8; INPUT_SIZE]],
        policy_map: &PolicyMap,
        outputs: PackedOutputs<'_>,
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        let mut start = 0;
        for (index, query) in self.prepared.iter().enumerate() {
            let value = match query.output {
                QueryOutput::Hit(hit) => {
                    let (cached_logits, value) = self.cache.output(hit);
                    logits.extend_from_slice(cached_logits);
                    value
                }
                QueryOutput::Miss { row, .. } => outputs.append_query(
                    index,
                    row,
                    policy_map,
                    self.labels[start..query.labels_end].iter().copied(),
                    logits,
                )?,
            };
            values.push(value);
            start = query.labels_end;
        }
        // 当たった値を使い、外れた値もすべて検査してから、項目を追加する。
        if !outputs.value.is_empty() {
            let mut start = 0;
            for (query, &value) in self.prepared.iter().zip(values.iter()) {
                let end = query.labels_end;
                if let QueryOutput::Miss { hash, row } = query.output {
                    self.cache.insert(
                        hash,
                        input[row].as_slice(),
                        &self.labels[start..end],
                        &logits[start..end],
                        value,
                    );
                }
                start = end;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::test_util::{position, sq};
    use minase_core::{Color, Move, PieceKind, Position};
    use ort::value::{Shape, SymbolicDimensions};

    // ortの契約: CUDAの機器番号は非負のi32とし、表せない番号は型付きエラーにする。
    #[test]
    fn device_ids_must_fit_ort_signed_integers() {
        for (input, expected) in [(0, 0), (3, 3), (i32::MAX as usize, i32::MAX)] {
            assert_eq!(ort_device_id(input).unwrap(), expected);
        }
        for invalid in [i32::MAX as usize + 1, usize::MAX] {
            assert!(matches!(
                ort_device_id(invalid),
                Err(NnError::InvalidDeviceId { device_id }) if device_id == invalid
            ));
        }
    }

    // [`Network`]の契約: バイト列を保持し、SHA-256の既知の値を返す。
    #[test]
    fn network_hash_matches_sha256_test_vector() {
        let network = Network::from_bytes(b"abc".to_vec());
        assert_eq!(network.bytes(), b"abc");
        assert_eq!(
            *network.sha256(),
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad,
            ]
        );
    }

    // [`Network::read`]の契約: 存在しないファイルではパスと元の入出力エラーを保持する。
    #[test]
    fn missing_network_preserves_read_error() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml/missing.onnx"
        ));
        let Err(NnError::ReadNetwork {
            path: actual,
            source,
        }) = Network::read(path)
        else {
            panic!("expected a network read error");
        };
        assert_eq!(actual, path);
        assert!(matches!(
            source.kind(),
            io::ErrorKind::NotADirectory | io::ErrorKind::NotFound
        ));
    }

    fn tensor_port(name: &str, shape: &[i64], ty: TensorElementType) -> (String, ValueType) {
        (
            name.to_owned(),
            ValueType::Tensor {
                ty,
                shape: Shape::new(shape.iter().copied()),
                dimension_symbols: SymbolicDimensions::empty(shape.len()),
            },
        )
    }

    // [`OnnxEvaluator::new`]の契約: 名前・入力u8・方策f16・価値f32・動的バッチ・固定幅を検査する。
    #[test]
    fn model_signature_requires_uint8_input_fp16_policy_fp32_value_and_dynamic_batches() {
        let input = tensor_port("input", &[-1, 159, 12, 12], TensorElementType::Uint8);
        let outputs = vec![
            tensor_port("value", &[-1, 1], TensorElementType::Float32),
            tensor_port("policy", &[-1, 3], TensorElementType::Float16),
        ];
        for width in [1, 3, 35856] {
            assert_eq!(
                validate_signature(
                    vec![input.clone()],
                    vec![
                        outputs[0].clone(),
                        tensor_port("policy", &[-1, width], TensorElementType::Float16),
                    ],
                )
                .unwrap(),
                width as usize
            );
        }
        let reject = |inputs: Vec<_>, outputs: Vec<_>| {
            let result = validate_signature(inputs.clone(), outputs.clone());
            assert!(
                matches!(&result, Err(NnError::ModelSignature { .. })),
                "inputs={inputs:?}, outputs={outputs:?}: {result:?}"
            );
            let Err(NnError::ModelSignature {
                expected,
                inputs: actual_inputs,
                outputs: actual_outputs,
            }) = result
            else {
                unreachable!();
            };
            assert_eq!(actual_inputs, inputs);
            assert_eq!(actual_outputs, outputs);
            let signature: String = expected.split_whitespace().collect();
            for requirement in [
                "inputu8[-1,159,12,12]",
                "policyf16[-1,width]",
                "valuef32[-1,1]",
                "fixedwidth",
                "width>0",
            ] {
                assert!(
                    signature.contains(requirement),
                    "{expected:?} does not describe {requirement}"
                );
            }
        };
        for inputs in [
            vec![],
            vec![input.clone(), input.clone()],
            vec![tensor_port(
                "other",
                &[-1, 159, 12, 12],
                TensorElementType::Uint8,
            )],
            vec![tensor_port(
                "input",
                &[7, 159, 12, 12],
                TensorElementType::Uint8,
            )],
            vec![tensor_port(
                "input",
                &[-1, -1, 12, 12],
                TensorElementType::Uint8,
            )],
            vec![tensor_port(
                "input",
                &[-1, 159, 12, 12],
                TensorElementType::Float16,
            )],
            vec![tensor_port(
                "input",
                &[-1, 159, 12, 12],
                TensorElementType::Float32,
            )],
        ] {
            reject(inputs, outputs.clone());
        }
        for invalid in [
            tensor_port("other", &[-1, 3], TensorElementType::Float16),
            tensor_port("policy", &[-1, 0], TensorElementType::Float16),
            tensor_port("policy", &[-1, -1], TensorElementType::Float16),
            tensor_port("policy", &[-1, -2], TensorElementType::Float16),
            tensor_port("policy", &[1, 3], TensorElementType::Float16),
            tensor_port("policy", &[-1], TensorElementType::Float16),
            tensor_port("policy", &[-1, 3, 1], TensorElementType::Float16),
            tensor_port("policy", &[-1, 3], TensorElementType::Float32),
        ] {
            reject(vec![input.clone()], vec![outputs[0].clone(), invalid]);
        }
        for invalid in [
            tensor_port("other", &[-1, 1], TensorElementType::Float32),
            tensor_port("value", &[-1, 2], TensorElementType::Float32),
            tensor_port("value", &[1, 1], TensorElementType::Float32),
            tensor_port("value", &[-1, 1], TensorElementType::Float16),
        ] {
            reject(vec![input.clone()], vec![invalid, outputs[1].clone()]);
        }
        reject(vec![input.clone()], vec![outputs[0].clone()]);
        let mut extra_output = outputs;
        extra_output.push(tensor_port("extra", &[-1, 1], TensorElementType::Float32));
        reject(vec![input], extra_output);
    }

    // [`Evaluator`]の契約: 依頼順・着手順に集め、未使用のlogitを検査せず、勝率0と1を受理する。
    #[test]
    fn gathers_only_requested_logits_in_query_order() {
        let black = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let white = position(Color::White, &[(sq(5, 5), Color::White, PieceKind::Rook)]);
        let moves = [
            Move {
                from: sq(5, 5),
                mid: None,
                to: sq(6, 5),
                promote: false,
            },
            Move {
                from: sq(5, 5),
                mid: None,
                to: sq(5, 6),
                promote: false,
            },
        ];
        let queries = [
            Query {
                position: &black,
                moves: &moves,
            },
            Query {
                position: &white,
                moves: &[],
            },
            Query {
                position: &white,
                moves: &moves[..1],
            },
        ];
        // 方策ラベルの仕様表: 南へ1歩は面0、東へ1歩は面22、後手から見た西へ1歩は面66。
        // 相対移動元は先手65、後手78なので、元のラベルは65、3233、9582である。
        let policy_map = PolicyMap::from_metadata(Some("0,65,3233,9582,35855"), 5).unwrap();
        let mut policy = vec![f16::NAN; 3 * 5];
        policy[1] = f16::from_f32(2.0);
        policy[2] = f16::from_f32(-3.0);
        policy[2 * 5 + 3] = f16::from_f32(4.0);
        let mut logits = Vec::new();
        let mut values = Vec::new();
        collect_outputs(
            &queries,
            &policy_map,
            PackedOutputs {
                policy: &policy,
                value: &[0.0, 0.5, 1.0],
            },
            &mut logits,
            &mut values,
        )
        .unwrap();
        assert_eq!(logits, [-3.0, 2.0, 4.0]);
        assert_eq!(values, [0.0, 0.5, 1.0]);
    }

    // メタデータの契約: 合法手が表にないときは、依頼番号と元のラベルを持つエラーを返す。
    #[test]
    fn rejects_requested_labels_missing_from_the_policy_map() {
        let position = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let moves = [Move {
            from: sq(5, 5),
            mid: None,
            to: sq(5, 6),
            promote: false,
        }];
        let queries = [
            Query {
                position: &position,
                moves: &[],
            },
            Query {
                position: &position,
                moves: &moves,
            },
        ];
        // 南へ1歩は面0、移動元の相対升は65。表の64と66の間に目的のラベルはない。
        let policy_map = PolicyMap::from_metadata(Some("64,66"), 2).unwrap();
        assert!(matches!(
            collect_outputs(
                &queries,
                &policy_map,
                PackedOutputs {
                    policy: &[f16::ZERO; 4],
                    value: &[0.5, 0.5],
                },
                &mut Vec::new(),
                &mut Vec::new(),
            ),
            Err(NnError::MissingPolicyLabel {
                query: 1,
                label: 65
            })
        ));
    }

    // [`Evaluator`]の契約: 合法手の非有限logit、非有限の価値、および範囲外の価値を区別して拒む。
    #[test]
    fn rejects_nonfinite_outputs_and_out_of_range_values() {
        let position = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let moves = [Move {
            from: sq(5, 5),
            mid: None,
            to: sq(5, 6),
            promote: false,
        }];
        let queries = [Query {
            position: &position,
            moves: &moves,
        }];
        // 南へ1歩の面0と相対升65から得るラベルを、幅1の出力に対応付ける。
        let policy_map = PolicyMap::from_metadata(Some("65"), 1).unwrap();
        let mut policy = [f16::ZERO];
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            policy[0] = f16::from_f32(invalid);
            assert!(matches!(
                collect_outputs(
                    &queries,
                    &policy_map,
                    PackedOutputs {
                        policy: &policy,
                        value: &[0.5],
                    },
                    &mut Vec::new(),
                    &mut Vec::new()
                ),
                Err(NnError::NonFiniteOutput { query: 0 })
            ));
            policy[0] = f16::ZERO;
            assert!(matches!(
                collect_outputs(
                    &queries,
                    &policy_map,
                    PackedOutputs {
                        policy: &policy,
                        value: &[invalid],
                    },
                    &mut Vec::new(),
                    &mut Vec::new()
                ),
                Err(NnError::NonFiniteOutput { query: 0 })
            ));
        }
        for invalid in [-0.01, 1.01] {
            assert!(matches!(
                collect_outputs(
                    &queries,
                    &policy_map,
                    PackedOutputs {
                        policy: &policy,
                        value: &[invalid],
                    },
                    &mut Vec::new(),
                    &mut Vec::new(),
                ),
                Err(NnError::ValueOutOfRange { query: 0, value }) if value == invalid
            ));
        }
    }

    // 先手の東はラベル3233、南はラベル65。表の昇順はこの依頼順と逆になる。
    fn rook_moves() -> [Move; 2] {
        [
            Move {
                from: sq(5, 5),
                mid: None,
                to: sq(6, 5),
                promote: false,
            },
            Move {
                from: sq(5, 5),
                mid: None,
                to: sq(5, 6),
                promote: false,
            },
        ]
    }

    fn evaluate_cached_with_outputs(
        cache: &mut CachedEvaluation,
        queries: &[Query<'_>],
        policy_map: &PolicyMap,
        expected_inputs: &[&Position],
        outputs: PackedOutputs<'_>,
    ) -> Result<(Vec<f32>, Vec<f32>), NnError> {
        let mut input = vec![[0; INPUT_SIZE]; queries.len()];
        let batch = cache.prepare(queries, &mut input);
        assert_eq!(batch, NonZeroUsize::new(expected_inputs.len()));
        assert_eq!(outputs.value.len(), expected_inputs.len());
        let mut expected = vec![0; INPUT_SIZE];
        for (index, (row, position)) in input.iter().zip(expected_inputs).enumerate() {
            super::super::encode(position, &mut expected);
            assert_eq!(row.as_slice(), expected.as_slice(), "inference row {index}");
        }
        let mut logits = Vec::new();
        let mut values = Vec::new();
        cache.collect(&input, policy_map, outputs, &mut logits, &mut values)?;
        Ok((logits, values))
    }

    #[test]
    fn different_label_lists_miss_without_overwriting_cached_outputs() {
        let position = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let moves = rook_moves();
        let east = || Query {
            position: &position,
            moves: &moves[..1],
        };
        let south = Query {
            position: &position,
            moves: &moves[1..],
        };
        let policy_map = PolicyMap::from_metadata(Some("65,3233"), 2).unwrap();
        let mut cache = CachedEvaluation::new(NonZeroUsize::new(128 * 1024).unwrap());
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &[east()],
            &policy_map,
            &[&position],
            PackedOutputs {
                policy: &[f16::NAN, f16::from_f32(3.0)],
                value: &[0.25],
            },
        )
        .unwrap();
        assert_eq!(logits, [3.0]);
        assert_eq!(values, [0.25]);

        let queries = [east(), south, east()];
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[&position],
            PackedOutputs {
                policy: &[f16::from_f32(-5.0), f16::NAN],
                value: &[0.75],
            },
        )
        .unwrap();
        assert_eq!(logits, [3.0, -5.0, 3.0]);
        assert_eq!(values, [0.25, 0.75, 0.25]);
        let cached = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[],
            PackedOutputs::EMPTY,
        )
        .unwrap();
        assert_eq!(cached, (logits, values));
    }

    #[test]
    fn batch_duplicates_share_one_row_and_preserve_request_order() {
        let position = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let moves = rook_moves();
        let reversed = [moves[1], moves[0]];
        let query = |moves| Query {
            position: &position,
            moves,
        };
        let queries = [&moves[..], &reversed, &moves, &moves[1..]].map(query);
        let policy_map = PolicyMap::from_metadata(Some("65,3233"), 2).unwrap();
        let mut cache = CachedEvaluation::new(NonZeroUsize::new(128 * 1024).unwrap());
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[&position],
            PackedOutputs {
                policy: &[f16::from_f32(-4.0), f16::from_f32(2.0)],
                value: &[0.5],
            },
        )
        .unwrap();
        assert_eq!(logits, [2.0, -4.0, -4.0, 2.0, 2.0, -4.0, -4.0]);
        assert_eq!(values, [0.5; 4]);
        let queries = [&moves[1..], &reversed, &moves, &moves].map(query);
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[],
            PackedOutputs {
                policy: &[],
                value: &[],
            },
        )
        .unwrap();
        assert_eq!(logits, [-4.0, -4.0, 2.0, 2.0, -4.0, 2.0, -4.0]);
        assert_eq!(values, [0.5; 4]);
    }

    #[test]
    fn distinct_inputs_get_separate_rows_despite_batch_duplicates() {
        let rook = (sq(5, 5), Color::Black, PieceKind::Rook);
        let first = position(Color::Black, &[rook]);
        let second = position(
            Color::Black,
            &[rook, (sq(2, 2), Color::Black, PieceKind::Pawn)],
        );
        let moves = rook_moves();
        let query = |position| Query {
            position,
            moves: &moves[..1],
        };
        let queries = [&first, &second, &first].map(query);
        let policy_map = PolicyMap::from_metadata(Some("3233"), 1).unwrap();
        let mut cache = CachedEvaluation::new(NonZeroUsize::new(128 * 1024).unwrap());
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[&first, &second],
            PackedOutputs {
                policy: &[f16::from_f32(2.0), f16::from_f32(-3.0)],
                value: &[0.25, 0.75],
            },
        )
        .unwrap();
        assert_eq!(logits, [2.0, -3.0, 2.0]);
        assert_eq!(values, [0.25, 0.75, 0.25]);
        let queries = [&second, &first, &second].map(query);
        let (logits, values) = evaluate_cached_with_outputs(
            &mut cache,
            &queries,
            &policy_map,
            &[],
            PackedOutputs {
                policy: &[],
                value: &[],
            },
        )
        .unwrap();
        assert_eq!(logits, [-3.0, 2.0, -3.0]);
        assert_eq!(values, [0.75, 0.25, 0.75]);
    }

    #[test]
    fn shared_rows_report_invalid_output_at_original_query_index() {
        let position = position(Color::Black, &[(sq(5, 5), Color::Black, PieceKind::Rook)]);
        let moves = rook_moves();
        let queries = [&moves[..1], &moves[1..]].map(|moves| Query {
            position: &position,
            moves,
        });
        let policy_map = PolicyMap::from_metadata(Some("3233"), 1).unwrap();
        let mut cache = CachedEvaluation::new(NonZeroUsize::new(128 * 1024).unwrap());
        assert!(matches!(
            evaluate_cached_with_outputs(
                &mut cache,
                &queries,
                &policy_map,
                &[&position],
                PackedOutputs {
                    policy: &[f16::ZERO],
                    value: &[0.5],
                },
            ),
            Err(NnError::MissingPolicyLabel {
                query: 1,
                label: 65
            })
        ));
    }

    // [`OnnxEvaluator::new`]の契約: 過大な外部指定でバッファ要素数が桁あふれしてもパニックしない。
    #[test]
    fn rejects_unrepresentable_input_buffer() {
        assert!(matches!(
            OnnxEvaluator::new(
                &Network::from_bytes(Vec::new()),
                &ExecutionProvider::Cpu,
                NonZeroUsize::new(usize::MAX).unwrap(),
            ),
            Err(NnError::InvalidMaxBatch { max: usize::MAX })
        ));
    }
}
