//! 対局で採用する規則セットの型と標準規則。

use core::fmt;

use super::RuleCode;

// 反復規則の排他群（第31条）。
/// Repetition rule adopted for a game.
///
/// Variants `R1`, `R2`, and `R3` are mutually exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RepetitionRule {
    /// Lishogi-style fourfold repetition adjudication (draw by default, loss for a sole continuous
    /// attacker after at least 12 consecutive reversible plies).
    R1,
    /// Strict prohibition of any move that repeats a previously occurred position with the same
    /// side to move.
    R2,
    /// Relaxed prohibition forbidding only moves that would produce a fourth occurrence of a
    /// position with the same side to move.
    R3,
}

// 獅子規則の排他群（第29条・第33条第2項）。
/// Lion capture restriction (*sakijishi*) rule adopted for move generation.
///
/// Variants `L0` and `L1` are mutually exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LionRule {
    // 第29条 L0
    /// Standard Okazaki-style *sakijishi* conditioned on whether the opponent's lion is protected.
    L0 {
        // 第29条 L4
        /// Restricts *sakijishi* to non-lion recaptures only (rule L4).
        l4: bool,
    },
    // 第29条 L1
    /// Unconditional *sakijishi* forbidding immediate non-lion recapture of a lion regardless of
    /// protection.
    L1,
}

// 成り規則の排他群（第30条・第33条第2項）。
/// Promotion rule adopted for move generation and position updates.
///
/// Variants `P0`, `P1`, and `P2` are mutually exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PromotionRule {
    // 第30条 P0
    /// Standard Japan Chu Shogi Association promotion rules.
    P0,
    // 第30条 P1
    /// Hodges-style deferred promotion with promotion-right recovery after one additional move.
    P1,
    // 第30条 P2
    /// Legacy English Wikipedia / HaChu deferred promotion with a one-turn waiting period on entry.
    P2,
}

// 駒枯れ規則の排他群（第32条・第33条第2項）。
/// Bare-king / exhaustion adjudication rule adopted for a game.
///
/// Variants `E0`, `E2`, and `E3` are mutually exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExhaustionRule {
    // 第32条 E0
    /// Standard bare-king / exhaustion adjudication.
    E0,
    // 第32条 E2
    /// Bare-king / exhaustion adjudication disabled.
    E2,
    // 第32条 E3
    /// Lishogi-style immediate bare-king adjudication checked after each move.
    E3,
}

// 排他群の識別子（第33条第2項）。
/// Exclusive rule group to which a required [`RuleCode`] belongs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RuleGroup {
    /// Lion capture restriction group (`L0`, `L1`).
    Lion,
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
/// adjudication settings (repetition, bare-king / exhaustion, and `E1`) belong to [`Rules`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MoveRules {
    // 第29条 L0・L1・L4
    /// Lion capture restriction (*sakijishi*) rule.
    pub lion: LionRule,
    // 第29条 L2
    /// Enables the same-square recapture exception for a lion created by kirin promotion.
    pub l2: bool,
    // 第29条 L3
    /// Enables step-by-step protection evaluation for two-step lion captures.
    pub l3: bool,
    // 第30条 P0・P1・P2
    /// Base promotion rule.
    pub promotion: PromotionRule,
    // 第30条 P3
    /// Enables last-rank non-capturing promotion rescue for lances.
    pub p3: bool,
    // 第30条 P4
    /// Enables last-rank non-capturing promotion rescue for go-betweens.
    pub p4: bool,
    // 第30条 P5
    /// Enables HaChu-style deferred last-rank forced promotion for pawns.
    pub p5: bool,
    // 第30条 P6
    /// Enables forced promotion on the farthest rank for forward-only pieces (pawns and lances).
    pub p6: bool,
}

impl MoveRules {
    // 標準の着手規則（第29条L0・第30条P0）。
    /// Returns the standard move rules (`L0` and `P0` with all modifiers disabled).
    pub const fn standard() -> Self {
        Self {
            lion: LionRule::L0 { l4: false },
            l2: false,
            l3: false,
            promotion: PromotionRule::P0,
            p3: false,
            p4: false,
            p5: false,
            p6: false,
        }
    }
}

