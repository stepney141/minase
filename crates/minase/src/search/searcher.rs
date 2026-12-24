//! 探索方式の選択、オプション、および対局内で持ち越す状態。

use core::{fmt, num::NonZeroUsize};

#[cfg(feature = "native")]
use super::mcts;
use super::{
    SearchHandle, SearchLimits, SearchSnapshot, TranspositionTable, TranspositionTableError,
    alphabeta,
};
use crate::eval::search::PreparedEvaluation;

/// Selected search algorithm together with its persistent per-game state.
pub enum Searcher {
    /// Alpha-beta search engine.
    AlphaBeta(alphabeta::Engine),
    /// Policy-value Monte Carlo tree search engine.
    #[cfg(feature = "native")]
    Mcts(mcts::Engine),
}

/// Protocol-independent option declaration exposed by a [`Searcher`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SearchOption {
    /// Canonical option name.
    pub name: &'static str,
    /// Value type, default, and accepted range or choices.
    pub kind: SearchOptionKind,
}

/// Type and domain of a [`SearchOption`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SearchOptionKind {
    /// Boolean flag option.
    Check {
        /// Default value.
        default: bool,
    },
    /// Bounded non-negative integer option.
    Spin {
        /// Default value.
        default: usize,
        /// Inclusive lower bound.
        min: usize,
        /// Inclusive upper bound.
        max: usize,
    },
    /// Free-form string option.
    String {
        /// Default value (may be empty).
        default: String,
    },
    /// Case-insensitive enumerated choice option.
    Combo {
        /// Default choice.
        default: &'static str,
        /// Allowed choices in declaration order.
        choices: &'static [&'static str],
    },
}

/// Parsed value for a [`SearchOption`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SearchOptionValue {
    /// Boolean option value.
    Check(bool),
    /// Integer option value.
    Spin(usize),
    /// String option value.
    String(String),
    /// Enumerated choice value.
    Combo(String),
}

impl fmt::Display for SearchOptionValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Check(value) => value.fmt(formatter),
            Self::Spin(value) => value.fmt(formatter),
            Self::String(value) | Self::Combo(value) => value.fmt(formatter),
        }
    }
}

impl SearchOption {
    /// プロトコルを通さない設定も、宣言された種類と範囲で検査する。
    pub(super) fn validate(&self, value: &SearchOptionValue) -> Result<(), SetOptionError> {
        match (&self.kind, value) {
            (SearchOptionKind::Check { .. }, SearchOptionValue::Check(_)) => {}
            (SearchOptionKind::Spin { min, max, .. }, SearchOptionValue::Spin(value)) => {
                if !(min..=max).contains(&value) {
                    return Err(SetOptionError::OutOfRange {
                        name: self.name,
                        value: *value,
                        min: *min,
                        max: *max,
                    });
                }
            }
            (SearchOptionKind::String { .. }, SearchOptionValue::String(_)) => {}
            (SearchOptionKind::Combo { choices, .. }, SearchOptionValue::Combo(value))
                if choices
                    .iter()
                    .any(|choice| choice.eq_ignore_ascii_case(value)) => {}
            _ => {
                return Err(SetOptionError::InvalidValue {
                    name: self.name,
                    value: value.to_string(),
                });
            }
        }
        Ok(())
    }
}

/// Reasons why [`Searcher::set_option`] failed to apply an option.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetOptionError {
    /// Protocol input could not be parsed as a boolean.
    InvalidCheckValue {
        /// Canonical option name.
        name: &'static str,
        /// Rejected input string.
        value: String,
    },
    /// The active search algorithm does not declare an option with this name.
    UnknownOption {
        /// Unknown option name supplied by the caller.
        name: String,
    },
    /// Integer option value fell outside its declared inclusive range.
    OutOfRange {
        /// Canonical option name.
        name: &'static str,
        /// Rejected integer value.
        value: usize,
        /// Inclusive lower bound.
        min: usize,
        /// Inclusive upper bound.
        max: usize,
    },
    /// Option value kind or combo choice did not match the declaration.
    InvalidValue {
        /// Canonical option name.
        name: &'static str,
        /// Formatted rejected value.
        value: String,
    },
    /// Allocating or resizing the transposition table failed.
    TranspositionTable(TranspositionTableError),
}

