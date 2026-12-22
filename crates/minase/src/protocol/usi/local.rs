//! Single-threaded USI entry point backed by a host-managed inbox and monotonic clock.
//!
//! # Worker Inbox and Driving
//!
//! In a browser Web Worker, the host appends incoming USI lines from the UI together with their
//! receipt timestamps to an inbox in arrival order. All timestamps must come from the same
//! monotonic millisecond clock (such as `performance.now()` in browsers).
//!
//! | Host method | Role |
//! |---|---|
//! | [`now_ms`](LocalHost::now_ms) | Returns the current monotonic timestamp in milliseconds used by the search clock. |
//! | [`emit_line`](LocalHost::emit_line) | Sends one USI response line (without a trailing newline) back to the UI. |
//! | [`take_line`](LocalHost::take_line) | Pops the oldest line and receipt timestamp from the inbox, or returns `None` when empty. |
//! | [`yield_to_host`](LocalHost::yield_to_host) | Yields control to the host event loop so newly arrived lines can be appended to the inbox. Its `ply` argument is the current search depth in plies from the root. |
//!
//! In WebAssembly hosts, the Worker implements the first three methods as ordinary synchronous
//! imports and `yield_to_host` as a suspending import via JSPI (JavaScript Promise Integration).
//! `yield_to_host` must yield until the next macrotask; awaiting an already-resolved Promise does
//! not allow the Worker to process queued `message` events.
//!
//! Whenever the Worker appends a line to the inbox and the session is neither running nor
//! suspended, it calls [`drive`](LocalUsiSession::drive) (wrapped with JSPI). While the session is
//! running or suspended, the Worker only appends to the inbox and must never re-enter the same
//! session. [`drive`](LocalUsiSession::drive) returns [`Waiting`](DriveStatus::Waiting) once the
//! inbox is empty and no search is actively executing, even when a finished search is holding its
//! result. When `quit` is processed, `drive` returns [`Quit`](DriveStatus::Quit) without consuming
//! any remaining lines in the inbox.
//!
//! # Polling Points and Timestamps
//!
//! During alpha-beta search, the main worker runs `check_time` every 4,096 nodes. Whenever the
//! configured wall-clock `poll_interval` has elapsed, it invokes
//! [`yield_to_host`](LocalHost::yield_to_host) and drains the inbox upon resuming. Polling happens
//! before the two early returns for searches without a time limit and for ponder searches awaiting
//! `ponderhit`, so `stop` for `go infinite` and `ponderhit` for `go ponder` are still observed.
//! The sum of `poll_interval` and the search time for 4,096 nodes gives an estimate of typical
//! polling delay rather than a hard upper bound, because Worker task scheduling and background-tab
//! throttling can introduce additional delay.
//!
//! Mate search checks for input every 4,096 visits through the same host polling interval.
//! A `go mate` time limit runs from receipt through verification, and expiry is checked before
//! search, at each poll, and before accepting the result. An empty inbox does not end search.
//!
//! The search clock origin is the receipt timestamp (`received_ms`) of the `go` command. Likewise,
//! the `ponderhit` timestamp is the receipt timestamp recorded when the Worker received
//! `ponderhit`, not the later time when polling resumed and processed the line. To absorb
//! UI-to-Worker delivery latency under byoyomi, configure `byoyomi_margin_ms` (`ByoyomiMargin`),
//! which is subtracted from the byoyomi budget.
//!
//! # Command Ordering During Search
//!
//! During search, lines are popped from the inbox one by one and processed in arrival order.
//! `ponderhit` is handled immediately, and a second `go` is rejected immediately with
//! `info string error: go is already running`. `stop` stops the search and schedules reporting
//! `bestmove`, whereas `gameover` and `quit` stop the search and schedule discarding the result.
//! Like `isready`, `setoption`, and `position`, the `gameover` and `quit` commands themselves are
//! pushed onto the USI deferred queue.
//!
//! Once a stop decision (`stop`, `gameover`, or `quit`) is made, polling stops popping further
//! lines from the inbox. When the search function returns, the session reclaims the searcher,
//! finishes emitting or discarding the result as decided, and then returns to the idle loop,
//! draining the deferred queue before pulling from the inbox. If an unstopped `go infinite` or an
//! unhit, unstopped `go ponder` completes naturally, the session remains out of idle state and
//! holds the result; if the inbox is empty, that held state carries over to the next
//! [`drive`](LocalUsiSession::drive) call.
//!
//! A mate search requires a completed `isready` handshake, unlike ordinary search in this
//! session with its supplied evaluation source. It reports `checkmate` on natural completion
//! or after `stop`, never holds a completed result, and rejects `ponderhit`. `gameover` and
//! `quit` cancel it without a statistics or `checkmate` line.
//!
//! In the table below, `go ponder` denotes a ponder search with finite search limits:
//!
//! | Command sequence | Expected outcome |
//! |---|---|
//! | `go ponder` followed immediately by `stop` | Emits `bestmove` once, either from the stopped search or from the already-held result. |
//! | `go ponder` followed by `ponderhit` | If still running, continues the same search under post-hit timing; emits `bestmove` once whether running or already holding a result. |
//! | `go ponder`, then `stop`, `gameover`, `isready` | Emits `bestmove` once for `stop`, then processes `gameover`, then emits `readyok` once. |
//! | `go ponder`, then `gameover`, `isready` | Discards the search result without emitting `bestmove`, then emits `readyok` once. |
//! | Timed `go`, then `gameover`, `isready` | Discards the search result without emitting `bestmove`, then emits `readyok` once. |
//! | `go infinite`, then `isready`, `stop` | Emits `bestmove` once, then emits `readyok` once. |
//! | Second `go` during search | Emits `info string error: go is already running` and continues the active search. |
//!
//! Processing `gameover` returns the engine to
//! [`EngineLifecycle::AwaitingStart`](crate::protocol::EngineLifecycle::AwaitingStart). Sending
//! `go depth 1` immediately after `readyok` in the examples above is rejected with
//! `info string error: go requires an active game`, whereas sending `position startpos` first
//! starts a new game so `go` succeeds.
//!
//! # Web Session Configuration
//!
//! The embedding application supplies the evaluation source, default and maximum `USI_Hash` sizes,
//! polling interval, and default `ByoyomiMargin` through [`LocalSessionConfig`]. In response to
//! `usi`, the session declares `USI_Hash` and `ByoyomiMargin` using those configured values and
//! omits `Threads` and `EvalFile`. A `setoption` command with an out-of-range value or an
//! undeclared option name is rejected with an error before allocating a transposition table. If no
//! transposition table has been allocated yet, `isready` or `go` allocates one at
//! `hash_default_mib`.
//!
//! Application UIs should match their `USI_Hash` default and maximum to the values declared by the
//! session. Resizing allocates a replacement table before freeing the old one. An accepted
//! `go mate` releases the normal table and reserves up to `21 / 16` times `USI_Hash`: up to
//! `USI_Hash` for the mate transposition table, plus three sixteenths of that table for
//! `ReuseTable` and one eighth for the lower-bound table. The next normal search allocates
//! its table again at the most recently accepted `USI_Hash` size.
//!
//! WebAssembly linear memory never shrinks once grown. To size its limit, add the peak memory
//! outside these tables to the larger of twice `hash_max_mib` (both normal tables during a
//! resize) or the total table budget for `go mate`, in MiB.
//!
//! The evaluation source is loaded during [`LocalUsiSession::new`] and reused across repeated
//! `isready` commands. When [`LocalEvaluation::Nnue`] is selected, the full-file SHA-256 digest is
//! checked against `expected_sha256` during construction, failing with
//! [`LocalSessionConfigError::NetworkChecksum`] on mismatch. When the `embedded-pst-search`
//! feature is enabled, this local session can explicitly select `LocalEvaluation::EmbeddedPstFm`
//! (a Piece-Square Table plus two-piece Factorization Machine model embedded in `minase`).
//! Embedded PST+FM is not a fallback for NNUE loading failures and does not affect native
//! `EvalFile` search. Sessions using embedded PST+FM omit `network_sha256` on `isready`, and the
//! `eval` diagnostic command returns an error.

