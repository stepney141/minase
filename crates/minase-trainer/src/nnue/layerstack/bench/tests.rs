use super::*;
use crate::nnue::data::synthetic::synthetic_batch;
use std::{cell::RefCell, time::Duration};

#[test]
fn layerstack_cpu_bench_reports_backward_and_optimizer_intervals() {
    let batch = synthetic_batch(FeatureSet::A, 1, 1).unwrap();
    let scale = Scale::new(1072.65, 8).unwrap();
    let mut execution = Execution::Cpu {
        weights: Box::new(Parameters::zeros()),
        optimizer: Box::new(AdamW::new(OptimizerConfig::default()).unwrap()),
        scale,
        loss: LossKind::Mse,
    };
    let start = crate::test_support::instant_anchor();
    let instants = RefCell::new([0, 4, 7, 9].into_iter());
    let now = || start + Duration::from_millis(instants.borrow_mut().next().unwrap());
    let timing = execution.update(&batch, &[0.5], &now).unwrap();
    assert_eq!(
        (timing.forward, timing.backward, timing.optimizer),
        (0.0, 4.0, 2.0)
    );
}
