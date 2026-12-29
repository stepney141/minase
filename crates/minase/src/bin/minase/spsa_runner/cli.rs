//! SPSAの実行と係数の生成・適用の引数。

use super::engine::tuning_spec;
use clap::{ArgGroup, Parser, Subcommand};
use minase::harness::{
    PlayerKind, PlayerSpec, SearchLimit, parse_positive_u32, parse_positive_u64, parse_search_limit,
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
    /// commit:エンジンへ追加する、空白区切りの起動引数。
    #[arg(long, allow_hyphen_values = true, conflicts_with = "resume")]
    pub(super) engine_args: Option<String>,
    /// 6欄の係数ファイル。
    #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
    pub(super) params: Option<PathBuf>,
    #[command(flatten)]
    pub(super) rule_input: crate::match_runner::RuleInput,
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
        /// commit:エンジンへ追加する、空白区切りの起動引数。
        #[arg(long, allow_hyphen_values = true)]
        engine_args: Option<String>,
    },
}

impl Arguments {
    pub(super) fn parse_engine_args(&self) -> Result<Vec<String>, clap::Error> {
        let (engine, args, command): (_, _, &[_]) = match &self.command {
            Some(Command::Params {
                engine,
                engine_args,
            }) => (Some(engine), engine_args.as_deref(), &["spsa", "params"]),
            _ => (self.engine.as_ref(), self.engine_args.as_deref(), &["spsa"]),
        };
        let Some(args) = args else {
            return Ok(Vec::new());
        };
        if !engine.is_some_and(|spec| matches!(spec.kind, PlayerKind::Commit(_))) {
            return Err(crate::subcommand_command(command).error(
                clap::error::ErrorKind::ValueValidation,
                "--engine-args requires --engine commit:<revision>",
            ));
        }
        Ok(args.split_whitespace().map(str::to_owned).collect())
    }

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

    const NEW_RUN: [&str; 17] = [
        "spsa",
        "--run-dir",
        "run",
        "--seed",
        "1",
        "--engine",
        "engine",
        "--params",
        "params.txt",
        "--each",
        "nodes=1",
        "--concurrency",
        "1",
        "--iterations",
        "1",
        "--pairs-per-iteration",
        "1",
    ];
    #[test]
    fn explicit_rules_are_parsed_before_engine_resolution() {
        let explicit = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
        let parse = |text| Arguments::try_parse_from(NEW_RUN.into_iter().chain(["--rules", text]));
        assert_eq!(
            parse(explicit).unwrap().rule_input.load().unwrap().rules,
            minase_core::Rules::JCSA,
        );
        let error = parse("L0,P0,R1,E0").err().unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
    }

    #[test]
    fn new_runs_require_exactly_one_rules_argument() {
        use clap::error::ErrorKind;

        let missing = Arguments::try_parse_from(NEW_RUN).err().unwrap();
        assert_eq!(missing.kind(), ErrorKind::MissingRequiredArgument);
        assert!(missing.to_string().contains("--rules"));

        let conflict = Arguments::try_parse_from(NEW_RUN.into_iter().chain([
            "--rules",
            "JCSA",
            "--rules-file",
            "rules.txt",
        ]))
        .err()
        .unwrap();
        assert_eq!(conflict.kind(), ErrorKind::ArgumentConflict);
    }

    #[test]
    fn resumed_runs_reject_each_rules_argument() {
        for (flag, value) in [("--rules", "JCSA"), ("--rules-file", "rules.txt")] {
            let error = Arguments::try_parse_from(["spsa", "--resume", "old", flag, value])
                .err()
                .unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{flag}: {error}"
            );
        }
    }

    #[test]
    fn fixed_options_reject_reserved_rules_file_name() {
        for value in ["RulesFile=rules.txt", "rUlEsFiLe=rules.txt"] {
            let error = Arguments::try_parse_from(
                NEW_RUN
                    .into_iter()
                    .chain(["--rules", "JCSA", "--option", value]),
            )
            .err()
            .unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
    }

    #[test]
    fn fixed_options_reject_duplicate_and_tuning_names_regardless_of_case() {
        let parse = |options: &[&str]| {
            Arguments::try_parse_from(
                NEW_RUN
                    .into_iter()
                    .chain(["--rules", "JCSA"])
                    .chain(options.iter().flat_map(|&value| ["--option", value])),
            )
            .unwrap()
        };
        assert_eq!(parse(&["EvalFile=a", "Label=b"]).validate_options(), Ok(()));
        for (options, name) in [
            (["EvalFile=a", "EvalFile=b"], "EvalFile"),
            (["EvalFile=a", "evalfile=b"], "evalfile"),
        ] {
            let error = parse(&options).validate_options().unwrap_err();
            assert!(
                error.contains("duplicate") && error.contains(name),
                "{name}: {error}"
            );
        }
        for (option, name) in [("Tune_X=1", "Tune_X"), ("tUnE_X=1", "tUnE_X")] {
            let error = parse(&[option]).validate_options().unwrap_err();
            assert!(
                error.contains("start with Tune_") && error.contains(name),
                "{name}: {error}"
            );
        }
    }
}
