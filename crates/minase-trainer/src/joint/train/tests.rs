use super::*;

#[test]
fn first_five_coefficient_gradients_distinguish_zero_and_nonzero() {
    for (pst, embedding, a, group) in [
        (1.0, 1.0, [0.0; 5], Some(GradientGroup::Coefficient)),
        (1.0, 1.0, [0.0, 0.0, 0.5, 0.0, 0.0], None),
        (1.0, 0.0, [0.0; 5], Some(GradientGroup::Embedding)),
        (0.0, 0.0, [0.0; 5], Some(GradientGroup::Pst)),
    ] {
        let mut recorded = Vec::new();
        for (i, a) in a.into_iter().enumerate() {
            let step = i as u64 + 1;
            let expected = match (step, group) {
                (5, Some(group)) => Err(ContractError::ZeroGradient(group)),
                _ => Ok(()),
            };
            assert_eq!(
                record_gradient_norm(
                    &mut recorded,
                    GradientNorm {
                        step,
                        pst,
                        embedding,
                        a
                    }
                ),
                expected,
                "step {step}"
            );
        }
        assert_eq!(recorded.last().unwrap().step, 5);
    }
}
