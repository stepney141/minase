//! v0または初期PSTを用いた整数の駒除去参照。
use super::{
    Batch, Error, Result,
    batch::{FEATURE_COLUMNS, SENTINEL},
    model::{CANONICAL_ROWS, canonical},
};
use crate::error::ContractError;
use minase::eval::{
    features::{FEATURE_COUNT, PIECE_STATE_COUNT, mirror_feature},
    piece_values::piece_value_of_state,
};

const PHASE_DIVISOR: i64 = 90;
const EVALUATION_LIMIT: i64 = 28_999;

/// エンジンと共有するv0の駒価値を駒状態順に返す。
pub fn v0_piece_values() -> [i32; PIECE_STATE_COUNT] {
    std::array::from_fn(piece_value_of_state)
}

/// 鏡映共有の整数PST。1/8センチポーンの2端点を正準行で保持する。
#[derive(Clone, Debug)]
pub struct RemovalReference {
    rows: Vec<[i64; 2]>,
}
impl RemovalReference {
    /// 自駒の行に+8×value、相手駒に−8×valueを両端点へ同じ値で置き、先獅子の行は0とする。
    /// valueは[`v0_piece_values`]であり、表の単位は1/8センチポーンである。
    /// 評価の±28,999への切り詰めがなければ、自駒の除去は評価を下げ、相手駒の除去は上げる。
    /// 同時学習の参照にはこの表だけを使う。
    pub fn v0() -> Self {
        let values = v0_piece_values();
        let mut rows = vec![[0; 2]; CANONICAL_ROWS];
        for (row, value) in rows[..94 * 72].iter_mut().enumerate() {
            let sign = if row / (47 * 72) == 0 { 1 } else { -1 };
            *value = [sign * i64::from(values[row / 72 % 47]) * 8; 2];
        }
        Self { rows }
    }
    /// `--removal-reference init`に使う初期MNPTの整数PSTを受け取る。
    /// 鏡映対の値が異なれば`removal reference mirror sharing`エラーにし、平均して補わない。
    pub fn new(endpoints: &[[i16; 2]]) -> Result<Self> {
        if endpoints.len() != FEATURE_COUNT {
            return Err(Error::Invalid("removal reference length"));
        }
        let mut rows = vec![[0; 2]; CANONICAL_ROWS];
        for base in 0..FEATURE_COUNT {
            if endpoints[base] != endpoints[mirror_feature(base)] {
                return Err(Error::Contract(ContractError::AsymmetricReference));
            }
            rows[canonical(base)] = endpoints[base].map(i64::from);
        }
        Ok(Self { rows })
    }
    /// 参照表の1/8センチポーンの端点和Tから`X = q×T_mg + (90−q)×T_eg`と除去後のX′を求める。
    /// 差分は`clamp(trunc(X′/720), ±28,999) − clamp(trunc(X/720), ±28,999)`とする。
    /// 符号にはこの整数差分、大きさには切り捨て前の`|X′−X|/720`を使う。
    /// 評価上限で差分0になる除去は対象外である。
    pub fn deltas(&self, batch: &Batch, b: usize) -> Result<(Vec<i32>, Vec<f64>)> {
        if b >= batch.len() || self.rows.len() != CANONICAL_ROWS {
            return Err(Error::Invalid("removal reference shape or position"));
        }
        let columns = batch.columns_at(b);
        let row = |col: usize| {
            if columns[col] == SENTINEL {
                [0; 2]
            } else {
                self.rows[columns[col] as usize]
            }
        };
        let mut sums = [0_i64; 2];
        for col in 0..FEATURE_COLUMNS {
            for (s, value) in sums.iter_mut().zip(row(col)) {
                *s += value;
            }
        }
        let [q, after_q] = batch.phase_numerators()[b].map(i64::from);
        let before = q * sums[0] + (PHASE_DIVISOR - q) * sums[1];
        let integer = |x: i64| (x / (PHASE_DIVISOR * 8)).clamp(-EVALUATION_LIMIT, EVALUATION_LIMIT);
        let mut deltas = vec![0; 144];
        let mut magnitude = vec![0.0; 144];
        for col in 0..144 {
            let w = row(col);
            let after = after_q * (sums[0] - w[0]) + (PHASE_DIVISOR - after_q) * (sums[1] - w[1]);
            deltas[col] = (integer(after) - integer(before)) as i32;
            magnitude[col] = ((after - before) as f64 / (PHASE_DIVISOR * 8) as f64).abs();
        }
        Ok((deltas, magnitude))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Outcome, Sample};
    use minase::training::records::Origin;
    use minase_core::{Color, PieceCode, PieceKind, PositionBuilder, Square};

