//! Batch evaluator abstraction for policy logits and side-to-move win probabilities.

use super::{INPUT_SIZE, NnError};
use minase_core::{Move, Position};
use std::time::Duration;

/// Evaluation request for a single position and its legal moves.
pub struct Query<'a> {
    /// Position to evaluate.
    pub position: &'a Position,
    /// Legal moves in `position` for which policy logits are requested.
    pub moves: &'a [Move],
}

/// Evaluates a batch of positions, returning legal-move policy logits and side-to-move win
/// probabilities.
///
/// The full policy space spans [`POLICY_SIZE`](super::POLICY_SIZE) (`35,856`) labels. The ONNX
/// Runtime implementation ([`OnnxEvaluator`](super::OnnxEvaluator)) receives packed `f16` outputs
/// indexed by the model's `policy_labels` metadata table, maps each requested legal move to its
/// packed index, converts only the requested logits to `f32`, and checks finiteness on the
/// extracted logits and the `f32` win probability.
///
/// # Examples
///
/// ```
/// use minase::nn::{Evaluator, NnError, Query, softmax};
/// use minase_core::{MoveGenerator, Position};
///
/// struct UniformEvaluator;
///
/// impl Evaluator for UniformEvaluator {
///     fn evaluate(
///         &mut self,
///         queries: &[Query<'_>],
///         logits: &mut Vec<f32>,
///         values: &mut Vec<f32>,
///     ) -> Result<(), NnError> {
///         logits.clear();
///         values.clear();
///         for query in queries {
///             logits.resize(logits.len() + query.moves.len(), 0.0);
///             values.push(0.5);
///         }
///         Ok(())
///     }
/// }
///
/// let pos = Position::initial();
/// let mut moves = Vec::new();
/// MoveGenerator::standard().generate_moves(&pos, &mut moves);
///
/// let mut evaluator = UniformEvaluator;
/// let mut logits = Vec::new();
/// let mut values = Vec::new();
/// evaluator.evaluate(
///     &[Query {
///         position: &pos,
///         moves: &moves,
///     }],
///     &mut logits,
///     &mut values,
/// )?;
///
/// assert_eq!(logits.len(), moves.len());
/// assert_eq!(values, vec![0.5]);
/// softmax(&mut logits);
/// assert!((logits.iter().sum::<f32>() - 1.0).abs() < 1e-6);
/// # Ok::<(), NnError>(())
/// ```
pub trait Evaluator {
    /// Evaluates every position in `queries`.
    ///
    /// Clears `logits` and `values` first, then processes `queries` in order: appends one policy
    /// logit per move in `query.moves` (matching move order) to `logits`, and pushes one
    /// side-to-move win probability in `[0.0, 1.0]` to `values`. When `queries` is empty, both
    /// vectors are cleared and `Ok(())` is returned.
    ///
    /// # Errors
    ///
    /// Returns [`NnError`] if inference fails, the batch exceeds evaluator limits, or any output
    /// violates the expected shape, finiteness, or range contract.
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError>;

    /// Evaluates `queries` with the output contract of [`Self::evaluate`], using pre-encoded input.
    ///
    /// Pack one [`INPUT_SIZE`]-byte row per position in query order using [`encode`](super::encode).
    /// The default implementation validates the input length and then evaluates from `queries`.
    ///
    /// # Errors
    ///
    /// Returns an [`NnError`] if `input` does not have exactly one row per query or evaluation fails.
    fn evaluate_encoded(
        &mut self,
        queries: &[Query<'_>],
        input: &[u8],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        validate_encoded_input_len(queries.len(), input.len())?;
        self.evaluate(queries, logits, values)
    }

    /// Returns the time spent running the network and checking output shapes in the last
    /// evaluation, or `None` if it was not measured.
    fn last_inference_time(&self) -> Option<Duration> {
        None
    }
}

pub(super) fn validate_encoded_input_len(queries: usize, bytes: usize) -> Result<(), NnError> {
    if queries.checked_mul(INPUT_SIZE) == Some(bytes) {
        Ok(())
    } else {
        Err(NnError::EncodedInputLength { queries, bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::test_util::{position, sq};
    use minase_core::{Color, PieceKind};

    struct RankEvaluator;

    impl Evaluator for RankEvaluator {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), NnError> {
            logits.clear();
            values.clear();
            for query in queries {
                logits.extend(query.moves.iter().map(|mv| f32::from(mv.to.rank())));
                values.push(match query.position.side_to_move() {
                    Color::Black => 0.25,
                    Color::White => 0.75,
                });
            }
            Ok(())
        }
    }

    #[test]
    fn default_evaluate_encoded_rejects_wrong_lengths_and_keeps_query_and_move_order() {
        let from = sq(5, 5);
        let black = position(Color::Black, &[(from, Color::Black, PieceKind::Rook)]);
        let white = position(Color::White, &[(from, Color::White, PieceKind::Rook)]);
        let to_rank = |rank| Move {
            from,
            mid: None,
            to: sq(5, rank),
            promote: false,
        };
        let black_moves = [6, 2, 4].map(to_rank);
        let white_moves = [8, 1, 3, 7, 10].map(to_rank);
        let queries = [
            Query {
                position: &black,
                moves: &black_moves,
            },
            Query {
                position: &black,
                moves: &[],
            },
            Query {
                position: &white,
                moves: &white_moves,
            },
        ];
        let input = vec![0; 3 * INPUT_SIZE + 1];
        let mut evaluator = RankEvaluator;
        let mut logits = vec![7.0; 20];
        let mut values = vec![9.0; 10];
        for bytes in [
            0,
            INPUT_SIZE,
            2 * INPUT_SIZE,
            3 * INPUT_SIZE - 1,
            input.len(),
        ] {
            assert!(matches!(
                evaluator.evaluate_encoded(&queries, &input[..bytes], &mut logits, &mut values),
                Err(NnError::EncodedInputLength { queries: 3, bytes: actual }) if actual == bytes
            ));
        }
        evaluator
            .evaluate_encoded(&queries, &input[..3 * INPUT_SIZE], &mut logits, &mut values)
            .unwrap();
        assert_eq!(logits, [6.0, 2.0, 4.0, 8.0, 1.0, 3.0, 7.0, 10.0]);
        assert_eq!(values, [0.25, 0.25, 0.75]);
        assert!(matches!(
            evaluator.evaluate_encoded(&[], &input[..1], &mut logits, &mut values),
            Err(NnError::EncodedInputLength {
                queries: 0,
                bytes: 1
            })
        ));
        evaluator
            .evaluate_encoded(&[], &[], &mut logits, &mut values)
            .unwrap();
        assert!(logits.is_empty() && values.is_empty());
    }
}
