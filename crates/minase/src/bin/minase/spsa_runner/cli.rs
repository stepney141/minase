//! SPSAの実行と係数の生成・適用の引数。

use super::engine::tuning_spec;
use clap::{ArgGroup, Parser, Subcommand};
use minase::harness::{
    PlayerSpec, SearchLimit, parse_positive_u32, parse_positive_u64, parse_search_limit,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "spsa_runner", subcommand_negates_reqs = true, args_conflicts_with_subcommands = true,
    group(ArgGroup::new("operation").required(true).args(["run_dir", "resume"])))]
pub(crate) struct Arguments {
    /// 新規に作る実行ディレクトリ。
    #[arg(long)]
    pub(super) run_dir: Option<PathBuf>,
    /// 同じ実行条件で再開するディレクトリ。
    /// 再開ではディレクトリだけを受け付け、条件は`manifest.json`から読む。
    #[arg(long)]
    pub(super) resume: Option<PathBuf>,
    /// 全対局で固定するUSIオプション。NAME=VALUEを指定順に繰り返せる。
    /// Tune_で始まる名前と、大文字小文字を区別しない同名の重複は拒否する。
    /// 再開時は指定せず、manifest.jsonに保存した列を使う。
    #[arg(long = "option", value_name = "NAME=VALUE", conflicts_with = "resume", value_parser = super::super::match_runner::parse_usi_option)]
    pub(super) options: Vec<(String, String)>,
    /// 全対局と摂動の基本シード。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) seed: Option<u64>,
    /// tuningビルドのcommit指定または起動コマンド。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume", value_parser = tuning_spec)]
    pub(super) engine: Option<PlayerSpec>,
    /// 6欄の係数ファイル。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) params: Option<PathBuf>,
    /// 両エンジンと審判に適用する規則。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) rules: Option<String>,
    /// 両エンジンの思考制限。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume", value_parser = parse_search_limit)]
    pub(super) each: Option<SearchLimit>,
    /// 同時に対局させるペアの数。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) concurrency: Option<std::num::NonZeroUsize>,
    /// 開始時に固定する総反復数。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume", value_parser = parse_positive_u64)]
    pub(super) iterations: Option<u64>,
    /// 1反復のペア数。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) pairs_per_iteration: Option<std::num::NonZeroUsize>,
    /// 1局の手数上限。
    #[arg(long, conflicts_with = "resume", default_value = "4096", value_parser = parse_positive_u32)]
    pub(super) max_ply: u32,
    /// 1回の応答期限を秒で指定する。
    #[arg(long, conflicts_with = "resume", default_value = "120", value_parser = parse_positive_u64)]
    pub(super) response_timeout: u64,
    #[command(subcommand)]
    pub(super) command: Option<Command>,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// 完了した調整結果を係数表の既定値へ反映する。
    Apply {
        /// 完了したセッションの実行ディレクトリ。
        #[arg(long)]
        run_dir: PathBuf,
        /// 書き換える係数表のソースファイル。
        #[arg(long)]
        source: PathBuf,
    },
    /// USIのTune_宣言から係数ファイルを標準出力へ生成する。
    Params {
        #[arg(long, value_parser = tuning_spec)]
        engine: PlayerSpec,
    },
}

impl Arguments {
    pub(super) fn validate_options(&self) -> Result<(), String> {
        let mut names = std::collections::HashSet::new();
        for (name, _) in &self.options {
            let key = name.to_ascii_lowercase();
            if key.starts_with("tune_") {
                return Err(format!("fixed option '{name}' must not start with Tune_"));
            }
            if !names.insert(key) {
                return Err(format!("duplicate fixed option '{name}'"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_options_reject_duplicate_and_tuning_names_regardless_of_case() {
        let base = [
            "spsa",
            "--run-dir",
            "run",
            "--seed",
            "1",
            "--engine",
            "engine",
            "--params",
            "params.txt",
            "--rules",
            "JCSA",
            "--each",
            "nodes=1",
            "--concurrency",
            "1",
            "--iterations",
            "1",
            "--pairs-per-iteration",
            "1",
        ];
        for (options, expected) in [
            (
                &["EvalFile=a", "EvalFile=b"][..],
                "duplicate fixed option 'EvalFile'",
            ),
            (
                &["EvalFile=a", "evalfile=b"],
                "duplicate fixed option 'evalfile'",
            ),
            (
                &["Tune_X=1"],
                "fixed option 'Tune_X' must not start with Tune_",
            ),
            (
                &["tUnE_X=1"],
                "fixed option 'tUnE_X' must not start with Tune_",
            ),
        ] {
            let parsed = Arguments::try_parse_from(
                base.into_iter()
                    .chain(options.iter().flat_map(|&value| ["--option", value])),
            )
            .unwrap();
            assert_eq!(parsed.validate_options().unwrap_err(), expected);
        }
    }

    #[test]
    fn resume_conflicts_with_a_fixed_option_override() {
        let error =
            Arguments::try_parse_from(["spsa", "--resume", "run", "--option", "EvalFile=a"])
                .err()
                .unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        assert_eq!(error.exit_code(), 2);
    }
}
