use std::cmp::Reverse;

use minase_core::{Color, PieceCode, PieceKind, Square};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FinishScore(u16, u16, Reverse<u16>, u16);

impl FinishScore {
    pub(super) const WORST: Self = Self(u16::MAX, u16::MAX, Reverse(0), u16::MAX);
}

// 比較順は駒数の昇順、占有升を囲む最小長方形の面積の昇順、
// 攻め方の駒の値の和の降順、受け方の駒の値の和の昇順。
// 駒の値は成る前の種類の番号の2倍。成駒には5を足し、成り権の保留には足さない。
pub(super) fn finish_score(
    pieces: impl IntoIterator<Item = (Square, PieceCode)>,
    attacker: Color,
) -> FinishScore {
    let mut count = 0;
    let mut min_file = u8::MAX;
    let mut min_rank = u8::MAX;
    let mut max_file = 0;
    let mut max_rank = 0;
    let mut attack_value = 0;
    let mut defence_value = 0;
    for (square, code) in pieces {
        count += 1;
        min_file = min_file.min(square.file());
        max_file = max_file.max(square.file());
        min_rank = min_rank.min(square.rank());
        max_rank = max_rank.max(square.rank());
        let kind = code.kind().expect("an occupied square has a piece kind");
        let value = if code.is_promoted() {
            number(kind.unpromoted().expect("a promoted piece has a base kind")) * 2 + 5
        } else {
            number(kind) * 2
        };
        if code.color() == Some(attacker) {
            attack_value += value;
        } else {
            defence_value += value;
        }
    }
    let area = if count == 0 {
        0
    } else {
        u16::from(max_file - min_file + 1) * u16::from(max_rank - min_rank + 1)
    };
    FinishScore(count, area, Reverse(attack_value), defence_value)
}

fn number(kind: PieceKind) -> u16 {
    use PieceKind::*;
    match kind {
        Pawn => 1,
        GoBetween => 2,
        Lance => 3,
        ReverseChariot => 4,
        FerociousLeopard => 5,
        CopperGeneral => 6,
        SilverGeneral => 7,
        GoldGeneral => 8,
        BlindTiger => 9,
        SideMover => 10,
        VerticalMover => 11,
        Bishop => 12,
        Rook => 13,
        DragonHorse => 14,
        DragonKing => 15,
        Kirin => 16,
        Phoenix => 17,
        FreeKing => 18,
        Lion => 19,
        DrunkElephant => 20,
        King => 21,
        CrownPrince | WhiteHorse | Whale | FlyingOx | FreeBoar | FlyingStag | HornedFalcon
        | SoaringEagle => unreachable!("promoted pieces are scored by their base kind"),
    }
}

#[cfg(test)]
mod tests;
