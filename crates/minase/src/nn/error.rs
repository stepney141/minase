use core::fmt;
use std::collections::TryReserveError;
use std::io;
use std::num::ParseIntError;
use std::path::PathBuf;

use super::tensorrt_cache::GpuQueryError;
use super::{INPUT_SIZE, POLICY_SIZE};

/// Error returned when loading a network, initializing ONNX Runtime, or evaluating a batch.
#[derive(Debug)]
pub enum NnError {
    /// The `ORT_DYLIB_PATH` environment variable is unset or empty.
    RuntimeLibraryPathUnset,
    /// Failed to resolve or inspect the configured ONNX Runtime shared library path.
    RuntimeLibraryPath {
        /// Configured shared library path.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// The configured ONNX Runtime library path does not point to a regular file.
    RuntimeLibraryNotFile {
        /// Configured shared library path.
        path: PathBuf,
    },
    /// Failed to dynamically load the ONNX Runtime shared library.
    RuntimeInitialization(ort::LoadDynamicError),
    /// The process-wide ONNX Runtime initialization mutex was poisoned by a prior panic.
    RuntimeInitializationPoisoned,
    /// Failed to read the ONNX network file from disk.
    ReadNetwork {
        /// Network file path.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// Failed to create the TensorRT engine cache directory.
    CreateCacheDir {
        /// Directory path that could not be created.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// The TensorRT engine cache directory path is not valid UTF-8.
    CachePathNotUtf8 {
        /// Non-UTF-8 cache directory path.
        path: PathBuf,
    },
    /// Failed to validate GPU environment variables or query GPU metadata.
    GpuQuery(GpuQueryError),
    /// The CUDA device index exceeds the `i32` range required by ONNX Runtime.
    InvalidDeviceId {
        /// Requested CUDA device index.
        device_id: usize,
    },
    /// Error returned by ONNX Runtime.
    Runtime(ort::Error),
    /// Model input or output names, element types, counts, or tensor shapes violate the contract.
    ModelSignature {
        /// Description of the expected input and output signature (`-1` denotes the dynamic batch
        /// dimension).
        expected: &'static str,
        /// Actual model input names and value types, including tensor shapes.
        inputs: Vec<(String, ort::value::ValueType)>,
        /// Actual model output names and value types, including tensor shapes.
        outputs: Vec<(String, ort::value::ValueType)>,
    },
    /// Model custom metadata does not contain a `policy_labels` entry.
    MissingPolicyLabels,
    /// The `policy_labels` metadata table contains no entries.
    EmptyPolicyLabels,
    /// An entry in `policy_labels` cannot be parsed as a base-10 non-negative integer.
    InvalidPolicyLabel {
        /// Zero-based index within `policy_labels`.
        index: usize,
        /// Raw entry string that failed to parse.
        value: String,
        /// Underlying integer parse error.
        source: ParseIntError,
    },
    /// Entries in `policy_labels` are not strictly ascending.
    PolicyLabelsNotAscending {
        /// Zero-based index of the out-of-order entry.
        index: usize,
        /// Preceding label value.
        previous: usize,
        /// Label value that is not greater than `previous`.
        label: usize,
    },
    /// A label in `policy_labels` is greater than or equal to [`POLICY_SIZE`].
    PolicyLabelOutOfRange {
        /// Zero-based index within `policy_labels`.
        index: usize,
        /// Out-of-range label value.
        label: usize,
    },
    /// The number of entries in `policy_labels` does not match the model's policy output width.
    PolicyLabelCount {
        /// Policy output width declared by the model signature.
        expected: usize,
        /// Number of labels present in `policy_labels`.
        actual: usize,
    },
    /// Computing the input buffer length for the requested maximum batch size overflowed `usize`.
    InvalidMaxBatch {
        /// Requested maximum batch size.
        max: usize,
    },
    /// Failed to allocate the reusable input buffer for the requested maximum batch size.
    AllocateInput {
        /// Requested maximum batch size.
        max: usize,
        /// Underlying allocation error.
        source: TryReserveError,
    },
    /// The number of queries in a batch exceeds the evaluator's configured maximum batch size.
    BatchTooLarge {
        /// Number of queries submitted.
        len: usize,
        /// Configured maximum batch size.
        max: usize,
    },
    /// The encoded input does not contain exactly one [`INPUT_SIZE`]-byte row per query.
    EncodedInputLength {
        /// Number of queries submitted.
        queries: usize,
        /// Number of input bytes supplied.
        bytes: usize,
    },
    /// Caller-encoded input cannot be used when the evaluator's output cache is enabled.
    EncodedInputWithOutputCache,
    /// A required output tensor was absent from the ONNX Runtime session outputs.
    MissingOutput {
        /// Name of the missing output tensor.
        name: &'static str,
    },
    /// An output tensor's shape did not match the requested batch size.
    OutputShape {
        /// Name of the output tensor.
        name: &'static str,
        /// Expected two-dimensional tensor shape.
        expected: [usize; 2],
        /// Actual tensor shape returned by the runtime.
        actual: Vec<i64>,
    },
    /// A requested legal move's policy label is missing from the model's `policy_labels` table.
    MissingPolicyLabel {
        /// Zero-based index of the query within the batch.
        query: usize,
        /// Unpacked policy label produced by [`policy_label`](super::policy_label).
        label: usize,
    },
    /// A requested legal move's policy logit or the predicted value was `NaN` or infinite.
    NonFiniteOutput {
        /// Zero-based index of the query within the batch.
        query: usize,
    },
    /// The predicted side-to-move win probability fell outside `[0.0, 1.0]`.
    ValueOutOfRange {
        /// Zero-based index of the query within the batch.
        query: usize,
        /// Out-of-range value returned by the model.
        value: f32,
    },
}

impl fmt::Display for NnError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RuntimeLibraryPathUnset => {
                formatter.write_str("ORT_DYLIB_PATH is unset or empty")
            }
            Self::RuntimeLibraryPath { path, source } => write!(
                formatter,
                "cannot resolve runtime library {}: {source}",
                path.display()
            ),
            Self::RuntimeLibraryNotFile { path } => {
                write!(
                    formatter,
                    "runtime library is not a file: {}",
                    path.display()
                )
            }
            Self::RuntimeInitialization(source) => {
                write!(formatter, "cannot initialize ONNX Runtime: {source}")
            }
            Self::RuntimeInitializationPoisoned => {
                formatter.write_str("ONNX Runtime initialization lock is poisoned")
            }
            Self::ReadNetwork { path, source } => {
                write!(
                    formatter,
                    "cannot read network {}: {source}",
                    path.display()
                )
            }
            Self::CreateCacheDir { path, source } => write!(
                formatter,
                "cannot create cache directory {}: {source}",
                path.display()
            ),
            Self::CachePathNotUtf8 { path } => {
                write!(formatter, "cache path is not UTF-8: {}", path.display())
            }
            Self::GpuQuery(source) => write!(formatter, "cannot query GPU: {source}"),
            Self::InvalidDeviceId { device_id } => {
                write!(
                    formatter,
                    "CUDA device ID exceeds the i32 range: {device_id}"
                )
            }
            Self::Runtime(source) => write!(formatter, "ONNX Runtime error: {source}"),
            Self::ModelSignature {
                expected,
                inputs,
                outputs,
            } => write!(
                formatter,
                "invalid model signature: expected {expected}; got inputs {inputs:?}, outputs {outputs:?}"
            ),
            Self::MissingPolicyLabels => formatter.write_str("missing policy_labels metadata"),
            Self::EmptyPolicyLabels => formatter.write_str("policy_labels must not be empty"),
            Self::InvalidPolicyLabel {
                index,
                value,
                source,
            } => write!(
                formatter,
                "invalid policy_labels entry {index} ({value:?}): {source}"
            ),
            Self::PolicyLabelsNotAscending {
                index,
                previous,
                label,
            } => write!(
                formatter,
                "policy_labels entry {index} ({label}) is not greater than {previous}"
            ),
            Self::PolicyLabelOutOfRange { index, label } => write!(
                formatter,
                "policy_labels entry {index} ({label}) is outside 0..{POLICY_SIZE}"
            ),
            Self::PolicyLabelCount { expected, actual } => write!(
                formatter,
                "policy_labels count {actual} differs from policy output width {expected}"
            ),
            Self::InvalidMaxBatch { max } => write!(formatter, "maximum batch is too large: {max}"),
            Self::AllocateInput { max, source } => {
                write!(formatter, "cannot allocate input for batch {max}: {source}")
            }
            Self::BatchTooLarge { len, max } => {
                write!(formatter, "batch size {len} exceeds maximum {max}")
            }
            Self::EncodedInputLength { queries, bytes } => write!(
                formatter,
                "encoded input has {bytes} bytes; expected {queries} rows of {INPUT_SIZE} bytes"
            ),
            Self::EncodedInputWithOutputCache => formatter
                .write_str("encoded input cannot be used with the evaluator's output cache"),
            Self::MissingOutput { name } => write!(formatter, "missing output: {name}"),
            Self::OutputShape {
                name,
                expected,
                actual,
            } => write!(
                formatter,
                "invalid {name} shape: expected {expected:?}, got {actual:?}"
            ),
            Self::MissingPolicyLabel { query, label } => write!(
                formatter,
                "policy label {label} for query {query} is missing from policy_labels"
            ),
            Self::NonFiniteOutput { query } => {
                write!(formatter, "non-finite output for query {query}")
            }
            Self::ValueOutOfRange { query, value } => {
                write!(
                    formatter,
                    "value {value} is outside [0, 1] for query {query}"
                )
            }
        }
    }
}

impl std::error::Error for NnError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::RuntimeLibraryPath { source, .. }
            | Self::ReadNetwork { source, .. }
            | Self::CreateCacheDir { source, .. } => Some(source),
            Self::RuntimeInitialization(source) => Some(source),
            Self::GpuQuery(source) => Some(source),
            Self::Runtime(source) => Some(source),
            Self::InvalidPolicyLabel { source, .. } => Some(source),
            Self::AllocateInput { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<ort::Error> for NnError {
    fn from(source: ort::Error) -> Self {
        Self::Runtime(source)
    }
}

impl From<GpuQueryError> for NnError {
    fn from(source: GpuQueryError) -> Self {
        Self::GpuQuery(source)
    }
}
