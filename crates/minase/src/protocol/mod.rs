//! Protocol-independent game state machine and USI/CECP protocol adapters.
//!
//! [`Engine`] owns the [`minase_core::Game`] together with active and pending rule sets. Protocol
//! adapters ([`UsiProtocol`] and, when the `native` feature is enabled, `cecp::CecpProtocol`) do
//! not instantiate an [`Engine`] until they accept the first valid rule specification.
//!
//! Adapters parse incoming lines and format outgoing responses, delegating move and position
//! notation conversion to [`minase_core::notation`]. Search startup, cancellation, and result
//! handling are driven directly by each adapter through [`crate::search`] rather than passed
//! through [`EngineCommand`].
//!
//! [`Engine`] enforces a strict transactional boundary so rejected commands never mutate game
//! state, while protocol-level tolerances such as ignoring unknown option names remain inside the
//! adapters.

// 探索の起動、停止、および結果受領を EngineCommand に入れず各アダプターから crate::search を
// 直接呼ぶ理由は docs/adr/call-search-from-protocol-modules.md にある。

use std::error::Error;
use std::fmt;
use std::io::{self, BufRead, Write};

#[cfg(feature = "native")]
pub mod cecp;
pub mod engine;
pub mod usi;

#[cfg(feature = "native")]
pub use cecp::CecpProtocol;
pub use engine::{Engine, EngineCommand, EngineLifecycle, EngineReply, RejectReason};
pub use usi::UsiProtocol;

/// Error returned when a command requires `RuleSet` before any valid rule set has been configured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleSetNotSet;

impl fmt::Display for RuleSetNotSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("required option RuleSet is not set")
    }
}

impl Error for RuleSetNotSet {}

/// `io::Error::source`から規則未設定の原因を取得できるように包む。
#[derive(Debug)]
struct SessionError(RuleSetNotSet);

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

impl From<RuleSetNotSet> for io::Error {
    fn from(error: RuleSetNotSet) -> Self {
        Self::other(SessionError(error))
    }
}

// 実バイナリは標準入力の専用スレッドと UsiProtocol::run_channel または CecpProtocol::run_channel を使い、
// 探索中も入力を受ける。台本テストはこの並行処理を覆わないため、入力スレッドや run_channel を変えた場合は、
// 実バイナリで時計つき go と stop、go infinite と stop、探索中の quit を確かめる。
// 理由は docs/adr/call-search-from-protocol-modules.md にある。

/// Sequential protocol session runner for scripted input streams.
///
/// [`Self::run`] reads and processes input lines strictly in arrival order. For interactive
/// sessions that must accept commands such as `stop` or `quit` while a search is running, drive
/// [`UsiProtocol::run_channel`] (or `CecpProtocol::run_channel` with the `native` feature) from a
/// dedicated reader thread, or use [`usi::local::LocalUsiSession`] in single-threaded hosts.
pub trait Protocol {
    /// Runs the protocol session until end-of-file or a quit command.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if reading from `input`, writing to `output`, or running a search
    /// fails. When `RuleSet` has not been configured yet, USI `isready` and CECP `new` flush
    /// their error notification and return an [`io::Error`] whose [`Error::source`] is
    /// [`RuleSetNotSet`].
    fn run(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<()>;
}
