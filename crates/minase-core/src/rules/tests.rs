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

// Preset membership from the chu shogi rulebook, Article 33(5)–(7).
const PRESETS: [(&str, RulePreset, &[RuleOption]); 3] = [
    (
        "JCSA",
        RulePreset::Jcsa,
        &[
            LionCounterProtected,
            PromotionStandard,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ],
    ),
    (
        "lishogi",
        RulePreset::Lishogi,
        &[
            LionCounterUnconditionalNonLion,
            KirinPromotionRecapture,
            PromotionStandard,
            LanceLastRankRescue,
            RepetitionFourfoldDraw,
            ExhaustionImmediateBareKing,
            RoyalCaptureOnly,
        ],
    ),
    (
        "hachu",
        RulePreset::Hachu,
        &[
            LionCounterUnconditionalNonLion,
            PerStepProtection,
            PromotionStandard,
            DeferredPawnLastRankOnly,
            ForcedLastRankPromotion,
            RepetitionForbidAny,
            ExhaustionNone,
            RoyalCaptureOnly,
        ],
    ),
];

const MODIFIERS: [RuleOption; 7] = [
    KirinPromotionRecapture,
    PerStepProtection,
    LanceLastRankRescue,
    GoBetweenLastRankRescue,
    DeferredPawnLastRankOnly,
    ForcedLastRankPromotion,
    RoyalCaptureOnly,
];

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
fn article_33_preset_deltas_reach_every_rules_value_in_both_orders() {
    use std::fmt::Write as _;

    let mut count = 0;
    let mut input = String::new();
    for (name, _, base) in PRESETS {
        for (lion, lion_option) in [
            (LionRule::Protected, LionCounterProtected),
            (LionRule::ProtectedNonLion, LionCounterProtectedNonLion),
            (
                LionRule::UnconditionalNonLion,
                LionCounterUnconditionalNonLion,
            ),
        ] {
            for (promotion, promotion_option) in [
                (PromotionRule::Standard, PromotionStandard),
                (PromotionRule::OneMoveRecovery, PromotionOneMoveRecovery),
                (
                    PromotionRule::ZoneWithEntryDelay,
                    PromotionZoneWithEntryDelay,
                ),
            ] {
                for (repetition, repetition_option) in [
                    (RepetitionRule::FourfoldDraw, RepetitionFourfoldDraw),
                    (RepetitionRule::ForbidAny, RepetitionForbidAny),
                    (RepetitionRule::ForbidFourth, RepetitionForbidFourth),
                ] {
                    for (exhaustion, exhaustion_option) in [
                        (ExhaustionRule::Standard, ExhaustionStandard),
                        (ExhaustionRule::None, ExhaustionNone),
                        (
                            ExhaustionRule::ImmediateBareKing,
                            ExhaustionImmediateBareKing,
                        ),
                    ] {
                        for bits in 0..128u8 {
                            let expected = Rules {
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
                            let mut elements = [
                                (lion_option, true),
                                (promotion_option, true),
                                (repetition_option, true),
                                (exhaustion_option, true),
                                (
                                    KirinPromotionRecapture,
                                    expected.moves.kirin_promotion_recapture,
                                ),
                                (PerStepProtection, expected.moves.per_step_protection),
                                (LanceLastRankRescue, expected.moves.lance_last_rank_rescue),
                                (
                                    GoBetweenLastRankRescue,
                                    expected.moves.go_between_last_rank_rescue,
                                ),
                                (
                                    DeferredPawnLastRankOnly,
                                    expected.moves.deferred_pawn_last_rank_only,
                                ),
                                (
                                    ForcedLastRankPromotion,
                                    expected.moves.forced_last_rank_promotion,
                                ),
                                (RoyalCaptureOnly, expected.royal_capture_only),
                            ];
                            for _ in 0..2 {
                                input.clear();
                                input.push_str(name);
                                for (option, enabled) in elements {
                                    if enabled != base.contains(&option) {
                                        let prefix = if enabled { "" } else { "no-" };
                                        write!(input, "+{prefix}{option}").unwrap();
                                    }
                                }
                                assert_eq!(input.parse(), Ok(expected), "{input}");
                                elements.reverse();
                            }
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 31_104);
}

#[test]
fn article_33_rule_presets_match_the_rulebook_options() {
    for (name, preset, base) in PRESETS {
        assert_eq!(preset.rules().options(), base, "{name}");
    }
}

#[test]
fn article_33_preset_delta_rejects_exactly_the_options_that_do_not_change_the_base() {
    for (name, preset, base) in PRESETS {
        assert_eq!(preset.to_string(), name);
        for option in RuleOption::ALL {
            let input = format!("{name}+{option}");
            let expected = if base.contains(&option) {
                Err(NoChange { preset, option })
            } else {
                Ok(())
            };
            assert_eq!(input.parse::<Rules>().map(|_| ()), expected, "{input}");
        }
        for option in MODIFIERS {
            let input = format!("{name}+no-{option}");
            let expected = if base.contains(&option) {
                Ok(())
            } else {
                Err(NoChange { preset, option })
            };
            assert_eq!(input.parse::<Rules>().map(|_| ()), expected, "{input}");
        }
    }
}

#[test]
fn article_33_preset_delta_accepts_mixed_ascii_case() {
    let expected = Rules {
        moves: MoveRules {
            lion: LionRule::UnconditionalNonLion,
            kirin_promotion_recapture: true,
            per_step_protection: false,
            promotion: PromotionRule::Standard,
            lance_last_rank_rescue: true,
            go_between_last_rank_rescue: false,
            deferred_pawn_last_rank_only: false,
            forced_last_rank_promotion: false,
        },
        repetition: RepetitionRule::FourfoldDraw,
        exhaustion: ExhaustionRule::None,
        royal_capture_only: false,
    };
    assert_eq!(
        "LiShOgI+NO-ROYAL-CAPTURE-ONLY+ExHaUsTiOn:NoNe".parse(),
        Ok(expected)
    );
}

#[test]
fn article_33_preset_delta_rejection_examples() {
    use RulePreset::{Jcsa, Lishogi};

    for input in ["exhaustion:none+lishogi", "JCSA+lishogi", "lishogi+LISHOGI"] {
        assert_eq!(
            input.parse::<Rules>(),
            Err(PresetNotFirst { preset: Lishogi }),
            "{input}"
        );
    }
    for (input, element) in [
        ("lishogi+BAD", "BAD"),
        ("lishogi+", ""),
        ("lishogi++exhaustion:none", ""),
        ("lishogi+no-exhaustion:none", "no-exhaustion:none"),
        ("lishogi+No-LiShOgI", "No-LiShOgI"),
        (
            "lishogi+no-no-royal-capture-only",
            "no-no-royal-capture-only",
        ),
        ("lishogi+promotion:standard+BAD", "BAD"),
    ] {
        assert_eq!(
            input.parse::<Rules>(),
            Err(UnknownOption {
                input: element.to_owned(),
            }),
            "{input}"
        );
    }
    for (input, error) in [
        (
            "no-royal-capture-only",
            NegationRequiresPreset(RoyalCaptureOnly),
        ),
        (
            concat!(
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw",
                "+exhaustion:standard+no-royal-capture-only",
            ),
            NegationRequiresPreset(RoyalCaptureOnly),
        ),
        (
            "lishogi+exhaustion:none+exhaustion:none",
            Duplicate(ExhaustionNone),
        ),
        (
            "JCSA+royal-capture-only+no-royal-capture-only",
            Duplicate(RoyalCaptureOnly),
        ),
        (
            "lishogi+no-royal-capture-only+royal-capture-only",
            Duplicate(RoyalCaptureOnly),
        ),
        (
            "lishogi+no-royal-capture-only+NO-ROYAL-CAPTURE-ONLY",
            Duplicate(RoyalCaptureOnly),
        ),
        (
            "lishogi+exhaustion:none+exhaustion:standard",
            Conflicting {
                first: ExhaustionStandard,
                second: ExhaustionNone,
            },
        ),
        (
            concat!(
                "JCSA+exhaustion:immediate-bare-king+exhaustion:none",
                "+promotion:one-move-recovery+promotion:zone-with-entry-delay",
            ),
            Conflicting {
                first: PromotionOneMoveRecovery,
                second: PromotionZoneWithEntryDelay,
            },
        ),
        (
            "lishogi+promotion:standard",
            NoChange {
                preset: Lishogi,
                option: PromotionStandard,
            },
        ),
        (
            "lishogi+royal-capture-only",
            NoChange {
                preset: Lishogi,
                option: RoyalCaptureOnly,
            },
        ),
        (
            "JCSA+no-royal-capture-only",
            NoChange {
                preset: Jcsa,
                option: RoyalCaptureOnly,
            },
        ),
        (
            "lishogi+royal-capture-only+promotion:standard",
            NoChange {
                preset: Lishogi,
                option: RoyalCaptureOnly,
            },
        ),
    ] {
        assert_eq!(input.parse::<Rules>(), Err(error), "{input}");
    }
}

#[test]
fn article_33_preset_delta_validation_prioritizes_stages_and_input_order() {
    use RulePreset::{Hachu, Lishogi};

    for (input, error) in [
        (
            "JCSA+royal-capture-only+no-royal-capture-only+BAD",
            UnknownOption {
                input: "BAD".to_owned(),
            },
        ),
        (
            "JCSA+exhaustion:none+exhaustion:standard+exhaustion:none",
            Duplicate(ExhaustionNone),
        ),
        (
            "lishogi+promotion:standard+exhaustion:none+exhaustion:standard",
            Conflicting {
                first: ExhaustionStandard,
                second: ExhaustionNone,
            },
        ),
        (
            "promotion:standard+BAD+hachu+no-royal-capture-only",
            UnknownOption {
                input: "BAD".to_owned(),
            },
        ),
        (
            "promotion:standard+hachu+no-royal-capture-only+BAD",
            PresetNotFirst { preset: Hachu },
        ),
        (
            "promotion:standard+no-royal-capture-only+BAD+hachu",
            NegationRequiresPreset(RoyalCaptureOnly),
        ),
        (
            "JCSA+royal-capture-only+per-step-protection+no-per-step-protection+no-royal-capture-only",
            Duplicate(PerStepProtection),
        ),
        (
            "lishogi+exhaustion:immediate-bare-king+exhaustion:none+exhaustion:standard",
            Conflicting {
                first: ExhaustionStandard,
                second: ExhaustionNone,
            },
        ),
        (
            concat!(
                "lishogi+exhaustion:none+exhaustion:standard",
                "+repetition:forbid-fourth+repetition:forbid-any",
            ),
            Conflicting {
                first: RepetitionForbidAny,
                second: RepetitionForbidFourth,
            },
        ),
        (
            "lishogi+promotion:standard+royal-capture-only",
            NoChange {
                preset: Lishogi,
                option: PromotionStandard,
            },
        ),
    ] {
        assert_eq!(input.parse::<Rules>(), Err(error), "{input}");
    }
}

#[test]
fn article_33_duplicate_priority_follows_the_second_occurrence() {
    let inputs = [
        "JCSA+per-step-protection+royal-capture-only+no-royal-capture-only+no-per-step-protection",
        concat!(
            "JCSA+royal-capture-only+no-royal-capture-only",
            "+per-step-protection+no-per-step-protection+royal-capture-only",
        ),
    ];
    assert_eq!(
        inputs.map(str::parse::<Rules>),
        [
            Err(Duplicate(RoyalCaptureOnly)),
            Err(Duplicate(RoyalCaptureOnly))
        ],
        "{inputs:?}"
    );
}

#[test]
fn article_33_negated_group_choices_without_a_preset_are_unknown_options() {
    let inputs = [
        "no-exhaustion:none",
        concat!(
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw",
            "+exhaustion:standard+no-exhaustion:none",
        ),
    ];
    let expected = Err(UnknownOption {
        input: "no-exhaustion:none".to_owned(),
    });
    assert_eq!(
        inputs.map(str::parse::<Rules>),
        [expected.clone(), expected],
        "{inputs:?}"
    );
}

#[test]
fn article_33_negation_lookalikes_are_unknown_options() {
    for element in [
        "🎲no-royal-capture-only",
        "noé-royal-capture-only",
        "no-王",
        "n",
        "no",
        "no-",
    ] {
        let expected = Err(UnknownOption {
            input: element.to_owned(),
        });
        assert_eq!(element.parse::<Rules>(), expected, "{element}");
        assert_eq!(
            format!("lishogi+{element}").parse::<Rules>(),
            expected,
            "{element}"
        );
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
            PresetNotFirst {
                preset: RulePreset::Jcsa,
            },
            "rule preset JCSA must be the first element",
        ),
        (
            NegationRequiresPreset(RoyalCaptureOnly),
            "no-royal-capture-only requires a leading rule preset",
        ),
        (
            NoChange {
                preset: RulePreset::Lishogi,
                option: PromotionStandard,
            },
            "rule preset lishogi already includes promotion:standard",
        ),
        (
            NoChange {
                preset: RulePreset::Jcsa,
                option: RoyalCaptureOnly,
            },
            "rule preset JCSA does not include royal-capture-only",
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
            "royal-capture-only+royal-capture-only+HaChU",
            PresetNotFirst {
                preset: RulePreset::Hachu,
            },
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
