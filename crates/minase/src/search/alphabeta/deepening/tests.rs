use super::*;

#[test]
fn next_ponder_iteration_uses_completed_budget_and_stability() {
    let ms = Duration::from_millis;
    let mut budgets = IterationBudgets::new(Some(TimeBudget {
        soft: ms(1000),
        hard: ms(4000),
        deadline: false,
    }));
    budgets.scale(&[1500], 2);

    for stable in [true, false] {
        let started = ms(12_000);
        let iteration = budgets
            .next_ponder_iteration(started, stable, false)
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
    }
    assert!(
        IterationBudgets::new(None)
            .next_ponder_iteration(ms(12_000), false, false)
            .is_none()
    );
}
