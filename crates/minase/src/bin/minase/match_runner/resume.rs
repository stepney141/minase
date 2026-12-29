//! 保存した実行条件からの対局設定の復元。
//!
//! 読み込む実行条件と起動履歴の欄は書き手の[`super::storage`]に定める。

use super::cli::Mode;
use super::storage::{EngineRecord, ManifestMode, RunManifest, StoredSearchLimit};
use minase::harness::*;
use minase_core::Rules;
use std::num::NonZeroU64;
use std::{io, time::Duration};

/// 再開時の`gsprt --elo0`と`--elo1`を、指定された値だけ保存済み仮説と照合する。
/// この指定で統計モードや仮説を変更することはできない。
pub(super) fn verify_mode(
    requested: Option<&Mode>,
    recorded: &ManifestMode,
) -> Result<(), ModeMismatch> {
    let Some(Mode::Gsprt { elo0, elo1, .. }) = requested else {
        return Ok(());
    };
    let ManifestMode::Gsprt { hypotheses, .. } = recorded else {
        return Err(ModeMismatch::Mode);
    };
    let (h0_elo, h1_elo) = hypotheses.elo();
    for (name, requested, saved) in [("elo0", elo0, h0_elo), ("elo1", elo1, h1_elo)] {
        if let Some(value) = requested
            && *value != saved
        {
            return Err(ModeMismatch::Hypothesis {
                name,
                requested: *value,
                saved,
            });
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub(super) enum ModeMismatch {
    Mode,
    Hypothesis {
        name: &'static str,
        requested: f64,
        saved: f64,
    },
}
impl std::fmt::Display for ModeMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mode => f.write_str("gsprt does not match the recorded mode"),
            Self::Hypothesis {
                name,
                requested,
                saved,
            } => write!(
                f,
                "--{name} {requested} does not match the recorded value {saved}"
            ),
        }
    }
}
impl std::error::Error for ModeMismatch {}

/// 保存した`manifest.json`から規則と両エンジンを復元する。
///
/// 再開の統計モードと仮説、基本シード、手数上限、応答期限、先読みの有無、
/// 置換表容量、および同時対局数も、呼び出し側が同じmanifestから読む。
/// `commit:`は記録した完全ハッシュと追加引数で再解決し、SHA-256、引数、作業ディレクトリの一致を要求する。
/// 起動コマンドは記録したプログラム、引数、プロトコルを使い、
/// 記録した作業ディレクトリと同じ場所からだけ復元する。
/// 任意の起動コマンドの実体と`random`にはSHA-256の照合がない。
/// `random`は現在の実行プログラム自身を`dev usi-random`で起動する。
/// 追加のUSIオプションは事前の起動より前に保存した列を復元し、宣言との照合は繰り返さない。
///
/// 各エンジンを1回起動して読んだ`Threads`の既定値とネットのSHA-256が記録と異なればエラーとする。
/// 置換表容量は記録値と既定値が等しければ送らず、異なれば記録値を送る。
/// 理由は`docs/adr/resume-from-the-manifest-and-accept-rebuilt-tuning-commits.md`にある。
pub(super) fn restore(manifest: &RunManifest) -> io::Result<(Rules, PlayerConfig, PlayerConfig)> {
    let rules = super::checked_manifest_rules(&manifest.rules_source, &manifest.canonical_rules)?;
    let rule_set_text = super::rule_set_text(&manifest.rules_source, &manifest.canonical_rules);
    let timeout = Duration::from_secs(manifest.response_timeout_secs);
    let candidate = restore_player(
        EngineSide::Candidate,
        &manifest.candidate,
        manifest.engine_threads.candidate,
        manifest.hash_mb.candidate,
        rule_set_text,
        timeout,
    )?;
    let baseline = restore_player(
        EngineSide::Baseline,
        &manifest.baseline,
        manifest.engine_threads.baseline,
        manifest.hash_mb.baseline,
        rule_set_text,
        timeout,
    )?;
    Ok((rules, candidate, baseline))
}

