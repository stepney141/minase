use super::*;

#[test]
fn first_five_gradients_reject_any_all_zero_group() {
    use GradientGroup::{Coefficient, Embedding, Pst};

    let zero = [0.0; 5];
    let nonzero = [1.0; 5];
    let first = [1.0, 0.0, 0.0, 0.0, 0.0];
    let middle = [0.0, 0.0, 1.0, 0.0, 0.0];
    let last = [0.0, 0.0, 0.0, 0.0, 1.0];
    for (case, pst, embedding, a, groups) in [
        ("zero PST", zero, nonzero, nonzero, &[Pst][..]),
        ("zero embedding", nonzero, zero, nonzero, &[Embedding]),
        ("zero coefficient", nonzero, nonzero, zero, &[Coefficient]),
        (
            "two zero groups",
            nonzero,
            zero,
            zero,
            &[Embedding, Coefficient],
        ),
        (
            "three zero groups",
            zero,
            zero,
            zero,
            &[Pst, Embedding, Coefficient],
        ),
        ("first nonzero", first, first, first, &[]),
        ("middle nonzero", middle, middle, middle, &[]),
        ("last nonzero", last, last, last, &[]),
    ] {
        let norms: [GradientNorm; 5] = std::array::from_fn(|i| GradientNorm {
            step: i as u64 + 1,
            pst: pst[i] * 0.25,
            embedding: embedding[i] * 0.5,
            a: a[i] * 0.75,
        });
        let mut recorded = Vec::new();
        for norm in &norms {
            let expected = if norm.step == 5 { groups } else { &[] };
            let result = record_gradient_norm(&mut recorded, norm.clone());
            let matches = match &result {
                Ok(()) => expected.is_empty(),
                Err(ContractError::ZeroGradient(group)) => expected.contains(group),
                Err(_) => false,
            };
            assert!(
                matches,
                "{case}, step {}: expected zero-gradient groups {expected:?}, got {result:?}",
                norm.step
            );
        }
        assert_eq!(recorded, norms, "{case}");
    }
}