// 対局で採用する規則の集合（第29条〜第33条）。
// 代数的データ型で表現する理由は `docs/adr/represent-rule-sets-as-algebraic-data-types.md` にある。
/// Complete set of chu shogi rules governing a game.
///
/// Mutually exclusive groups are encoded as enums, and modifier `L4` exists only inside
/// [`LionRule::L0`], so invalid rule combinations are unrepresentable by construction. Construct
/// values via [`Self::from_codes`], the preset constants [`Self::JCSA`] and [`Self::LISHOGI`], or
/// struct literals.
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
    // 第31条 R1・R2・R3
    /// Repetition rule applied to game history.
    pub repetition: RepetitionRule,
    // 第32条 E1
    /// When true, disables checkmate adjudication so that royal-piece wins require actually
    /// capturing the opponent's last royal piece (other endings such as repetition, exhaustion,
    /// and stalemate still apply).
    pub e1: bool,
    // 第32条 E0・E2・E3
    /// Bare-king / exhaustion adjudication rule.
    pub exhaustion: ExhaustionRule,
}

impl Rules {
    // 規則セット名 JCSA: L0・P0・R1・E0（第33条第5項）。
    /// Standard Japan Chu Shogi Association preset (`L0,P0,R1,E0`).
    ///
    /// Because the traditional Japan Chu Shogi Association repetition rule (`R0`) is not offered as
    /// a selectable code, this preset substitutes [`RepetitionRule::R1`] for repetition while
    /// keeping standard lion, promotion, and exhaustion rules.
    pub const JCSA: Self = Self {
        moves: MoveRules::standard(),
        repetition: RepetitionRule::R1,
        e1: false,
        exhaustion: ExhaustionRule::E0,
    };

    // Lishogi に近い規則集合: L1・L2・P0・P3・R1・E1・E3（第33条第6項）。
    /// Lishogi-compatible preset (`L1,L2,P0,P3,R1,E1,E3`).
    pub const LISHOGI: Self = Self {
        moves: MoveRules {
            lion: LionRule::L1,
            l2: true,
            l3: false,
            promotion: PromotionRule::P0,
            p3: true,
            p4: false,
            p5: false,
            p6: false,
        },
        repetition: RepetitionRule::R1,
        e1: true,
        exhaustion: ExhaustionRule::E3,
    };
}

impl Rules {
    /// 指定コードを採用しているかどうかを返す。L0、P0およびE0も採用コードとして数える。
    const fn adopts(self, code: RuleCode) -> bool {
        match code {
            RuleCode::L0 => matches!(self.moves.lion, LionRule::L0 { .. }),
            RuleCode::L1 => matches!(self.moves.lion, LionRule::L1),
            RuleCode::L2 => self.moves.l2,
            RuleCode::L3 => self.moves.l3,
            RuleCode::L4 => matches!(self.moves.lion, LionRule::L0 { l4: true }),
            RuleCode::P0 => matches!(self.moves.promotion, PromotionRule::P0),
            RuleCode::P1 => matches!(self.moves.promotion, PromotionRule::P1),
            RuleCode::P2 => matches!(self.moves.promotion, PromotionRule::P2),
            RuleCode::P3 => self.moves.p3,
            RuleCode::P4 => self.moves.p4,
            RuleCode::P5 => self.moves.p5,
            RuleCode::P6 => self.moves.p6,
            RuleCode::R1 => matches!(self.repetition, RepetitionRule::R1),
            RuleCode::R2 => matches!(self.repetition, RepetitionRule::R2),
            RuleCode::R3 => matches!(self.repetition, RepetitionRule::R3),
            RuleCode::E0 => matches!(self.exhaustion, ExhaustionRule::E0),
            RuleCode::E1 => self.e1,
            RuleCode::E2 => matches!(self.exhaustion, ExhaustionRule::E2),
            RuleCode::E3 => matches!(self.exhaustion, ExhaustionRule::E3),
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
