use super::*;
use std::{cell::Cell, time::Duration};

#[test]
fn layerstack_cpu_update_reports_loss_and_intervals_and_updates_weights() {
    let batch = crate::nnue::data::synthetic::synthetic_batch(FeatureSet::A, 1, 1).unwrap();
    let mut execution = Execution::Cpu {
        weights: Box::new(Parameters::zeros()),
        optimizer: Box::new(AdamW::new(OptimizerConfig::default()).unwrap()),
        scale: Scale::new(1072.65).unwrap(),
    };
    let start = crate::test_support::instant_anchor();
    let clock = Cell::new(start);
    // Any complete interval has positive duration; no fixed read count or order.
    let now = || {
        let time = clock.get();
        clock.set(time + Duration::from_millis(1));
        time
    };
    let timing = execution.update(&batch, &[1.0], &now).unwrap();
    // The zero network predicts 1/2. Its squared error is 1/4, and the
    // first bias-corrected AdamW update of L3Bias is approximately +0.001.
    assert_eq!(timing.loss, 0.25);
    let Execution::Cpu { weights, .. } = execution else {
        unreachable!("CPU update cannot change devices");
    };
    let bias = weights[Parameter::L3Bias][0];
    assert!((bias - 0.001).abs() < 1e-8, "updated L3 bias: {bias}");
    assert!(
        clock.get() > start,
        "CPU update did not read the supplied clock"
    );
    assert!(timing.backward > 0.0, "backward: {}", timing.backward);
    assert!(timing.optimizer > 0.0, "optimizer: {}", timing.optimizer);
}
