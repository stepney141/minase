//! 診断用の推論の失敗と、探索と共有する出力の検査。

use crate::nn::{NnError, Query};
use std::fmt;

/// Reasons why [`crate::search::Searcher::evaluate`] cannot run policy-value inference.
#[derive(Debug)]
pub enum EvaluationError {
    /// Alpha-beta searchers do not own a policy-value neural-network evaluator.
    UnsupportedSearch,
    /// The evaluator has not been prepared yet, or was invalidated after [`crate::search::Searcher::prepare`].
    NotPrepared,
    /// Running the evaluator or validating its output shapes and values failed.
    Inference(NnError),
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSearch => f.write_str("network evaluation requires --search mcts"),
            Self::NotPrepared => f.write_str("eval requires isready"),
            Self::Inference(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EvaluationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Inference(error) => Some(error),
            Self::UnsupportedSearch | Self::NotPrepared => None,
        }
    }
}

pub(super) fn validate_output_shape(
    queries: &[Query<'_>],
    logits: &[f32],
    values: &[f32],
) -> Result<(), NnError> {
    let total_logits = queries.iter().map(|query| query.moves.len()).sum::<usize>();
    for (name, expected, actual) in [
        ("values", queries.len(), values.len()),
        ("logits", total_logits, logits.len()),
    ] {
        if actual != expected {
            return Err(NnError::OutputShape {
                name,
                expected: [expected, 1],
                actual: vec![actual as i64, 1],
            });
        }
    }
    Ok(())
}
