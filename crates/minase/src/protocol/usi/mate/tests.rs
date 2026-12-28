use super::*;
use std::sync::atomic::AtomicU64;

#[derive(Default)]
struct ManualClock(AtomicU64);

impl SearchClock for ManualClock {
    fn elapsed(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::Relaxed))
    }
}

impl ManualClock {
    fn advance_to_limit(&self) {
        self.0.store(1, Ordering::Relaxed);
    }
}

#[test]
fn mate_request_preserves_table_failure_before_expired_deadline() {
    let clock = ManualClock::default();
    clock.advance_to_limit();
    let stop = AtomicBool::new(false);
    let rules = MateRules::from(minase_core::Rules::JCSA);
    let position = super::super::parse_extended_sfen(
        "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let mut request = MateRequest {
        position,
        rules,
        goal: MateGoal::Any,
        hash_size_mib: 0,
        movetime: Some(Duration::from_millis(1)),
        nodes: None,
        max_ply: NonZeroU32::MIN,
        search_id: 1,
    };
    let (result, timed_out) = request.solve(&clock, &stop, &mut |_| {}, None);
    assert_eq!(
        result.err(),
        Some(MateSearchError::Table(MateSolverError::Empty))
    );
    assert!(!timed_out);
    assert!(!stop.load(Ordering::Relaxed));

    request.hash_size_mib = 1;
    let (result, timed_out) = request.solve(&clock, &stop, &mut |_| {}, None);
    assert!(result.is_ok());
    assert!(timed_out);
    assert!(stop.load(Ordering::Relaxed));
}

#[test]
fn deadline_sets_stop_before_computation_at_the_limit() {
    let clock = ManualClock::default();
    clock.advance_to_limit();
    let stop = AtomicBool::new(false);
    let (stopped_at_start, timed_out) =
        with_mate_deadline(&clock, &stop, Some(Duration::from_millis(1)), None, |_| {
            stop.load(Ordering::Relaxed)
        });
    assert!(stopped_at_start);
    assert!(timed_out);
}

#[test]
fn deadline_rechecks_after_computation_without_a_poll() {
    let clock = ManualClock::default();
    let stop = AtomicBool::new(false);
    let (stopped_at_start, timed_out) =
        with_mate_deadline(&clock, &stop, Some(Duration::from_millis(1)), None, |_| {
            let stopped = stop.load(Ordering::Relaxed);
            clock.advance_to_limit();
            stopped
        });
    assert!(!stopped_at_start);
    assert!(timed_out);
    assert!(stop.load(Ordering::Relaxed));
}

#[test]
fn deadline_polls_during_computation_without_a_host_callback() {
    let clock = ManualClock::default();
    let stop = AtomicBool::new(false);
    let (stopped_after_poll, timed_out) = with_mate_deadline(
        &clock,
        &stop,
        Some(Duration::from_millis(1)),
        None,
        |poll| {
            clock.advance_to_limit();
            poll.map(|poll| {
                poll(7);
                stop.load(Ordering::Relaxed)
            })
        },
    );
    assert_eq!(stopped_after_poll, Some(true));
    assert!(timed_out);
}

#[test]
fn deadline_does_not_stop_early_or_unbounded_computation() {
    for (limit, expected_poll) in [(Some(Duration::from_millis(2)), true), (None, false)] {
        let clock = ManualClock::default();
        let stop = AtomicBool::new(false);
        let (has_poll, timed_out) = with_mate_deadline(&clock, &stop, limit, None, |poll| {
            clock.advance_to_limit();
            poll.is_some()
        });
        assert_eq!(has_poll, expected_poll, "{limit:?}");
        assert!(!timed_out, "{limit:?}");
        assert!(!stop.load(Ordering::Relaxed), "{limit:?}");
    }
}

#[test]
fn deadline_checks_both_sides_of_host_poll() {
    for expires_before_poll in [false, true] {
        let clock = ManualClock::default();
        let stop = AtomicBool::new(false);
        let mut polled_at = None;
        let mut host_poll = |ply| {
            polled_at = Some(ply);
            clock.advance_to_limit();
        };
        let (stopped_after_poll, timed_out) = with_mate_deadline(
            &clock,
            &stop,
            Some(Duration::from_millis(1)),
            Some(&mut host_poll),
            |poll| {
                assert!(!stop.load(Ordering::Relaxed));
                if expires_before_poll {
                    clock.advance_to_limit();
                }
                poll.unwrap()(7);
                stop.load(Ordering::Relaxed)
            },
        );
        assert!(
            stopped_after_poll,
            "expired before poll: {expires_before_poll}"
        );
        assert!(timed_out);
        assert_eq!(polled_at, (!expires_before_poll).then_some(7));
    }
}
