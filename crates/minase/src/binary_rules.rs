// 32バイト規則区画は、MNSDでは8..40、MNPTでは16..48に置く。
// 以下の位置は区画の先頭を0とする。排他群の番号は1〜3だけを認める。
// 位置0（獅子）: 1 = L0、2 = L0とL4、3 = L1。
// 位置1（成り）: 1 = P0、2 = P1、3 = P2。
// 位置2（反復）: 1 = R1、2 = R2、3 = R3。
// 位置3（駒枯れ）: 1 = E0、2 = E2、3 = E3。
// 位置4: bit 0 = L2、bit 1 = L3、bit 2 = P3、bit 3 = P4、
// bit 4 = P5、bit 5 = P6、bit 6 = E1。bit 7および位置5〜31は必ず0とする。

use minase_core::Rules;
use minase_core::rules::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    // 排他群とその未定義の番号。
    Group(RuleGroup, u8),
    // 未定義のビットが立っている修飾バイト。
    Modifiers(u8),
    // 非0の予約バイトの位置と値。
    Reserved(usize, u8),
}

pub(crate) fn encode(rules: Rules) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[0] = match rules.moves.lion {
        LionRule::L0 { l4: false } => 1,
        LionRule::L0 { l4: true } => 2,
        LionRule::L1 => 3,
    };
    bytes[1] = match rules.moves.promotion {
        PromotionRule::P0 => 1,
        PromotionRule::P1 => 2,
        PromotionRule::P2 => 3,
    };
    bytes[2] = match rules.repetition {
        RepetitionRule::R1 => 1,
        RepetitionRule::R2 => 2,
        RepetitionRule::R3 => 3,
    };
    bytes[3] = match rules.exhaustion {
        ExhaustionRule::E0 => 1,
        ExhaustionRule::E2 => 2,
        ExhaustionRule::E3 => 3,
    };
    bytes[4] = u8::from(rules.moves.l2)
        | (u8::from(rules.moves.l3) << 1)
        | (u8::from(rules.moves.p3) << 2)
        | (u8::from(rules.moves.p4) << 3)
        | (u8::from(rules.moves.p5) << 4)
        | (u8::from(rules.moves.p6) << 5)
        | (u8::from(rules.e1) << 6);
    bytes
}

pub(crate) fn decode(bytes: &[u8; 32]) -> Result<Rules, Error> {
    let lion = match bytes[0] {
        1 => LionRule::L0 { l4: false },
        2 => LionRule::L0 { l4: true },
        3 => LionRule::L1,
        value => return Err(Error::Group(RuleGroup::Lion, value)),
    };
    let promotion = match bytes[1] {
        1 => PromotionRule::P0,
        2 => PromotionRule::P1,
        3 => PromotionRule::P2,
        value => return Err(Error::Group(RuleGroup::Promotion, value)),
    };
    let repetition = match bytes[2] {
        1 => RepetitionRule::R1,
        2 => RepetitionRule::R2,
        3 => RepetitionRule::R3,
        value => return Err(Error::Group(RuleGroup::Repetition, value)),
    };
    let exhaustion = match bytes[3] {
        1 => ExhaustionRule::E0,
        2 => ExhaustionRule::E2,
        3 => ExhaustionRule::E3,
        value => return Err(Error::Group(RuleGroup::Exhaustion, value)),
    };
    if bytes[4] & 0x80 != 0 {
        return Err(Error::Modifiers(bytes[4]));
    }
    for (index, &value) in bytes.iter().enumerate().skip(5) {
        if value != 0 {
            return Err(Error::Reserved(index, value));
        }
    }
    Ok(Rules {
        moves: MoveRules {
            lion,
            promotion,
            l2: bytes[4] & 1 != 0,
            l3: bytes[4] & 2 != 0,
            p3: bytes[4] & 4 != 0,
            p4: bytes[4] & 8 != 0,
            p5: bytes[4] & 16 != 0,
            p6: bytes[4] & 32 != 0,
        },
        repetition,
        exhaustion,
        e1: bytes[4] & 64 != 0,
    })
}

#[cfg(test)]
mod tests;