// ホスト依存の切り分けの理由は docs/adr/gate-host-dependent-code-behind-the-default-native-feature.md、
// 探索を USI から駆動する理由は docs/adr/call-search-from-protocol-modules.md、
// 評価源の選択の理由は docs/adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md にある。

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::eval::nnue::{FormatError, decode_network_file};
#[cfg(feature = "embedded-pst-search")]
use crate::eval::pst;
use crate::eval::search::PreparedEvaluation;
use crate::search::mate::MateProgress;
use crate::search::{
    CurrentThreadSearchControl, SearchClock, SearchEvent, SearchProgress, Searcher, alphabeta,
};

use super::{
    IdleAction, MAX_BYOYOMI_MARGIN_MS, MateRequest, SearchAction, SearchRequest, UsiProtocol,
    write_error,
};

/// One USI input line paired with its host receipt timestamp.
pub struct ReceivedLine {
    /// USI command line without a trailing newline.
    pub line: String,
    /// Receipt timestamp in milliseconds on the same monotonic clock as [`LocalHost::now_ms`].
    pub received_ms: f64,
}

/// Host interface providing the command inbox, output sink, monotonic clock, and yield hook for
/// [`LocalUsiSession`].
///
/// [`Sync`] is required so the search clock can share a reference to the host, even though every
/// method is invoked only on the thread running [`LocalUsiSession::drive`]. While yielded inside
/// [`LocalHost::yield_to_host`], the host may only enqueue incoming lines and must not re-enter
/// the same session.
pub trait LocalHost: Sync {
    /// Pops the oldest line from the inbox, or returns `None` when the inbox is empty.
    fn take_line(&self) -> Option<ReceivedLine>;
    /// Emits one USI output line without a trailing newline.
    fn emit_line(&self, line: &str);
    /// Returns a finite, non-negative, monotonically non-decreasing timestamp in milliseconds
    /// (such as `performance.now()`).
    fn now_ms(&self) -> f64;
    /// Yields control to the host event loop so newly arrived lines can enter the inbox before
    /// polling resumes.
    ///
    /// `ply` is the current search depth in plies from the root.
    fn yield_to_host(&self, ply: u32);
}

