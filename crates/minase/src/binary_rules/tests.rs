use super::*;

const LIONS: [LionRule; 3] = [
    LionRule::Protected,
    LionRule::ProtectedNonLion,
    LionRule::UnconditionalNonLion,
];
const PROMOTIONS: [PromotionRule; 3] = [
    PromotionRule::Standard,
    PromotionRule::OneMoveRecovery,
    PromotionRule::ZoneWithEntryDelay,
];
const REPETITIONS: [RepetitionRule; 3] = [
    RepetitionRule::FourfoldDraw,
    RepetitionRule::ForbidAny,
    RepetitionRule::ForbidFourth,
];
const EXHAUSTIONS: [ExhaustionRule; 3] = [
    ExhaustionRule::Standard,
    ExhaustionRule::None,
    ExhaustionRule::ImmediateBareKing,
];

fn with_modifiers(mask: u8) -> Rules {
    let flag = |bit: u32| mask & (1_u8 << bit) != 0;
    Rules {
        moves: MoveRules {
            kirin_promotion_recapture: flag(0),
            per_step_protection: flag(1),
            lance_last_rank_rescue: flag(2),
            go_between_last_rank_rescue: flag(3),
            deferred_pawn_last_rank_only: flag(4),
            forced_last_rank_promotion: flag(5),
            ..Rules::JCSA.moves
        },
        royal_capture_only: flag(6),
        ..Rules::JCSA
    }
}

#[test]
fn every_rules_combination_round_trips() {
    for lion in LIONS {
        for promotion in PROMOTIONS {
            for repetition in REPETITIONS {
                for exhaustion in EXHAUSTIONS {
                    for mask in 0..128 {
                        let mut rules = with_modifiers(mask);
                        rules.moves.lion = lion;
                        rules.moves.promotion = promotion;
                        rules.repetition = repetition;
                        rules.exhaustion = exhaustion;
                        assert_eq!(decode(&encode(rules)), Ok(rules));
                    }
                }
            }
        }
    }
}

fn assert_encoding(rules: Rules, prefix: [u8; 5]) {
    let mut bytes = [0; 32];
    bytes[..5].copy_from_slice(&prefix);
    assert_eq!(encode(rules), bytes);
    assert_eq!(decode(&bytes), Ok(rules));
}

#[test]
fn groups_and_modifiers_match_the_wire_values() {
    for (value, lion, promotion, repetition, exhaustion) in [
        (1, LIONS[0], PROMOTIONS[0], REPETITIONS[0], EXHAUSTIONS[0]),
        (2, LIONS[1], PROMOTIONS[1], REPETITIONS[1], EXHAUSTIONS[1]),
        (3, LIONS[2], PROMOTIONS[2], REPETITIONS[2], EXHAUSTIONS[2]),
    ] {
        let mut rules = Rules::JCSA;
        rules.moves.lion = lion;
        assert_encoding(rules, [value, 1, 1, 1, 0]);
        rules = Rules::JCSA;
        rules.moves.promotion = promotion;
        assert_encoding(rules, [1, value, 1, 1, 0]);
        assert_encoding(
            Rules {
                repetition,
                ..Rules::JCSA
            },
            [1, 1, value, 1, 0],
        );
        assert_encoding(
            Rules {
                exhaustion,
                ..Rules::JCSA
            },
            [1, 1, 1, value, 0],
        );
    }
    for (mask, rules) in [
        (
            0x01,
            Rules {
                moves: MoveRules {
                    kirin_promotion_recapture: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x02,
            Rules {
                moves: MoveRules {
                    per_step_protection: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x04,
            Rules {
                moves: MoveRules {
                    lance_last_rank_rescue: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x08,
            Rules {
                moves: MoveRules {
                    go_between_last_rank_rescue: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x10,
            Rules {
                moves: MoveRules {
                    deferred_pawn_last_rank_only: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x20,
            Rules {
                moves: MoveRules {
                    forced_last_rank_promotion: true,
                    ..Rules::JCSA.moves
                },
                ..Rules::JCSA
            },
        ),
        (
            0x40,
            Rules {
                royal_capture_only: true,
                ..Rules::JCSA
            },
        ),
    ] {
        assert_encoding(rules, [1, 1, 1, 1, mask]);
    }
}

#[test]
fn representative_rule_sets_match_the_wire_values() {
    assert_encoding(Rules::JCSA, [1, 1, 1, 1, 0]);
    assert_encoding(Rules::LISHOGI, [3, 1, 1, 3, 0x45]);
    assert_encoding(Rules::HACHU, [3, 1, 2, 2, 0x72]);
}

#[test]
fn rejects_undefined_group_values_and_nonzero_reserved_bits_and_bytes() {
    let valid = encode(Rules::JCSA);
    for (index, group) in [
        RuleGroup::LionCounter,
        RuleGroup::Promotion,
        RuleGroup::Repetition,
        RuleGroup::Exhaustion,
    ]
    .into_iter()
    .enumerate()
    {
        for value in [0, 4, 255] {
            let mut bytes = valid;
            bytes[index] = value;
            assert_eq!(decode(&bytes), Err(Error::Group(group, value)));
        }
    }
    for modifiers in [0x80, 0x81, 0xff] {
        let mut bytes = valid;
        bytes[4] = modifiers;
        assert_eq!(decode(&bytes), Err(Error::Modifiers(modifiers)));
    }
    for index in 5..32 {
        let mut bytes = valid;
        bytes[index] = 1;
        assert_eq!(decode(&bytes), Err(Error::Reserved(index, 1)));
    }
}
