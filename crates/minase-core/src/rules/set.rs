//! Rule-set types and built-in presets.

use core::fmt;

use super::RuleOption;

// 反復規則の排他群（第31条）。
/// Repetition rule adopted for a game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RepetitionRule {
    /// Lishogi-style fourfold repetition adjudication (draw by default, loss for a sole continuous
    /// attacker after at least 12 consecutive reversible plies).
    FourfoldDraw,
    /// Strict prohibition of any move that repeats a previously occurred position with the same
    /// side to move.
    ForbidAny,
    /// Relaxed prohibition forbidding only moves that would produce a fourth occurrence of a
    /// position with the same side to move.
    ForbidFourth,
}

// 獅子規則の排他群（第29条・第33条第2項）。
/// Lion capture restriction (*sakijishi*) rule adopted for move generation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LionRule {
    /// Standard Okazaki-style *sakijishi* conditioned on whether the opponent's lion is protected.
    Protected,
    /// Protection-based restriction limited to non-lion recaptures.
    ProtectedNonLion,
    /// Unconditional *sakijishi* forbidding immediate non-lion recapture of a lion regardless of
    /// protection.
    UnconditionalNonLion,
}

// 成り規則の排他群（第30条・第33条第2項）。
/// Promotion rule adopted for move generation and position updates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PromotionRule {
    /// Standard Japan Chu Shogi Association promotion rules.
    Standard,
    /// Hodges-style deferred promotion with promotion-right recovery after one additional move.
    OneMoveRecovery,
    /// Legacy English Wikipedia / HaChu deferred promotion with a one-turn waiting period on entry.
    ZoneWithEntryDelay,
}

// 駒枯れ規則の排他群（第32条・第33条第2項）。
/// Bare-king / exhaustion adjudication rule adopted for a game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExhaustionRule {
    /// Standard bare-king / exhaustion adjudication.
    Standard,
    /// Bare-king / exhaustion adjudication disabled.
    None,
    /// Lishogi-style immediate bare-king adjudication checked after each move.
    ImmediateBareKing,
}

// 排他群の識別子（第33条第2項）。
/// Exclusive rule group to which a required [`RuleOption`] belongs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RuleGroup {
    /// Lion capture restriction group.
    LionCounter,
    /// Promotion group.
    Promotion,
    /// Repetition group.
    Repetition,
    /// Bare-king / exhaustion group.
    Exhaustion,
}

impl fmt::Display for RuleGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LionCounter => "lion-counter",
            Self::Promotion => "promotion",
            Self::Repetition => "repetition",
            Self::Exhaustion => "exhaustion",
        })
    }
}

// 着手生成と局面更新に用いる規則（第29条・第30条）。
// 2層に分ける理由は `docs/adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md` にある。
/// Subset of chu shogi rules affecting move generation and position updates.
///
/// [`Position`](crate::Position), [`MoveGenerator`](crate::MoveGenerator), and
/// [`PredecessorGenerator`](crate::PredecessorGenerator) accept only `MoveRules`. Game-level
/// adjudication settings (repetition, bare-king / exhaustion, and royal-capture-only) belong to [`Rules`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MoveRules {
    /// Lion capture restriction (*sakijishi*) rule.
    pub lion: LionRule,
    /// Enables the same-square recapture exception for a lion created by kirin promotion.
    pub kirin_promotion_recapture: bool,
    /// Enables step-by-step protection evaluation for two-step lion captures.
    pub per_step_protection: bool,
    /// Base promotion rule.
    pub promotion: PromotionRule,
    /// Enables last-rank non-capturing promotion rescue for lances.
    pub lance_last_rank_rescue: bool,
    /// Enables last-rank non-capturing promotion rescue for go-betweens.
    pub go_between_last_rank_rescue: bool,
    /// Enables HaChu-style deferred last-rank forced promotion for pawns.
    pub deferred_pawn_last_rank_only: bool,
    /// Enables forced promotion on the farthest rank for forward-only pieces (pawns and lances).
    pub forced_last_rank_promotion: bool,
}

impl MoveRules {
    // 標準の着手規則（第29条・第30条）。
    /// Returns the standard move rules with all modifiers disabled.
    pub const fn standard() -> Self {
        Self {
            lion: LionRule::Protected,
            kirin_promotion_recapture: false,
            per_step_protection: false,
            promotion: PromotionRule::Standard,
            lance_last_rank_rescue: false,
            go_between_last_rank_rescue: false,
            deferred_pawn_last_rank_only: false,
            forced_last_rank_promotion: false,
        }
    }
}

/// A named chu shogi rule set.
///
/// Formatting a preset produces its canonical input name, not its full rule-set text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RulePreset {
    /// Japan Chu Shogi Association preset (`JCSA`).
    Jcsa,
    /// Lishogi-compatible preset (`lishogi`).
    Lishogi,
    /// HaChu-compatible preset (`hachu`).
    Hachu,
}

impl RulePreset {
    /// Returns the rule set represented by this preset.
    pub const fn rules(self) -> Rules {
        match self {
            Self::Jcsa => Rules::JCSA,
            Self::Lishogi => Rules::LISHOGI,
            Self::Hachu => Rules::HACHU,
        }
    }

    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Jcsa => "JCSA",
            Self::Lishogi => "lishogi",
            Self::Hachu => "hachu",
        }
    }
}

