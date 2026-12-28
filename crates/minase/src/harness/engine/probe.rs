//! 対局前のエンジンの既定値とオプションの確認。

use crate::harness::engine::EngineDefaults;
use crate::harness::engine::cecp::CECP_MEMORY_MB;
use crate::harness::engine::process::{EngineProcess, InitializationError, Link};
use crate::harness::failure::EngineFailure;
use crate::harness::player::{PlayerConfig, Protocol};
use crate::harness::records::EngineIdentity;
use std::io;
use std::time::Duration;

/// 事前の起動に失敗した側と、文字列化していない元の原因。
#[derive(Debug)]
pub struct EngineProbeError {
    /// 候補側または基準側。
    pub side: crate::harness::EngineSide,
    /// 起動、宣言の検査、または準備の失敗。
    pub source: io::Error,
}

impl std::fmt::Display for EngineProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} engine: {}", self.side, self.source)
    }
}

impl std::error::Error for EngineProbeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// 1エンジンを事前起動し、実際のプロトコル応答から既定資源とネットのSHA-256を得る。
/// 握手後は対局開始時と同じ設定を送り、`readyok`まで待つ。
/// CECPは対局と同じ初期化列を`pong`まで実行し、ネットのSHA-256は`None`とする。
/// `random`は事前起動しない。
///
/// `validate_options`が真なら、追加のUSIオプションを同じ応答の宣言と名前を完全一致で照合する。
/// 再開では保存時に検査済みの列を使い、この照合を繰り返さず送信する。
/// `spin`は宣言範囲の整数、`combo`は宣言された選択肢、`check`は`true`か`false`を受理する。
/// `string`の値は変更せず、未宣言の名前や未対応の型は入力エラーにする。
pub fn probe_engine_defaults(
    player: &PlayerConfig,
    validate_options: bool,
    timeout: Duration,
) -> io::Result<EngineDefaults> {
    if player.is_random {
        return Ok(EngineDefaults {
            threads: Some(1),
            hash_mb: None,
            network_sha256: None,
        });
    }
    if player.protocol == Protocol::Cecp {
        let process = EngineProcess::spawn(&player.path, &player.args, player.protocol, timeout)
            .map_err(InitializationError::from)
            .map_err(io::Error::other)?;
        return probe_cecp_defaults(player, process);
    }
    let mut process = EngineProcess::spawn(&player.path, &player.args, player.protocol, timeout)
        .map_err(|_| {
            io::Error::other(format!(
                "failed to start {} for USI resource probe",
                player.text
            ))
        })?;
    probe_usi_defaults(player, validate_options, &mut process)
}

fn probe_usi_defaults(
    player: &PlayerConfig,
    validate_options: bool,
    process: &mut EngineProcess<impl Link>,
) -> io::Result<EngineDefaults> {
    let (mut defaults, declarations) = process.read_usi_declarations().map_err(|failure| {
        io::Error::other(format!(
            "failed to read USI resource defaults from {}: {failure:?}",
            player.text
        ))
    })?;
    if validate_options {
        validate_usi_options(&player.options, &declarations).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                InvalidUsiOptions {
                    player: player.text.clone(),
                    error,
                },
            )
        })?;
    }
    if matches!(player.identity, EngineIdentity::Commit { .. })
        && (defaults.threads.is_none() || defaults.hash_mb.is_none())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "commit engine {} did not report Threads and USI_Hash defaults",
                player.text
            ),
        ));
    }
    defaults.network_sha256 = process
        .initialize_usi(player, 0)
        .map_err(io::Error::other)?;
    Ok(defaults)
}

fn probe_cecp_defaults(
    player: &PlayerConfig,
    mut process: EngineProcess<impl Link>,
) -> io::Result<EngineDefaults> {
    process.initialize(player, 0).map_err(io::Error::other)?;
    Ok(EngineDefaults {
        threads: None,
        hash_mb: Some(CECP_MEMORY_MB),
        network_sha256: None,
    })
}

