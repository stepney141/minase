use super::*;

#[test]
fn next_iteration_start_uses_scaled_soft_budget() {
    let ms = Duration::from_millis;
    let mut budgets = IterationBudgets::new(Some(TimeBudget {
        soft: ms(1000),
        hard: ms(7000),
        deadline: false,
    }));
    let hit = ms(100);
    let elapsed = ms(1100);
    assert_eq!(
        budgets.can_start_next_iteration(elapsed, hit, false),
        Some(false)
    );

    budgets.scale(&[1500], 2);
    assert_eq!(
        budgets.can_start_next_iteration(elapsed, hit, false),
        Some(true)
    );
    assert_eq!(
        budgets.can_start_next_iteration(ms(1600), hit, false),
        Some(false)
    );
}

#[test]
fn next_ponder_iteration_uses_completed_budget_and_stability() {
    let ms = Duration::from_millis;
    let mut budgets = IterationBudgets::new(Some(TimeBudget {
        soft: ms(1000),
        hard: ms(4000),
        deadline: false,
    }));
    budgets.scale(&[1500], 2);

    for (stable, mate_early_stop) in [(true, false), (false, true)] {
        let started = ms(12_000);
        let iteration = budgets
            .next_ponder_iteration(started, stable, mate_early_stop)
            .unwrap();
        assert_eq!(
            iteration.budget,
            TimeBudget {
                soft: ms(1500),
                hard: ms(4000),
                deadline: false,
            },
        );
        assert_eq!(iteration.stable, stable);
        assert_eq!(iteration.started, started);
        assert!(!iteration.checked);
        assert_eq!(iteration.mate_early_stop, mate_early_stop);
    }
    assert!(
        IterationBudgets::new(None)
            .next_ponder_iteration(ms(12_000), false, false)
            .is_none()
    );
}
