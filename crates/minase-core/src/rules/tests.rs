use super::*;

pub(crate) fn options_for_test(options: &[RuleOption]) -> Rules {
    options
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("+")
        .parse()
        .unwrap()
}
use RuleOption::*;
use RuleSetParseError::*;

const JCSA: &str =
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";

#[test]
fn article_33_presets_and_canonical_order() {
    for (input, rules, expected, length) in [
        ("jCsA", Rules::JCSA, JCSA, 86),
        (
            "LiShOgI",
            Rules::LISHOGI,
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
            178,
        ),
        (
            "HaChU",
            Rules::HACHU,
            "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only",
            187,
        ),
    ] {
        assert_eq!(input.parse(), Ok(rules));
        assert_eq!(expected.parse(), Ok(rules));
        assert_eq!(rules.to_string(), expected);
        assert_eq!(expected.len(), length);
    }
    let rules: Rules =
        "Exhaustion:STANDARD+REPETITION:fourfold-draw+PROMOTION:standard+lion-counter:PROTECTED"
            .parse()
            .unwrap();
    assert_eq!(rules.to_string(), JCSA);
}

#[test]
fn article_33_every_rules_value_round_trips() {
    let mut count = 0;
    let mut shortest = usize::MAX;
    let mut longest = 0;
    for lion in [
        LionRule::Protected,
        LionRule::ProtectedNonLion,
        LionRule::UnconditionalNonLion,
    ] {
        for promotion in [
            PromotionRule::Standard,
            PromotionRule::OneMoveRecovery,
            PromotionRule::ZoneWithEntryDelay,
        ] {
            for repetition in [
                RepetitionRule::FourfoldDraw,
                RepetitionRule::ForbidAny,
                RepetitionRule::ForbidFourth,
            ] {
                for exhaustion in [
                    ExhaustionRule::Standard,
                    ExhaustionRule::None,
                    ExhaustionRule::ImmediateBareKing,
                ] {
                    for bits in 0..128u8 {
                        let rules = Rules {
                            moves: MoveRules {
                                lion,
                                promotion,
                                kirin_promotion_recapture: bits & 1 != 0,
                                per_step_protection: bits & 2 != 0,
                                lance_last_rank_rescue: bits & 4 != 0,
                                go_between_last_rank_rescue: bits & 8 != 0,
                                deferred_pawn_last_rank_only: bits & 16 != 0,
                                forced_last_rank_promotion: bits & 32 != 0,
                            },
                            repetition,
                            exhaustion,
                            royal_capture_only: bits & 64 != 0,
                        };
                        let text = rules.to_string();
                        assert_eq!(text.parse(), Ok(rules), "{text}");
                        shortest = shortest.min(text.len());
                        longest = longest.max(text.len());
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!((count, shortest, longest), (10368, 79, 295));
}

#[test]
fn article_33_options_match_their_individual_fields() {
    let base = Rules {
        moves: MoveRules::standard(),
        repetition: RepetitionRule::FourfoldDraw,
        exhaustion: ExhaustionRule::Standard,
        royal_capture_only: false,
    };
    let moves = base.moves;
    let cases = [
        (
            "lion-counter:protected",
            "lion-counter:protected",
            LionCounterProtected,
            base,
        ),
        (
            "lion-counter:protected",
            "lion-counter:protected-non-lion",
            LionCounterProtectedNonLion,
            Rules {
                moves: MoveRules {
                    lion: LionRule::ProtectedNonLion,
                    ..moves
                },
                ..base
            },
        ),
        (
            "lion-counter:protected",
            "lion-counter:unconditional-non-lion",
            LionCounterUnconditionalNonLion,
            Rules {
                moves: MoveRules {
                    lion: LionRule::UnconditionalNonLion,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "kirin-promotion-recapture",
            KirinPromotionRecapture,
            Rules {
                moves: MoveRules {
                    kirin_promotion_recapture: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "per-step-protection",
            PerStepProtection,
            Rules {
                moves: MoveRules {
                    per_step_protection: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "promotion:standard",
            "promotion:standard",
            PromotionStandard,
            base,
        ),
        (
            "promotion:standard",
            "promotion:one-move-recovery",
            PromotionOneMoveRecovery,
            Rules {
                moves: MoveRules {
                    promotion: PromotionRule::OneMoveRecovery,
                    ..moves
                },
                ..base
            },
        ),
        (
            "promotion:standard",
            "promotion:zone-with-entry-delay",
            PromotionZoneWithEntryDelay,
            Rules {
                moves: MoveRules {
                    promotion: PromotionRule::ZoneWithEntryDelay,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "lance-last-rank-rescue",
            LanceLastRankRescue,
            Rules {
                moves: MoveRules {
                    lance_last_rank_rescue: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "go-between-last-rank-rescue",
            GoBetweenLastRankRescue,
            Rules {
                moves: MoveRules {
                    go_between_last_rank_rescue: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "deferred-pawn-last-rank-only",
            DeferredPawnLastRankOnly,
            Rules {
                moves: MoveRules {
                    deferred_pawn_last_rank_only: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "",
            "forced-last-rank-promotion",
            ForcedLastRankPromotion,
            Rules {
                moves: MoveRules {
                    forced_last_rank_promotion: true,
                    ..moves
                },
                ..base
            },
        ),
        (
            "repetition:fourfold-draw",
            "repetition:fourfold-draw",
            RepetitionFourfoldDraw,
            base,
        ),
        (
            "repetition:fourfold-draw",
            "repetition:forbid-any",
            RepetitionForbidAny,
            Rules {
                repetition: RepetitionRule::ForbidAny,
                ..base
            },
        ),
        (
            "repetition:fourfold-draw",
            "repetition:forbid-fourth",
            RepetitionForbidFourth,
            Rules {
                repetition: RepetitionRule::ForbidFourth,
                ..base
            },
        ),
        (
            "exhaustion:standard",
            "exhaustion:standard",
            ExhaustionStandard,
            base,
        ),
        (
            "exhaustion:standard",
            "exhaustion:none",
            ExhaustionNone,
            Rules {
                exhaustion: ExhaustionRule::None,
                ..base
            },
        ),
        (
            "exhaustion:standard",
            "exhaustion:immediate-bare-king",
            ExhaustionImmediateBareKing,
            Rules {
                exhaustion: ExhaustionRule::ImmediateBareKing,
                ..base
            },
        ),
        (
            "",
            "royal-capture-only",
            RoyalCaptureOnly,
            Rules {
                royal_capture_only: true,
                ..base
            },
        ),
    ];
    assert_eq!(RuleOption::ALL, cases.map(|(_, _, option, _)| option));
    for (replaced, text, option, expected) in cases {
        let input = if replaced.is_empty() {
            format!("{JCSA}+{text}")
        } else {
            JCSA.replace(replaced, text)
        };
        assert_eq!(input.parse(), Ok(expected), "{input}");
        assert_eq!(option.to_string(), text);
        assert!(expected.options().contains(&option));
    }
}

#[test]
fn article_33_invalid_elements_keep_original_spelling() {
    for (input, element) in [
        ("", ""),
        ("+royal-capture-only", ""),
        ("royal-capture-only+", ""),
        ("royal-capture-only++promotion:standard", ""),
        (" JCSA", " JCSA"),
        ("JCSA ", "JCSA "),
        ("promotion: standard", "promotion: standard"),
        ("JCSA＋hachu", "JCSA＋hachu"),
        ("promotion：standard", "promotion：standard"),
        (
            "exhaustion:immediate-bare-King",
            "exhaustion:immediate-bare-King",
        ),
        ("promotion:ſtandard", "promotion:ſtandard"),
        (
            "repetition:initiator-obligation",
            "repetition:initiator-obligation",
        ),
        ("other:standard", "other:standard"),
        ("promotion:unknown", "promotion:unknown"),
        ("royal-capture-only:true", "royal-capture-only:true"),
        ("royal-capture-only+royal-capture-only+BAD", "BAD"),
        ("BAD+JCSA", "BAD"),
    ] {
        assert_eq!(
            input.parse::<Rules>(),
            Err(UnknownOption {
                input: element.to_owned()
            }),
            "{input}"
        );
    }
}

#[test]
fn article_33_rejects_obsolete_rule_syntax() {
    for input in ["L0", "E0", "L0,P0,R1,E0", "L0+P0+R1+E0"] {
        assert_eq!(
            input.parse::<Rules>(),
            Err(UnknownOption {
                input: input.split('+').next().unwrap().to_owned(),
            })
        );
    }
}

#[test]
fn article_33_options_return_the_complete_list_in_canonical_order() {
    assert_eq!(
        Rules::HACHU.options(),
        [
            LionCounterUnconditionalNonLion,
            PerStepProtection,
            PromotionStandard,
            DeferredPawnLastRankOnly,
            ForcedLastRankPromotion,
            RepetitionForbidAny,
            ExhaustionNone,
            RoyalCaptureOnly,
        ]
    );
}

#[test]
fn article_33_rule_groups_and_parse_errors_display_protocol_text() {
    for (group, text) in [
        (RuleGroup::LionCounter, "lion-counter"),
        (RuleGroup::Promotion, "promotion"),
        (RuleGroup::Repetition, "repetition"),
        (RuleGroup::Exhaustion, "exhaustion"),
    ] {
        assert_eq!(group.to_string(), text);
    }
    for (error, text) in [
        (
            UnknownOption {
                input: " bad".to_owned(),
            },
            "unknown rule option: \" bad\"",
        ),
        (
            PresetMustBeAlone { preset: "JCSA" },
            "rule preset JCSA must be specified alone",
        ),
        (
            Duplicate(RoyalCaptureOnly),
            "duplicate rule option: royal-capture-only",
        ),
        (
            Conflicting {
                first: ExhaustionNone,
                second: ExhaustionImmediateBareKing,
            },
            "conflicting rule options: exhaustion:none and exhaustion:immediate-bare-king",
        ),
        (Missing(RuleGroup::LionCounter), "missing lion-counter rule"),
    ] {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn article_33_validation_order_is_deterministic() {
    for (input, error) in [
        (
            "royal-capture-only+jcsa",
            PresetMustBeAlone { preset: "JCSA" },
        ),
        ("LiShOgI+BAD", PresetMustBeAlone { preset: "lishogi" }),
        (
            "royal-capture-only+royal-capture-only+HaChU",
            PresetMustBeAlone { preset: "hachu" },
        ),
        (
            "royal-capture-only+per-step-protection+PER-STEP-PROTECTION+royal-capture-only",
            Duplicate(PerStepProtection),
        ),
        (
            "promotion:standard+promotion:one-move-recovery+promotion:standard",
            Duplicate(PromotionStandard),
        ),
        (
            "lion-counter:unconditional-non-lion+lion-counter:protected-non-lion",
            Conflicting {
                first: LionCounterProtectedNonLion,
                second: LionCounterUnconditionalNonLion,
            },
        ),
        (
            "promotion:standard+promotion:one-move-recovery+lion-counter:unconditional-non-lion+lion-counter:protected-non-lion+lion-counter:protected",
            Conflicting {
                first: LionCounterProtected,
                second: LionCounterProtectedNonLion,
            },
        ),
        (
            "promotion:standard+promotion:one-move-recovery",
            Conflicting {
                first: PromotionStandard,
                second: PromotionOneMoveRecovery,
            },
        ),
        (
            "repetition:forbid-any+repetition:fourfold-draw",
            Conflicting {
                first: RepetitionFourfoldDraw,
                second: RepetitionForbidAny,
            },
        ),
        (
            "exhaustion:immediate-bare-king+exhaustion:none",
            Conflicting {
                first: ExhaustionNone,
                second: ExhaustionImmediateBareKing,
            },
        ),
        (
            "repetition:forbid-any+repetition:fourfold-draw+promotion:one-move-recovery+promotion:standard",
            Conflicting {
                first: PromotionStandard,
                second: PromotionOneMoveRecovery,
            },
        ),
        ("royal-capture-only", Missing(RuleGroup::LionCounter)),
        ("lion-counter:protected", Missing(RuleGroup::Promotion)),
        (
            "lion-counter:protected+promotion:standard",
            Missing(RuleGroup::Repetition),
        ),
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw",
            Missing(RuleGroup::Exhaustion),
        ),
    ] {
        assert_eq!(input.parse::<Rules>(), Err(error), "{input}");
    }
}
