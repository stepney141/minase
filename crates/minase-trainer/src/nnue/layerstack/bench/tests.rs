use super::*;
use std::{cell::Cell, time::Duration};

#[test]
fn cpu_bench_reports_backward_and_optimizer_intervals() {
    let clock = Cell::new(crate::test_support::instant_anchor());
    let advance = |ms| clock.set(clock.get() + Duration::from_millis(ms));
    let timing = Timing::measure_cpu(
        &|| clock.get(),
        &mut (),
        |()| {
            advance(8);
            Ok((0.125, ()))
        },
        |(), ()| {
            advance(4);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        (
            timing.forward,
            timing.backward,
            timing.optimizer,
            timing.loss
        ),
        (0.0, 8.0, 4.0, 0.125)
    );
}
