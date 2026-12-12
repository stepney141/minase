//! チャネルと台本からUSIの状態遷移を駆動する。

use std::fmt;
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvError, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::protocol::Protocol;
use crate::search::mate::{MateProgress, MateResult};
use crate::search::{MonotonicClock, SearchEvent, SearchHandle, SearchJoinError, Searcher};

use super::{
    ActiveSearch, DriverError, IdleAction, MateRequest, MateSearchError, SearchAction,
    SearchRequest, UsiProtocol, write_error,
};

pub(super) enum RunningThread {
    Normal(SearchHandle),
    Mate(MateThread),
}

enum ThreadEvent {
    Normal(SearchEvent),
    Mate(MateThreadEvent),
}

impl RunningThread {
    fn try_event(&self) -> Result<ThreadEvent, TryRecvError> {
        match self {
            Self::Normal(handle) => handle.events().try_recv().map(ThreadEvent::Normal),
            Self::Mate(handle) => handle.events.try_recv().map(ThreadEvent::Mate),
        }
    }

    fn recv_event(&self) -> Result<ThreadEvent, RecvError> {
        match self {
            Self::Normal(handle) => handle.events().recv().map(ThreadEvent::Normal),
            Self::Mate(handle) => handle.events.recv().map(ThreadEvent::Mate),
        }
    }
}

enum MateThreadEvent {
    Progress(MateProgress),
    // Take the result from the joined worker rather than carrying it in progress messages.
    Finished,
}

type MateThreadOutput = (Result<MateResult, MateSearchError>, bool);

pub(super) struct MateThread {
    search_id: u64,
    stop: Arc<AtomicBool>,
    events: Receiver<MateThreadEvent>,
    thread: Option<JoinHandle<MateThreadOutput>>,
}

impl MateThread {
    fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn join(&mut self) -> io::Result<MateThreadOutput> {
        self.thread
            .take()
            .expect("running mate thread can be joined once")
            .join()
            .map_err(|payload| {
                io::Error::other(ThreadError(Mutex::new(SearchJoinError::Panic(payload))))
            })
    }

    fn stop_and_join(&mut self) -> io::Result<()> {
        if self.thread.is_some() {
            self.request_stop();
            let _ = self.join()?;
        }
        Ok(())
    }
}

impl Drop for MateThread {
    fn drop(&mut self) {
        let _ = self.stop_and_join();
    }
}

impl UsiProtocol {
    /// Processes USI commands from a reader-thread channel concurrently with search events.
    ///
    /// Each channel item represents one command line without requiring a trailing newline
    /// (trailing whitespace is trimmed). While a search is running, incoming input lines are
    /// prioritized ahead of polling search events, waiting up to 10 ms when neither is ready. If
    /// the input sender closes, finite searches run to completion. Ordinary `go infinite` and
    /// `go ponder` are discarded, as is a `go mate infinite` with no visit limit that has not
    /// finished yet.
    ///
    /// # Errors
    ///
    /// Returns any [`io::Error`] forwarded from `input` or raised while writing to `output`. If
    /// `isready` is received before `RuleSet` is configured, an error line is flushed without
    /// emitting `readyok` and an [`io::Error`] wrapping [`crate::protocol::RuleSetNotSet`] as its
    /// [`std::error::Error::source`] is returned. Also returns an [`io::Error`] if searcher
    /// preparation fails during `isready`, if the search thread panics, or if the search ends
    /// without emitting a finished event.
    pub fn run_channel(
        &mut self,
        input: &Receiver<io::Result<String>>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let result = self.run_channel_inner(input, output);
        self.active = None;
        self.pending.clear();
        result
    }

    fn run_channel_inner(
        &mut self,
        input: &Receiver<io::Result<String>>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let mut thread = None;
        let mut input_open = true;

        loop {
            if !self.has_active_search() {
                let line = if let Some(line) = self.take_deferred_line() {
                    line
                } else if input_open {
                    match input.recv() {
                        Ok(line) => line?,
                        Err(_) => return Ok(()),
                    }
                } else {
                    return Ok(());
                };
                match self.handle_idle_line(line.trim_end(), output)? {
                    IdleAction::Continue => {}
                    IdleAction::Start(request) => thread = self.start_threaded(request, output)?,
                    IdleAction::StartMate(request) => {
                        thread = Some(self.start_mate_threaded(request)?)
                    }
                    IdleAction::Quit => return Ok(()),
                }
                continue;
            }

            if input_open {
                match input.try_recv() {
                    Ok(Ok(line)) => {
                        self.handle_threaded_searching_line(&mut thread, line, output)?;
                        continue;
                    }
                    Ok(Err(error)) => {
                        self.discard_threaded(&mut thread)?;
                        return Err(error);
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => input_open = false,
                }
            }

            self.poll_search(&mut thread, output)?;
            if !self.has_active_search() {
                continue;
            }

            if input_open {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "入力がなくても探索の完了を確認する"
                )]
                let received = input.recv_timeout(Duration::from_millis(10));
                match received {
                    Ok(Ok(line)) => {
                        self.handle_threaded_searching_line(&mut thread, line, output)?
                    }
                    Ok(Err(error)) => {
                        self.discard_threaded(&mut thread)?;
                        return Err(error);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => input_open = false,
                }
            } else if self
                .active
                .as_ref()
                .is_some_and(ActiveSearch::waits_for_input)
            {
                self.discard_threaded(&mut thread)?;
            } else {
                self.wait_search_event(&mut thread, output)?;
            }
        }
    }