/// Evaluation source selected when constructing a [`LocalUsiSession`].
pub enum LocalEvaluation<'a> {
    /// Externally supplied NNUE file bytes verified against an expected SHA-256 digest.
    Nnue {
        /// Complete NNUE file bytes, including header and weights.
        bytes: &'a [u8],
        /// Expected SHA-256 digest of the entire file.
        expected_sha256: [u8; 32],
    },
    /// Embedded Piece-Square Table and Factorization Machine (PST+FM) weights compiled into
    /// `minase`.
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFm,
}

/// Configuration required to construct a [`LocalUsiSession`].
pub struct LocalSessionConfig<'a> {
    /// Evaluation source validated and loaded during construction.
    pub evaluation: LocalEvaluation<'a>,
    /// Default transposition table size in MiB (`1 <= hash_default_mib <= hash_max_mib`).
    pub hash_default_mib: usize,
    /// Maximum allowed transposition table size in MiB.
    pub hash_max_mib: usize,
    /// Wall-clock interval between input polls during search; [`Duration::ZERO`] polls on every
    /// clock check.
    pub poll_interval: Duration,
    /// Default safety margin subtracted from byoyomi time in milliseconds (`0..=60_000`).
    pub byoyomi_margin_ms: u64,
}

/// Error returned when [`LocalUsiSession::new`] rejects a configuration or evaluation source.
#[derive(Debug)]
pub enum LocalSessionConfigError {
    /// The default or maximum transposition table size is invalid or overflows byte sizing.
    InvalidHashRange {
        /// Configured default size in MiB.
        default_mib: usize,
        /// Configured maximum size in MiB.
        max_mib: usize,
    },
    /// The configured `ByoyomiMargin` default exceeds the declarable maximum (`60,000` ms).
    InvalidByoyomiMargin(u64),
    /// Decoding the supplied NNUE network bytes failed.
    NetworkFormat(FormatError),
    /// The full-file SHA-256 digest of the decoded NNUE file did not match `expected`.
    NetworkChecksum {
        /// Expected SHA-256 digest supplied by the caller.
        expected: [u8; 32],
        /// Actual SHA-256 digest of `bytes`.
        actual: [u8; 32],
    },
    /// Decoding the embedded PST+FM weights failed.
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFormat(pst::Error),
}