impl fmt::Display for SetOptionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCheckValue { name, .. } => {
                write!(formatter, "{name} must be true or false")
            }
            Self::UnknownOption { name } => write!(formatter, "unknown search option {name}"),
            Self::OutOfRange { name, min, max, .. } => {
                write!(formatter, "{name} must be an integer from {min} to {max}")
            }
            Self::InvalidValue { name, value } => {
                write!(formatter, "invalid {name} value '{value}'")
            }
            Self::TranspositionTable(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SetOptionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TranspositionTable(error) => Some(error),
            Self::InvalidCheckValue { .. }
            | Self::UnknownOption { .. }
            | Self::OutOfRange { .. }
            | Self::InvalidValue { .. } => None,
        }
    }
}

/// Reasons why [`Searcher::prepare`] failed to initialize evaluation resources.
#[derive(Debug)]
pub enum PrepareError {
    /// Required `EvalFile` option was not set for alpha-beta search.
    MissingEvalFile,
    /// Reading or decoding the NNUE file failed.
    Nnue(crate::eval::nnue::NetworkFileError),
    /// Allocating the transposition table with the host-configured default size failed.
    TranspositionTable(TranspositionTableError),
    /// Required `NnCpPerLogit` win-probability scale option was not set for PV-MCTS.
    #[cfg(feature = "native")]
    MissingScale,
    /// `NnCpPerLogit` could not be parsed as a finite positive number.
    #[cfg(feature = "native")]
    InvalidScale(String),
    /// Required `NnModel` path option was not set for PV-MCTS.
    #[cfg(feature = "native")]
    MissingModel,
    /// `NnCacheDir` was empty when the `tensorrt` execution provider was selected.
    #[cfg(feature = "native")]
    MissingCacheDir,
    /// Loading the neural-network model or creating an inference session failed.
    #[cfg(feature = "native")]
    Network(crate::nn::NnError),
}

impl fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEvalFile => formatter.write_str("required option EvalFile is not set"),
            Self::Nnue(error) => error.fmt(formatter),
            Self::TranspositionTable(error) => error.fmt(formatter),
            #[cfg(feature = "native")]
            Self::MissingScale => formatter.write_str("required option NnCpPerLogit is not set"),
            #[cfg(feature = "native")]
            Self::InvalidScale(value) => write!(
                formatter,
                "NnCpPerLogit must be a positive finite number: '{value}'"
            ),
            #[cfg(feature = "native")]
            Self::MissingModel => formatter.write_str("required option NnModel is not set"),
            #[cfg(feature = "native")]
            Self::MissingCacheDir => {
                formatter.write_str("NnCacheDir must be set for NnBackend tensorrt")
            }
            #[cfg(feature = "native")]
            Self::Network(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PrepareError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingEvalFile => None,
            #[cfg(feature = "native")]
            Self::MissingModel
            | Self::MissingCacheDir
            | Self::MissingScale
            | Self::InvalidScale(_) => None,
            Self::Nnue(error) => Some(error),
            Self::TranspositionTable(error) => Some(error),
            #[cfg(feature = "native")]
            Self::Network(error) => Some(error),
        }
    }
}

/// Reasons why [`Searcher::start`] could not launch a search.
#[derive(Clone, Debug)]
pub enum StartError {
    /// The NNUE network does not support the root position's royal piece configuration.
    UnsupportedRoot(crate::eval::nnue::input::AnchorError),
    /// Evaluation resources have not been prepared via [`Searcher::prepare`].
    NotPrepared,
    /// PV-MCTS rejected the search inputs or configuration.
    #[cfg(feature = "native")]
    Mcts(mcts::Error),
    /// Allocating the transposition table failed.
    TranspositionTable(TranspositionTableError),
    /// Starting a single-threaded search on the caller's thread failed.
    CurrentThreadSearch(super::SearchError),
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedRoot(error) => error.fmt(formatter),
            Self::NotPrepared => formatter.write_str("go requires isready"),
            #[cfg(feature = "native")]
            Self::Mcts(error) => error.fmt(formatter),
            Self::TranspositionTable(error) => error.fmt(formatter),
            Self::CurrentThreadSearch(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::UnsupportedRoot(error) => Some(error),
            Self::NotPrepared => None,
            #[cfg(feature = "native")]
            Self::Mcts(error) => Some(error),
            Self::TranspositionTable(error) => Some(error),
            Self::CurrentThreadSearch(error) => Some(error),
        }
    }
}

/// Failed search launch carrying both the untouched [`Searcher`] and the [`StartError`].
pub struct StartFailure {
    /// Searcher restored to its pre-start state.
    pub searcher: Searcher,
    /// Reason the search could not be started.
    pub error: StartError,
}

