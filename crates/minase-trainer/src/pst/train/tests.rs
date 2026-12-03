use super::*;
use crate::nn::{BestEpoch, checkpoint::Configuration};

#[test]
fn patience_takes_precedence_over_epoch_budget() {
    let mut progress = Progress {
        epoch: 4,
        best: Some(BestEpoch {
            epoch: 3,
            validation_loss: 0.5,
        }),
        elapsed_seconds: 0.0,
        seed: 1,
        config: Configuration::from_document(
            &json!({"settings": {}, "inputs": {}, "preprocessing": {}}),
        )
        .unwrap(),
    };
    assert_eq!(epoch_stop_reason(&progress, 5, 2), None);
    assert_eq!(
        epoch_stop_reason(&progress, 4, 2),
        Some(StopReason::MaxEpochs)
    );
    progress.epoch = 5;
    assert_eq!(
        epoch_stop_reason(&progress, 5, 2),
        Some(StopReason::EarlyStopping)
    );
}
