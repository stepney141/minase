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
    #[expect(clippy::disallowed_methods, reason = "本番の探索時計の起点を記録する")]
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl SearchClock for MonotonicClock {
    #[expect(clippy::disallowed_methods, reason = "本番の探索時計の経過時間を返す")]
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::SearchClock;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    /// テストが明示した経過時間だけを返す時計。
    pub(crate) struct ManualClock {
        nanos: AtomicU64,
    }

    impl ManualClock {
        pub(crate) fn new(elapsed: Duration) -> Self {
            Self {
                nanos: AtomicU64::new(elapsed.as_nanos().try_into().unwrap()),
            }
        }

        pub(crate) fn set(&self, elapsed: Duration) {
            let nanos = elapsed.as_nanos().try_into().unwrap();
            let previous = self.nanos.swap(nanos, Ordering::Relaxed);
            assert!(nanos >= previous, "manual clock must be monotonic");
        }
    }

    impl SearchClock for ManualClock {
        fn elapsed(&self) -> Duration {
            Duration::from_nanos(self.nanos.load(Ordering::Relaxed))
        }
    }
}

#[cfg(test)]
pub fn cfg_probe_only_for_tests() {}