    #[test]
    fn v0_removal_reference_uses_centipawns_and_the_movers_sign() {
        let square = |file, rank| Square::new(file, rank).unwrap();
        let pieces = [
            (square(0, 0), Color::Black, PieceKind::King, 2_600),
            (square(11, 11), Color::White, PieceKind::King, 2_600),
            (square(2, 3), Color::Black, PieceKind::Pawn, 100),
            (square(8, 6), Color::White, PieceKind::Lion, 2_500),
        ];
        let reference = RemovalReference::v0();
        for side in Color::ALL {
            let mut builder = PositionBuilder::new(side);
            for (sq, color, kind, _) in pieces {
                builder
                    .put(sq, PieceCode::new(color, kind).unwrap())
                    .unwrap();
            }
            let position = builder.finish().unwrap();
            let mut with_lion_flag = position.clone();
            with_lion_flag.set_lion_capture(Some(square(5, 5))).unwrap();
            let samples = [position, with_lion_flag].map(|position| {
                Sample::from_position(&position, 0, Outcome::Draw, 0, 0, Origin::RandomSelfplay)
                    .unwrap()
            });
            let batch = Batch::from_records(&samples, &[0.0; 2], &[0; 2]).unwrap();
            let mut expected = vec![0; 144];
            for (sq, color, _, value) in pieces {
                expected[sq.dense_index()] = if color == side { -value } else { value };
            }
            for i in 0..2 {
                let (deltas, magnitudes) = reference.deltas(&batch, i).unwrap();
                assert_eq!(deltas, expected);
                assert!(
                    magnitudes
                        .into_iter()
                        .eq(expected.iter().map(|v| f64::from(v.abs())))
                );
            }
        }

        // Make the lion flag observable even if an erroneous row is the same
        // at both phase endpoints: ±1 cp alters a removal at the clipping edge.
        // 11×2500 + 1500 + 2×(500−503) + (385−380) = 28,999 cp.
        let mut builder = PositionBuilder::new(Color::Black);
        for (index, color, kind) in [
            (142, Color::Black, PieceKind::King),
            (143, Color::White, PieceKind::King),
            (12, Color::Black, PieceKind::FreeKing),
            (13, Color::Black, PieceKind::SideMover),
            (14, Color::Black, PieceKind::SideMover),
            (15, Color::Black, PieceKind::Kirin),
            (16, Color::White, PieceKind::DrunkElephant),
            (17, Color::White, PieceKind::DrunkElephant),
            (18, Color::White, PieceKind::BlindTiger),
        ]
        .into_iter()
        .chain((0..11).map(|i| (i, Color::Black, PieceKind::Lion)))
        {
            builder
                .put(
                    Square::from_dense(index).unwrap(),
                    PieceCode::new(color, kind).unwrap(),
                )
                .unwrap();
        }
        let mut position = builder.finish().unwrap();
        position.set_lion_capture(Some(square(5, 5))).unwrap();
        let sample =
            Sample::from_position(&position, 0, Outcome::Draw, 0, 0, Origin::RandomSelfplay)
                .unwrap();
        let batch = Batch::from_records(&[sample], &[0.0], &[0]).unwrap();
        let (deltas, magnitudes) = reference.deltas(&batch, 0).unwrap();
        assert_eq!((deltas[0], magnitudes[0]), (-2_500, 2_500.0));
        assert_eq!((deltas[143], magnitudes[143]), (0, 2_600.0));
    }
}