impl fmt::Display for LocalSessionConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHashRange {
                default_mib,
                max_mib,
            } => write!(
                formatter,
                "invalid USI_Hash configuration: default {default_mib} MiB, maximum {max_mib} MiB"
            ),
            Self::InvalidByoyomiMargin(ms) => write!(
                formatter,
                "ByoyomiMargin default must be between 0 and {MAX_BYOYOMI_MARGIN_MS} ms, got {ms}"
            ),
            Self::NetworkFormat(error) => error.fmt(formatter),
            Self::NetworkChecksum { expected, actual } => {
                formatter.write_str("network SHA-256 mismatch: expected ")?;
                for byte in expected {
                    write!(formatter, "{byte:02x}")?;
                }
                formatter.write_str(", got ")?;
                for byte in actual {
                    write!(formatter, "{byte:02x}")?;
                }
                Ok(())
            }
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFormat(error) => write!(formatter, "embedded PST+FM: {error}"),
        }
    }
}

impl std::error::Error for LocalSessionConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NetworkFormat(error) => Some(error),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFormat(error) => Some(error),
            _ => None,
        }
    }
}

/// Error returned when a [`LocalHost`] supplies an invalid or non-monotonic timestamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostTimeError {
    /// Timestamp was negative, non-finite, or exceeded the representable nanosecond range.
    InvalidMilliseconds(f64),
    /// [`LocalHost::now_ms`] returned a timestamp earlier than a previous reading.
    ClockWentBackwards,
    /// A line's `received_ms` timestamp was later than [`LocalHost::now_ms`].
    ReceiptAfterClock,
    /// A `ponderhit` line's `received_ms` timestamp preceded the active `go` command's timestamp.
    PonderHitBeforeGo,
}

impl fmt::Display for HostTimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMilliseconds(ms) => write!(formatter, "invalid host timestamp: {ms} ms"),
            Self::ClockWentBackwards => formatter.write_str("host clock went backwards"),
            Self::ReceiptAfterClock => formatter.write_str("host received a line in the future"),
            Self::PonderHitBeforeGo => formatter.write_str("ponderhit timestamp precedes go"),
        }
    }
}

impl std::error::Error for HostTimeError {}

/// Reason [`LocalUsiSession::drive`] returned control to the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveStatus {
    /// The inbox is empty and no search is actively running; any held result carries over to the
    /// next call.
    Waiting,
    /// The session processed `quit` and stopped without consuming any remaining inbox lines.
    Quit,
}

/// Drives single-threaded alpha-beta and mate searches from USI commands supplied through a
/// [`LocalHost`] inbox.
///
/// See the [module documentation](crate::protocol::usi::local) for the full inbox, polling,
/// command-ordering, and configuration contracts.
///
/// # Examples
///
/// ```
/// use std::collections::VecDeque;
/// use std::sync::Mutex;
/// use std::time::Duration;
///
/// use minase::eval::nnue::input::FeatureSet;
/// use minase::eval::nnue::{LayerStackNetwork, LayerStackParameters, decode_network_file};
/// use minase::protocol::usi::local::{
///     DriveStatus, LocalEvaluation, LocalHost, LocalSessionConfig, LocalUsiSession, ReceivedLine,
/// };
///
/// struct MemoryHost {
///     inbox: Mutex<VecDeque<ReceivedLine>>,
///     outbox: Mutex<Vec<String>>,
/// }
///
/// impl LocalHost for MemoryHost {
///     fn take_line(&self) -> Option<ReceivedLine> {
///         self.inbox.lock().unwrap().pop_front()
///     }
///     fn emit_line(&self, line: &str) {
///         self.outbox.lock().unwrap().push(line.to_owned());
///     }
///     fn now_ms(&self) -> f64 {
///         1_000.0
///     }
///     fn yield_to_host(&self, _ply: u32) {}
/// }
///
/// let dims = FeatureSet::A.spec().dimensions();
/// let width = 2;
/// let bytes = LayerStackNetwork::new(LayerStackParameters {
///     width,
///     fv_scale: 16,
///     ft_biases: vec![0; width],
///     ft_weights: vec![0; dims * width],
///     psqt_bias: 0,
///     psqt_weights: vec![0; dims],
///     l1_biases: vec![0; 16],
///     l1_weights: vec![0; 16 * width],
///     l2_biases: vec![0; 32],
///     l2_weights: vec![0; 32 * 30],
///     output_bias: 0,
///     output_weights: vec![0; 32],
/// })?
/// .encode();
/// let expected_sha256 = *decode_network_file(&bytes)?.sha256();
///
/// let mut session = LocalUsiSession::new(LocalSessionConfig {
///     evaluation: LocalEvaluation::Nnue {
///         bytes: &bytes,
///         expected_sha256,
///     },
///     hash_default_mib: 1,
///     hash_max_mib: 4,
///     poll_interval: Duration::ZERO,
///     byoyomi_margin_ms: 50,
/// })?;
///
/// let commands = [
///     "usi",
///     "setoption name RuleSet value jcsa",
///     "isready",
///     "position startpos",
///     "go depth 1",
/// ];
/// let host = MemoryHost {
///     inbox: Mutex::new(
///         commands
///             .into_iter()
///             .map(|line| ReceivedLine {
///                 line: line.to_owned(),
///                 received_ms: 1_000.0,
///             })
///             .collect(),
///     ),
///     outbox: Mutex::new(Vec::new()),
/// };
///
/// assert_eq!(session.drive(&host)?, DriveStatus::Waiting);
/// {
///     let out = host.outbox.lock().unwrap();
///     assert!(out.iter().any(|line| line == "readyok"));
///     assert!(out.iter().any(|line| line.starts_with("bestmove ")));
/// }
///
/// host.inbox.lock().unwrap().push_back(ReceivedLine {
///     line: "quit".to_owned(),
///     received_ms: 1_000.0,
/// });
/// assert_eq!(session.drive(&host)?, DriveStatus::Quit);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct LocalUsiSession {
    protocol: UsiProtocol,
    poll_interval: Duration,
    output_buffer: Vec<u8>,
    quit: bool,
}

