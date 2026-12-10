//! 探索の開始と実行中の探索チームの操作。

use core::{fmt, num::NonZeroUsize};
use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use crate::eval::nnue::Network;
use crate::search::alphabeta::team::{run_search_on_current_thread, run_search_team};
use crate::search::clock::{MonotonicClock, SearchClock};
use crate::search::error::SearchError;
use crate::search::events::{SearchCompletion, SearchEvent, SearchProgress, SearchResult};
use crate::search::limits::SearchLimits;
use crate::search::snapshot::SearchSnapshot;
use crate::search::{HistoryTables, Searcher, TranspositionTable};

/// Handle controlling a running background search team.
///
/// Dropping a `SearchHandle` requests termination and waits until all search workers have exited.
pub struct SearchHandle {
    /// 探索イベントの受信端。
    pub(super) events: mpsc::Receiver<SearchEvent>,
    /// 探索チームと同じ起点から測る時計。
    pub(super) clock: Arc<dyn SearchClock>,
    /// 的中までのナノ秒数。先読み中はu64::MAX。
    pub(super) hit_ns: Arc<AtomicU64>,
    /// 探索チームと共有する外部停止フラグ。
    pub(super) stop: Arc<AtomicBool>,
    /// 全ワーカーの終了後に探索器を返す調整役のハンドル。
    pub(super) thread: Option<thread::JoinHandle<Result<Searcher, SearchJoinError>>>,
}

impl SearchHandle {
    /// Returns the receiver for [`SearchEvent`] progress and completion notifications.
    ///
    /// Principal variations in each event's `lines` field are ordered from best to worst.
    pub fn events(&self) -> &mpsc::Receiver<SearchEvent> {
        &self.events
    }

    /// Starts the move clock for a pondering search from the moment of the ponderhit.
    ///
    /// Duplicate calls are ignored.
    pub fn ponderhit(&self) {
        record_ponderhit(&self.hit_ns, self.clock.elapsed());
    }

    /// Requests that all workers in the search team stop as soon as possible.
    pub fn request_stop(&self) {
        self.stop.store(true, AtomicOrdering::Relaxed);
    }

    /// Requests termination, waits for all workers to finish, and returns the [`Searcher`].
    ///
    /// # Errors
    ///
    /// Returns [`SearchJoinError::Panic`] if a worker panicked, or (with the `native` feature)
    /// `SearchJoinError::Inference` / `SearchJoinError::Mcts` if PV-MCTS inference or tree
    /// operations failed. In any error case, no [`SearchEvent::Finished`] event is emitted.
    pub fn join(mut self) -> Result<Searcher, SearchJoinError> {
        self.stop_and_join()
            .expect("a live SearchHandle must own its search thread")
    }

    /// 停止要求と探索スレッドの回収を1回だけ行う。
    fn stop_and_join(&mut self) -> Option<Result<Searcher, SearchJoinError>> {
        self.request_stop();
        self.thread.take().map(|thread| {
            thread
                .join()
                .map_err(SearchJoinError::Panic)
                .and_then(|result| result)
        })
    }

    /// 共通の停止・時刻を引き渡し、呼び出し側の終了処理が返す探索器を回収する。
    pub(super) fn spawn(
        clock: Arc<dyn SearchClock>,
        ponder: bool,
        run_to_completion: impl FnOnce(
            &dyn SearchClock,
            &AtomicU64,
            &AtomicBool,
            &mpsc::Sender<SearchEvent>,
        ) -> Result<Searcher, SearchJoinError>
        + Send
        + 'static,
    ) -> Self {
        let thread_clock = Arc::clone(&clock);
        let hit_ns = Arc::new(AtomicU64::new(if ponder { u64::MAX } else { 0 }));
        let thread_hit_ns = Arc::clone(&hit_ns);
        let (sender, events) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            run_to_completion(thread_clock.as_ref(), &thread_hit_ns, &thread_stop, &sender)
        });
        Self {
            clock,
            hit_ns,
            events,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for SearchHandle {
    fn drop(&mut self) {
        let _ = self.stop_and_join();
    }
}

fn record_ponderhit(hit_ns: &AtomicU64, elapsed: Duration) {
    let elapsed = elapsed.as_nanos().min(u128::from(u64::MAX - 1)) as u64;
    let _ = hit_ns.compare_exchange(
        u64::MAX,
        elapsed,
        AtomicOrdering::Relaxed,
        AtomicOrdering::Relaxed,
    );
}

/// Control handle for signaling stop and ponderhit to a single-threaded search running on the
/// caller's thread via [`search_on_current_thread`].
///
/// Construct a fresh instance for each search.
pub struct CurrentThreadSearchControl {
    pub(super) stop: AtomicBool,
    pub(super) hit_ns: AtomicU64,
    pub(super) ponder: bool,
}

impl CurrentThreadSearchControl {
    /// Creates a new control handle.
    ///
    /// When `ponder` is `true`, time limits remain suspended until [`Self::ponderhit`] is called.
    pub const fn new(ponder: bool) -> Self {
        Self {
            stop: AtomicBool::new(false),
            hit_ns: AtomicU64::new(if ponder { u64::MAX } else { 0 }),
            ponder,
        }
    }

    /// Signals the running search to stop at the next stop check.
    pub fn request_stop(&self) {
        self.stop.store(true, AtomicOrdering::Relaxed);
    }

    /// Borrows the stop flag shared with a search running on the caller's thread.
    pub fn stop_flag(&self) -> &AtomicBool {
        &self.stop
    }

    /// Records the elapsed time from the search clock origin at which a ponderhit arrived.
    ///
    /// Has no effect on non-ponder searches or after the first ponderhit.
    pub fn ponderhit(&self, elapsed: Duration) {
        record_ponderhit(&self.hit_ns, elapsed);
    }
}

/// Runs iterative-deepening alpha-beta search synchronously using worker threads and blocks until
/// completion.
///
/// `histories` should be constructed with the same worker count as `threads` and reused across
/// searches within the same game. In environments without OS threads or monotonic clocks (such as
/// `wasm32-unknown-unknown`), use [`search_on_current_thread`] instead.
///
/// If a node or time limit interrupts iterative deepening, the result of the last fully completed
/// depth is returned; if interrupted before depth 1 finishes, the first move in
/// [`SearchSnapshot::root_moves`] is returned at depth `0`.
///
/// # Errors
///
/// Returns [`SearchError::InfiniteSynchronousSearch`] if `limits` is infinite, or
/// [`SearchError::UnsupportedRoot`] if `nnue` does not support the root position's royal piece
/// configuration.
pub fn search(
    nnue: &Network,
    snapshot: &SearchSnapshot,
    limits: &SearchLimits,
    threads: NonZeroUsize,
    tt: &mut TranspositionTable,
    histories: &mut HistoryTables,
) -> Result<SearchResult, SearchError> {
    if limits.is_infinite() {
        return Err(SearchError::InfiniteSynchronousSearch);
    }
    nnue.check_search_root(snapshot.position())
        .map_err(SearchError::UnsupportedRoot)?;
    let stop = AtomicBool::new(false);
    Ok(run_search_team(
        nnue.into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        snapshot.draw_value(),
        &snapshot.root_moves,
        snapshot.multi_pv(),
        &snapshot.history_keys,
        limits,
        &stop,
        threads,
        tt,
        histories,
        None,
        &{
            #[expect(
                clippy::disallowed_methods,
                reason = "対局の同期探索に実時間の時計を渡す"
            )]
            let clock = MonotonicClock::new();
            clock
        },
        &AtomicU64::new(0),
        false,
    )
    .result)
}

