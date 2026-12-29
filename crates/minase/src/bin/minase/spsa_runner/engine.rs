//! 調整用ビルドのエンジンの指定と解決。

use minase::harness::*;
use std::{fs, io};

/// 調整エンジンの起動コマンドを解決できない原因。
#[derive(Debug)]
enum CommandError {
    /// 実行ファイルを検索するPATHが未設定である。
    PathNotSet,
    /// 実行ファイルがPATH内に見つからない。
    NotFound,
    /// 指定されたプレイヤーはUSIの調整エンジンではない。
    UnsupportedPlayer,
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::PathNotSet => "PATH is not set",
            Self::NotFound => "engine command is not in PATH",
            Self::UnsupportedPlayer => "SPSA requires a USI tuning engine",
        })
    }
}

impl std::error::Error for CommandError {}

pub(super) fn tuning_spec(text: &str) -> Result<PlayerSpec, String> {
    let spec = parse_player_spec(text)?;
    if matches!(spec.kind, PlayerKind::Random | PlayerKind::Cecp { .. }) {
        return Err(
            "SPSA requires a USI tuning engine; random and cecp: are not supported".to_owned(),
        );
    }
    Ok(spec)
}

/// コミットの起動引数と、追加分だけを記録する識別情報を組み立てる。
pub(super) fn commit_startup(
    hash: String,
    sha256: String,
    working_directory: std::path::PathBuf,
    extra_args: &[String],
) -> (Vec<String>, EngineIdentity) {
    let mut args = Vec::with_capacity(2 + extra_args.len());
    args.extend(["--protocol".to_owned(), "usi".to_owned()]);
    args.extend_from_slice(extra_args);
    (
        args,
        EngineIdentity::Commit {
            hash,
            sha256,
            args: extra_args.to_vec(),
            working_directory,
        },
    )
}

/// 起動コマンドを解決する。握手だけの照会では対局の規則や探索制限を要求しない。
pub(super) fn resolve_command(
    spec: &PlayerSpec,
    extra_args: &[String],
) -> io::Result<(std::path::PathBuf, Vec<String>, EngineIdentity)> {
    match &spec.kind {
        PlayerKind::Commit(revision) => {
            let (path, hash, sha256) = resolve_commit(revision, Some("tuning"))?;
            let (args, identity) =
                commit_startup(hash, sha256, std::env::current_dir()?, extra_args);
            Ok((path, args, identity))
        }
        PlayerKind::Command { program, args } => {
            // 裸のコマンド名は起動時と同じPATHで解決し、ハッシュ対象を固定する。
            let mut path = program.clone();
            if path.components().count() == 1 {
                let search_path = std::env::var_os("PATH").ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, CommandError::PathNotSet)
                })?;
                path = std::env::split_paths(&search_path)
                    .map(|p| p.join(program))
                    .find(|p| p.is_file())
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::NotFound, CommandError::NotFound)
                    })?;
            }
            Ok((
                fs::canonicalize(path)?,
                args.clone(),
                EngineIdentity::Command {
                    program: program.clone(),
                    args: args.clone(),
                    protocol: StoredProtocol::Usi,
                    working_directory: std::env::current_dir()?,
                },
            ))
        }
        PlayerKind::Random | PlayerKind::Cecp { .. } => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            CommandError::UnsupportedPlayer,
        )),
    }
}

pub(super) fn resolve_engine(
    spec: PlayerSpec,
    extra_args: &[String],
    each: SearchLimit,
    rule_set_text: &str,
) -> io::Result<PlayerConfig> {
    let (path, args, identity) = resolve_command(&spec, extra_args)?;
    Ok(PlayerConfig {
        text: spec.text,
        identity,
        path,
        args,
        protocol: Protocol::Usi,
        is_random: false,
        limit: each,
        hash_mb: None,
        rule_set_text: rule_set_text.to_owned(),
        options: Vec::new(),
        network_sha256: None,
    })
}

/// 保存したエンジン指定と、コミットに追加する起動引数を復元する。
pub(super) fn restore_startup(identity: &EngineIdentity) -> io::Result<(PlayerSpec, &[String])> {
    let spec = restore_player_spec(identity)?;
    let extra_args = match identity {
        EngineIdentity::Commit { args, .. } => args.as_slice(),
        _ => &[],
    };
    Ok((spec, extra_args))
}

/// 保存された条件で調整エンジンを復元し、コミットまたは実行ファイルの同一性を検査する。
pub(super) fn restore_engine(manifest: &super::storage::Manifest) -> io::Result<PlayerConfig> {
    let (spec, extra_args) = restore_startup(&manifest.engine)?;
    let each = parse_search_limit(&manifest.each)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let rule_set_text =
        crate::match_runner::rule_set_text(&manifest.rules_source, &manifest.canonical_rules);
    let player = resolve_engine(spec, extra_args, each, rule_set_text)?;
    let sha256 = sha256_file(&player.path)?;
    if check_restored_engine(manifest, &player.identity, &sha256)? {
        eprintln!(
            "notice: engine SHA-256 differs from the session start: recorded={}, current={sha256}",
            manifest.engine_sha256
        );
    }
    Ok(player)
}

/// コミットを同定できても実行ファイルのバイトは変わりうる。
/// 通知はセッション開始時の検査和との差で決める。
fn check_restored_engine(
    manifest: &super::storage::Manifest,
    identity: &EngineIdentity,
    sha256: &str,
) -> Result<bool, ResumeError> {
    check_engine_identity(manifest, identity, sha256)?;
    Ok(
        matches!(manifest.engine, EngineIdentity::Commit { .. })
            && sha256 != manifest.engine_sha256,
    )
}

/// コミット指定は完全ハッシュ、引数、作業ディレクトリ、それ以外は開始時の実行ファイルのSHA-256で照合する。
pub(super) fn check_engine_identity(
    manifest: &super::storage::Manifest,
    identity: &EngineIdentity,
    sha256: &str,
) -> Result<(), ResumeError> {
    let matches = match &manifest.engine {
        EngineIdentity::Commit {
            hash,
            args,
            working_directory,
            ..
        } => {
            matches!(identity, EngineIdentity::Commit {
                hash: resolved, args: resolved_args, working_directory: resolved_directory, ..
            } if resolved == hash && resolved_args == args && resolved_directory == working_directory)
        }
        _ => sha256 == manifest.engine_sha256,
    };
    if !matches {
        return Err(ResumeError::EngineIdentityMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spsa_runner::tests::{manifest, settings};

    #[test]
    fn rebuilt_commit_notice_depends_on_session_start_digest() {
        let current = "c".repeat(64);
        for (starting_digest_matches, identity_digest_matches, expected) in [
            (true, true, false),
            (true, false, false),
            (false, true, true),
            (false, false, true),
        ] {
            let mut saved = manifest(settings(1, 1, 1));
            if starting_digest_matches {
                saved.engine_sha256.clone_from(&current);
            }
            let mut resolved = saved.engine.clone();
            let EngineIdentity::Commit { sha256, .. } = &mut resolved else {
                panic!("expected a commit identity");
            };
            sha256.clone_from(&current);
            if identity_digest_matches {
                saved.engine.clone_from(&resolved);
            }
            assert_eq!(
                check_restored_engine(&saved, &resolved, &current),
                Ok(expected),
                "session digest matches: {starting_digest_matches}, identity digest matches: {identity_digest_matches}"
            );
        }
    }
}
