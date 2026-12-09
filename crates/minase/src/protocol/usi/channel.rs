//! チャネルと台本からUSIの状態遷移を駆動する。

use std::fmt;
use std::io::{self, BufRead, Write};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use crate::protocol::Protocol;
use crate::search::{SearchEvent, SearchHandle, SearchJoinError, Searcher};

use super::{
    ActiveSearch, DriverError, IdleAction, SearchAction, SearchRequest, UsiProtocol, write_error,
};

impl UsiProtocol {
    /// Processes USI commands from a reader-thread channel concurrently with search events.
    ///
    /// Each channel item represents one command line without requiring a trailing newline
    /// (trailing whitespace is trimmed). While a search is running, incoming input lines are
    /// prioritized ahead of polling search events, waiting up to 10 ms when neither is ready. If
    /// the input sender closes, finite searches run to completion and emit `bestmove`, whereas
    /// `go infinite` and `go ponder` searches that withhold results are discarded.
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
                .is_some_and(ActiveSearch::withholds_bestmove)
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
    ) -> io::Result<Option<SearchHandle>> {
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
        Ok(thread)
    }

    pub(super) fn handle_threaded_searching_line(
        &mut self,
        thread: &mut Option<SearchHandle>,
        line: String,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match self.handle_searching_line(line, output)? {
            SearchAction::Continue => return Ok(()),
            SearchAction::PonderHit => thread
                .as_ref()
                .expect("a running search has a thread")
                .ponderhit(),
            SearchAction::Stop => {
                thread
                    .as_ref()
                    .expect("a running search has a thread")
                    .request_stop();
                self.finish_threaded(thread, output)?;
            }
            SearchAction::Discard => self.discard_threaded(thread)?,
        }
        output.flush()
    }

    fn poll_search(
        &mut self,
        thread: &mut Option<SearchHandle>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        while let Some(handle) = thread.as_ref() {
            match handle.events().try_recv() {
                Ok(event) => self.handle_threaded_event(thread, event, output)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return self.handle_search_disconnect(thread),
            }
        }
        Ok(())
    }

    /// 入力が閉じたら短時間だけ探索イベントを待つ。
    pub(super) fn wait_search_event(
        &mut self,
        thread: &mut Option<SearchHandle>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        if let Some(handle) = thread.as_ref() {
            #[expect(
                clippy::disallowed_methods,
                reason = "探索を待つ間にも停止条件を確認する"
            )]
            let received = handle.events().recv_timeout(Duration::from_millis(50));
            match received {
                Ok(event) => self.handle_threaded_event(thread, event, output)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return self.handle_search_disconnect(thread);
                }
            }
        }
        Ok(())
    }

    fn finish_threaded(
        &mut self,
        thread: &mut Option<SearchHandle>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        while let Some(handle) = thread.as_ref() {
            let event = handle
                .events()
                .recv()
                .map_err(|_| io::Error::other(DriverError::MissingSearchResult))?;
            self.handle_threaded_event(thread, event, output)?;
        }
        Ok(())
    }

    pub(super) fn handle_threaded_event(
        &mut self,
        thread: &mut Option<SearchHandle>,
        event: SearchEvent,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let returned_searcher = if matches!(event, SearchEvent::Finished { .. })
            && self.running_search_id() == Some(event.search_id())
        {
            thread.take().map(join_search).transpose()?
        } else {
            None
        };
        self.handle_search_event(event, returned_searcher, output)
    }

    fn handle_search_disconnect(&mut self, thread: &mut Option<SearchHandle>) -> io::Result<()> {
        self.discard_threaded(thread)?;
        Err(io::Error::other(DriverError::MissingSearchResult))
    }

    pub(super) fn discard_threaded(&mut self, thread: &mut Option<SearchHandle>) -> io::Result<()> {
        if let Some(handle) = thread.take() {
            let search_id = self
                .running_search_id()
                .expect("an active thread has a search ID");
            self.abandon_search(search_id, join_search(handle)?);
        } else {
            self.active = None;
        }
        Ok(())
    }

    fn run_script(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<()> {
        let mut thread = None;
        let mut line = String::new();
        loop {
            let command = if let Some(command) = self.take_deferred_line() {
                command
            } else {
                line.clear();
                if input.read_line(&mut line)? == 0 {
                    break;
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
                    IdleAction::Quit => return Ok(()),
                }
            }
            if self
                .active
                .as_ref()
                .is_some_and(|search| !search.withholds_bestmove())
            {
                self.finish_threaded(&mut thread, output)?;
            }
        }
        self.discard_threaded(&mut thread)
    }
}

impl Protocol for UsiProtocol {
    /// Runs a scripted USI session sequentially.
    ///
    /// Finite searches complete before reading subsequent lines, whereas `go infinite` and
    /// `go ponder` wait for `stop`, `ponderhit`, `gameover`, or `quit`.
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