impl LocalUsiSession {
    /// Validates `config`, loads the selected evaluation source, and creates a session with no
    /// rule set configured yet.
    ///
    /// `USI_Hash` defaults and limits must be positive, and `hash_max_mib` must fit in `usize`
    /// when converted to bytes.
    ///
    /// # Errors
    ///
    /// Returns [`LocalSessionConfigError::InvalidHashRange`] if `hash_default_mib` is `0`,
    /// exceeds `hash_max_mib`, or `hash_max_mib * 1024 * 1024` overflows `usize`. Returns
    /// [`LocalSessionConfigError::InvalidByoyomiMargin`] if `byoyomi_margin_ms` exceeds `60_000`.
    /// Returns [`LocalSessionConfigError::NetworkFormat`] or
    /// [`LocalSessionConfigError::NetworkChecksum`] if [`LocalEvaluation::Nnue`] fails decoding or
    /// SHA-256 verification. With the `embedded-pst-search` feature enabled, returns
    /// `LocalSessionConfigError::EmbeddedPstFormat` if the embedded PST+FM weights fail to decode.
    pub fn new(config: LocalSessionConfig<'_>) -> Result<Self, LocalSessionConfigError> {
        if !(1..=config.hash_max_mib).contains(&config.hash_default_mib)
            || config.hash_max_mib.checked_mul(1024 * 1024).is_none()
        {
            return Err(LocalSessionConfigError::InvalidHashRange {
                default_mib: config.hash_default_mib,
                max_mib: config.hash_max_mib,
            });
        }
        if config.byoyomi_margin_ms > MAX_BYOYOMI_MARGIN_MS {
            return Err(LocalSessionConfigError::InvalidByoyomiMargin(
                config.byoyomi_margin_ms,
            ));
        }
        let evaluation = match config.evaluation {
            LocalEvaluation::Nnue {
                bytes,
                expected_sha256,
            } => {
                let network =
                    decode_network_file(bytes).map_err(LocalSessionConfigError::NetworkFormat)?;
                let actual = *network.sha256();
                if actual != expected_sha256 {
                    return Err(LocalSessionConfigError::NetworkChecksum {
                        expected: expected_sha256,
                        actual,
                    });
                }
                PreparedEvaluation::Nnue(network)
            }
            #[cfg(feature = "embedded-pst-search")]
            LocalEvaluation::EmbeddedPstFm => PreparedEvaluation::EmbeddedPstFm(
                pst::weights().map_err(LocalSessionConfigError::EmbeddedPstFormat)?,
            ),
        };
        let searcher = Searcher::AlphaBeta(alphabeta::Engine::with_evaluation(
            evaluation,
            config.hash_default_mib,
            config.hash_max_mib,
        ));
        let mut protocol = UsiProtocol::with_searcher(searcher);
        protocol.local = true;
        protocol.byoyomi_margin_ms = config.byoyomi_margin_ms;
        protocol.byoyomi_margin_default_ms = config.byoyomi_margin_ms;
        Ok(Self {
            protocol,
            poll_interval: config.poll_interval,
            output_buffer: Vec::new(),
            quit: false,
        })
    }

