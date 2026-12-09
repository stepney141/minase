#[allow(dead_code)]
mod probes {
    use super::super::clock::{MonotonicClock, SearchClock};
    use std::thread::sleep as nap;
    use std::time::{Duration, Instant};

    fn production_clock() {
        let _ = MonotonicClock::new();
    }

    #[test]
    #[deny(clippy::disallowed_methods)]
    fn test_clock() {
        let _ = MonotonicClock::new();
    }

    fn direct_sleep() {
        std::thread::sleep(Duration::ZERO);
    }

    fn alias() {
        nap(Duration::ZERO);
    }

    fn function_values() {
        let _f = std::thread::sleep;
        let _ = (0..1).map(|_| ()).map(|()| Instant::now());
        let _ = Some(()).map(|()| ()).map(|()| Instant::now());
        let _ = Some(()).map(|()| Instant::now).map(|f| f());
        let _ = true.then(Instant::now);
    }

    fn elapsed(instant: Instant) {
        let _ = instant.elapsed();
    }

    #[cfg(feature = "search-stats")]
    fn search_stats_only() {
        std::thread::sleep(Duration::ZERO);
    }

    #[cfg(feature = "embedded-pst-search")]
    fn embedded_only() {
        std::thread::sleep(Duration::ZERO);
    }

    struct ManualClock(Duration);

    impl SearchClock for ManualClock {
        fn elapsed(&self) -> Duration {
            self.0
        }
    }

    fn manual_elapsed() {
        let clock = ManualClock(Duration::ZERO);
        let _ = clock.elapsed();
    }
}
