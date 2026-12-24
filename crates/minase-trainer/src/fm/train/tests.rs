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

#[test]
fn first_five_embedding_gradients_distinguish_zero_and_nonzero() {
    for (a, embedding, expected) in [
        (
            [1.0; 5],
            [0.0; 5],
            Err(ContractError::ZeroGradient(GradientGroup::Embedding)),
        ),
        ([0.0; 5], [0.25, 0.0, 0.0, 0.0, 0.0], Ok(())),
        ([0.0; 5], [0.0, 0.0, 0.25, 0.0, 0.0], Ok(())),
        ([0.0; 5], [0.0, 0.0, 0.0, 0.0, 0.25], Ok(())),
    ] {
        let norms: [GradientNorm; 5] = std::array::from_fn(|i| GradientNorm {
            step: i as u64 + 1,
            a: a[i],
            embedding: embedding[i],
        });
        let mut recorded = Vec::new();
        for norm in &norms {
            assert_eq!(
                record_gradient_norm(&mut recorded, norm.clone()),
                if norm.step == 5 { expected } else { Ok(()) },
                "{embedding:?}, step {}",
                norm.step
            );
        }
        assert_eq!(recorded, norms);
    }
}