impl fmt::Display for RulePreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// 対局で採用する規則の集合（第29条〜第33条）。
// 代数的データ型で表現する理由は `docs/adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md` にある。
/// Complete set of chu shogi rules governing a game.
///
/// Parse a [complete or preset-based rule-set string](crate::rules#input-syntax), or construct
/// rules using a preset or struct literal. Formatting a rule set always writes the full
/// list of adopted options in canonical order.
///
/// ```
/// use minase_core::{ExhaustionRule, RulePreset, Rules};
///
/// assert_eq!("LiShOgI".parse(), Ok(RulePreset::Lishogi.rules()));
/// assert_eq!("lishogi+exhaustion:none".parse(), Ok(Rules {
///     exhaustion: ExhaustionRule::None,
///     ..Rules::LISHOGI
/// }));
/// assert_eq!(Rules::JCSA.to_string(),
///     "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rules {
    // 第29条・第30条
    /// Rules affecting move generation and position updates.
    pub moves: MoveRules,
    /// Repetition rule applied to game history.
    pub repetition: RepetitionRule,
    /// When true, disables checkmate adjudication so that royal-piece wins require actually
    /// capturing the opponent's last royal piece (other endings such as repetition, exhaustion,
    /// and stalemate still apply).
    pub royal_capture_only: bool,
    /// Bare-king / exhaustion adjudication rule.
    pub exhaustion: ExhaustionRule,
}

impl Rules {
    /// Standard Japan Chu Shogi Association preset.
    ///
    /// Because the traditional Japan Chu Shogi Association repetition rule is not offered as
    /// a selectable option, this preset substitutes [`RepetitionRule::FourfoldDraw`] for repetition while
    /// keeping standard lion, promotion, and exhaustion rules.
    pub const JCSA: Self = Self {
        moves: MoveRules::standard(),
        repetition: RepetitionRule::FourfoldDraw,
        royal_capture_only: false,
        exhaustion: ExhaustionRule::Standard,
    };

    /// Lishogi-compatible preset.
    pub const LISHOGI: Self = Self {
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
        royal_capture_only: true,
        exhaustion: ExhaustionRule::ImmediateBareKing,
    };

    /// HaChu-compatible preset.
    pub const HACHU: Self = Self {
        moves: MoveRules {
            lion: LionRule::UnconditionalNonLion,
            per_step_protection: true,
            deferred_pawn_last_rank_only: true,
            forced_last_rank_promotion: true,
            ..MoveRules::standard()
        },
        repetition: RepetitionRule::ForbidAny,
        exhaustion: ExhaustionRule::None,
        royal_capture_only: true,
    };
}

impl Rules {
    /// Returns whether the rule set adopts the option.
    pub const fn adopts(self, option: RuleOption) -> bool {
        match option {
            RuleOption::LionCounterProtected => matches!(self.moves.lion, LionRule::Protected),
            RuleOption::LionCounterUnconditionalNonLion => {
                matches!(self.moves.lion, LionRule::UnconditionalNonLion)
            }
            RuleOption::KirinPromotionRecapture => self.moves.kirin_promotion_recapture,
            RuleOption::PerStepProtection => self.moves.per_step_protection,
            RuleOption::LionCounterProtectedNonLion => {
                matches!(self.moves.lion, LionRule::ProtectedNonLion)
            }
            RuleOption::PromotionStandard => {
                matches!(self.moves.promotion, PromotionRule::Standard)
            }
            RuleOption::PromotionOneMoveRecovery => {
                matches!(self.moves.promotion, PromotionRule::OneMoveRecovery)
            }
            RuleOption::PromotionZoneWithEntryDelay => {
                matches!(self.moves.promotion, PromotionRule::ZoneWithEntryDelay)
            }
            RuleOption::LanceLastRankRescue => self.moves.lance_last_rank_rescue,
            RuleOption::GoBetweenLastRankRescue => self.moves.go_between_last_rank_rescue,
            RuleOption::DeferredPawnLastRankOnly => self.moves.deferred_pawn_last_rank_only,
            RuleOption::ForcedLastRankPromotion => self.moves.forced_last_rank_promotion,
            RuleOption::RepetitionFourfoldDraw => {
                matches!(self.repetition, RepetitionRule::FourfoldDraw)
            }
            RuleOption::RepetitionForbidAny => matches!(self.repetition, RepetitionRule::ForbidAny),
            RuleOption::RepetitionForbidFourth => {
                matches!(self.repetition, RepetitionRule::ForbidFourth)
            }
            RuleOption::ExhaustionStandard => matches!(self.exhaustion, ExhaustionRule::Standard),
            RuleOption::RoyalCaptureOnly => self.royal_capture_only,
            RuleOption::ExhaustionNone => matches!(self.exhaustion, ExhaustionRule::None),
            RuleOption::ExhaustionImmediateBareKing => {
                matches!(self.exhaustion, ExhaustionRule::ImmediateBareKing)
            }
        }
    }

    /// Returns the adopted options in canonical order.
    pub fn options(self) -> Vec<RuleOption> {
        RuleOption::ALL
            .into_iter()
            .filter(|&option| self.adopts(option))
            .collect()
    }
}

impl fmt::Display for Rules {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for code in RuleOption::ALL
            .into_iter()
            .filter(|&code| self.adopts(code))
        {
            if !first {
                formatter.write_str("+")?;
            }
            write!(formatter, "{code}")?;
            first = false;
        }
        Ok(())
    }
}
