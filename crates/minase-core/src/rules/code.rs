//! ローカルルールコードと、その文字列の解析。

use core::fmt;
use core::str::FromStr;

// 第10章（第29条〜第32条）のローカルルールコード。
/// Local rule code identifying an individual chu shogi rule option.
///
/// Each code belongs to one of four rule categories: lion capture restrictions (`L0`–`L4`),
/// promotion (`P0`–`P6`), repetition (`R1`–`R3`), and bare-king / exhaustion (`E0`–`E3`).
/// Parsing via [`FromStr`] is ASCII case-insensitive. For detailed historical definitions and
/// references, see the
/// [Minase chu shogi rules specification](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RuleCode {
    // 第29条 L0
    /// Standard lion capture restriction (*sakijishi*) with the protected-lion ("foot") condition
    /// (Okazaki rule).
    L0,
    // 第29条 L1
    /// Unconditional *sakijishi* forbidding immediate recapture of a lion by a non-lion piece
    /// regardless of whether the lion is protected.
    L1,
    // 第29条 L2
    /// Same-square exception permitting immediate recapture of a promoted lion created by a
    /// kirin that captured a lion on the preceding move.
    L2,
    // 第29条 L3
    /// Step-by-step protection check for two-step lion captures: if a pawn or go-between was the
    /// opponent lion's sole defender and is captured on step 1, the lion is treated as unprotected
    /// on step 2.
    L3,
    // 第29条 L4
    /// HaChu-style modifier restricting [`Self::L0`] *sakijishi* to non-lion recaptures only,
    /// leaving lion-takes-lion captures governed by the standard lion-takes-lion rules
    /// (adjacency, protection, and *tsukegui* capture priority).
    L4,
    // 第30条 P0
    /// Standard Japan Chu Shogi Association promotion rules.
    P0,
    // 第30条 P1
    /// Hodges-style deferred promotion: a piece that declines promotion inside the promotion zone
    /// regains the right to promote on a non-capturing move ending in the zone after making one
    /// additional move.
    P1,
    // 第30条 P2
    /// Legacy English Wikipedia / HaChu deferred promotion: non-capturing moves inside or leaving
    /// the promotion zone may promote, except that a piece entering the zone without promoting
    /// must wait one turn before promoting on a non-capturing move.
    P2,
    // 第30条 P3
    /// Last-rank promotion rescue for lances, granting an extra non-capturing promotion chance on
    /// the farthest rank like pawns.
    P3,
    // 第30条 P4
    /// Last-rank promotion rescue for go-betweens (Okazaki rule), granting an extra non-capturing
    /// promotion chance on the farthest rank like pawns.
    P4,
    // 第30条 P5
    /// HaChu-style pawn promotion: removes standard last-rank non-capturing rescue and restricts a
    /// pawn that declined promotion on entry to forced promotion only on an otherwise promotable
    /// move reaching the farthest rank.
    P5,
    // 第30条 P6
    /// HaChu-style forced promotion on the farthest rank for forward-only pieces (pawns and
    /// lances) whenever a move reaching the farthest rank is eligible to promote.
    P6,
    // 第31条 R1
    /// Lishogi-style fourfold repetition adjudication (draw by default, or loss for a side whose
    /// moves throughout the repetition span were all attacking, after at least 12 consecutive
    /// reversible plies).
    R1,
    // 第31条 R2
    /// Strict prohibition of any move that repeats a previously occurred position with the same
    /// side to move.
    R2,
    // 第31条 R3
    /// Relaxed repetition prohibition forbidding only moves that would cause a fourth occurrence
    /// of a position with the same side to move.
    R3,
    // 第32条 E0
    /// Standard bare-king / exhaustion adjudication.
    E0,
    // 第32条 E1
    /// Disables checkmate adjudication so that royal-piece wins require actually capturing the
    /// opponent's last royal piece (other endings such as repetition, exhaustion, and stalemate
    /// still apply).
    E1,
    // 第32条 E2
    /// Disables bare-king / exhaustion adjudication.
    E2,
    // 第32条 E3
    /// Lishogi-style immediate bare-king adjudication checked after each move.
    E3,
}

impl RuleCode {
    /// All 19 supported rule codes in canonical group order from `L0` through `E3`.
    ///
    /// This order governs conflict reporting in [`Rules::from_codes`](super::Rules::from_codes),
    /// string formatting in [`Display`](fmt::Display) for [`Rules`](super::Rules), and the element
    /// order produced by `From<Rules> for Vec<RuleCode>`.
    pub const ALL: [Self; 19] = [
        Self::L0,
        Self::L1,
        Self::L2,
        Self::L3,
        Self::L4,
        Self::P0,
        Self::P1,
        Self::P2,
        Self::P3,
        Self::P4,
        Self::P5,
        Self::P6,
        Self::R1,
        Self::R2,
        Self::R3,
        Self::E0,
        Self::E1,
        Self::E2,
        Self::E3,
    ];

    /// コードの表示名を返す。
    const fn text(self) -> &'static str {
        match self {
            Self::L0 => "L0",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::L4 => "L4",
            Self::P0 => "P0",
            Self::P1 => "P1",
            Self::P2 => "P2",
            Self::P3 => "P3",
            Self::P4 => "P4",
            Self::P5 => "P5",
            Self::P6 => "P6",
            Self::R1 => "R1",
            Self::R2 => "R2",
            Self::R3 => "R3",
            Self::E0 => "E0",
            Self::E1 => "E1",
            Self::E2 => "E2",
            Self::E3 => "E3",
        }
    }
}

impl fmt::Display for RuleCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

impl FromStr for RuleCode {
    type Err = RuleCodeParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|code| input.eq_ignore_ascii_case(code.text()))
            .ok_or_else(|| RuleCodeParseError {
                input: input.to_owned(),
            })
    }
}

/// Error returned when parsing a string that does not match any known [`RuleCode`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RuleCodeParseError {
    input: String,
}

impl RuleCodeParseError {
    /// Returns the unrecognized input string.
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl fmt::Display for RuleCodeParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "unknown rule code '{}'", self.input)
    }
}

impl std::error::Error for RuleCodeParseError {}