fn restore_player(
    side: EngineSide,
    record: &EngineRecord,
    threads: Option<u32>,
    hash_mb: Option<u64>,
    rule_set_text: &str,
    timeout: Duration,
) -> io::Result<PlayerConfig> {
    let spec = restore_player_spec(&record.identity)?;
    let limit = restore_search_limit(&record.limit)?;
    let args = match &record.identity {
        EngineIdentity::Commit { args, .. } => Some(args.clone()),
        _ => None,
    };
    let mut player = resolve_player(
        spec,
        limit,
        hash_mb,
        rule_set_text,
        record.options.clone(),
        args,
    )?;
    verify_identity(&record.identity, &player.identity)?;
    player.network_sha256 = record.network_sha256.clone();
    let defaults = probe_engine_defaults(&player, false, timeout)
        .map_err(|source| io::Error::other(EngineProbeError { side, source }))?;
    if defaults.threads != threads {
        return Err(ResumeError::ThreadsMismatch.into());
    }
    NetworkError::verify_checksum(&record.network_sha256, defaults.network_sha256).map_err(
        |source| {
            ResumeError::NetworkMismatch(MatchEngineError {
                side,
                source: source.into(),
            })
        },
    )?;
    player.hash_mb = restored_hash(hash_mb, defaults.hash_mb)?;
    Ok(player)
}

/// 保存した値を思考制限の型へ戻す。
fn restore_search_limit(limit: &StoredSearchLimit) -> io::Result<SearchLimit> {
    Ok(match *limit {
        StoredSearchLimit::Fixed { depth, nodes } => SearchLimit::Fixed { depth, nodes },
        StoredSearchLimit::Time {
            base_ms,
            increment_ms,
            byoyomi_ms,
        } => {
            let narrow = |ms| {
                u32::try_from(ms).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
            };
            SearchLimit::Time(TimeControl {
                base_ms: narrow(base_ms)?,
                increment_ms: narrow(increment_ms)?,
                byoyomi_ms: narrow(byoyomi_ms)?,
            })
        }
        StoredSearchLimit::Movetime {
            movetime_ms,
            timemargin_ms,
        } => SearchLimit::Movetime {
            movetime_ms: NonZeroU64::new(movetime_ms).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "saved movetime must be nonzero")
            })?,
            timemargin_ms,
        },
    })
}

fn verify_identity(
    recorded: &EngineIdentity,
    resolved: &EngineIdentity,
) -> Result<(), ResumeError> {
    if recorded != resolved {
        return Err(ResumeError::EngineIdentityMismatch);
    }
    Ok(())
}