impl fmt::Debug for StartFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StartFailure")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for StartFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(formatter)
    }
}

impl std::error::Error for StartFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl Searcher {
    /// Creates an alpha-beta searcher with [`super::DEFAULT_THREADS`] workers configured,
    /// without loading an evaluation network or allocating search tables.
    pub fn alpha_beta() -> Self {
        Self::AlphaBeta(alphabeta::Engine::new())
    }

    /// Creates a PV-MCTS searcher with no model or win-probability scale configured yet.
    ///
    /// Configure `NnModel` and `NnCpPerLogit` with [`Self::set_option`], then call
    /// [`Self::prepare`] before starting a search.
    #[cfg(feature = "native")]
    pub fn mcts() -> Self {
        Self::Mcts(mcts::Engine::new())
    }

    /// Returns the options declared by the active search algorithm, in declaration order.
    pub fn options(&self) -> Vec<SearchOption> {
        match self {
            Self::AlphaBeta(engine) => engine.options(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.options(),
        }
    }

    /// Applies an option by its exact canonical name.
    ///
    /// Case-insensitive name matching and string parsing are handled by the protocol layer; value
    /// types and bounds are also validated here.
    ///
    /// # Errors
    ///
    /// Returns [`SetOptionError`] without modifying searcher state if `name` is unknown, `value`
    /// has the wrong type, choice, or range, or allocating a resized transposition table fails.
    pub fn set_option(
        &mut self,
        name: &str,
        value: SearchOptionValue,
    ) -> Result<(), SetOptionError> {
        match self {
            Self::AlphaBeta(engine) => engine.set_option(name, value),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.set_option(name, value),
        }
    }

    /// Returns the configured number of search worker threads.
    pub fn threads(&self) -> NonZeroUsize {
        match self {
            Self::AlphaBeta(engine) => engine.threads,
            #[cfg(feature = "native")]
            Self::Mcts(_) => super::DEFAULT_THREADS,
        }
    }

    /// Clears per-game search state (transposition table, history tables, or retained MCTS tree).
    pub fn clear(&mut self) {
        match self {
            Self::AlphaBeta(engine) => engine.clear(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.clear(),
        }
    }

    /// Prepares evaluation resources and tables required before searching.
    ///
    /// For alpha-beta search, loads `EvalFile` unless a host-supplied evaluation source is
    /// already attached, and allocates any missing history and transposition tables.
    /// In `EvalFile` mode, a transposition-table allocation failure is deferred and retried
    /// on the next [`Self::start`]. For PV-MCTS, validates `NnModel` and `NnCpPerLogit` and
    /// initializes the neural-network evaluator.
    ///
    /// # Errors
    ///
    /// Returns [`PrepareError`] if a required option is missing or invalid, loading or decoding
    /// the network fails, creating an inference session fails, or allocating a host-configured
    /// transposition table fails.
    pub fn prepare(&mut self) -> Result<(), PrepareError> {
        match self {
            Self::AlphaBeta(engine) => engine.prepare(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.prepare(),
        }
    }

    /// Returns whether evaluation and any tables required by preparation are available.
    ///
    /// This can be false after changing evaluation options, when alpha-beta table allocation
    /// was deferred, or after a USI mate request released the alpha-beta table. It does not track
    /// a protocol's `isready` handshake.
    pub fn is_prepared(&self) -> bool {
        match self {
            Self::AlphaBeta(engine) => {
                engine.evaluation.is_some() && engine.transposition_table.is_some()
            }
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.is_prepared(),
        }
    }

    pub(crate) fn is_evaluation_prepared(&self) -> bool {
        match self {
            Self::AlphaBeta(engine) => engine.evaluation.is_some(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.is_prepared(),
        }
    }

    pub(crate) fn release_transposition_table_for_mate(&mut self) {
        match self {
            Self::AlphaBeta(engine) => engine.release_transposition_table(),
            #[cfg(feature = "native")]
            Self::Mcts(_) => {}
        }
    }

    /// Returns the last accepted `USI_Hash` size in MiB, or the configured default before
    /// any change. This is the requested size, not the rounded storage capacity.
    pub fn hash_size_mib(&self) -> usize {
        match self {
            Self::AlphaBeta(engine) => engine.hash_size_mib,
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.hash_size_mib(),
        }
    }

    pub(crate) fn not_prepared_error(&self) -> StartError {
        match self {
            Self::AlphaBeta(_) => StartError::NotPrepared,
            #[cfg(feature = "native")]
            Self::Mcts(_) => StartError::Mcts(mcts::Error::MissingEvaluator),
        }
    }

    /// Returns the SHA-256 digest of the loaded network file, or `None` if no network file is
    /// loaded (including when using an embedded PST+FM evaluator).
    pub fn network_sha256(&self) -> Option<&[u8; 32]> {
        match self {
            Self::AlphaBeta(engine) => engine
                .evaluation
                .as_ref()
                .and_then(PreparedEvaluation::network_file)
                .map(|file| file.sha256()),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.network_sha256(),
        }
    }

    /// Borrows the prepared NNUE [`crate::eval::nnue::Network`] for diagnostics.
    ///
    /// Returns `None` if not prepared, if using PV-MCTS, or if using an embedded PST+FM
    /// evaluator.
    pub fn network(&self) -> Option<&std::sync::Arc<crate::eval::nnue::Network>> {
        match self {
            Self::AlphaBeta(engine) => engine
                .evaluation
                .as_ref()
                .and_then(PreparedEvaluation::network_file)
                .map(|file| file.network()),
            #[cfg(feature = "native")]
            Self::Mcts(_) => None,
        }
    }

    #[cfg(feature = "embedded-pst-search")]
    pub(crate) fn uses_embedded_pst_fm(&self) -> bool {
        match self {
            Self::AlphaBeta(engine) => {
                matches!(
                    engine.evaluation,
                    Some(PreparedEvaluation::EmbeddedPstFm(_))
                )
            }
            #[cfg(feature = "native")]
            Self::Mcts(_) => false,
        }
    }

    /// Evaluates a slice of [`crate::nn::Query`] positions with the prepared PV-MCTS evaluator.
    ///
    /// Queries are processed in batches of `NnBatchSize`. Raw policy logits are concatenated into
    /// `logits` in query order, and side-to-move win probabilities (one per query) are written to
    /// `values`. Both output buffers are cleared before inference; their contents are unspecified
    /// if an error is returned. Search tree state is not modified. Callers must pass legal moves
    /// under the active rules for each query.
    ///
    /// # Errors
    ///
    /// Returns [`super::EvaluationError::UnsupportedSearch`] for alpha-beta searchers,
    /// [`super::EvaluationError::NotPrepared`] if [`Self::prepare`] has not been called, or
    /// [`super::EvaluationError::Inference`] if evaluation or output validation fails.
    #[cfg(feature = "native")]
    pub fn evaluate(
        &mut self,
        queries: &[crate::nn::Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), super::EvaluationError> {
        logits.clear();
        values.clear();
        match self {
            Self::AlphaBeta(_) => Err(super::EvaluationError::UnsupportedSearch),
            Self::Mcts(engine) => engine.evaluate(queries, logits, values),
        }
    }

    /// Borrows the allocated [`TranspositionTable`] for diagnostics, or `None` if unallocated or
    /// using PV-MCTS.
    pub fn transposition_table(&self) -> Option<&TranspositionTable> {
        match self {
            Self::AlphaBeta(engine) => engine.transposition_table.as_ref(),
            #[cfg(feature = "native")]
            Self::Mcts(_) => None,
        }
    }

    /// Moves this searcher onto a background thread and starts searching `snapshot` under
    /// `limits`.
    ///
    /// When `ponder` is `true`, time limits remain inactive until [`SearchHandle::ponderhit`] is
    /// called. To replace an active search, stop and reclaim the previous [`SearchHandle`] via
    /// [`SearchHandle::join`] before starting a new one, and filter late events with
    /// [`super::SearchEvent::search_id`]. If a worker panics or PV-MCTS inference fails, no
    /// [`super::SearchEvent::Finished`] event is emitted and [`SearchHandle::join`] returns the
    /// underlying error.
    ///
    /// # Errors
    ///
    /// Returns [`StartFailure`] containing the untouched searcher and the [`StartError`] if
    /// validation fails (for alpha-beta: prepared network, root royal-piece support, and
    /// transposition table allocation; for PV-MCTS: prepared evaluator, unsupported depth limits,
    /// and tree/configuration validation).
    #[expect(
        clippy::result_large_err,
        reason = "再試行に必要な探索状態を所有権ごと返す。"
    )]
    pub fn start(
        self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
    ) -> Result<SearchHandle, StartFailure> {
        match self {
            Self::AlphaBeta(engine) => engine.start(snapshot, limits, search_id, ponder),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.start(snapshot, limits, search_id, ponder),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn alpha_beta_hash_size_reports_the_request_not_the_rounded_capacity() {
        let mut searcher = Searcher::alpha_beta();
        assert_eq!(searcher.hash_size_mib(), 256);
        assert!(!searcher.is_prepared());
        searcher
            .set_option("USI_Hash", SearchOptionValue::Spin(3))
            .unwrap();
        assert_eq!(searcher.hash_size_mib(), 3);
        assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 2);
        assert_eq!(
            searcher.set_option("USI_Hash", SearchOptionValue::Spin(0)),
            Err(SetOptionError::OutOfRange {
                name: "USI_Hash",
                value: 0,
                min: 1,
                max: 65_536,
            })
        );
        assert_eq!(searcher.hash_size_mib(), 3);
    }

    #[cfg(feature = "native")]
    #[test]
    fn mcts_hash_size_reports_the_accepted_request() {
        let mut searcher = Searcher::mcts();
        assert_eq!(searcher.hash_size_mib(), 256);
        assert!(!searcher.is_prepared());
        searcher
            .set_option("USI_Hash", SearchOptionValue::Spin(3))
            .unwrap();
        assert_eq!(searcher.hash_size_mib(), 3);
        assert_eq!(
            searcher.set_option("USI_Hash", SearchOptionValue::Spin(0)),
            Err(SetOptionError::OutOfRange {
                name: "USI_Hash",
                value: 0,
                min: 1,
                max: 65_536,
            })
        );
        assert_eq!(searcher.hash_size_mib(), 3);
    }

    #[test]
    fn threads_declaration_accepts_exact_bounds() {
        let searcher = Searcher::alpha_beta();
        let options = searcher.options();
        let [hash, threads, eval_file] = options.as_slice() else {
            panic!("expected USI_Hash, Threads, EvalFile in declaration order");
        };
        assert_eq!(hash.name, "USI_Hash");
        assert_eq!(threads.name, "Threads");
        assert_eq!(eval_file.name, "EvalFile");
        assert_eq!(
            threads.kind,
            SearchOptionKind::Spin {
                default: 1,
                min: 1,
                max: 256
            }
        );
        for value in [1, 256] {
            assert_eq!(threads.validate(&SearchOptionValue::Spin(value)), Ok(()));
        }
        for value in [0, 257] {
            assert_eq!(
                threads.validate(&SearchOptionValue::Spin(value)),
                Err(SetOptionError::OutOfRange {
                    name: "Threads",
                    value,
                    min: 1,
                    max: 256
                })
            );
        }
        assert!(searcher.network().is_none());
        assert!(searcher.transposition_table().is_none());
        assert!(!searcher.has_histories_for_test());
    }

    #[test]
    fn declared_options_distinguish_wrong_type_from_out_of_range() {
        let searcher = Searcher::alpha_beta();
        let options = searcher.options();
        let hash = options
            .iter()
            .find(|option| option.name == "USI_Hash")
            .unwrap();
        assert_eq!(
            hash.kind,
            SearchOptionKind::Spin {
                default: 256,
                min: 1,
                max: 65_536
            }
        );
        for value in [1, 65_536] {
            assert_eq!(
                hash.validate(&SearchOptionValue::Spin(value)),
                Ok(()),
                "USI_Hash={value}"
            );
        }
        for value in [0, 65_537] {
            assert_eq!(
                hash.validate(&SearchOptionValue::Spin(value)),
                Err(SetOptionError::OutOfRange {
                    name: "USI_Hash",
                    value,
                    min: 1,
                    max: 65_536
                }),
            );
        }
        let threads = options
            .iter()
            .find(|option| option.name == "Threads")
            .unwrap();
        assert_eq!(
            threads.validate(&SearchOptionValue::String("1".to_owned())),
            Err(SetOptionError::InvalidValue {
                name: "Threads",
                value: "1".to_owned()
            }),
        );
    }

    #[test]
    fn undeclared_option_preserves_the_supplied_name() {
        let mut searcher = Searcher::alpha_beta();
        assert_eq!(
            searcher.set_option("Unknown", SearchOptionValue::Spin(1)),
            Err(SetOptionError::UnknownOption {
                name: "Unknown".to_owned()
            }),
        );
        assert!(searcher.network().is_none());
        assert!(searcher.transposition_table().is_none());
        assert!(!searcher.has_histories_for_test());
    }

    #[cfg(feature = "native")]
    #[test]
    fn alpha_beta_inference_is_unsupported_even_for_empty_queries() {
        use crate::nn::Query;
        use crate::search::EvaluationError;

        let mut searcher = Searcher::alpha_beta();
        let position = minase_core::Position::initial();
        let nonempty = [Query {
            position: &position,
            moves: &[],
        }];
        for queries in [&[][..], nonempty.as_slice()] {
            assert!(matches!(
                searcher.evaluate(queries, &mut Vec::new(), &mut Vec::new()),
                Err(EvaluationError::UnsupportedSearch)
            ));
        }
    }

    // メモリ確保の失敗は文字列へ失わず、従来の表示と元のエラー型を保持する。
    #[test]
    fn search_boundary_errors_preserve_allocation_causes_and_messages() {
        let cause = TranspositionTableError::AllocationFailed;
        let option_error = SetOptionError::TranspositionTable(cause);
        assert_eq!(option_error.to_string(), cause.to_string());
        assert_eq!(
            option_error
                .source()
                .unwrap()
                .downcast_ref::<TranspositionTableError>(),
            Some(&cause)
        );
        let start_error = StartError::TranspositionTable(cause);
        assert_eq!(start_error.to_string(), cause.to_string());
        assert_eq!(
            start_error
                .source()
                .unwrap()
                .downcast_ref::<TranspositionTableError>(),
            Some(&cause)
        );
    }

    #[test]
    fn rejected_alpha_beta_setting_keeps_previous_value_and_history() {
        use crate::search::history_test_support::{
            TT_SENTINEL, history_samples, seed_histories, seed_tt, tt_sample,
        };

        let mut searcher = Searcher::alpha_beta();
        searcher
            .set_option("Threads", SearchOptionValue::Spin(2))
            .unwrap();
        searcher
            .set_option("USI_Hash", SearchOptionValue::Spin(1))
            .unwrap();
        searcher
            .set_option(
                "EvalFile",
                SearchOptionValue::String(
                    concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin").to_owned(),
                ),
            )
            .unwrap();
        searcher.prepare().unwrap();
        let before = seed_histories(searcher.histories_mut_for_test());
        seed_tt(&searcher);
        let network_id = *searcher.network_sha256().expect("the searcher is prepared");
        assert_eq!(
            searcher.set_option("Threads", SearchOptionValue::Spin(0)),
            Err(SetOptionError::OutOfRange {
                name: "Threads",
                value: 0,
                min: 1,
                max: 256,
            })
        );
        assert_eq!(searcher.threads().get(), 2);
        assert!(searcher.is_prepared());
        assert_eq!(searcher.network_sha256(), Some(&network_id));
        assert_eq!(searcher.hash_size_mib(), 1);
        assert_eq!(tt_sample(&searcher), Some(TT_SENTINEL));
        assert_eq!(history_samples(searcher.histories_for_test()), before);
    }

    #[cfg(feature = "native")]
    #[test]
    fn mcts_options_reject_wrong_value_kinds_without_panicking() {
        let mut searcher = Searcher::mcts();
        for (name, value) in [
            ("Threads", SearchOptionValue::Combo("1".to_owned())),
            ("Threads", SearchOptionValue::Check(true)),
            ("VerboseMoveStats", SearchOptionValue::Spin(1)),
            (
                "VerboseMoveStats",
                SearchOptionValue::String("true".to_owned()),
            ),
            (
                "VerboseMoveStats",
                SearchOptionValue::Combo("true".to_owned()),
            ),
            ("NnBackend", SearchOptionValue::Spin(1)),
            ("NnCacheDir", SearchOptionValue::Combo("/cache".to_owned())),
        ] {
            assert!(matches!(
                searcher.set_option(name, value),
                Err(SetOptionError::InvalidValue { .. })
            ));
        }
    }

    #[cfg(feature = "native")]
    #[test]
    fn preparation_error_preserves_the_network_error_source() {
        let error = PrepareError::Network(crate::nn::NnError::RuntimeLibraryPathUnset);
        assert!(matches!(
            error.source().unwrap().downcast_ref::<crate::nn::NnError>(),
            Some(crate::nn::NnError::RuntimeLibraryPathUnset)
        ));
    }
}

#[cfg(test)]
mod test_support;