/// USI握手で宣言されたoption行を、期限つきの既存通信経路で取得する。
pub fn probe_usi_options(
    path: &std::path::Path,
    args: &[String],
    timeout: Duration,
) -> Result<Vec<String>, EngineFailure> {
    let mut process = EngineProcess::spawn(path, args, Protocol::Usi, timeout)?;
    let (_, options) = process.read_usi_declarations()?;
    Ok(options)
}

#[derive(Debug)]
struct InvalidUsiOptions {
    player: String,
    error: UsiOptionError,
}

impl std::fmt::Display for InvalidUsiOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid USI options for {}: {}", self.player, self.error)
    }
}

impl std::error::Error for InvalidUsiOptions {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct UsiOptionError {
    name: String,
    reason: UsiOptionRejection,
}

#[derive(Debug, PartialEq, Eq)]
enum UsiOptionRejection {
    Undeclared,
    Duplicate,
    MissingType,
    UnsupportedType(String),
    InvalidSpinBound(&'static str),
    ReversedSpinBounds,
    NotAnInteger(String),
    OutsideSpinRange { value: String, min: i128, max: i128 },
    UndeclaredComboChoice(String),
    NotABoolean,
}

impl std::fmt::Display for UsiOptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use UsiOptionRejection::*;
        write!(f, "USI option '{}'", self.name)?;
        match &self.reason {
            Undeclared => f.write_str(" is not declared"),
            Duplicate => f.write_str(" has multiple declarations"),
            MissingType => f.write_str(": option declaration is missing its type"),
            UnsupportedType(kind) => write!(f, ": unsupported option type '{kind}'"),
            InvalidSpinBound(field) => write!(f, ": spin declaration requires an integer {field}"),
            ReversedSpinBounds => f.write_str(": spin declaration has min greater than max"),
            NotAnInteger(value) => write!(f, ": spin value '{value}' must be an integer"),
            OutsideSpinRange { value, min, max } => {
                write!(f, ": spin value '{value}' must be in {min}..={max}")
            }
            UndeclaredComboChoice(value) => {
                write!(f, ": combo value '{value}' is not a declared choice")
            }
            NotABoolean => f.write_str(": check value must be true or false"),
        }
    }
}

impl std::error::Error for UsiOptionError {}

/// 指定した名前の宣言を選び、型が定める値の範囲を検査する。
fn validate_usi_options(
    options: &[(String, String)],
    declarations: &[String],
) -> Result<(), UsiOptionError> {
    for (name, value) in options {
        let error = |reason| UsiOptionError {
            name: name.clone(),
            reason,
        };
        let mut matching = declarations.iter().filter_map(|line| {
            let tokens: Vec<_> = line.split_whitespace().collect();
            if !tokens.starts_with(&["option", "name"]) {
                return None;
            }
            let type_index = tokens[2..].iter().position(|token| *token == "type")? + 2;
            (tokens[2..type_index].join(" ") == *name).then(|| tokens[type_index + 1..].to_vec())
        });
        let declaration = matching
            .next()
            .ok_or_else(|| error(UsiOptionRejection::Undeclared))?;
        if matching.next().is_some() {
            return Err(error(UsiOptionRejection::Duplicate));
        }
        validate_usi_value(value, &declaration).map_err(error)?;
    }
    Ok(())
}

