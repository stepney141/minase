//! αβ探索が対局内で持ち越す状態と、非同期探索の開始。

use core::num::NonZeroUsize;
use std::sync::Arc;

use crate::eval::nnue::Network;
use crate::eval::search::PreparedEvaluation;
use crate::search::alphabeta::team::{run_search_on_current_thread, run_search_team};
use crate::search::clock::{MonotonicClock, SearchClock};
use crate::search::events::{SearchEvent, SearchProgress};
use crate::search::{
    CurrentThreadSearchControl, DEFAULT_THREADS, DEFAULT_TT_SIZE_MB, HistoryTables, PrepareError,
    SearchCompletion, SearchHandle, SearchLimits, SearchOption, SearchOptionKind,
    SearchOptionValue, SearchSnapshot, Searcher, SetOptionError, StartError, StartFailure,
    TranspositionTable, TranspositionTableError,
};

pub(super) enum Settings {
    /// `isready`で外部ファイルを読む。
    Native { eval_file: String },
    /// ホストが準備済みの評価源を渡し、置換表の範囲を決める。
    Local {
        hash_default_mib: usize,
        hash_max_mib: usize,
    },
}

impl Settings {
    fn hash_range(&self) -> (usize, usize) {
        match *self {
            Self::Native { .. } => (DEFAULT_TT_SIZE_MB, 65_536),
            Self::Local {
                hash_default_mib,
                hash_max_mib,
            } => (hash_default_mib, hash_max_mib),
        }
    }
}

// 対局内での表の持ち越しと消去の理由は、次のADRにある。
// docs/adr/carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md
/// Persistent per-game state for alpha-beta search.
///
/// Owns the transposition table, move-ordering and correction history tables, configured worker
/// thread count, and evaluation source (loaded from an external NNUE file in `prepare` or supplied
/// directly by a local session). Tables are carried over across moves within a game and cleared
/// on a new game or rule change. Accepting a USI mate request releases only the transposition
/// table, which is allocated again for the next ordinary search.
pub struct Engine {
    pub(super) settings: Settings,
    /// 準備済みの評価源。nativeでは`EvalFile`を読むまで未設定。
    pub(in crate::search) evaluation: Option<PreparedEvaluation>,
    /// 未確保、または詰み探索のために解放済みなら `None`。
    pub(in crate::search) transposition_table: Option<TranspositionTable>,
    /// `USI_Hash`の受理値。実際の置換表容量への丸めは含まない。
    pub(in crate::search) hash_size_mib: usize,
    /// 対局内で持ち越す履歴表。ネイティブでは準備または最初の探索まで未確保。
    pub(in crate::search) histories: Option<HistoryTables>,
    /// 設定された探索ワーカー数。確保済みの履歴表はこの人数分を持つ。
    pub(in crate::search) threads: NonZeroUsize,
}

impl Engine {
    /// 既定のワーカー数を設定する。評価源と表はまだ持たない。
    pub(in crate::search) fn new() -> Self {
        Self::with_settings(
            Settings::Native {
                eval_file: String::new(),
            },
            None,
            DEFAULT_THREADS,
        )
    }

    /// ローカルセッションの準備済み評価源で、ファイルを読まず1ワーカーで探索する。
    pub(crate) fn with_evaluation(
        evaluation: PreparedEvaluation,
        hash_default_mib: usize,
        hash_max_mib: usize,
    ) -> Self {
        Self::with_settings(
            Settings::Local {
                hash_default_mib,
                hash_max_mib,
            },
            Some(evaluation),
            NonZeroUsize::MIN,
        )
    }

    fn with_settings(
        settings: Settings,
        evaluation: Option<PreparedEvaluation>,
        threads: NonZeroUsize,
    ) -> Self {
        let histories =
            matches!(settings, Settings::Local { .. }).then(|| HistoryTables::new(threads));
        let hash_size_mib = settings.hash_range().0;
        Self {
            settings,
            evaluation,
            transposition_table: None,
            hash_size_mib,
            histories,
            threads,
        }
    }

