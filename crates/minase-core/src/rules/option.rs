use core::fmt;

macro_rules! rule_options {
    ($($(#[$doc:meta])* $option:ident => $text:literal),+ $(,)?) => {
        /// An individual chu shogi rule option, ordered canonically.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum RuleOption {
            $($(#[$doc])* $option),+
        }

        impl RuleOption {
            /// All rule options in canonical output order.
            pub const ALL: [Self; 19] = [$(Self::$option),+];

            pub(super) const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$option => $text),+
                }
            }
        }
    };
}

rule_options! {
    /// Restricts recaptures of protected lions.
    LionCounterProtected => "lion-counter:protected",
    /// Restricts recaptures of protected lions by non-lions only.
    LionCounterProtectedNonLion => "lion-counter:protected-non-lion",
    /// Restricts recaptures by non-lions regardless of protection.
    LionCounterUnconditionalNonLion => "lion-counter:unconditional-non-lion",
    /// Allows the same-square recapture of a lion created by kirin promotion.
    KirinPromotionRecapture => "kirin-promotion-recapture",
    /// Checks protection after each step of a two-step lion capture.
    PerStepProtection => "per-step-protection",
    /// Uses standard promotion rules.
    PromotionStandard => "promotion:standard",
    /// Restores promotion rights after an additional move in the zone.
    PromotionOneMoveRecovery => "promotion:one-move-recovery",
    /// Allows promotion in the zone after a one-turn entry delay.
    PromotionZoneWithEntryDelay => "promotion:zone-with-entry-delay",
    /// Gives lances a non-capturing promotion opportunity on the last rank.
    LanceLastRankRescue => "lance-last-rank-rescue",
    /// Gives go-betweens a non-capturing promotion opportunity on the last rank.
    GoBetweenLastRankRescue => "go-between-last-rank-rescue",
    /// Limits promotion of deferred pawns to the last rank.
    DeferredPawnLastRankOnly => "deferred-pawn-last-rank-only",
    /// Forces eligible pawn and lance promotions on the last rank.
    ForcedLastRankPromotion => "forced-last-rank-promotion",
    /// Adjudicates fourfold repetition, usually as a draw.
    RepetitionFourfoldDraw => "repetition:fourfold-draw",
    /// Forbids any repeated position.
    RepetitionForbidAny => "repetition:forbid-any",
    /// Forbids a fourth occurrence of a position.
    RepetitionForbidFourth => "repetition:forbid-fourth",
    /// Uses standard exhaustion adjudication.
    ExhaustionStandard => "exhaustion:standard",
    /// Disables exhaustion and bare-king adjudication.
    ExhaustionNone => "exhaustion:none",
    /// Adjudicates bare kings after each move.
    ExhaustionImmediateBareKing => "exhaustion:immediate-bare-king",
    /// Requires capture of the last royal rather than adjudicating checkmate.
    RoyalCaptureOnly => "royal-capture-only",
}

impl fmt::Display for RuleOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
