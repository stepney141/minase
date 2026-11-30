//! 探索と先読み的中の経過時間を同じ起点から測る時計。

use std::time::{Duration, Instant};

/// Monotonic clock measuring elapsed time from the start of a search.
pub trait SearchClock: Send + Sync {
    /// Returns the elapsed duration since the search start origin.
    fn elapsed(&self) -> Duration;
}

/// OSの時計が使える経路で、スレッド生成前の起点から実時間を測る。
pub(crate) struct MonotonicClock {
    started: Instant,
}

impl MonotonicClock {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl SearchClock for MonotonicClock {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}
