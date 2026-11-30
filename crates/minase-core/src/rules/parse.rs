//! 規則セットのプリセット名とコード列の解析。

use core::fmt;

use super::{RuleCode, RuleCodeParseError, Rules};

/// Syntax error returned by [`parse_rule_set`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RuleSetParseError {
    /// An element did not match any known [`RuleCode`].
    UnknownCode(RuleCodeParseError),
    /// A preset name (such as `"JCSA"` or `"lishogi"`) was combined with other elements.
    PresetMustBeAlone {
        /// Canonical name of the preset that was combined with other elements.
        preset: &'static str,
    },
}

impl fmt::Display for RuleSetParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCode(error) => error.fmt(formatter),
            Self::PresetMustBeAlone { preset } => {
                write!(
                    formatter,
                    "rule set preset '{preset}' must be specified alone"
                )
            }
        }
    }
}

impl std::error::Error for RuleSetParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::UnknownCode(error) => Some(error),
            Self::PresetMustBeAlone { .. } => None,
        }
    }
}

impl From<RuleCodeParseError> for RuleSetParseError {
    fn from(error: RuleCodeParseError) -> Self {
        Self::UnknownCode(error)
    }
}

/// 規則セット名と、名前が表す規則集合の対応表。
///
/// `JCSA`は[`Rules::JCSA`]と同じ規則を表す。
/// `lishogi`の組合せはchu-shogi.md第33条第6項に基づき、名前と組合せの一致は
/// `tests/lishogi_replay.rs`の棋譜リプレイ照合が検証する。
const RULE_SET_PRESETS: &[(&str, Rules)] = &[("JCSA", Rules::JCSA), ("lishogi", Rules::LISHOGI)];

// プリセット名の単独指定規則（第33条第5項・第6項）。
/// Parses a rule-set string as either a preset name or a comma-separated list of [`RuleCode`]s.
///
/// Supported preset names are `"JCSA"` ([`Rules::JCSA`]) and `"lishogi"` ([`Rules::LISHOGI`]).
/// Presets must be specified alone and cannot be combined with individual codes. Matching for both
/// presets and rule codes is ASCII case-insensitive, and surrounding whitespace around elements is
/// not permitted. Semantic validation (duplicates, conflicts, and missing groups) is performed by
/// [`Rules::from_codes`].
///
/// # Errors
///
/// Returns [`RuleSetParseError::PresetMustBeAlone`] if a preset name appears in a comma-separated
/// list, or [`RuleSetParseError::UnknownCode`] if any element is not a recognized [`RuleCode`].
///
/// # Examples
///
/// ```
/// use minase_core::rules::parse_rule_set;
/// use minase_core::Rules;
///
/// let jcsa_codes = parse_rule_set("jcsa")?;
/// assert_eq!(Rules::from_codes(&jcsa_codes).unwrap(), Rules::JCSA);
///
/// let custom_codes = parse_rule_set("L1,L2,P0,P3,R1,E1,E3")?;
/// assert_eq!(Rules::from_codes(&custom_codes).unwrap(), Rules::LISHOGI);
/// # Ok::<(), minase_core::RuleSetParseError>(())
/// ```
pub fn parse_rule_set(input: &str) -> Result<Vec<RuleCode>, RuleSetParseError> {
    if let Some((_, rules)) = RULE_SET_PRESETS
        .iter()
        .find(|(name, _)| input.eq_ignore_ascii_case(name))
    {
        return Ok((*rules).into());
    }

    input
        .split(',')
        .map(|element| {
            if let Some((name, _)) = RULE_SET_PRESETS
                .iter()
                .find(|(name, _)| element.eq_ignore_ascii_case(name))
            {
                Err(RuleSetParseError::PresetMustBeAlone { preset: name })
            } else {
                element.parse().map_err(RuleSetParseError::from)
            }
        })
        .collect()
}