    /// Drains the host inbox and executes any requested alpha-beta or mate searches until the
    /// session is waiting or quits.
    ///
    /// Callers must not re-enter this method on the same session while an earlier call is running
    /// or suspended inside [`LocalHost::yield_to_host`]. Once `quit` has been handled, subsequent
    /// calls return `Ok(DriveStatus::Quit)` immediately.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] wrapping the underlying cause if the host reports an invalid or
    /// non-monotonic timestamp ([`HostTimeError`]), if `isready` arrives before `RuleSet` is set
    /// ([`RuleSetNotSet`](crate::protocol::RuleSetNotSet)), or if searcher preparation fails.
    pub fn drive(&mut self, host: &dyn LocalHost) -> io::Result<DriveStatus> {
        if self.quit {
            return Ok(DriveStatus::Quit);
        }
        let mut output = HostOutput {
            host,
            pending: &mut self.output_buffer,
        };
        loop {
            while let Some(line) = self.protocol.take_deferred_line() {
                match self.protocol.handle_idle_line(&line, &mut output)? {
                    IdleAction::Continue => {}
                    IdleAction::Quit => {
                        self.quit = true;
                        return Ok(DriveStatus::Quit);
                    }
                    IdleAction::Start(_) | IdleAction::StartMate(_) => {
                        unreachable!("go cannot be deferred during search");
                    }
                }
            }
            let Some((line, received_ns)) = take_line(host)? else {
                return Ok(DriveStatus::Waiting);
            };
            if self.protocol.has_active_search() {
                // この位置では探索の関数は走っておらず、結果の保留だけが残り得る。
                self.protocol.handle_searching_line(line, &mut output)?;
                continue;
            }
            match self.protocol.handle_idle_line(&line, &mut output)? {
                IdleAction::Continue => {}
                IdleAction::Start(request) => run_search(
                    &mut self.protocol,
                    &mut output,
                    host,
                    received_ns,
                    self.poll_interval,
                    request,
                )?,
                IdleAction::StartMate(request) => run_mate_search(
                    &mut self.protocol,
                    &mut output,
                    host,
                    received_ns,
                    self.poll_interval,
                    &request,
                )?,
                IdleAction::Quit => {
                    self.quit = true;
                    return Ok(DriveStatus::Quit);
                }
            }
        }
    }
}

fn take_line(host: &dyn LocalHost) -> io::Result<Option<(String, u64)>> {
    host.take_line()
        .map(|input| timestamp_ns(input.received_ms).map(|received_ns| (input.line, received_ns)))
        .transpose()
        .map_err(io::Error::other)
}

fn timestamp_ns(milliseconds: f64) -> Result<u64, HostTimeError> {
    if milliseconds < 0.0 {
        return Err(HostTimeError::InvalidMilliseconds(milliseconds));
    }
    Duration::try_from_secs_f64(milliseconds / 1000.0)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_nanos()).ok())
        .filter(|&ns| ns < u64::MAX)
        .ok_or(HostTimeError::InvalidMilliseconds(milliseconds))
}

struct HostClock<'a> {
    host: &'a dyn LocalHost,
    control: &'a CurrentThreadSearchControl,
    origin_ns: u64,
    last_now_ns: AtomicU64,
    error: OnceLock<HostTimeError>,
}

impl<'a> HostClock<'a> {
    fn new(
        host: &'a dyn LocalHost,
        control: &'a CurrentThreadSearchControl,
        origin_ns: u64,
    ) -> Result<Self, HostTimeError> {
        let now_ns = timestamp_ns(host.now_ms())?;
        if now_ns < origin_ns {
            return Err(HostTimeError::ReceiptAfterClock);
        }
        Ok(Self {
            host,
            control,
            origin_ns,
            last_now_ns: AtomicU64::new(now_ns),
            error: OnceLock::new(),
        })
    }