/// 宣言の型に従って値を検査し、範囲の欠落や未対応の型も拒否する。
fn validate_usi_value(value: &str, declaration: &[&str]) -> Result<(), UsiOptionRejection> {
    use UsiOptionRejection::*;
    match declaration.first().copied() {
        Some("spin") => {
            let bound = |field| {
                declaration
                    .windows(2)
                    .find(|pair| pair[0] == field)
                    .and_then(|pair| pair[1].parse::<i128>().ok())
                    .ok_or(InvalidSpinBound(field))
            };
            let min = bound("min")?;
            let max = bound("max")?;
            if min > max {
                return Err(ReversedSpinBounds);
            }
            let number = value
                .parse::<i128>()
                .map_err(|_| NotAnInteger(value.to_owned()))?;
            if !(min..=max).contains(&number) {
                return Err(OutsideSpinRange {
                    value: value.to_owned(),
                    min,
                    max,
                });
            }
        }
        Some("combo") => {
            let valid = declaration[1..]
                .split(|token| *token == "var")
                .skip(1)
                .any(|choice| {
                    choice
                        .iter()
                        .copied()
                        .take_while(|token| *token != "default")
                        .collect::<Vec<_>>()
                        .join(" ")
                        == value
                });
            if !valid {
                return Err(UndeclaredComboChoice(value.to_owned()));
            }
        }
        Some("check") if matches!(value, "true" | "false") => {}
        Some("check") => return Err(NotABoolean),
        Some("string") => {}
        Some(kind) => return Err(UnsupportedType(kind.to_owned())),
        None => return Err(MissingType),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::engine::EngineResourceUsage;
    use crate::harness::engine::test_support::{
        ScriptStep, ScriptedLink, cecp_initialization_steps,
    };
    use crate::harness::{parse_player_spec, parse_search_limit, resolve_player};
    use std::error::Error;

    #[test]
    fn usi_option_rejections_preserve_probe_diagnostics() {
        use UsiOptionRejection::*;
        // These diagnostics predate the typed errors.
        for (reason, diagnostic) in [
            (Undeclared, "USI option 'Engine Setting' is not declared"),
            (
                Duplicate,
                "USI option 'Engine Setting' has multiple declarations",
            ),
            (
                MissingType,
                "USI option 'Engine Setting': option declaration is missing its type",
            ),
            (
                UnsupportedType("button".into()),
                "USI option 'Engine Setting': unsupported option type 'button'",
            ),
            (
                InvalidSpinBound("max"),
                "USI option 'Engine Setting': spin declaration requires an integer max",
            ),
            (
                ReversedSpinBounds,
                "USI option 'Engine Setting': spin declaration has min greater than max",
            ),
            (
                NotAnInteger("1.5".into()),
                "USI option 'Engine Setting': spin value '1.5' must be an integer",
            ),
            (
                OutsideSpinRange {
                    value: "9".into(),
                    min: -2,
                    max: 8,
                },
                "USI option 'Engine Setting': spin value '9' must be in -2..=8",
            ),
            (
                UndeclaredComboChoice("cuda graph".into()),
                "USI option 'Engine Setting': combo value 'cuda graph' is not a declared choice",
            ),
            (
                NotABoolean,
                "USI option 'Engine Setting': check value must be true or false",
            ),
        ] {
            let error = InvalidUsiOptions {
                player: "test-engine".into(),
                error: UsiOptionError {
                    name: "Engine Setting".into(),
                    reason,
                },
            };
            assert_eq!(
                error.to_string(),
                format!("invalid USI options for test-engine: {diagnostic}")
            );
        }
    }

    #[test]
    fn cecp_preflight_preserves_initialization_error_source() {
        let mut player = resolve_player(
            parse_player_spec("python3").unwrap(),
            parse_search_limit("depth=1").unwrap(),
            None,
            "JCSA",
            Vec::new(),
            None,
        )
        .unwrap();
        player.protocol = Protocol::Cecp;
        let process = EngineProcess::connected(
            ScriptedLink::new(
                cecp_initialization_steps("feature done=1", [], ScriptStep::new("ping 0")),
                EngineResourceUsage::default(),
            ),
            player.protocol,
            Duration::from_millis(300),
        );
        let error = probe_cecp_defaults(&player, process).unwrap_err();
        assert_eq!(
            error
                .source()
                .and_then(|source| source.downcast_ref::<EngineFailure>()),
            Some(&EngineFailure::Timeout)
        );
    }

    fn player(name: &str, value: &str) -> PlayerConfig {
        resolve_player(
            parse_player_spec("python3").unwrap(),
            parse_search_limit("depth=1").unwrap(),
            None,
            "JCSA",
            vec![(name.to_owned(), value.to_owned())],
            None,
        )
        .unwrap()
    }

    fn usi_handshake(lines: &str) -> ScriptStep {
        lines
            .lines()
            .fold(ScriptStep::new("usi"), |step, line| {
                step.reply(Duration::ZERO, line)
            })
            .reply(Duration::ZERO, "usiok")
    }

    #[test]
    fn usi_resource_probe_parses_exact_spin_option_defaults() {
        let player = player("Label", "");
        let link = ScriptedLink::new(
            [
                usi_handshake(concat!(
                    "option name Threads type spin default 2 min 1 max 20\n",
                    "option name USI_Hash type spin default 256 min 1 max 65536\n",
                    "option name Other Threads type spin default 99 min 1 max 100\n",
                    "option name Threads type check default true\n",
                    "option name USI_Hash type spin default invalid min 1 max 65536\n",
                    "option name Label type string default <empty>\n",
                )),
                ScriptStep::new("setoption name RuleSet value JCSA"),
                ScriptStep::new("setoption name ResignValue value 99999"),
                ScriptStep::new("setoption name Label value "),
                ScriptStep::new("isready")
                    .reply(
                        Duration::ZERO,
                        format!("info string network_sha256 {}", "a".repeat(64)),
                    )
                    .reply(Duration::ZERO, "readyok"),
            ],
            EngineResourceUsage::default(),
        );
        let mut process = EngineProcess::connected(link, player.protocol, Duration::from_secs(1));
        assert_eq!(
            probe_usi_defaults(&player, true, &mut process).unwrap(),
            EngineDefaults {
                threads: Some(2),
                hash_mb: Some(256),
                network_sha256: Some("a".repeat(64).try_into().unwrap()),
            }
        );
    }

    #[test]
    fn usi_declaration_values_are_validated_by_type() {
        use UsiOptionRejection::*;
        let declarations = declarations(concat!(
            "option name NnBatchSize type spin default 256 min 1 max 1024\n",
            "option name Offset type spin default 0 min -8 max 16\n",
            "option name Backend type combo default cpu var cpu var cuda graph\n",
            "option name Verify type check default false\n",
            "option name Output File type string default <empty>\n",
            "option name Clear type button\n",
        ));
        let outside = |value: &str, min, max| {
            Some(OutsideSpinRange {
                value: value.into(),
                min,
                max,
            })
        };
        let not_integer = |value: &str| Some(NotAnInteger(value.into()));
        let not_choice = |value: &str| Some(UndeclaredComboChoice(value.into()));
        let huge = "999999999999999999999999999999999999999999";
        for (name, value, rejection) in [
            ("NnBatchSize", "1", None),
            ("NnBatchSize", "1024", None),
            ("NnBatchSize", "0", outside("0", 1, 1024)),
            ("NnBatchSize", "1025", outside("1025", 1, 1024)),
            ("NnBatchSize", "1.5", not_integer("1.5")),
            ("NnBatchSize", "", not_integer("")),
            ("NnBatchSize", huge, not_integer(huge)),
            ("Offset", "-8", None),
            ("Offset", "16", None),
            ("Offset", "-9", outside("-9", -8, 16)),
            ("Offset", "17", outside("17", -8, 16)),
            ("Backend", "cpu", None),
            ("Backend", "cuda graph", None),
            ("Backend", "cuda", not_choice("cuda")),
            ("Backend", "", not_choice("")),
            ("Verify", "true", None),
            ("Verify", "false", None),
            ("Verify", "True", Some(NotABoolean)),
            ("Verify", "1", Some(NotABoolean)),
            ("Output File", " path=a b ", None),
            ("Output File", "", None),
            ("Unknown", "1", Some(Undeclared)),
            ("Clear", "", Some(UnsupportedType("button".into()))),
        ] {
            let result =
                validate_usi_options(&[(name.to_owned(), value.to_owned())], &declarations);
            assert_eq!(
                result,
                rejection.map_or(Ok(()), |reason| Err(UsiOptionError {
                    name: name.into(),
                    reason
                })),
                "{name}={value}"
            );
        }
    }

    #[test]
    fn usi_declaration_names_are_exact_and_unique() {
        use UsiOptionRejection::*;
        let names = declarations(
            "option name Output File type string\noption name Output type spin min 1 max 1",
        );
        assert_eq!(
            validate_usi_options(&[("Output File".into(), "path=a b".into())], &names),
            Ok(())
        );
        assert_eq!(
            validate_usi_options(&[("output file".into(), String::new())], &names),
            Err(UsiOptionError {
                name: "output file".into(),
                reason: Undeclared
            }),
        );
        let duplicate = declarations(
            "option name Output File type string\noption name Output File type spin min 0 max 8",
        );
        assert_eq!(
            validate_usi_options(&[("Output File".into(), String::new())], &duplicate),
            Err(UsiOptionError {
                name: "Output File".into(),
                reason: Duplicate
            }),
        );
    }

    fn declarations(lines: &str) -> Vec<String> {
        lines.lines().map(str::to_owned).collect()
    }

    #[test]
    fn unusable_usi_declarations_reject_requested_values() {
        use UsiOptionRejection::*;
        for (declaration, reason) in [
            (
                "option name Setting type spin default 1 max 8",
                InvalidSpinBound("min"),
            ),
            (
                "option name Setting type spin default 1 min 0",
                InvalidSpinBound("max"),
            ),
            (
                "option name Setting type spin default 1 min x max 8",
                InvalidSpinBound("min"),
            ),
            (
                "option name Setting type spin default 1 min 8 max 0",
                ReversedSpinBounds,
            ),
            (
                "option name Setting type combo default 1",
                UndeclaredComboChoice("1".into()),
            ),
            (
                "option name Setting type filename default path",
                UnsupportedType("filename".into()),
            ),
            ("option name Setting type", MissingType),
        ] {
            assert_eq!(
                validate_usi_options(
                    &[("Setting".into(), "1".into())],
                    &declarations(declaration)
                ),
                Err(UsiOptionError {
                    name: "Setting".into(),
                    reason
                }),
                "{declaration}"
            );
        }
    }

    #[test]
    fn probe_does_not_initialize_after_invalid_options() {
        let player = player("Threads", "9");
        let link = ScriptedLink::new(
            [usi_handshake(
                "option name Threads type spin default 1 min 1 max 8",
            )],
            EngineResourceUsage::default(),
        );
        let mut process = EngineProcess::connected(link, player.protocol, Duration::from_secs(1));
        let error = probe_usi_defaults(&player, true, &mut process).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<InvalidUsiOptions>())
                .map(|invalid| &invalid.error),
            Some(&UsiOptionError {
                name: "Threads".into(),
                reason: UsiOptionRejection::OutsideSpinRange {
                    value: "9".into(),
                    min: 1,
                    max: 8
                },
            })
        );
        assert_eq!(process.link.sent(), ["usi"]);
    }

    #[test]
    fn resumed_usi_probe_sends_saved_options_without_revalidation() {
        let player = player("Threads", "9");
        let link = ScriptedLink::new(
            [
                usi_handshake("option name Threads type spin default 1 min 1 max 8"),
                ScriptStep::new("setoption name RuleSet value JCSA"),
                ScriptStep::new("setoption name ResignValue value 99999"),
                ScriptStep::new("setoption name Threads value 9"),
                ScriptStep::new("isready").reply(Duration::ZERO, "readyok"),
            ],
            EngineResourceUsage::default(),
        );
        let mut process = EngineProcess::connected(link, player.protocol, Duration::from_secs(1));
        assert_eq!(
            probe_usi_defaults(&player, false, &mut process)
                .unwrap()
                .threads,
            Some(1)
        );
        assert_eq!(
            process.link.sent().last().map(String::as_str),
            Some("isready")
        );
    }
}
