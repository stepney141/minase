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
                format!("invalid USI options for {}: {error}", player.text),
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

/// 指定した名前の宣言を選び、型が定める値の範囲を検査する。
fn validate_usi_options(
    options: &[(String, String)],
    declarations: &[String],
) -> Result<(), String> {
    for (name, value) in options {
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
            .ok_or_else(|| format!("USI option '{name}' is not declared"))?;
        if matching.next().is_some() {
            return Err(format!("USI option '{name}' has multiple declarations"));
        }
        validate_usi_value(value, &declaration)
            .map_err(|error| format!("USI option '{name}': {error}"))?;
    }
    Ok(())
}

/// 宣言の型に従って値を検査し、範囲の欠落や未対応の型も拒否する。
fn validate_usi_value(value: &str, declaration: &[&str]) -> Result<(), String> {
    match declaration.first().copied() {
        Some("spin") => {
            let bound = |field| {
                declaration
                    .windows(2)
                    .find(|pair| pair[0] == field)
                    .and_then(|pair| pair[1].parse::<i128>().ok())
                    .ok_or_else(|| format!("spin declaration requires an integer {field}"))
            };
            let min = bound("min")?;
            let max = bound("max")?;
            if min > max {
                return Err("spin declaration has min greater than max".to_owned());
            }
            let number = value
                .parse::<i128>()
                .map_err(|_| format!("spin value '{value}' must be an integer"))?;
            if !(min..=max).contains(&number) {
                return Err(format!("spin value '{value}' must be in {min}..={max}"));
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
                return Err(format!("combo value '{value}' is not a declared choice"));
            }
        }
        Some("check") if matches!(value, "true" | "false") => {}
        Some("check") => return Err("check value must be true or false".to_owned()),
        Some("string") => {}
        Some(kind) => return Err(format!("unsupported option type '{kind}'")),
        None => return Err("option declaration is missing its type".to_owned()),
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

    fn probe(
        declarations: &str,
        name: &str,
        value: &str,
        log: &std::path::Path,
    ) -> io::Result<EngineDefaults> {
        let mut player = resolve_player(
            parse_player_spec("python3").unwrap(),
            parse_search_limit("depth=1").unwrap(),
            None,
            "JCSA",
            vec![(name.to_owned(), value.to_owned())],
            None,
        )
        .unwrap();
        player.args = vec![
            "-u".to_owned(),
            "-c".to_owned(),
            r#"
import sys
with open(sys.argv[2], 'w', encoding='utf-8') as log:
    for line in sys.stdin:
        log.write(line)
        log.flush()
        if line.strip() == 'usi':
            print(sys.argv[1] + '\nusiok', flush=True)
        elif line.strip() == 'isready':
            print('info string network_sha256 ' + 'a' * 64, flush=True)
            print('readyok', flush=True)
"#
            .to_owned(),
            declarations.to_owned(),
            log.to_str().unwrap().to_owned(),
        ];
        probe_engine_defaults(&player, true, Duration::from_secs(5))
    }

    #[test]
    fn usi_resource_probe_parses_exact_spin_option_defaults() {
        let declarations = concat!(
            "option name Threads type spin default 2 min 1 max 20\n",
            "option name USI_Hash type spin default 256 min 1 max 65536\n",
            "option name Other Threads type spin default 99 min 1 max 100\n",
            "option name Threads type check default true\n",
            "option name USI_Hash type spin default invalid min 1 max 65536\n",
            "option name Label type string default <empty>\n",
        );
        let directory = crate::diagnostics::test_support::TempDir::new();
        let log = directory.path().join("ready-probe.log");
        assert_eq!(
            probe(declarations, "Label", "", &log).unwrap(),
            EngineDefaults {
                threads: Some(2),
                hash_mb: Some(256),
                network_sha256: Some("a".repeat(64).try_into().unwrap())
            }
        );
        let lines = std::fs::read_to_string(log).unwrap();
        assert!(
            lines.contains("setoption name Label value \nisready\n"),
            "{lines}"
        );
    }

    #[test]
    fn usi_declaration_values_are_validated_by_type() {
        let declarations = declarations(concat!(
            "option name Threads type spin default 1 min 1 max 8\n",
            "option name USI_Hash type spin default 16 min 1 max 1024\n",
            "option name NnBatchSize type spin default 256 min 1 max 1024\n",
            "option name Offset type spin default 0 min -8 max 16\n",
            "option name Backend type combo default cpu var cpu var cuda graph\n",
            "option name Verify type check default false\n",
            "option name Output File type string default <empty>\n",
            "option name Clear type button\n",
        ));
        for (name, value, rejection) in [
            ("NnBatchSize", "1", None),
            ("NnBatchSize", "1024", None),
            ("NnBatchSize", "0", Some("must be in 1..=1024")),
            ("NnBatchSize", "1025", Some("must be in 1..=1024")),
            ("NnBatchSize", "1.5", Some("must be an integer")),
            ("NnBatchSize", "", Some("must be an integer")),
            (
                "NnBatchSize",
                "999999999999999999999999999999999999999999",
                Some("must be an integer"),
            ),
            ("Offset", "-8", None),
            ("Offset", "16", None),
            ("Offset", "-9", Some("must be in -8..=16")),
            ("Offset", "17", Some("must be in -8..=16")),
            ("Backend", "cpu", None),
            ("Backend", "cuda graph", None),
            ("Backend", "cuda", Some("not a declared choice")),
            ("Backend", "", Some("not a declared choice")),
            ("Verify", "true", None),
            ("Verify", "false", None),
            ("Verify", "True", Some("must be true or false")),
            ("Verify", "1", Some("must be true or false")),
            ("Output File", " path=a b ", None),
            ("Output File", "", None),
            ("Unknown", "1", Some("not declared")),
            ("Clear", "", Some("unsupported option type")),
        ] {
            let result =
                validate_usi_options(&[(name.to_owned(), value.to_owned())], &declarations);
            if let Some(rejection) = rejection {
                let error = result.unwrap_err();
                let message = error.to_string();
                assert!(
                    message.contains(name) && message.contains(rejection),
                    "{name}={value}: {message}"
                );
            } else {
                assert_eq!(result, Ok(()), "{name}={value}");
            }
        }
    }

    #[test]
    fn usi_declaration_names_are_exact_and_unique() {
        let names = declarations(
            "option name Output File type string\noption name Output type spin min 1 max 1",
        );
        assert_eq!(
            validate_usi_options(&[("Output File".into(), "path=a b".into())], &names),
            Ok(())
        );
        assert!(
            validate_usi_options(&[("output file".into(), String::new())], &names)
                .unwrap_err()
                .contains("not declared")
        );
        let duplicate = declarations(
            "option name Output File type string\noption name Output File type spin min 0 max 8",
        );
        assert!(
            validate_usi_options(&[("Output File".into(), String::new())], &duplicate)
                .unwrap_err()
                .contains("multiple declarations")
        );
    }

    fn declarations(lines: &str) -> Vec<String> {
        lines.lines().map(str::to_owned).collect()
    }

    #[test]
    fn unusable_usi_declarations_reject_requested_values() {
        for declaration in [
            "option name Setting type spin default 1 max 8",
            "option name Setting type spin default 1 min 0",
            "option name Setting type spin default 1 min x max 8",
            "option name Setting type spin default 1 min 8 max 0",
            "option name Setting type combo default 1",
            "option name Setting type filename default path",
            "option name Setting type",
        ] {
            assert!(
                validate_usi_options(
                    &[("Setting".into(), "1".into())],
                    &declarations(declaration)
                )
                .is_err(),
                "{declaration}"
            );
        }
    }

    #[test]
    fn probe_does_not_initialize_after_invalid_options() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let log = directory.path().join("invalid-probe.log");
        let error = probe(
            "option name Threads type spin default 1 min 1 max 8",
            "Threads",
            "9",
            &log,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("Threads"));
        assert_eq!(std::fs::read(log).unwrap(), b"usi\n");
    }
}