    fn checked_elapsed(&self) -> Result<Duration, HostTimeError> {
        let now_ns = timestamp_ns(self.host.now_ms())?;
        if now_ns < self.last_now_ns.load(Ordering::Relaxed) {
            return Err(HostTimeError::ClockWentBackwards);
        }
        self.last_now_ns.store(now_ns, Ordering::Relaxed);
        Ok(Duration::from_nanos(now_ns - self.origin_ns))
    }

    fn ponderhit(&self, received_ns: u64) -> Result<(), HostTimeError> {
        let hit = Duration::from_nanos(
            received_ns
                .checked_sub(self.origin_ns)
                .ok_or(HostTimeError::PonderHitBeforeGo)?,
        );
        if hit > self.checked_elapsed()? {
            return Err(HostTimeError::ReceiptAfterClock);
        }
        self.control.ponderhit(hit);
        Ok(())
    }
}

impl SearchClock for HostClock<'_> {
    fn elapsed(&self) -> Duration {
        if self.error.get().is_none() {
            match self.checked_elapsed() {
                Ok(elapsed) => return elapsed,
                Err(error) => {
                    let _ = self.error.set(error);
                    self.control.request_stop();
                }
            }
        }
        // 探索が停止判定を通って戻るまで時計の型を保つ。結果は捨て、記録した原因を返す。
        Duration::from_nanos(self.last_now_ns.load(Ordering::Relaxed) - self.origin_ns)
    }
}

fn run_search(
    protocol: &mut UsiProtocol,
    output: &mut dyn Write,
    host: &dyn LocalHost,
    origin_ns: u64,
    poll_interval: Duration,
    request: SearchRequest,
) -> io::Result<()> {
    let SearchRequest {
        mut searcher,
        snapshot,
        limits,
        search_id,
        ponder,
    } = request;
    let control = CurrentThreadSearchControl::new(ponder);
    let clock = match HostClock::new(host, &control, origin_ns) {
        Ok(clock) => clock,
        Err(error) => {
            protocol.abandon_search(search_id, searcher);
            return Err(io::Error::other(error));
        }
    };
    let (completion, callback_error) = {
        let callbacks = RefCell::new(SearchCallbacks::new(
            protocol,
            output,
            &clock,
            search_id,
            poll_interval,
        ));
        let completion = match &mut searcher {
            Searcher::AlphaBeta(engine) => engine.run_on_current_thread(
                &snapshot,
                &limits,
                &clock,
                &control,
                &mut |progress| callbacks.borrow_mut().progress(progress),
                &mut |ply| callbacks.borrow_mut().poll(ply),
            ),
            #[cfg(feature = "native")]
            Searcher::Mcts(_) => unreachable!("the local session only starts alpha-beta search"),
        };
        (completion, callbacks.into_inner().error)
    };
    if let Some(error) = callback_error.or_else(|| clock.error.get().copied().map(io::Error::other))
    {
        protocol.abandon_search(search_id, searcher);
        return Err(error);
    }
    let completion = match completion {
        Ok(completion) => completion,
        Err(error) => {
            protocol.abandon_search(search_id, searcher);
            return write_error(output, &error.to_string());
        }
    };
    protocol.handle_search_event(
        SearchEvent::Finished {
            search_id,
            partial_score: completion.partial_score,
            best_move: completion.result.best_move,
            score: completion.result.score,
            depth: completion.result.depth,
            nodes: completion.result.nodes,
            elapsed: completion.elapsed,
            lines: completion.lines,
            stop_reason: completion.stop_reason,
        },
        Some(searcher),
        output,
    )
}

