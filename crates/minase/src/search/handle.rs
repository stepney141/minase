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

/// 実行中の探索チームを操作するハンドル。
///
/// 値を破棄すると探索チームへ停止を要求し、全ワーカーを回収するまで待つ。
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
    /// 探索イベントの受信端を返す。読み筋は`lines`に最善から順位順で格納される。
    pub fn events(&self) -> &mpsc::Receiver<SearchEvent> {
        &self.events
    }

    /// 先読みを的中の時点から計時する。重複した通知は無視する。
    pub fn ponderhit(&self) {
        record_ponderhit(&self.hit_ns, self.clock.elapsed());
    }

    /// 探索チーム全体へ停止を要求する。
    pub fn request_stop(&self) {
        self.stop.store(true, AtomicOrdering::Relaxed);
    }

    /// 探索チームへ停止を要求して全ワーカーの終了を待ち、探索器を返す。
    ///
    /// パニックはペイロードを、推論の失敗は元のエラーを保持して返す。
    /// いずれの場合も探索イベントの[`SearchEvent::Finished`]は送信されない。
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

    /// 時計、停止、的中通知、およびスレッドの回収を両方式で共有する。
    pub(super) fn spawn(
        clock: Arc<dyn SearchClock>,
        ponder: bool,
        run: impl FnOnce(
            Arc<dyn SearchClock>,
            Arc<AtomicU64>,
            Arc<AtomicBool>,
            mpsc::Sender<SearchEvent>,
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
        let thread = thread::spawn(move || run(thread_clock, thread_hit_ns, thread_stop, sender));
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

/// 呼び出したスレッドの探索へ停止と先読み的中を通知する。探索ごとに新しく作る。
pub struct CurrentThreadSearchControl {
    pub(super) stop: AtomicBool,
    pub(super) hit_ns: AtomicU64,
    pub(super) ponder: bool,
}

impl CurrentThreadSearchControl {
    /// 先読みなら的中の通知まで計時を止めた状態で作る。
    pub const fn new(ponder: bool) -> Self {
        Self {
            stop: AtomicBool::new(false),
            hit_ns: AtomicU64::new(if ponder { u64::MAX } else { 0 }),
            ponder,
        }
    }

    /// 次の停止判定で探索を停止させる。
    pub fn request_stop(&self) {
        self.stop.store(true, AtomicOrdering::Relaxed);
    }

    /// 探索時計の起点から的中を受領した時刻までの経過時間を通知する。
    /// 先読みでない探索や、2回目以降の通知では何もしない。
    pub fn ponderhit(&self, elapsed: Duration) {
        record_ponderhit(&self.hit_ns, elapsed);
    }
}

/// 指定局面を別スレッドのワーカーで反復深化探索し、完了まで呼び出し側を待たせる。
/// `histories`は`threads`と同じワーカー数で作成し、次の探索へ持ち越す。
/// OSのスレッドと時計を持たない環境では[`search_on_current_thread`]を使う。
///
/// ノード上限によって反復深化が中断された場合は、直前に完了した深さの
/// 結果を返す。深さ1の完了前に中断された場合も、スナップショットが保持する
/// ルート合法手の先頭を返す。
///
/// # Errors
///
/// 無期限探索、またはネットが対応しない王駒構成の根を指定した場合は
/// [`SearchError`]を返す。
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
    validate_search_root(nnue, snapshot)?;
    let stop = AtomicBool::new(false);
    Ok(run_search_team(
        nnue,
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
        &MonotonicClock::new(),
        &AtomicU64::new(0),
        false,
    )
    .result)
}

/// スレッドを生成せず、呼び出したスレッド上で1ワーカーの反復深化探索を実行する。
///
/// 時計は探索の経過時間と制限時間の判定に使う。時計の起点は呼び出し側が決める。
/// `on_progress`には完了した反復ごとに同じスレッドから進捗を届ける。
/// `on_poll`は時間制限の有無や的中前かどうかにかかわらず、主ワーカーの時計検査の冒頭で
/// 根からの手数を受け取る。照会中に`control`へ停止や的中を通知できる。
/// `histories`を次の探索に持ち越し、ワーカー数が1でなければ1ワーカー分で作り直す。
/// 探索に必要なスタック容量は呼び出し側が確保する。
///
/// # Errors
///
/// 無期限探索に照会関数がない場合、またはネットが根の王駒構成に対応しない場合は拒否する。
#[allow(clippy::too_many_arguments)]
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
    if limits.is_infinite() && on_poll.is_none() {
        return Err(SearchError::InfiniteSynchronousSearch);
    }
    validate_search_root(nnue, snapshot)?;
    Ok(run_search_on_current_thread(
        nnue,
        snapshot,
        limits,
        tt,
        histories,
        clock,
        control,
        on_progress,
        on_poll,
    )
    .into_completion())
}

fn validate_search_root(nnue: &Network, snapshot: &SearchSnapshot) -> Result<(), SearchError> {
    nnue.check_search_root(snapshot.position())
        .map_err(SearchError::UnsupportedRoot)
}

/// 探索スレッドのパニックと、型を保持した探索の失敗。
#[derive(Debug)]
pub enum SearchJoinError {
    /// スレッドのパニックのペイロード。
    Panic(Box<dyn Any + Send + 'static>),
    /// ネットの推論の失敗。
    #[cfg(feature = "native")]
    Inference(crate::nn::NnError),
    /// MCTSの木または駆動部の契約違反。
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
