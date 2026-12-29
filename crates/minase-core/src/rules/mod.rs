//! Chu shogi rule sets and their ASCII case-insensitive text representation.
//!
//! Chu shogi has several documented regional and software rule variations. This module models a
//! complete rule set as [`Rules`], split into [`MoveRules`] (rules that affect move generation and
//! position updates) and game-level adjudication rules ([`RepetitionRule`], [`ExhaustionRule`],
//! and `royal-capture-only`).
//!
//! # Input syntax
//!
//! `str::parse::<Rules>()` accepts a `+`-separated list in either of these forms:
//!
//! - A complete specification selects exactly one option from each [`RuleGroup`] and lists
//!   any modifiers to enable. Elements can appear in any order.
//! - A preset specification starts with `JCSA`, `lishogi`, or `hachu`, followed by zero or
//!   more changes. A group option replaces the preset's choice for that group, a modifier
//!   enables it, and `no-<modifier>` disables it. Each change must differ from the original
//!   preset. The changes can appear in any order.
//!
//! Names and the `no-` prefix are ASCII case-insensitive. Empty elements, whitespace, and
//! non-ASCII text are not allowed. Formatting a rule set always produces its full lowercase
//! option list in canonical order.
//!
//! # Validation order
//!
//! 1. From left to right, reject an unknown element, a preset outside the first position,
//!    or a negated modifier without a leading preset. Negating anything besides a modifier
//!    is an unknown element.
//! 2. Reject the earliest second occurrence of an option, regardless of negation.
//! 3. Reject conflicts between explicit group choices. Report the first conflicting group
//!    (lion counter, promotion, repetition, then exhaustion) and its first two choices
//!    in canonical order.
//! 4. For a complete specification, report the first missing group in that same order.
//!    For a preset specification, report the leftmost change that leaves the original
//!    preset unchanged.

mod option;
mod parse;
mod set;

#[cfg(test)]
pub(crate) mod tests;

pub use option::RuleOption;
pub use parse::RuleSetParseError;
pub use set::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, RulePreset,
    Rules,
};
