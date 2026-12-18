//! A型の駒状態を所有者から見た段と中央からの距離に分け、係数を駒位置表の単位に直す。

use super::{Error, Result};
use minase::eval::features::{FEATURE_COUNT, PIECE_STATE_COUNT, piece_state};
use minase_core::{Color, Position, Square};
use serde::Serialize;

// 駒状態の順序は piece_state に従う。麒麟成りの獅子と鳳凰成りの奔王は同じ行を共有する。
const STATES: [usize; 21] = [
    10, 11, 20, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46,
];
pub(super) const KINDS: [&str; 21] = [
    "FreeKing",
    "King",
    "Lion",
    "Pawn",
    "GoBetween",
    "Lance",
    "ReverseChariot",
    "SideMover",
    "VerticalMover",
    "Bishop",
    "Rook",
    "DragonHorse",
    "DragonKing",
    "DrunkElephant",
    "FerociousLeopard",
    "BlindTiger",
    "CopperGeneral",
    "SilverGeneral",
    "GoldGeneral",
    "Kirin",
    "Phoenix",
];
pub(super) const RANK_PARAMETERS: usize = 21 * 7;
pub(super) const PARAMETERS: usize = RANK_PARAMETERS + 21 * 6;

const HORSE: usize = 37;
type Deltas = [i32; FEATURE_COUNT];

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "kind", content = "fv_scale", rename_all = "kebab-case")]
pub(super) enum Layout {
    Direct,
    LayerStack(i32),
}

fn indices(kind: usize, rank: usize, file: usize) -> [usize; 2] {
    let distance = if file < 6 { 5 - file } else { file - 6 };
    [
        kind * 7 + rank.min(6),
        RANK_PARAMETERS + kind * 6 + distance,
    ]
}

pub(super) struct Features {
    pub(super) counts: Box<[(usize, f64)]>,
    // 回帰中は q/90 を掛ける。単一の表しかない LayerStack では常に1。
    pub(super) q: f64,
}
impl Features {
    pub(super) fn new(position: &Position, layout: Layout) -> Self {
        let mut counts = [0_i16; PARAMETERS];
        for square in Square::all() {
            let Some(piece) = position.piece_at(square) else {
                continue;
            };
            let Ok(kind) = STATES.binary_search(&piece_state(piece)) else {
                continue;
            };
            let rank = if piece.color() == Some(Color::Black) {
                square.rank()
            } else {
                11 - square.rank()
            };
            let sign = if piece.color() == Some(position.side_to_move()) {
                1
            } else {
                -1
            };
            for i in indices(kind, usize::from(rank), usize::from(square.file())) {
                counts[i] += sign;
            }
        }
        let q = match layout {
            Layout::Direct => position.occupied().popcount().saturating_sub(2).min(90),
            Layout::LayerStack(_) => 90,
        };
        Self {
            counts: counts
                .into_iter()
                .enumerate()
                .filter(|&(_, x)| x != 0)
                .map(|(i, x)| (i, f64::from(x)))
                .collect(),
            q: f64::from(q),
        }
    }
    pub(super) fn correction(&self, theta: &[f64]) -> f64 {
        self.q / 90.0 * self.counts.iter().map(|&(i, x)| theta[i] * x).sum::<f64>()
    }
}

pub(super) fn by_square(theta: &[f64], layout: Layout) -> Result<Box<Deltas>> {
    let scale = match layout {
        Layout::Direct => 8,
        Layout::LayerStack(v) => v,
    };
    let mut delta = Box::new([0; FEATURE_COUNT]);
    for (kind, &state) in STATES.iter().enumerate() {
        for rank in 0..12 {
            for file in 0..12 {
                let [r, f] = indices(kind, rank, file);
                let value = (f64::from(scale) * (theta[r] + theta[f])).round_ties_even();
                // 相手側にも正負を反転して格納するため i32::MIN は使えない。
                if !value.is_finite() || value.abs() > f64::from(i32::MAX) {
                    return Err(Error::Range(KINDS[kind], value));
                }
                delta[state * 144 + rank * 12 + file] = value as i32;
                delta[(state + PIECE_STATE_COUNT) * 144 + (11 - rank) * 12 + file] =
                    -(value as i32);
            }
        }
    }
    Ok(delta)
}

// 棋譜の度数は持ち主を先手にそろえ、1筋の最下段から筋ごとに並べる。
// A型の行番号と違い、後手の升は180度回転する。
pub(super) fn count_horses(counts: &mut [u64; 144], ply: u16, position: &Position) {
    if !(20..=96).contains(&ply) || !ply.is_multiple_of(4) {
        return;
    }
    for sq in Square::all() {
        if let Some(piece) = position.piece_at(sq)
            && piece_state(piece) == HORSE
        {
            let i = usize::from(11 - sq.file()) * 12 + usize::from(sq.rank());
            counts[if piece.color() == Some(Color::Black) {
                i
            } else {
                143 - i
            }] += 1;
        }
    }
}

pub(super) struct HorseCounts {
    pub(super) cells: [u64; 144],
    total: i128,
}

impl HorseCounts {
    pub(super) fn new(cells: [u64; 144]) -> Result<Self> {
        let total = cells.iter().map(|&n| i128::from(n)).sum();
        if total == 0 {
            return Err(Error::NoHorses);
        }
        Ok(Self { cells, total })
    }

    // 144個のu64とi32の積和は符号を含めても104ビットで足りる。
    pub(super) fn apply(&self, delta: &mut Deltas) -> i32 {
        let mut sum = 0_i128;
        for (i, &count) in self.cells.iter().enumerate() {
            let row = HORSE * 144 + (i % 12) * 12 + (11 - i / 12);
            sum += i128::from(count) * i128::from(delta[row]);
        }
        let floor = sum.div_euclid(self.total);
        let twice = 2 * sum.rem_euclid(self.total);
        let up = twice > self.total || (twice == self.total && floor % 2 != 0);
        let mean = (floor + i128::from(up)) as i32;
        for (state, value) in [(HORSE, mean), (PIECE_STATE_COUNT + HORSE, -mean)] {
            delta[state * 144..(state + 1) * 144].fill(value);
        }
        mean
    }
}

#[cfg(test)]
mod tests;