    /// αβ探索が受理するオプションを宣言順に返す。
    pub(in crate::search) fn options(&self) -> Vec<SearchOption> {
        let (default, max) = self.settings.hash_range();
        let hash = SearchOption {
            name: "USI_Hash",
            kind: SearchOptionKind::Spin {
                default,
                min: 1,
                max,
            },
        };
        match self.settings {
            Settings::Local { .. } => vec![hash],
            Settings::Native { .. } => vec![
                hash,
                SearchOption {
                    name: "Threads",
                    kind: SearchOptionKind::Spin {
                        default: DEFAULT_THREADS.get(),
                        min: 1,
                        max: 256,
                    },
                },
                SearchOption {
                    name: "EvalFile",
                    kind: SearchOptionKind::String {
                        default: String::new(),
                    },
                },
            ],
        }
    }

    /// 値を宣言範囲で検査し、確保が成功した場合だけ状態を変更する。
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
        match (&mut self.settings, option.name, value) {
            (Settings::Native { eval_file }, "EvalFile", SearchOptionValue::String(value)) => {
                *eval_file = value;
                self.evaluation = None;
                self.clear();
            }
            (_, "USI_Hash", SearchOptionValue::Spin(value)) => {
                match &mut self.transposition_table {
                    Some(table) => table.resize(value),
                    None => TranspositionTable::new(value).map(|table| {
                        self.transposition_table = Some(table);
                    }),
                }
                .map_err(SetOptionError::TranspositionTable)?;
                self.hash_size_mib = value;
                if let Some(histories) = &mut self.histories {
                    histories.clear();
                }
            }
            (_, "Threads", SearchOptionValue::Spin(value)) => {
                let threads =
                    NonZeroUsize::new(value).ok_or_else(|| SetOptionError::InvalidValue {
                        name: option.name,
                        value: value.to_string(),
                    })?;
                if self.threads != threads {
                    if self.histories.take().is_some() {
                        self.histories = Some(HistoryTables::new(threads));
                    }
                    self.threads = threads;
                }
            }
            (_, _, value) => {
                return Err(SetOptionError::InvalidValue {
                    name: option.name,
                    value: value.to_string(),
                });
            }
        }
        Ok(())
    }

    /// 詰み探索の前に通常置換表だけを解放する。
    pub(in crate::search) fn release_transposition_table(&mut self) {
        self.transposition_table = None;
    }

    /// 確保済みの置換表と履歴表を空にする。
    pub(in crate::search) fn clear(&mut self) {
        if let Some(histories) = &mut self.histories {
            histories.clear();
        }
        if let Some(table) = &mut self.transposition_table {
            table.clear();
        }
    }

    /// 未確保の置換表を直近に受理した容量で確保する。
    /// `EvalFile`を使う場合はネットを読み、未確保の履歴表も用意する。
    /// ネイティブの置換表の確保に失敗した場合は次の`go`で再試行する。
    /// ホストが評価源を渡した場合はファイルを読まず、置換表の確保の失敗をその場で返す。
    pub(in crate::search) fn prepare(&mut self) -> Result<(), PrepareError> {
        if let Settings::Native { eval_file } = &self.settings {
            if eval_file.is_empty() {
                return Err(PrepareError::MissingEvalFile);
            }
            if self.evaluation.is_none() {
                let network = crate::eval::nnue::read_network_file(std::path::Path::new(eval_file))
                    .map_err(PrepareError::Nnue)?;
                self.evaluation = Some(PreparedEvaluation::Nnue(network));
            }
            let _ =
                Self::ensure_transposition_table(&mut self.transposition_table, self.hash_size_mib);
            Self::ensure_histories(&mut self.histories, self.threads);
            return Ok(());
        }
        Self::ensure_transposition_table(&mut self.transposition_table, self.hash_size_mib)
            .map(|_| ())
            .map_err(PrepareError::TranspositionTable)
    }

    fn ensure_transposition_table(
        table: &mut Option<TranspositionTable>,
        hash_size_mib: usize,
    ) -> Result<&TranspositionTable, TranspositionTableError> {
        match table {
            Some(table) => Ok(table),
            None => Ok(table.insert(TranspositionTable::new(hash_size_mib)?)),
        }
    }

    fn ensure_histories(
        histories: &mut Option<HistoryTables>,
        threads: NonZeroUsize,
    ) -> &mut HistoryTables {
        histories.get_or_insert_with(|| HistoryTables::new(threads))
    }

    /// 準備済みの評価源で、置換表と履歴表を持ち越しながら呼び出したスレッド上で探索する。
    pub(crate) fn run_on_current_thread(
        &mut self,
        snapshot: &SearchSnapshot,
        limits: &SearchLimits,
        clock: &dyn SearchClock,
        control: &CurrentThreadSearchControl,
        on_progress: &mut dyn FnMut(SearchProgress),
        on_poll: &mut dyn FnMut(u32),
    ) -> Result<SearchCompletion, StartError> {
        let evaluation = self.evaluation.as_ref().ok_or(StartError::NotPrepared)?;
        let table =
            Self::ensure_transposition_table(&mut self.transposition_table, self.hash_size_mib)
                .map_err(StartError::TranspositionTable)?;
        let histories = Self::ensure_histories(&mut self.histories, self.threads);
        run_search_on_current_thread(
            evaluation.weights(),
            snapshot,
            limits,
            table,
            histories,
            clock,
            control,
            Some(on_progress),
            Some(on_poll),
        )
        .map_err(StartError::CurrentThreadSearch)
    }

    /// 評価源を検査して必要な表を確保し、状態を探索スレッドへ移す。
    #[expect(
        clippy::result_large_err,
        reason = "失敗時も呼び出し側が探索状態を回収する。"
    )]
    pub(in crate::search) fn start(
        mut self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
    ) -> Result<SearchHandle, StartFailure> {
        let nnue = match self
            .evaluation
            .as_ref()
            .and_then(PreparedEvaluation::network_file)
        {
            Some(file) => Arc::clone(file.network()),
            None => {
                return Err(StartFailure {
                    searcher: Searcher::AlphaBeta(self),
                    error: StartError::NotPrepared,
                });
            }
        };
        if let Err(error) = nnue.check_search_root(&snapshot.position) {
            return Err(StartFailure {
                searcher: Searcher::AlphaBeta(self),
                error: StartError::UnsupportedRoot(error),
            });
        }
        if let Err(error) =
            Self::ensure_transposition_table(&mut self.transposition_table, self.hash_size_mib)
        {
            return Err(StartFailure {
                searcher: Searcher::AlphaBeta(self),
                error: StartError::TranspositionTable(error),
            });
        }
        Self::ensure_histories(&mut self.histories, self.threads);
        Ok(start_search_with_clock(
            self,
            nnue,
            snapshot,
            limits,
            search_id,
            ponder,
            {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "対局のαβ探索に実時間の時計を渡す"
                )]
                let clock = MonotonicClock::new();
                Arc::new(clock)
            },
        ))
    }
}

