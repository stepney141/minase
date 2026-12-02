//! 保存した実行条件からの対局設定の復元。
//!
//! 読み込む実行条件と起動履歴の欄は書き手の[`super::storage`]に定める。

use super::cli::Mode;
use super::storage::{EngineRecord, ManifestMode, RunManifest, StoredSearchLimit};
use minase::harness::*;
use minase_core::{Rules, rules::parse_rule_set};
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
    let ManifestMode::Gsprt { h0_elo, h1_elo, .. } = recorded else {
        return Err(ModeMismatch::Mode);
    };
    for (name, requested, saved) in [("elo0", elo0, h0_elo), ("elo1", elo1, h1_elo)] {
        if let Some(value) = requested
            && value != saved
        {
            return Err(ModeMismatch::Hypothesis {
                name,
                requested: *value,
                saved: *saved,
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
    let codes = parse_rule_set(&manifest.rules_source)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let rules = Rules::from_codes(&codes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let candidate = restore_player(
        EngineSide::Candidate,
        &manifest.candidate,
        manifest.engine_threads.candidate,
        manifest.hash_mb.candidate,
        manifest,
    )?;
    let baseline = restore_player(
        EngineSide::Baseline,
        &manifest.baseline,
        manifest.engine_threads.baseline,
        manifest.hash_mb.baseline,
        manifest,
    )?;
    Ok((rules, candidate, baseline))
}

fn restore_player(
    side: EngineSide,
    record: &EngineRecord,
    threads: Option<u32>,
    hash_mb: Option<u64>,
    manifest: &RunManifest,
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
        &manifest.rules_source,
        record.options.clone(),
        args,
    )?;
    verify_identity(&record.identity, &player.identity)?;
    player.network_sha256 = record.network_sha256.clone();
    let defaults = probe_engine_defaults(
        &player,
        false,
        Duration::from_secs(manifest.response_timeout_secs),
    )
    .map_err(|source| io::Error::other(EngineProbeError { side, source }))?;
    if defaults.threads != threads {
        return Err(ResumeError::ThreadsMismatch.into());
    }
    if defaults.network_sha256 != record.network_sha256 {
        return Err(ResumeError::NetworkMismatch(MatchEngineError {
            side,
            source: NetworkError::Mismatch {
                recorded: record.network_sha256.clone(),
                received: defaults.network_sha256,
            }
            .into(),
        })
        .into());
    }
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
        } => SearchLimit::Time(TimeControl {
            base_ms,
            increment_ms,
            byoyomi_ms,
        }),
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
            "format_version": 8, "ponder": false,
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
            "rules_source": "JCSA", "canonical_rules": ["L0", "P0", "R1", "E0"],
            "mode": {"kind": "elo"},
            "seed": 1, "max_ply": 16, "response_timeout_secs": 5, "concurrency": 1,
            "engine_threads": {"candidate": 1, "baseline": 1},
            "hash_mb": {"candidate": null, "baseline": null}
        }))
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn restore_requires_each_network_checksum_to_match_its_saved_value() {
        const A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        const B: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
        let digest = |value: &str| NetworkSha256::try_from(value.to_owned()).unwrap();
        for side in [EngineSide::Candidate, EngineSide::Baseline] {
            for (recorded, received) in [
                (Some(A), Some(A)),
                (None, None),
                (Some(A), Some(B)),
                (None, Some(A)),
                (Some(A), None),
            ] {
                let mut manifest = random_manifest();
                let record = match side {
                    EngineSide::Candidate => &mut manifest.candidate,
                    EngineSide::Baseline => &mut manifest.baseline,
                };
                record.identity = EngineIdentity::Command {
                    program: "/bin/sh".into(),
                    args: vec![
                        "-c".into(),
                        r#"
while IFS= read -r line; do
    case "$line" in
        usi) printf 'option name Threads type spin default 1 min 1 max 1\nusiok\n' ;;
        isready)
            if [ -n "$1" ]; then printf 'info string network_sha256 %s\n' "$1"; fi
            echo readyok ;;
    esac
done
"#
                        .into(),
                        "network-checksum-test".into(),
                        received.unwrap_or("").into(),
                    ],
                    protocol: StoredProtocol::Usi,
                    working_directory: std::env::current_dir().unwrap(),
                };
                record.network_sha256 = recorded.map(digest);
                let result = restore(&manifest);
                if recorded == received {
                    let (_, candidate, baseline) = result.unwrap();
                    let (tested, other) = match side {
                        EngineSide::Candidate => (candidate, baseline),
                        EngineSide::Baseline => (baseline, candidate),
                    };
                    assert_eq!(tested.network_sha256, recorded.map(digest));
                    assert_eq!(other.network_sha256, None);
                } else {
                    let error = result.err().expect("mismatched network must reject resume");
                    assert_eq!(
                        error.get_ref().unwrap().downcast_ref::<ResumeError>(),
                        Some(&ResumeError::NetworkMismatch(MatchEngineError {
                            side,
                            source: MatchInitializationError::Network(NetworkError::Mismatch {
                                recorded: recorded.map(digest),
                                received: received.map(digest),
                            }),
                        }))
                    );
                }
            }
        }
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
            h0_elo: 20.0,
            h1_elo: 30.0,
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
