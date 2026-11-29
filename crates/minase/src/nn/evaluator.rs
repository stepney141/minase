//! 合法手の方策logitと手番側の勝率をまとめて求める評価器。

use super::{INPUT_SIZE, NnError};
use minase_core::{Move, Position};
use std::time::Duration;

/// 1局面の評価の依頼。
pub struct Query<'a> {
    /// 評価する局面。
    pub position: &'a Position,
    /// 方策のlogitを求める着手。`position`の合法手であること。
    pub moves: &'a [Move],
}

/// 局面の束を評価し、指定した合法手の方策logitと手番側の勝率を返す。
///
/// 方策全体のラベルは35,856個である。ONNX Runtimeによる実装は、メタデータ`policy_labels`の
/// 表に従って詰めた16ビット浮動小数点（FP16）の出力を受け取り、各依頼の`moves`のラベルから
/// 詰めた後の添字を逆引きして、必要なlogitだけをf32へ変換して集める。
/// 非有限値の検査も、変換後のlogitとf32の価値だけに行う。
pub trait Evaluator {
    /// `queries`の各局面を評価する。
    ///
    /// `logits`と`values`を空にしてから、依頼の順に、各依頼の`moves`と同じ順の
    /// 方策logitを`logits`へ連結し、手番側の勝率（0〜1）を`values`へ1つずつ積む。
    /// `queries`が空なら、両方のVecを空にして成功する。
    ///
    /// # Errors
    /// ネットの評価に失敗した場合は[`NnError`]を返す。
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError>;

    /// [`Self::evaluate`]と同じ評価を行う。`input`は各局面を[符号化](super::encode)した
    /// [`INPUT_SIZE`]バイトの行を、依頼順に詰めたものとする。
    /// ネットの入力を使わない評価器は`queries`から評価してよい。
    ///
    /// # Errors
    /// `input`の長さが依頼数分の行と一致しない場合や評価に失敗した場合は[`NnError`]を返す。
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

    /// 直前の評価でネットを実行し、出力の形を検査した時間。未計測なら`None`を返す。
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
    use super::super::test_util::UniformEvaluator;
    use super::*;

    #[test]
    fn default_evaluate_encoded_rejects_wrong_lengths_and_accepts_complete_rows() {
        let position = Position::initial();
        let queries = [&position; 2].map(|position| Query {
            position,
            moves: &[],
        });
        let input = vec![0; 2 * INPUT_SIZE + 1];
        let mut evaluator = UniformEvaluator;
        let mut logits = Vec::new();
        let mut values = Vec::new();
        for bytes in [0, INPUT_SIZE, 2 * INPUT_SIZE - 1, input.len()] {
            assert!(matches!(
                evaluator.evaluate_encoded(&queries, &input[..bytes], &mut logits, &mut values),
                Err(NnError::EncodedInputLength { queries: 2, bytes: actual }) if actual == bytes
            ));
        }
        evaluator
            .evaluate_encoded(&queries, &input[..2 * INPUT_SIZE], &mut logits, &mut values)
            .unwrap();
        assert_eq!(values, [0.5; 2]);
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