    pub(super) fn start_threaded(
        &mut self,
        request: SearchRequest,
        output: &mut dyn Write,
    ) -> io::Result<Option<RunningThread>> {
        let SearchRequest {
            searcher,
            snapshot,
            limits,
            search_id,
            ponder,
        } = request;
        #[cfg(feature = "native")]
        let is_mcts = matches!(searcher, Searcher::Mcts(_));
        let thread = match searcher.start(snapshot, limits, search_id, ponder) {
            Ok(thread) => Some(thread),
            Err(failure) => {
                self.abandon_search(search_id, failure.searcher);
                write_error(output, &failure.error.to_string())?;
                None
            }
        };
        #[cfg(feature = "native")]
        if is_mcts && thread.is_some() {
            writeln!(
                output,
                "info string nodes count MCTS simulations, not alpha-beta move applications"
            )?;
        }
        output.flush()?;
        Ok(thread.map(RunningThread::Normal))
    }

    fn start_mate_threaded(&mut self, request: MateRequest) -> io::Result<RunningThread> {
        let search_id = request.search_id;
        if cfg!(target_family = "wasm") {
            self.abandon_mate_search(search_id);
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "threaded mate search requires OS threads",
            ));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "詰み探索の時間予算をスレッド起動前から計る"
        )]
        let clock = MonotonicClock::new();
        let (send, events) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let spawn = thread::Builder::new().spawn(move || {
            let outcome = request.solve(
                &clock,
                &worker_stop,
                &mut |progress| {
                    let _ = send.send(MateThreadEvent::Progress(progress));
                },
                None,
            );
            let _ = send.send(MateThreadEvent::Finished);
            outcome
        });
        match spawn {
            Ok(thread) => Ok(RunningThread::Mate(MateThread {
                search_id,
                stop,
                events,
                thread: Some(thread),
            })),
            Err(error) => {
                self.abandon_mate_search(search_id);
                Err(error)
            }
        }
    }

    pub(super) fn handle_threaded_searching_line(
        &mut self,
        thread: &mut Option<RunningThread>,
        line: String,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match self.handle_searching_line(line, output)? {
            SearchAction::Continue => return Ok(()),
            SearchAction::PonderHit => {
                let Some(RunningThread::Normal(handle)) = thread else {
                    unreachable!("a running ponder search has a normal search thread");
                };
                handle.ponderhit();
            }
            SearchAction::Stop => {
                match thread.as_ref().expect("a running search has a thread") {
                    RunningThread::Normal(handle) => handle.request_stop(),
                    RunningThread::Mate(handle) => handle.request_stop(),
                }
                self.finish_threaded(thread, output)?;
            }
            SearchAction::Discard => self.discard_threaded(thread)?,
        }
        output.flush()
    }

    fn poll_search(
        &mut self,
        thread: &mut Option<RunningThread>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        while let Some(handle) = thread.as_ref() {
            match handle.try_event() {
                Ok(event) => self.handle_thread_event(thread, event, output)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return self.handle_search_disconnect(thread),
            }
        }
        Ok(())
    }

    /// 入力が閉じたら有限の探索の次のイベントを待つ。
    pub(super) fn wait_search_event(
        &mut self,
        thread: &mut Option<RunningThread>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(handle) = thread.as_ref() else {
            return Ok(());
        };
        match handle.recv_event() {
            Ok(event) => self.handle_thread_event(thread, event, output),
            Err(_) => self.handle_search_disconnect(thread),
        }
    }

    fn finish_threaded(
        &mut self,
        thread: &mut Option<RunningThread>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        while thread.is_some() {
            self.wait_search_event(thread, output)?;
        }
        Ok(())
    }

    fn handle_thread_event(
        &mut self,
        thread: &mut Option<RunningThread>,
        event: ThreadEvent,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match event {
            ThreadEvent::Normal(event) => self.handle_threaded_event(thread, event, output),
            ThreadEvent::Mate(MateThreadEvent::Progress(progress)) => {
                let Some(RunningThread::Mate(handle)) = thread else {
                    unreachable!("mate progress comes from the running mate thread");
                };
                self.handle_mate_progress(handle.search_id, progress, output)
            }
            ThreadEvent::Mate(MateThreadEvent::Finished) => {
                let Some(RunningThread::Mate(mut handle)) = thread.take() else {
                    unreachable!("mate completion comes from the running mate thread");
                };
                let (result, timed_out) = handle.join()?;
                self.handle_mate_finished(handle.search_id, result, timed_out, output)
            }
        }
    }

    pub(super) fn handle_threaded_event(
        &mut self,
        thread: &mut Option<RunningThread>,
        event: SearchEvent,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let returned_searcher = if matches!(event, SearchEvent::Finished { .. })
            && self.running_search_id() == Some(event.search_id())
        {
            let Some(RunningThread::Normal(handle)) = thread.take() else {
                unreachable!("normal completion comes from the running normal search thread");
            };
            Some(join_search(handle)?)
        } else {
            None
        };
        self.handle_search_event(event, returned_searcher, output)
    }

    fn handle_search_disconnect(&mut self, thread: &mut Option<RunningThread>) -> io::Result<()> {
        self.discard_threaded(thread)?;
        Err(io::Error::other(DriverError::MissingSearchResult))
    }

    pub(super) fn discard_threaded(
        &mut self,
        thread: &mut Option<RunningThread>,
    ) -> io::Result<()> {
        match thread.take() {
            Some(RunningThread::Normal(handle)) => {
                let search_id = self
                    .running_search_id()
                    .expect("an active normal thread has a search ID");
                self.abandon_search(search_id, join_search(handle)?);
            }
            Some(RunningThread::Mate(mut handle)) => {
                self.abandon_mate_search(handle.search_id);
                handle.stop_and_join()?;
            }
            None => self.active = None,
        }
        Ok(())
    }

    fn run_script(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<()> {
        let mut thread = None;
        let mut line = String::new();
        let mut input_eof = false;
        loop {
            let command = if let Some(command) = self.take_deferred_line() {
                command
            } else if input_eof {
                return Ok(());
            } else {
                line.clear();
                if input.read_line(&mut line)? == 0 {
                    input_eof = true;
                    if matches!(self.active, Some(ActiveSearch::RunningMate { .. })) {
                        self.poll_search(&mut thread, output)?;
                    }
                    self.discard_threaded(&mut thread)?;
                    continue;
                }
                line.trim_end().to_owned()
            };

            if self.has_active_search() {
                self.handle_threaded_searching_line(&mut thread, command, output)?;
                self.poll_search(&mut thread, output)?;
            } else {
                match self.handle_idle_line(&command, output)? {
                    IdleAction::Continue => {}
                    IdleAction::Start(request) => thread = self.start_threaded(request, output)?,
                    IdleAction::StartMate(request) => {
                        thread = Some(self.start_mate_threaded(request)?)
                    }
                    IdleAction::Quit => return Ok(()),
                }
            }
            if self
                .active
                .as_ref()
                .is_some_and(|search| !search.waits_for_input())
            {
                self.finish_threaded(&mut thread, output)?;
            }
        }
    }
}

impl Protocol for UsiProtocol {
    /// Runs a scripted USI session sequentially.
    ///
    /// Finite searches complete before reading subsequent lines, whereas `go infinite` and
    /// `go ponder` wait for `stop`, `ponderhit`, `gameover`, or `quit`. A `go mate infinite`
    /// without a visit limit allows subsequent input but reports a finished result as soon as
    /// the driver observes completion.
    fn run(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<()> {
        let result = self.run_script(input, output);
        self.active = None;
        self.pending.clear();
        result
    }
}

fn join_search(handle: SearchHandle) -> io::Result<Searcher> {
    handle
        .join()
        .map_err(|error| io::Error::other(ThreadError(Mutex::new(error))))
}

/// `io::Error`に格納できるよう、`Sync`でないパニックの値も排他保護して保持する。
#[derive(Debug)]
struct ThreadError(Mutex<SearchJoinError>);

impl fmt::Display for ThreadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.lock().map_err(|_| fmt::Error)?.fmt(formatter)
    }
}

impl std::error::Error for ThreadError {}
