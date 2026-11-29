//! αβ探索が対局内で持ち越す状態と、非同期探索の開始。

use core::num::NonZeroUsize;
use std::sync::Arc;

use crate::eval::nnue::Network;
use crate::search::alphabeta::team::run_search_team;
use crate::search::clock::{MonotonicClock, SearchClock};
use crate::search::events::{SearchEvent, SearchProgress};
use crate::search::{
    DEFAULT_THREADS, DEFAULT_TT_SIZE_MB, HistoryTables, PrepareError, SearchHandle, SearchLimits,
    SearchOption, SearchOptionKind, SearchOptionValue, SearchSnapshot, Searcher, SetOptionError,
    StartError, StartFailure, TranspositionTable,
};

/// αβ探索の置換表、history表、およびワーカー数。
///
/// 表は対局内で持ち越し、新規対局や規則の変更で消去する。
/// 理由は`docs/adr/carry-histories-and-correction-histories-within-a-game.md`にある。
/// NNUEの重みは`prepare`で外部ファイルから取得する。
pub struct Engine {
    /// 準備時に読むNNUEファイルのパス。
    pub(in crate::search) eval_file: String,
    /// 準備済みのネットとファイル全体のSHA-256。
    pub(in crate::search) network: Option<crate::eval::nnue::NetworkFile>,
    /// 準備または最初の探索まで未確保の置換表。
    pub(in crate::search) transposition_table: Option<TranspositionTable>,
    /// 次の探索へ持ち越す履歴表。
    pub(in crate::search) histories: HistoryTables,
    /// 探索ワーカー数。履歴表のワーカー数と一致する。
    pub(in crate::search) threads: NonZeroUsize,
}

impl Engine {
    /// 置換表を確保せず、既定のワーカー数で履歴表を作る。
    pub(in crate::search) fn new() -> Self {
        Self {
            eval_file: String::new(),
            network: None,
            transposition_table: None,
            histories: HistoryTables::new(DEFAULT_THREADS),
            threads: DEFAULT_THREADS,
        }
    }

    /// αβ探索が受理するオプションを宣言順に返す。
    pub(in crate::search) fn options(&self) -> Vec<SearchOption> {
        vec![
            SearchOption {
                name: "USI_Hash",
                kind: SearchOptionKind::Spin {
                    default: DEFAULT_TT_SIZE_MB,
                    min: 1,
                    max: 65_536,
                },
            },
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
        ]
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
        match (option.name, value) {
            ("EvalFile", SearchOptionValue::String(value)) => {
                self.eval_file = value;
                self.network = None;
                self.clear();
            }
            ("USI_Hash", SearchOptionValue::Spin(value)) => {
                match &mut self.transposition_table {
                    Some(table) => table.resize(value),
                    None => TranspositionTable::new(value).map(|table| {
                        self.transposition_table = Some(table);
                    }),
                }
                .map_err(SetOptionError::TranspositionTable)?;
                self.histories.clear();
            }
            ("Threads", SearchOptionValue::Spin(value)) => {
                let threads =
                    NonZeroUsize::new(value).ok_or_else(|| SetOptionError::InvalidValue {
                        name: option.name,
                        value: value.to_string(),
                    })?;
                if self.threads != threads {
                    self.histories = HistoryTables::new(threads);
                    self.threads = threads;
                }
            }
            (_, value) => {
                return Err(SetOptionError::InvalidValue {
                    name: option.name,
                    value: value.to_string(),
                });
            }
        }
        Ok(())
    }

    /// 置換表と履歴表を空にする。未確保の置換表は確保しない。
    pub(in crate::search) fn clear(&mut self) {
        self.histories.clear();
        if let Some(table) = &mut self.transposition_table {
            table.clear();
        }
    }

    /// USIの`isready`でEvalFileのネットを読み、未確保の置換表の確保を試みる。
    /// 最初の`go`での確保が時計上の思考時間に含まれるのを避ける。
    /// 置換表の確保の失敗は`go`で再試行した際に報告する。
    pub(in crate::search) fn prepare(&mut self) -> Result<(), PrepareError> {
        if self.eval_file.is_empty() {
            return Err(PrepareError::MissingEvalFile);
        }
        if self.network.is_none() {
            self.network = Some(
                crate::eval::nnue::read_network_file(std::path::Path::new(&self.eval_file))
                    .map_err(PrepareError::Nnue)?,
            );
        }
        if self.transposition_table.is_none()
            && let Ok(table) = TranspositionTable::new(DEFAULT_TT_SIZE_MB)
        {
            self.transposition_table = Some(table);
        }
        Ok(())
    }

    /// 重みと置換表を準備し、状態を探索スレッドへ移す。
    #[allow(clippy::result_large_err)] // 失敗時も呼び出し側が探索状態を回収する。
    pub(in crate::search) fn start(
        mut self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
    ) -> Result<SearchHandle, StartFailure> {
        let nnue = match &self.network {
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
        if self.transposition_table.is_none() {
            match TranspositionTable::new(DEFAULT_TT_SIZE_MB) {
                Ok(table) => self.transposition_table = Some(table),
                Err(error) => {
                    return Err(StartFailure {
                        searcher: Searcher::AlphaBeta(self),
                        error: StartError::TranspositionTable(error),
                    });
                }
            }
        }
        Ok(start_search_with_clock(
            self,
            nnue,
            snapshot,
            limits,
            search_id,
            ponder,
            Arc::new(MonotonicClock::new()),
        ))
    }
}

/// 指定した重みと時計を使い、置換表を確保済みの探索器を開始する。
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
                &nnue,
                &snapshot.position,
                snapshot.rules(),
                snapshot.repetition(),
                snapshot.draw_value(),
                &snapshot.root_moves,
                snapshot.multi_pv(),
                &snapshot.history_keys,
                &limits,
                &thread_stop,
                engine.threads,
                engine
                    .transposition_table
                    .as_ref()
                    .expect("a prepared search engine must own its transposition table"),
                &mut engine.histories,
                Some(&on_progress),
                thread_clock.as_ref(),
                &thread_hit_ns,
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
