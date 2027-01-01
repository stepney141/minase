use std::ffi::OsString;
use std::path::PathBuf;

use thiserror::Error;

use crate::cpu::X86EngineVariant;
use crate::persistence::Language;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelfTestOptions {
    pub language: Language,
    pub report_out: PathBuf,
    pub test_net: Option<PathBuf>,
    pub variant: Option<X86EngineVariant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Gui,
    SelfTest(SelfTestOptions),
    ProbeChildConsole(u32),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ArgumentError {
    #[error("unknown argument: {0}")]
    Unknown(String),
    #[error("invalid value for {0}")]
    Value(&'static str),
    #[error(
        "invalid argument combination (--self-test requires --lang and --report-out; --probe-child-console must be used alone)"
    )]
    Combination,
}

pub fn parse_arguments<I, S>(args: I) -> Result<LaunchMode, ArgumentError>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into).peekable();
    if args.peek().is_none() {
        return Ok(LaunchMode::Gui);
    }
    let mut self_test = false;
    let mut language = None;
    let mut report_out = None;
    let mut test_net = None;
    let mut variant = None;
    let mut seen = std::collections::HashSet::new();
    while let Some(flag) = args.next() {
        if !seen.insert(flag.clone()) {
            return Err(ArgumentError::Combination);
        }
        let mut value = |name| {
            args.next()
                .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                .ok_or(ArgumentError::Value(name))
        };
        match flag.to_str() {
            Some("--probe-child-console") => {
                if seen.len() != 1 {
                    return Err(ArgumentError::Combination);
                }
                let pid = value("--probe-child-console")?
                    .to_str()
                    .and_then(|value| value.parse::<std::num::NonZeroU32>().ok())
                    .ok_or(ArgumentError::Value("--probe-child-console"))?;
                if args.next().is_some() {
                    return Err(ArgumentError::Combination);
                }
                return Ok(LaunchMode::ProbeChildConsole(pid.get()));
            }
            Some("--self-test") => self_test = true,
            Some("--lang") => {
                language = Some(match value("--lang")?.to_str() {
                    Some("ja") => Language::Ja,
                    Some("en") => Language::En,
                    _ => return Err(ArgumentError::Value("--lang")),
                })
            }
            Some("--report-out") => report_out = Some(value("--report-out")?.into()),
            Some("--test-net") => test_net = Some(value("--test-net")?.into()),
            Some("--engine-variant") => {
                variant = match value("--engine-variant")?.to_str() {
                    Some("auto") => None,
                    Some("v2") => Some(X86EngineVariant::V2),
                    Some("v3") => Some(X86EngineVariant::V3),
                    _ => return Err(ArgumentError::Value("--engine-variant")),
                }
            }
            _ => return Err(ArgumentError::Unknown(flag.to_string_lossy().into_owned())),
        }
    }
    if !self_test {
        return Err(ArgumentError::Combination);
    }
    Ok(LaunchMode::SelfTest(SelfTestOptions {
        language: language.ok_or(ArgumentError::Combination)?,
        report_out: report_out.ok_or(ArgumentError::Combination)?,
        test_net,
        variant,
    }))
}
