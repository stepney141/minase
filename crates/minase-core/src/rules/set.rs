//! 対局で採用する規則セットの型と標準規則。

use core::fmt;

use super::RuleCode;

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
/// Exclusive rule group to which a required [`RuleCode`] belongs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RuleGroup {
    /// Lion capture restriction group (`L0`, `L1`).
    LionCounter,
    /// Promotion group (`P0`, `P1`, `P2`).
    Promotion,
    /// Repetition group (`R1`, `R2`, `R3`).
    Repetition,
    /// Bare-king / exhaustion group (`E0`, `E2`, `E3`).
    Exhaustion,
}

// 着手生成と局面更新に用いる規則（第29条・第30条）。
// 2層に分ける理由は `docs/adr/represent-rule-sets-as-algebraic-data-types.md` にある。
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

// 対局で採用する規則の集合（第29条〜第33条）。
// 代数的データ型で表現する理由は `docs/adr/represent-rule-sets-as-algebraic-data-types.md` にある。
/// Complete set of chu shogi rules governing a game.
///
/// Mutually exclusive groups are encoded as enums. Construct values via [`Self::from_codes`],
/// the preset constants [`Self::JCSA`], [`Self::LISHOGI`], and [`Self::HACHU`], or struct literals.
///
/// # Examples
///
/// ```
/// use minase_core::rules::parse_rule_set;
/// use minase_core::{RuleCode, Rules};
///
/// // Presets format to canonical comma-separated rule codes.
/// assert_eq!(Rules::JCSA.to_string(), "L0,P0,R1,E0");
/// assert_eq!(Rules::LISHOGI.to_string(), "L1,L2,P0,P3,R1,E1,E3");
///
/// // Parse a preset name or explicit code list and assemble Rules.
/// let codes = parse_rule_set("lishogi").unwrap();
/// let parsed = Rules::from_codes(&codes).unwrap();
/// assert_eq!(parsed, Rules::LISHOGI);
///
/// let custom = Rules::from_codes(&[
///     RuleCode::L0,
///     RuleCode::P1,
///     RuleCode::R2,
///     RuleCode::E2,
/// ]).unwrap();
/// assert_eq!(custom.to_string(), "L0,P1,R2,E2");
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
    // 規則セット名 JCSA: L0・P0・R1・E0（第33条第5項）。
    /// Standard Japan Chu Shogi Association preset (`L0,P0,R1,E0`).
    ///
    /// Because the traditional Japan Chu Shogi Association repetition rule (`R0`) is not offered as
    /// a selectable code, this preset substitutes [`RepetitionRule::FourfoldDraw`] for repetition while
    /// keeping standard lion, promotion, and exhaustion rules.
    pub const JCSA: Self = Self {
        moves: MoveRules::standard(),
        repetition: RepetitionRule::FourfoldDraw,
        royal_capture_only: false,
        exhaustion: ExhaustionRule::Standard,
    };

    // Lishogi に近い規則集合: L1・L2・P0・P3・R1・E1・E3（第33条第6項）。
    /// Lishogi-compatible preset (`L1,L2,P0,P3,R1,E1,E3`).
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
    /// 指定コードを採用しているかどうかを返す。L0、P0およびE0も採用コードとして数える。
    const fn adopts(self, code: RuleCode) -> bool {
        match code {
            RuleCode::L0 => matches!(
                self.moves.lion,
                LionRule::Protected | LionRule::ProtectedNonLion
            ),
            RuleCode::L1 => matches!(self.moves.lion, LionRule::UnconditionalNonLion),
            RuleCode::L2 => self.moves.kirin_promotion_recapture,
            RuleCode::L3 => self.moves.per_step_protection,
            RuleCode::L4 => matches!(self.moves.lion, LionRule::ProtectedNonLion),
            RuleCode::P0 => matches!(self.moves.promotion, PromotionRule::Standard),
            RuleCode::P1 => matches!(self.moves.promotion, PromotionRule::OneMoveRecovery),
            RuleCode::P2 => matches!(self.moves.promotion, PromotionRule::ZoneWithEntryDelay),
            RuleCode::P3 => self.moves.lance_last_rank_rescue,
            RuleCode::P4 => self.moves.go_between_last_rank_rescue,
            RuleCode::P5 => self.moves.deferred_pawn_last_rank_only,
            RuleCode::P6 => self.moves.forced_last_rank_promotion,
            RuleCode::R1 => matches!(self.repetition, RepetitionRule::FourfoldDraw),
            RuleCode::R2 => matches!(self.repetition, RepetitionRule::ForbidAny),
            RuleCode::R3 => matches!(self.repetition, RepetitionRule::ForbidFourth),
            RuleCode::E0 => matches!(self.exhaustion, ExhaustionRule::Standard),
            RuleCode::E1 => self.royal_capture_only,
            RuleCode::E2 => matches!(self.exhaustion, ExhaustionRule::None),
            RuleCode::E3 => matches!(self.exhaustion, ExhaustionRule::ImmediateBareKing),
        }
    }
}

// 第33条第4項。
/// Lists all adopted rule codes in [`RuleCode::ALL`] order, including base identifiers `L0`, `P0`,
/// and `E0`.
impl From<Rules> for Vec<RuleCode> {
    fn from(rules: Rules) -> Self {
        RuleCode::ALL
            .into_iter()
            .filter(|&code| rules.adopts(code))
            .collect()
    }
}

impl fmt::Display for Rules {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for code in RuleCode::ALL.into_iter().filter(|&code| self.adopts(code)) {
            if !first {
                formatter.write_str(",")?;
            }
            write!(formatter, "{code}")?;
            first = false;
        }
        Ok(())
    }
}
