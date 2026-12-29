use core::{fmt, str::FromStr};

use super::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, RuleOption,
    RulePreset, Rules,
};

/// An invalid rule-set string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleSetParseError {
    /// An unrecognized element, in its original spelling.
    UnknownOption {
        /// The unrecognized element.
        input: String,
    },
    /// A preset appeared after the first element.
    PresetNotFirst {
        /// The misplaced preset.
        preset: RulePreset,
    },
    /// A modifier was negated without a leading preset.
    NegationRequiresPreset(RuleOption),
    /// The first option to appear for a second time, regardless of negation.
    Duplicate(RuleOption),
    /// The first two options in canonical order in the first conflicting group.
    Conflicting {
        /// The first option in canonical order.
        first: RuleOption,
        /// The next option in canonical order.
        second: RuleOption,
    },
    /// The first required group with no selection in a complete specification.
    Missing(RuleGroup),
    /// The first delta element that would leave the preset unchanged.
    NoChange {
        /// The base preset.
        preset: RulePreset,
        /// The option that would remain included or excluded.
        option: RuleOption,
    },
}

impl fmt::Display for RuleSetParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption { input } => write!(f, "unknown rule option: {input:?}"),
            Self::PresetNotFirst { preset } => {
                write!(f, "rule preset {preset} must be the first element")
            }
            Self::NegationRequiresPreset(option) => {
                write!(f, "no-{option} requires a leading rule preset")
            }
            Self::Duplicate(option) => write!(f, "duplicate rule option: {option}"),
            Self::Conflicting { first, second } => {
                write!(f, "conflicting rule options: {first} and {second}")
            }
            Self::Missing(group) => write!(f, "missing {group} rule"),
            Self::NoChange { preset, option } => {
                let includes = if preset.rules().adopts(*option) {
                    "already includes"
                } else {
                    "does not include"
                };
                write!(f, "rule preset {preset} {includes} {option}")
            }
        }
    }
}

impl std::error::Error for RuleSetParseError {}

fn parse_preset(input: &str) -> Option<RulePreset> {
    [RulePreset::Jcsa, RulePreset::Lishogi, RulePreset::Hachu]
        .into_iter()
        .find(|preset| input.eq_ignore_ascii_case(preset.as_str()))
}

impl FromStr for Rules {
    type Err = RuleSetParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        use RuleOption::*;
        use RuleSetParseError::*;

        let mut preset = None;
        let mut elements = [None; RuleOption::ALL.len()];
        let mut duplicate = None;
        for (index, token) in input.split('+').enumerate() {
            if let Some(found) = parse_preset(token) {
                if index != 0 {
                    return Err(PresetNotFirst { preset: found });
                }
                preset = Some(found);
                continue;
            }
            let (name, negated) = match token.split_at_checked(3) {
                Some((prefix, name)) if prefix.eq_ignore_ascii_case("no-") => (name, true),
                _ => (token, false),
            };
            let Some(option) = RuleOption::ALL.into_iter().find(|option| {
                name.eq_ignore_ascii_case(option.as_str())
                    && (!negated || !option.as_str().contains(':'))
            }) else {
                return Err(UnknownOption {
                    input: token.to_owned(),
                });
            };
            if negated && preset.is_none() {
                return Err(NegationRequiresPreset(option));
            }
            if elements[option as usize]
                .replace((index, negated))
                .is_some()
            {
                duplicate.get_or_insert(option);
            }
        }
        if let Some(option) = duplicate {
            return Err(Duplicate(option));
        }

        let explicit = |option: RuleOption| elements[option as usize];
        let mut lion = None;
        let mut promotion = None;
        let mut repetition = None;
        let mut exhaustion = None;
        for option in RuleOption::ALL
            .into_iter()
            .filter(|&option| explicit(option).is_some())
        {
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
        let base = if let Some(preset) = preset {
            let base = preset.rules();
            let first_unchanged = RuleOption::ALL
                .into_iter()
                .filter_map(|option| {
                    let (index, negated) = explicit(option)?;
                    (base.adopts(option) != negated).then_some((index, option))
                })
                .min_by_key(|&(index, _)| index);
            if let Some((_, option)) = first_unchanged {
                return Err(NoChange { preset, option });
            }
            Some(base)
        } else {
            None
        };
        let enabled = |option| match explicit(option) {
            Some((_, negated)) => !negated,
            None => base.is_some_and(|rules| rules.adopts(option)),
        };
        Ok(Self {
            moves: MoveRules {
                lion: selected(
                    lion,
                    base.map(|rules| rules.moves.lion),
                    RuleGroup::LionCounter,
                )?,
                kirin_promotion_recapture: enabled(KirinPromotionRecapture),
                per_step_protection: enabled(PerStepProtection),
                promotion: selected(
                    promotion,
                    base.map(|rules| rules.moves.promotion),
                    RuleGroup::Promotion,
                )?,
                lance_last_rank_rescue: enabled(LanceLastRankRescue),
                go_between_last_rank_rescue: enabled(GoBetweenLastRankRescue),
                deferred_pawn_last_rank_only: enabled(DeferredPawnLastRankOnly),
                forced_last_rank_promotion: enabled(ForcedLastRankPromotion),
            },
            repetition: selected(
                repetition,
                base.map(|rules| rules.repetition),
                RuleGroup::Repetition,
            )?,
            exhaustion: selected(
                exhaustion,
                base.map(|rules| rules.exhaustion),
                RuleGroup::Exhaustion,
            )?,
            royal_capture_only: enabled(RoyalCaptureOnly),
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

fn selected<T>(
    slot: Option<(T, RuleOption)>,
    base: Option<T>,
    group: RuleGroup,
) -> Result<T, RuleSetParseError> {
    slot.map(|(value, _)| value)
        .or(base)
        .ok_or(RuleSetParseError::Missing(group))
}