fn run_mate_search(
    protocol: &mut UsiProtocol,
    output: &mut dyn Write,
    host: &dyn LocalHost,
    origin_ns: u64,
    poll_interval: Duration,
    request: &MateRequest,
) -> io::Result<()> {
    let search_id = request.search_id;
    let control = CurrentThreadSearchControl::new(false);
    let clock = match HostClock::new(host, &control, origin_ns) {
        Ok(clock) => clock,
        Err(error) => {
            protocol.abandon_mate_search(search_id);
            return Err(io::Error::other(error));
        }
    };
    let callbacks = RefCell::new(SearchCallbacks::new(
        protocol,
        output,
        &clock,
        search_id,
        poll_interval,
    ));
    let (result, timed_out) = request.solve(
        &clock,
        control.stop_flag(),
        &mut |progress| callbacks.borrow_mut().mate_progress(progress),
        Some(&mut |ply| callbacks.borrow_mut().poll(ply)),
    );
    let callbacks = callbacks.into_inner();
    if let Some(error) = callbacks
        .error
        .or_else(|| clock.error.get().copied().map(io::Error::other))
    {
        protocol.abandon_mate_search(search_id);
        return Err(error);
    }
    protocol.handle_mate_finished(search_id, result, timed_out, output)
}

struct SearchCallbacks<'a, 'host> {
    protocol: &'a mut UsiProtocol,
    output: &'a mut dyn Write,
    clock: &'a HostClock<'host>,
    search_id: u64,
    poll_interval: Duration,
    last_poll: Duration,
    stop_requested: bool,
    error: Option<io::Error>,
}

impl<'a, 'host> SearchCallbacks<'a, 'host> {
    fn new(
        protocol: &'a mut UsiProtocol,
        output: &'a mut dyn Write,
        clock: &'a HostClock<'host>,
        search_id: u64,
        poll_interval: Duration,
    ) -> Self {
        Self {
            protocol,
            output,
            clock,
            search_id,
            poll_interval,
            last_poll: Duration::ZERO,
            stop_requested: false,
            error: None,
        }
    }

    fn poll(&mut self, ply: u32) {
        if self.error.is_none()
            && self.clock.error.get().is_none()
            && let Err(error) = self.poll_input(ply)
        {
            self.error = Some(error);
            self.clock.control.request_stop();
        }
    }

    fn poll_input(&mut self, ply: u32) -> io::Result<()> {
        if self.stop_requested {
            return Ok(());
        }
        if !self.poll_interval.is_zero() {
            let elapsed = self.clock.checked_elapsed().map_err(io::Error::other)?;
            if elapsed - self.last_poll < self.poll_interval {
                return Ok(());
            }
            self.last_poll = elapsed;
        }
        let host = self.clock.host;
        host.yield_to_host(ply);
        while let Some((line, received_ns)) = take_line(host)? {
            match self.protocol.handle_searching_line(line, self.output)? {
                SearchAction::Continue => {}
                SearchAction::PonderHit => self
                    .clock
                    .ponderhit(received_ns)
                    .map_err(io::Error::other)?,
                SearchAction::Stop | SearchAction::Discard => {
                    self.stop_requested = true;
                    self.clock.control.request_stop();
                    break;
                }
            }
        }
        Ok(())
    }

    fn progress(&mut self, progress: SearchProgress) {
        if self.error.is_none()
            && self.clock.error.get().is_none()
            && let Err(error) = self.protocol.handle_search_event(
                SearchEvent::Progress {
                    search_id: self.search_id,
                    nodes: progress.nodes,
                    elapsed: progress.elapsed,
                    lines: progress.lines,
                },
                None,
                self.output,
            )
        {
            self.error = Some(error);
            self.clock.control.request_stop();
        }
    }

    fn mate_progress(&mut self, progress: MateProgress) {
        if self.error.is_none()
            && self.clock.error.get().is_none()
            && let Err(error) =
                self.protocol
                    .handle_mate_progress(self.search_id, progress, self.output)
        {
            self.error = Some(error);
            self.clock.control.request_stop();
        }
    }
}

struct HostOutput<'a> {
    host: &'a dyn LocalHost,
    pending: &'a mut Vec<u8>,
}

impl Write for HostOutput<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut tail = bytes;
        while let Some(index) = tail.iter().position(|&byte| byte == b'\n') {
            let (line, rest) = tail.split_at(index);
            if self.pending.is_empty() {
                self.host
                    .emit_line(std::str::from_utf8(line).map_err(io::Error::other)?);
            } else {
                self.pending.extend_from_slice(line);
                self.host
                    .emit_line(std::str::from_utf8(self.pending).map_err(io::Error::other)?);
                self.pending.clear();
            }
            tail = &rest[1..];
        }
        self.pending.extend_from_slice(tail);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