/// 指定した重みと時計を使い、置換表と履歴表を確保済みの探索器を開始する。
/// 時計は探索チームと的中通知で共有する。
pub(in crate::search) fn start_search_with_clock(
    mut engine: crate::search::alphabeta::Engine,
    nnue: Arc<Network>,
    snapshot: SearchSnapshot,
    limits: SearchLimits,
    search_id: u64,
    ponder: bool,
    clock: Arc<dyn SearchClock>,
) -> SearchHandle {
    SearchHandle::spawn(
        clock,
        ponder,
        move |thread_clock, thread_hit_ns, thread_stop, sender| {
            let on_progress = |progress: SearchProgress| {
                let _ = sender.send(SearchEvent::Progress {
                    search_id,
                    nodes: progress.nodes,
                    elapsed: progress.elapsed,
                    lines: progress.lines,
                });
            };
            let outcome = run_search_team(
                nnue.as_ref().into(),
                &snapshot.position,
                snapshot.rules(),
                snapshot.repetition(),
                snapshot.draw_value(),
                &snapshot.root_moves,
                snapshot.multi_pv(),
                &snapshot.history_keys,
                &limits,
                thread_stop,
                engine.threads,
                engine
                    .transposition_table
                    .as_ref()
                    .expect("a prepared search engine must own its transposition table"),
                engine
                    .histories
                    .as_mut()
                    .expect("a prepared search engine must own its histories"),
                Some(&on_progress),
                thread_clock,
                thread_hit_ns,
                ponder,
            )
            .into_completion();
            let result = outcome.result;
            let _ = sender.send(SearchEvent::Finished {
                partial_score: outcome.partial_score,
                search_id,
                best_move: result.best_move,
                score: result.score,
                depth: result.depth,
                nodes: result.nodes,
                elapsed: outcome.elapsed,
                lines: outcome.lines,
                stop_reason: outcome.stop_reason,
            });
            Ok(Searcher::AlphaBeta(engine))
        },
    )
}
