//! Chu shogi rule sets and their ASCII case-insensitive text representation.
//!
//! Chu shogi has several documented regional and software rule variations. This module models a
//! complete rule set as [`Rules`], split into [`MoveRules`] (rules that affect move generation and
//! position updates) and game-level adjudication rules ([`RepetitionRule`], [`ExhaustionRule`],
//! and `royal-capture-only`).
//!
//! Parse a preset (`JCSA`, `lishogi`, or `hachu`) or a `+`-separated list with
//! `str::parse::<Rules>()`. A list selects one option from each [`RuleGroup`] and
//! may include additional modifiers. Whitespace and non-ASCII text are not allowed.
//! Formatting a rule set produces its lowercase option list in canonical order.
//!
//! For the full chu shogi rulebook and historical references, see the
//! [Minase chu shogi rules specification](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).

mod option;
mod parse;
mod set;

#[cfg(test)]
pub(crate) mod tests;

pub use option::RuleOption;
pub use parse::RuleSetParseError;
pub use set::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, Rules,
};
