use std::{ffi::OsString, path::PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cpu::X86EngineVariant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ja,
    En,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Gui,
    SelfTest(SelfTestOptions),
    #[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
    InternalUsiEngine,
    #[cfg(windows)]
    ProbeChildConsole {
        pid: u32,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct SelfTestOptions {
    pub language: Language,
    pub report_out: PathBuf,
    pub test_net: Option<PathBuf>,
    pub variant: Option<X86EngineVariant>,
}

#[derive(Debug, Error)]
pub enum ArgumentError {
    #[error("unknown or repeated argument: {0:?}")]
    Unknown(OsString),
    #[error("missing or invalid argument value: {0}")]
    Value(&'static str),
    #[error("--self-test requires --lang and --report-out; self-test options require --self-test")]
    Combination,
    #[error("--engine-variant is supported only in sidecar mode")]
    EmbeddedVariant,
    #[error("expected --internal-usi-engine --protocol usi")]
    InternalEngineArguments,
}

impl LaunchMode {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, ArgumentError> {
        let args: Vec<_> = args.into_iter().collect();
        #[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
        if args
            .first()
            .is_some_and(|arg| arg == "--internal-usi-engine")
        {
            return if args == crate::engine_host::INTERNAL_ENGINE_ARGS {
                Ok(Self::InternalUsiEngine)
            } else {
                Err(ArgumentError::InternalEngineArguments)
            };
        }
        #[cfg(windows)]
        if args
            .first()
            .is_some_and(|arg| arg == "--probe-child-console")
        {
            let [_, pid] = args.as_slice() else {
                return Err(ArgumentError::Value("--probe-child-console"));
            };
            let pid = pid
                .to_str()
                .and_then(|pid| pid.parse::<u32>().ok())
                .filter(|&pid| pid != 0 && pid != u32::MAX)
                .ok_or(ArgumentError::Value("--probe-child-console"))?;
            return Ok(Self::ProbeChildConsole { pid });
        }
        let mut args = args.into_iter();
        let mut self_test = false;
        let mut language = None;
        let mut report_out = None;
        let mut test_net = None;
        let mut variant = None;
        while let Some(arg) = args.next() {
            let mut value = |name| {
                args.next()
                    .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                    .ok_or(ArgumentError::Value(name))
            };
            match arg.to_str() {
                Some("--self-test") if !self_test => self_test = true,
                Some("--lang") if language.is_none() => {
                    language = Some(match value("--lang")?.to_str() {
                        Some("ja") => Language::Ja,
                        Some("en") => Language::En,
                        _ => return Err(ArgumentError::Value("--lang")),
                    });
                }
                Some("--report-out") if report_out.is_none() => {
                    report_out = Some(PathBuf::from(value("--report-out")?))
                }
                Some("--test-net") if test_net.is_none() => {
                    test_net = Some(PathBuf::from(value("--test-net")?))
                }
                Some("--engine-variant") if variant.is_none() => {
                    if !cfg!(feature = "mode-sidecar") {
                        return Err(ArgumentError::EmbeddedVariant);
                    }
                    variant = Some(match value("--engine-variant")?.to_str() {
                        Some("auto") => None,
                        Some("v2") => Some(X86EngineVariant::V2),
                        Some("v3") => Some(X86EngineVariant::V3),
                        _ => return Err(ArgumentError::Value("--engine-variant")),
                    });
                }
                _ => return Err(ArgumentError::Unknown(arg)),
            }
        }
        match (self_test, language, report_out) {
            (true, Some(language), Some(report_out)) => Ok(Self::SelfTest(SelfTestOptions {
                language,
                report_out,
                test_net,
                variant: variant.flatten(),
            })),
            (false, None, None) if test_net.is_none() && variant.is_none() => Ok(Self::Gui),
            _ => Err(ArgumentError::Combination),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<LaunchMode, ArgumentError> {
        LaunchMode::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn gui_and_self_test() {
        assert_eq!(parse(&[]).unwrap(), LaunchMode::Gui);
        for (lang, language) in [("ja", Language::Ja), ("en", Language::En)] {
            assert_eq!(
                parse(&[
                    "--report-out",
                    "report.json",
                    "--lang",
                    lang,
                    "--self-test",
                    "--test-net",
                    "net file"
                ])
                .unwrap(),
                LaunchMode::SelfTest(SelfTestOptions {
                    language,
                    report_out: "report.json".into(),
                    test_net: Some("net file".into()),
                    variant: None,
                })
            );
        }
    }

    #[test]
    fn rejects_unknown_or_repeated_arguments() {
        for args in [
            &["--unknown"][..],
            &["--self-test", "--self-test"],
            &["--lang", "ja", "--lang", "en"],
            &["--report-out", "a", "--report-out", "b"],
            &["--test-net", "a", "--test-net", "b"],
        ] {
            assert!(
                matches!(parse(args), Err(ArgumentError::Unknown(_))),
                "{args:?}"
            );
        }
    }

    #[test]
    fn rejects_missing_or_invalid_values() {
        for args in [
            &["--lang"][..],
            &["--lang", "fr"],
            &["--lang", "--self-test"],
            &["--report-out"],
            &["--report-out", ""],
            &["--test-net"],
            &["--test-net", "--lang"],
        ] {
            assert!(
                matches!(parse(args), Err(ArgumentError::Value(_))),
                "{args:?}"
            );
        }
    }

    #[test]
    fn rejects_invalid_self_test_combinations() {
        for args in [
            &["--self-test"][..],
            &["--self-test", "--lang", "ja"],
            &["--self-test", "--report-out", "report"],
            &["--lang", "en"],
            &["--report-out", "report"],
            &["--test-net", "net"],
            &["--lang", "ja", "--report-out", "report"],
        ] {
            assert!(
                matches!(parse(args), Err(ArgumentError::Combination)),
                "{args:?}"
            );
        }
    }

    #[test]
    fn engine_variants() {
        let base = [
            "--self-test",
            "--lang",
            "ja",
            "--report-out",
            "report",
            "--engine-variant",
        ];
        for (value, variant) in [
            ("auto", None),
            ("v2", Some(X86EngineVariant::V2)),
            ("v3", Some(X86EngineVariant::V3)),
        ] {
            let args = [&base[..], &[value]].concat();
            if cfg!(feature = "mode-sidecar") {
                assert_eq!(
                    parse(&args).unwrap(),
                    LaunchMode::SelfTest(SelfTestOptions {
                        language: Language::Ja,
                        report_out: "report".into(),
                        test_net: None,
                        variant,
                    })
                );
            } else {
                assert!(matches!(parse(&args), Err(ArgumentError::EmbeddedVariant)));
            }
        }
        if cfg!(feature = "mode-sidecar") {
            assert!(matches!(
                parse(&["--engine-variant"]),
                Err(ArgumentError::Value(_))
            ));
            assert!(matches!(
                parse(&["--engine-variant", "v4"]),
                Err(ArgumentError::Value(_))
            ));
            assert!(matches!(
                parse(&["--engine-variant", "auto"]),
                Err(ArgumentError::Combination)
            ));
            assert!(matches!(
                parse(&["--engine-variant", "auto", "--engine-variant", "v2"]),
                Err(ArgumentError::Unknown(_))
            ));
        }
    }

    #[test]
    fn internal_engine_arguments() {
        let valid = ["--internal-usi-engine", "--protocol", "usi"];
        let result = parse(&valid);
        match result {
            #[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
            Ok(LaunchMode::InternalUsiEngine) => {}
            Err(ArgumentError::Unknown(_)) if cfg!(feature = "mode-sidecar") => {}
            other => panic!("unexpected result: {other:?}"),
        }
        for args in [
            &["--internal-usi-engine"][..],
            &["--internal-usi-engine", "--protocol", "cecp"],
            &[
                "--internal-usi-engine",
                "--protocol",
                "usi",
                "--engine-variant",
                "v2",
            ],
            &["--internal-usi-engine", "--protocol"],
        ] {
            let result = parse(args);
            if cfg!(feature = "mode-sidecar") {
                assert!(matches!(result, Err(ArgumentError::Unknown(_))));
            } else {
                assert!(matches!(
                    result,
                    Err(ArgumentError::InternalEngineArguments)
                ));
            }
        }
    }
    #[cfg(windows)]
    #[test]
    fn parses_console_probe_pid() {
        assert_eq!(
            parse(&["--probe-child-console", "123"]).unwrap(),
            LaunchMode::ProbeChildConsole { pid: 123 }
        );
        for args in [
            &["--probe-child-console"][..],
            &["--probe-child-console", "0"],
            &["--probe-child-console", "4294967295"],
            &["--probe-child-console", "4294967296"],
            &["--probe-child-console", "abc"],
            &["--probe-child-console", "123", "--self-test"],
        ] {
            assert!(matches!(
                parse(args),
                Err(ArgumentError::Value("--probe-child-console"))
            ));
        }
    }
}
