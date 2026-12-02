//! 学習済みのネットや推論ランタイムを使わない試験用の評価器。

use super::{Evaluator, NnError, Query};

/// 各着手のlogitを0.0、価値を0.5にする試験用の評価器。
///
/// GPUのない環境でモンテカルロ木探索（MCTS）の単体試験に使い、
/// lc0のrandom/mockバックエンドと同じ役割を持つ。
#[derive(Default)]
pub struct UniformEvaluator;

impl Evaluator for UniformEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        for query in queries {
            logits.resize(logits.len() + query.moves.len(), 0.0);
            values.push(0.5);
        }
        Ok(())
    }
}

/// 先頭の着手のlogitをln(4)、残りを0.0、価値を0.5にする試験用の評価器。
pub struct NonUniformEvaluator;

impl Evaluator for NonUniformEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        UniformEvaluator.evaluate(queries, logits, values)?;
        let mut offset = 0;
        for query in queries {
            if !query.moves.is_empty() {
                logits[offset] = 4.0_f32.ln();
            }
            offset += query.moves.len();
        }
        Ok(())
    }
}
