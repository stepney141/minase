//! Rule-set representation, local rule codes, presets, and parsing.
//!
//! Chu shogi has several documented regional and software rule variations. This module models a
//! complete rule set as [`Rules`], split into [`MoveRules`] (rules that affect move generation and
//! position updates) and game-level adjudication rules ([`RepetitionRule`], [`ExhaustionRule`],
//! and royal capture termination `E1`).
//!
//! Every valid rule set selects exactly one code from each of four mutually exclusive groups
//! ([`RuleGroup`]: lion capture restrictions, promotion, repetition, and bare-king / exhaustion)
//! plus zero or more optional modifier codes. Common presets are provided as [`Rules::JCSA`] and
//! [`Rules::LISHOGI`], and rule-set strings can be parsed with [`parse_rule_set`] and validated
//! with [`Rules::from_codes`].
//!
//! For the full chu shogi rulebook and historical references for each code, see the
//! [Minase chu shogi rules specification](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).

mod assembly;
mod code;
mod parse;
mod set;

#[cfg(test)]
mod tests;

pub use assembly::RulesError;
pub use code::{RuleCode, RuleCodeParseError};
pub use parse::{RuleSetParseError, parse_rule_set};
pub use set::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, Rules,
};
