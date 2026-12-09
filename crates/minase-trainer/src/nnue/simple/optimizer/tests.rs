use super::*;
use Parameter as P;

#[test]
fn adam_coefficients_reject_unrepresentable_effective_rates() {
    let default = OptimizerConfig::default().ft;
    for multiplier in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            Coefficients::new(1, default, multiplier),
            Err(Error::Invalid("learning rate multiplier"))
        ));
    }
    for (group, multiplier) in [
        (default, f64::from_bits(1)),
        (default, 1e-60),
        (
            AdamWGroup {
                lr: f64::MAX,
                weight_decay: 0.0,
            },
            2.0,
        ),
        (
            AdamWGroup {
                lr: 1e40,
                weight_decay: 0.0,
            },
            1.0,
        ),
        (
            AdamWGroup {
                lr: 1.0,
                weight_decay: f64::MAX,
            },
            1.0,
        ),
    ] {
        assert!(matches!(
            Coefficients::new(1, group, multiplier),
            Err(Error::Invalid(
                "AdamW scaled learning rate or decay overflow"
            ))
        ));
    }
    let minimum = AdamWGroup {
        lr: f64::from(f32::from_bits(1)),
        weight_decay: 0.0,
    };
    assert_eq!(Coefficients::new(1, minimum, 1.0).unwrap().lr.to_bits(), 1);
}

#[test]
fn adam_scalar_updates_both_moments_and_bias_correction() {
    let group = AdamWGroup {
        lr: 0.02,
        weight_decay: 0.25,
    };
    let (mut weight, mut m, mut v) = (0.25, 0.0, 0.0);
    // AdamW with half the base rate. The second gradient differs from the first,
    // and zero on the third update still decays the moments and moves the weight.
    let mut expected = 0.25_f64;
    for (step, gradient, mean, square, bias_mean, bias_square) in [
        (1, 0.5, 0.05, 0.00025_f64, 0.1, 0.001),
        (2, -0.25, 0.02, 0.00031225, 0.19, 0.001999),
        (3, 0.0, 0.018, 0.00031193775, 0.271, 0.002997001),
    ] {
        Coefficients::new(step, group, 0.5)
            .unwrap()
            .update(&mut weight, gradient, &mut m, &mut v);
        expected =
            0.9975 * expected - 0.01 * (mean / bias_mean) / ((square / bias_square).sqrt() + 1e-8);
        assert!(
            (f64::from(weight) - expected).abs() < 2e-7,
            "step {step}: {weight} vs {expected}"
        );
        assert!((f64::from(m) - mean).abs() < 1e-8, "step {step}: m={m}");
        assert!((f64::from(v) - square).abs() < 1e-10, "step {step}: v={v}");
    }
}

#[test]
fn real_rows_require_marks_for_signed_zero_moments_and_outliers() {
    let mut weights = Parameters::zeros(2).unwrap();
    let mut adam = AdamW::new(OptimizerConfig::default(), 2).unwrap();
    let limit = 112.0_f32 / 127.0;
    weights[P::FtWeights][..2].copy_from_slice(&[-limit, limit]);
    adam.m[P::FtWeights][3] = 0.125;
    adam.m[P::FtWeights][4] = -0.0;
    adam.v[P::FtWeights][7] = 0.25;
    adam.v[P::FtWeights][8] = -0.0;
    weights[P::FtWeights][11] = 0.9;
    weights[P::FtWeights][12] = -0.9;
    weights[P::FtVirtual][14] = 1.0;
    adam.m[P::FtVirtual][15] = -0.0;

    let mut marks = initial_marks(&weights, Some(&adam));
    assert_eq!(
        &marks[..8],
        &[false, true, true, true, true, true, true, false]
    );
    assert!(marks[8..].iter().all(|&marked| !marked));
    for row in 1..=6 {
        marks[row] = false;
        assert!(
            matches!(validate_marks(&weights, &adam, &marks), Err(Error::UnmarkedFtRow(actual)) if actual == row)
        );
        marks[row] = true;
    }
}
