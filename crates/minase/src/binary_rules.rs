// 32バイト規則区画は、MNSDでは8..40、MNPTでは16..48に置く。
// 以下の位置は区画の先頭を0とする。排他群の番号は1〜3だけを認める。
// 位置0（獅子）: 1 = lion-counter:protected、2 = lion-counter:protected-non-lion、3 = lion-counter:unconditional-non-lion。
// 位置1（成り）: 1 = promotion:standard、2 = promotion:one-move-recovery、3 = promotion:zone-with-entry-delay。
// 位置2（反復）: 1 = repetition:fourfold-draw、2 = repetition:forbid-any、3 = repetition:forbid-fourth。
// 位置3（駒枯れ）: 1 = exhaustion:standard、2 = exhaustion:none、3 = exhaustion:immediate-bare-king。
// 位置4: bit 0 = kirin-promotion-recapture、bit 1 = per-step-protection、bit 2 = lance-last-rank-rescue、bit 3 = go-between-last-rank-rescue、
// bit 4 = deferred-pawn-last-rank-only、bit 5 = forced-last-rank-promotion、bit 6 = royal-capture-only。bit 7および位置5〜31は必ず0とする。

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

// 二進形式の診断に出す群名は、Rustの列挙子名とは独立に保つ。
pub(crate) const fn group_label(group: RuleGroup) -> &'static str {
    match group {
        RuleGroup::LionCounter => "Lion",
        RuleGroup::Promotion => "Promotion",
        RuleGroup::Repetition => "Repetition",
        RuleGroup::Exhaustion => "Exhaustion",
    }
}

pub(crate) fn encode(rules: Rules) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[0] = match rules.moves.lion {
        LionRule::Protected => 1,
        LionRule::ProtectedNonLion => 2,
        LionRule::UnconditionalNonLion => 3,
    };
    bytes[1] = match rules.moves.promotion {
        PromotionRule::Standard => 1,
        PromotionRule::OneMoveRecovery => 2,
        PromotionRule::ZoneWithEntryDelay => 3,
    };
    bytes[2] = match rules.repetition {
        RepetitionRule::FourfoldDraw => 1,
        RepetitionRule::ForbidAny => 2,
        RepetitionRule::ForbidFourth => 3,
    };
    bytes[3] = match rules.exhaustion {
        ExhaustionRule::Standard => 1,
        ExhaustionRule::None => 2,
        ExhaustionRule::ImmediateBareKing => 3,
    };
    bytes[4] = u8::from(rules.moves.kirin_promotion_recapture)
        | (u8::from(rules.moves.per_step_protection) << 1)
        | (u8::from(rules.moves.lance_last_rank_rescue) << 2)
        | (u8::from(rules.moves.go_between_last_rank_rescue) << 3)
        | (u8::from(rules.moves.deferred_pawn_last_rank_only) << 4)
        | (u8::from(rules.moves.forced_last_rank_promotion) << 5)
        | (u8::from(rules.royal_capture_only) << 6);
    bytes
}

pub(crate) fn decode(bytes: &[u8; 32]) -> Result<Rules, Error> {
    let lion = match bytes[0] {
        1 => LionRule::Protected,
        2 => LionRule::ProtectedNonLion,
        3 => LionRule::UnconditionalNonLion,
        value => return Err(Error::Group(RuleGroup::LionCounter, value)),
    };
    let promotion = match bytes[1] {
        1 => PromotionRule::Standard,
        2 => PromotionRule::OneMoveRecovery,
        3 => PromotionRule::ZoneWithEntryDelay,
        value => return Err(Error::Group(RuleGroup::Promotion, value)),
    };
    let repetition = match bytes[2] {
        1 => RepetitionRule::FourfoldDraw,
        2 => RepetitionRule::ForbidAny,
        3 => RepetitionRule::ForbidFourth,
        value => return Err(Error::Group(RuleGroup::Repetition, value)),
    };
    let exhaustion = match bytes[3] {
        1 => ExhaustionRule::Standard,
        2 => ExhaustionRule::None,
        3 => ExhaustionRule::ImmediateBareKing,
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
            kirin_promotion_recapture: bytes[4] & 1 != 0,
            per_step_protection: bytes[4] & 2 != 0,
            lance_last_rank_rescue: bytes[4] & 4 != 0,
            go_between_last_rank_rescue: bytes[4] & 8 != 0,
            deferred_pawn_last_rank_only: bytes[4] & 16 != 0,
            forced_last_rank_promotion: bytes[4] & 32 != 0,
        },
        repetition,
        exhaustion,
        royal_capture_only: bytes[4] & 64 != 0,
    })
}

#[cfg(test)]
mod tests;
