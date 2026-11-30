//! Batch evaluator abstraction for policy logits and side-to-move win probabilities.

use super::NnError;
use minase_core::{Move, Position};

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
}