/// Runs single-worker iterative-deepening alpha-beta search directly on the calling thread without
/// spawning OS threads.
///
/// `clock` measures elapsed search time from a caller-defined origin. `on_progress` is invoked on
/// the same thread after each completed iteration. `on_poll` is invoked with the current ply from
/// the root at the start of every clock check regardless of whether time limits or ponder mode are
/// active, allowing the caller to signal stop or ponderhit through `control`. `histories` is
/// carried over to subsequent searches and automatically resized to one worker if its worker count
/// differs from `1`. Callers are responsible for ensuring sufficient stack space on the calling
/// thread.
///
/// # Errors
///
/// Returns [`SearchError::InfiniteSynchronousSearch`] if `limits` is infinite and `on_poll` is
/// `None`, or [`SearchError::UnsupportedRoot`] if `nnue` does not support the root position's
/// royal piece configuration.
#[expect(
    clippy::too_many_arguments,
    reason = "公開APIで表と履歴を呼び出し側に残し、時計・停止制御・通知の各借用を分ける"
)]
pub fn search_on_current_thread(
    nnue: &Network,
    snapshot: &SearchSnapshot,
    limits: &SearchLimits,
    tt: &mut TranspositionTable,
    histories: &mut HistoryTables,
    clock: &dyn SearchClock,
    control: &CurrentThreadSearchControl,
    on_progress: Option<&mut dyn FnMut(SearchProgress)>,
    on_poll: Option<&mut dyn FnMut(u32)>,
) -> Result<SearchCompletion, SearchError> {
    run_search_on_current_thread(
        nnue.into(),
        snapshot,
        limits,
        tt,
        histories,
        clock,
        control,
        on_progress,
        on_poll,
    )
}

/// Error returned by [`SearchHandle::join`] when a background search fails or panics.
#[derive(Debug)]
pub enum SearchJoinError {
    /// Panic payload from a search worker thread.
    Panic(Box<dyn Any + Send + 'static>),
    /// Neural-network inference failure during PV-MCTS.
    #[cfg(feature = "native")]
    Inference(crate::nn::NnError),
    /// Tree or driver contract failure during PV-MCTS.
    #[cfg(feature = "native")]
    Mcts(crate::search::mcts::Error),
}

impl fmt::Display for SearchJoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Panic(payload) => {
                f.write_str("search thread panicked")?;
                if let Some(message) = payload.downcast_ref::<String>() {
                    write!(f, ": {message}")?;
                } else if let Some(message) = payload.downcast_ref::<&str>() {
                    write!(f, ": {message}")?;
                }
                Ok(())
            }
            #[cfg(feature = "native")]
            Self::Inference(error) => write!(f, "search inference failed: {error}"),
            #[cfg(feature = "native")]
            Self::Mcts(error) => write!(f, "MCTS search failed: {error}"),
        }
    }
}

impl std::error::Error for SearchJoinError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Panic(_) => None,
            #[cfg(feature = "native")]
            Self::Inference(error) => Some(error),
            #[cfg(feature = "native")]
            Self::Mcts(error) => Some(error),
        }
    }
}