fn restored_hash(recorded: Option<u64>, default: Option<u64>) -> Result<Option<u64>, ResumeError> {
    if recorded == default {
        Ok(None)
    } else {
        recorded.map(Some).ok_or(ResumeError::HashUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_runner::{
        Arguments, run_manifest,
        storage::{RunStore, tests::temporary_directory},
    };
    use clap::Parser;
    use std::{ffi::OsStr, fs};

    #[test]
    fn rules_file_run_saves_source_and_restores_both_players_without_the_file() {
        let jcsa = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
        let no_exhaustion =
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";
        for (contents, source, canonical, engine_text) in [
            (
                "# comment\n jCsA \n\n  exhaustion:none # change\n",
                "jCsA+exhaustion:none",
                no_exhaustion,
                no_exhaustion,
            ),
            ("# comment\n jCsA \n", "jCsA", jcsa, "jCsA"),
        ] {
            let directory = temporary_directory("rules-file");
            fs::create_dir(&directory).unwrap();
            let path = directory.join("rules.txt");
            let run = directory.join("run");
            fs::write(&path, contents).unwrap();
            let mut arguments = Arguments::try_parse_from([
                OsStr::new("match_runner"),
                OsStr::new("--run-dir"),
                run.as_os_str(),
                OsStr::new("--rules-file"),
                path.as_os_str(),
            ])
            .unwrap();
            let rules = arguments.rule_input.load().unwrap();
            let random = resolve_player(
                arguments.candidate,
                arguments.each,
                None,
                engine_text,
                Vec::new(),
                None,
            )
            .unwrap();
            let manifest = run_manifest(
                &random,
                &random,
                rules,
                ManifestMode::Elo,
                1,
                16,
                5,
                Some(1),
                false,
            )
            .unwrap();
            drop(RunStore::create(&run, manifest, 1).unwrap());
            let json: serde_json::Value =
                serde_json::from_slice(&fs::read(run.join("manifest.json")).unwrap()).unwrap();
            assert_eq!(json["rules_source"], source);
            assert_eq!(json["canonical_rules"], canonical);

            fs::remove_file(path).unwrap();
            let (saved, _) = RunStore::resume(&run, None).unwrap();
            let (_, candidate, baseline) = restore(&saved.manifest).unwrap();
            assert_eq!(candidate.rule_set_text, engine_text);
            assert_eq!(baseline.rule_set_text, engine_text);
        }
    }

    #[test]
    fn resume_identity_compares_commit_directory_arguments_and_digest() {
        let commit = |directory: &str, args: &[&str], sha: &str| EngineIdentity::Commit {
            hash: "a".repeat(40),
            sha256: sha.repeat(64),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            working_directory: directory.into(),
        };
        let recorded = commit("engine-root", &["--search", "mcts"], "b");
        for (directory, args, sha, matches) in [
            ("engine-root", &["--search", "mcts"][..], "b", true),
            ("different-root", &["--search", "mcts"][..], "b", false),
            ("engine-root", &[][..], "b", false),
            ("engine-root", &["--search", "alphabeta"][..], "b", false),
            ("engine-root", &["--search", "mcts"][..], "c", false),
        ] {
            let expected = if matches {
                Ok(())
            } else {
                Err(ResumeError::EngineIdentityMismatch)
            };
            assert_eq!(
                verify_identity(&recorded, &commit(directory, args, sha)),
                expected
            );
        }
    }

    fn random_manifest() -> RunManifest {
        serde_json::from_value(serde_json::json!({
            "format_version": 9, "ponder": false,
            "candidate": {
                "identity": {"kind": "random"},
                "limit": {"kind": "movetime", "movetime_ms": 300, "timemargin_ms": 100},
                "options": [], "network_sha256": null
            },
            "baseline": {
                "identity": {"kind": "random"},
                "limit": {"kind": "movetime", "movetime_ms": 1, "timemargin_ms": 0},
                "options": [], "network_sha256": null
            },
            "rules_source": "JCSA", "canonical_rules": "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
            "mode": {"kind": "elo"},
            "seed": 1, "max_ply": 16, "response_timeout_secs": 5, "concurrency": 1,
            "engine_threads": {"candidate": 1, "baseline": 1},
            "hash_mb": {"candidate": null, "baseline": null}
        }))
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn resume_preserves_typed_network_error_and_engine_side() {
        let digest = "0123456789abcdef".repeat(4);
        let mut manifest = random_manifest();
        manifest.baseline.identity = EngineIdentity::Command {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                r#"
while IFS= read -r line; do
    case "$line" in
        usi) printf 'option name Threads type spin default 1 min 1 max 1\nusiok\n' ;;
        isready) printf 'info string network_sha256 %s\nreadyok\n' "$1" ;;
    esac
done
"#
                .into(),
                "network-checksum-test".into(),
                digest.clone(),
            ],
            protocol: StoredProtocol::Usi,
            working_directory: std::env::current_dir().unwrap(),
        };
        assert!(manifest.baseline.network_sha256.is_none());
        let error = restore(&manifest)
            .err()
            .expect("a new checksum must reject resume");
        assert_eq!(
            error.get_ref().unwrap().downcast_ref::<ResumeError>(),
            Some(&ResumeError::NetworkMismatch(MatchEngineError {
                side: EngineSide::Baseline,
                source: MatchInitializationError::Network(NetworkError::Mismatch {
                    recorded: None,
                    received: Some(digest.try_into().unwrap()),
                }),
            })),
        );
    }

    // docs/plans/archived/movetime-deadline.md: 再開は保存された2値から同じ制限を復元する。
    #[test]
    fn movetime_resume_restores_saved_duration_and_margin() {
        let (_, candidate, baseline) = restore(&random_manifest()).unwrap();
        for (limit, duration, margin) in [(candidate.limit, 300, 100), (baseline.limit, 1, 0)] {
            assert_eq!(
                limit,
                SearchLimit::Movetime {
                    movetime_ms: NonZeroU64::new(duration).unwrap(),
                    timemargin_ms: margin,
                }
            );
        }
    }

    #[test]
    fn time_limit_resume_rejects_increment_above_u32_max() {
        let result = restore_search_limit(&StoredSearchLimit::Time {
            base_ms: 1,
            increment_ms: 4_294_967_296,
            byoyomi_ms: 0,
        });
        assert_eq!(
            result.err().as_ref().map(io::Error::kind),
            Some(io::ErrorKind::InvalidData)
        );
    }

    // 保存値0はNonZero型に戻せないため、不正な記録として扱う。
    #[test]
    fn movetime_resume_rejects_zero_as_invalid_data() {
        let mut manifest = random_manifest();
        manifest.baseline.limit = StoredSearchLimit::Movetime {
            movetime_ms: 0,
            timemargin_ms: 100,
        };
        let error = restore(&manifest).err().expect("zero must not be restored");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("saved movetime must be nonzero"));
    }

    #[test]
    fn verify_mode_checks_only_explicit_hypotheses() {
        let recorded = ManifestMode::Gsprt {
            hypotheses: minase::stats::GsprtHypotheses::new(20.0, 30.0).unwrap(),
            alpha: 0.05,
            beta: 0.05,
        };
        assert_eq!(verify_mode(None, &recorded), Ok(()));
        for (elo0, elo1, expected) in [
            (None, None, Ok(())),
            (Some(20.0), None, Ok(())),
            (None, Some(30.0), Ok(())),
            (Some(20.0), Some(30.0), Ok(())),
            (
                Some(0.0),
                None,
                Err(ModeMismatch::Hypothesis {
                    name: "elo0",
                    requested: 0.0,
                    saved: 20.0,
                }),
            ),
            (
                None,
                Some(10.0),
                Err(ModeMismatch::Hypothesis {
                    name: "elo1",
                    requested: 10.0,
                    saved: 30.0,
                }),
            ),
            (
                Some(21.0),
                None,
                Err(ModeMismatch::Hypothesis {
                    name: "elo0",
                    requested: 21.0,
                    saved: 20.0,
                }),
            ),
            (
                None,
                Some(31.0),
                Err(ModeMismatch::Hypothesis {
                    name: "elo1",
                    requested: 31.0,
                    saved: 30.0,
                }),
            ),
        ] {
            let requested = Mode::Gsprt {
                max_pairs: None,
                elo0,
                elo1,
            };
            assert_eq!(verify_mode(Some(&requested), &recorded), expected);
        }
        let requested = Mode::Gsprt {
            max_pairs: None,
            elo0: Some(0.0),
            elo1: None,
        };
        assert_eq!(
            verify_mode(Some(&requested), &ManifestMode::Elo),
            Err(ModeMismatch::Mode)
        );
    }

    #[test]
    fn resume_sends_hash_only_when_it_differs_from_the_default() {
        assert_eq!(restored_hash(Some(256), Some(256)), Ok(None));
        assert_eq!(restored_hash(Some(128), Some(256)), Ok(Some(128)));
        assert_eq!(restored_hash(Some(128), None), Ok(Some(128)));
        assert_eq!(restored_hash(None, None), Ok(None));
        assert_eq!(
            restored_hash(None, Some(256)),
            Err(ResumeError::HashUnavailable)
        );
    }
}
