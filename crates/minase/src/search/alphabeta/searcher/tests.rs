use super::*;

fn ponder_iteration(started_ms: u64) -> PonderIteration {
    PonderIteration {
        started: Duration::from_millis(started_ms),
        stable: false,
        mate_early_stop: false,
        checked: false,
        budget: TimeBudget {
            soft: Duration::from_millis(100),
            hard: Duration::from_millis(400),
            deadline: false,
        },
    }
}

#[test]
fn hit_rechecks_only_iterations_started_before_hit() {
    let hit = Duration::from_secs(1);
    // IterationRatioが下限の150%でも、950 msからの予測完了時刻は1425 msとなり、
    // 締切の1400 msを越える。100 msなら範囲内のどの倍率でも締切に収まる。
    for (started_ms, stops) in [(100, false), (950, true), (1000, false), (1001, false)] {
        assert_eq!(ponder_iteration(started_ms).stops_on_hit(hit), stops);
    }
}

#[test]
fn stable_ponder_iteration_also_checks_the_soft_prediction_deadline() {
    let hit = Duration::from_secs(1);
    // 予測時刻をsoft（1100 ms）とhard（1400 ms）の間へ置く。
    let started_ms = 1200 * 100 / params::iteration_ratio() as u64;
    for (stable, stops) in [(false, false), (true, true)] {
        let mut iteration = ponder_iteration(started_ms);
        iteration.stable = stable;
        assert_eq!(iteration.stops_on_hit(hit), stops);
    }
}

#[test]
fn hit_does_not_recheck_a_ponder_iteration_that_already_fit() {
    let hit = Duration::from_secs(1);
    let mut iteration = ponder_iteration(100);
    assert!(!iteration.stops_on_hit(hit));
    // 未検査なら予測が上限を越える値に差し替え、検査済みの反復を再判定しないことを確かめる。
    iteration.started = Duration::from_millis(950);
    assert!(!iteration.stops_on_hit(hit));
}

#[test]
fn hit_stops_for_mate_even_when_the_prediction_fits() {
    let mut iteration = ponder_iteration(100);
    iteration.mate_early_stop = true;
    assert!(iteration.stops_on_hit(Duration::from_secs(1)));
}

#[test]
fn clock_stop_checks_hard_deadline_before_ponder_recheck() {
    let ms = Duration::from_millis;
    let (hit, hard) = (ms(1000), ms(400));
    let mut iteration = ponder_iteration(950);
    assert_eq!(
        clock_stop_reason(ms(1400), hit, hard, Some(&mut iteration)),
        Some(StopReason::HardLimit),
    );
    assert_eq!(
        clock_stop_reason(ms(1399), hit, hard, Some(&mut iteration)),
        Some(StopReason::SoftLimit),
    );
    assert_eq!(clock_stop_reason(ms(1399), hit, hard, None), None);
    assert_eq!(
        clock_stop_reason(ms(1400), hit, hard, None),
        Some(StopReason::HardLimit),
    );
}

#[test]
fn deadline_only_budget_skips_recheck_but_keeps_hard_limit() {
    let ms = Duration::from_millis;
    for stable in [false, true] {
        let mut iteration = ponder_iteration(950);
        iteration.stable = stable;
        iteration.budget.deadline = true;
        iteration.budget.soft = iteration.budget.hard;
        assert_eq!(
            clock_stop_reason(ms(1399), ms(1000), ms(400), Some(&mut iteration)),
            None,
        );
        assert_eq!(
            clock_stop_reason(ms(1400), ms(1000), ms(400), Some(&mut iteration)),
            Some(StopReason::HardLimit),
        );
    }
}
