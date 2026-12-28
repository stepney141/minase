use core::{fmt, str::FromStr};

use super::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, RuleOption,
    Rules,
};

/// An invalid rule-set string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleSetParseError {
    /// An unrecognized element, in its original spelling.
    UnknownOption {
        /// The unrecognized element.
        input: String,
    },
    /// A preset was combined with other elements.
    PresetMustBeAlone {
        /// The canonical name of the preset.
        preset: &'static str,
    },
    /// The first option to appear for a second time.
    Duplicate(RuleOption),
    /// The first two options in canonical order in the first conflicting group.
    Conflicting {
        /// The first option in canonical order.
        first: RuleOption,
        /// The next option in canonical order.
        second: RuleOption,
    },
    /// The first required group with no selection.
    Missing(RuleGroup),
}

impl fmt::Display for RuleSetParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption { input } => write!(f, "unknown rule option: {input:?}"),
            Self::PresetMustBeAlone { preset } => {
                write!(f, "rule preset {preset} must be specified alone")
            }
            Self::Duplicate(option) => write!(f, "duplicate rule option: {option}"),
            Self::Conflicting { first, second } => {
                write!(f, "conflicting rule options: {first} and {second}")
            }
            Self::Missing(group) => write!(f, "missing {group} rule"),
        }
    }
}

impl std::error::Error for RuleSetParseError {}

fn preset(input: &str) -> Option<(&'static str, Rules)> {
    [
        ("JCSA", Rules::JCSA),
        ("lishogi", Rules::LISHOGI),
        ("hachu", Rules::HACHU),
    ]
    .into_iter()
    .find(|(name, _)| input.eq_ignore_ascii_case(name))
}

impl FromStr for Rules {
    type Err = RuleSetParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        use RuleOption::*;
        use RuleSetParseError::*;

        if let Some((_, rules)) = preset(input) {
            return Ok(rules);
        }
        let mut seen = 0u32;
        let mut duplicate = None;
        for token in input.split('+') {
            if let Some((preset, _)) = preset(token) {
                return Err(PresetMustBeAlone { preset });
            }
            let Some(option) = RuleOption::ALL
                .into_iter()
                .find(|opt| token.eq_ignore_ascii_case(opt.as_str()))
            else {
                return Err(UnknownOption {
                    input: token.to_owned(),
                });
            };
            let bit = 1 << option as u8;
            if seen & bit != 0 && duplicate.is_none() {
                duplicate = Some(option);
            }
            seen |= bit;
        }
        if let Some(option) = duplicate {
            return Err(Duplicate(option));
        }

        let has = |option: RuleOption| seen & (1 << option as u8) != 0;
        let mut lion = None;
        let mut promotion = None;
        let mut repetition = None;
        let mut exhaustion = None;
        for option in RuleOption::ALL.into_iter().filter(|&option| has(option)) {
            match option {
                LionCounterProtected => select(&mut lion, LionRule::Protected, option)?,
                LionCounterProtectedNonLion => {
                    select(&mut lion, LionRule::ProtectedNonLion, option)?
                }
                LionCounterUnconditionalNonLion => {
                    select(&mut lion, LionRule::UnconditionalNonLion, option)?
                }
                PromotionStandard => select(&mut promotion, PromotionRule::Standard, option)?,
                PromotionOneMoveRecovery => {
                    select(&mut promotion, PromotionRule::OneMoveRecovery, option)?
                }
                PromotionZoneWithEntryDelay => {
                    select(&mut promotion, PromotionRule::ZoneWithEntryDelay, option)?
                }
                RepetitionFourfoldDraw => {
                    select(&mut repetition, RepetitionRule::FourfoldDraw, option)?
                }
                RepetitionForbidAny => select(&mut repetition, RepetitionRule::ForbidAny, option)?,
                RepetitionForbidFourth => {
                    select(&mut repetition, RepetitionRule::ForbidFourth, option)?
                }
                ExhaustionStandard => select(&mut exhaustion, ExhaustionRule::Standard, option)?,
                ExhaustionNone => select(&mut exhaustion, ExhaustionRule::None, option)?,
                ExhaustionImmediateBareKing => {
                    select(&mut exhaustion, ExhaustionRule::ImmediateBareKing, option)?
                }
                KirinPromotionRecapture
                | PerStepProtection
                | LanceLastRankRescue
                | GoBetweenLastRankRescue
                | DeferredPawnLastRankOnly
                | ForcedLastRankPromotion
                | RoyalCaptureOnly => {}
            }
        }
        Ok(Self {
            moves: MoveRules {
                lion: required(lion, RuleGroup::LionCounter)?,
                kirin_promotion_recapture: has(KirinPromotionRecapture),
                per_step_protection: has(PerStepProtection),
                promotion: required(promotion, RuleGroup::Promotion)?,
                lance_last_rank_rescue: has(LanceLastRankRescue),
                go_between_last_rank_rescue: has(GoBetweenLastRankRescue),
                deferred_pawn_last_rank_only: has(DeferredPawnLastRankOnly),
                forced_last_rank_promotion: has(ForcedLastRankPromotion),
            },
            repetition: required(repetition, RuleGroup::Repetition)?,
            exhaustion: required(exhaustion, RuleGroup::Exhaustion)?,
            royal_capture_only: has(RoyalCaptureOnly),
        })
    }
}

fn select<T>(
    slot: &mut Option<(T, RuleOption)>,
    value: T,
    second: RuleOption,
) -> Result<(), RuleSetParseError> {
    if let Some((_, first)) = slot {
        return Err(RuleSetParseError::Conflicting {
            first: *first,
            second,
        });
    }
    *slot = Some((value, second));
    Ok(())
}

fn required<T>(slot: Option<(T, RuleOption)>, group: RuleGroup) -> Result<T, RuleSetParseError> {
    slot.map(|(value, _)| value)
        .ok_or(RuleSetParseError::Missing(group))
}
