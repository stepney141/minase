//! 自己対局データ生成器の引数と既定値の解釈。

use super::{DEFAULT_HASH_MB, DEFAULT_MAX_PLY, DEFAULT_NODES};
use clap::{Parser, Subcommand};
use std::{
    num::{NonZeroU32, NonZeroUsize},
    path::PathBuf,
};

/// 自己対局データ生成器のコマンドライン引数。
#[derive(Parser)]
#[command(name = "selfplay_gen")]
pub(crate) struct Arguments {
    /// 実行する操作。
    #[command(subcommand)]
    pub(super) command: Operation,
}

/// 自己対局データに対する操作。
#[derive(Subcommand)]
pub(super) enum Operation {
    /// 自己対局から学習データを生成する。
    Generate(GenerateArguments),
    /// 学習データの形式と全局面を検査する。
    Inspect(InspectArguments),
}

/// `generate`サブコマンドの引数。
#[derive(clap::Args)]
pub(super) struct GenerateArguments {
    /// 評価に使うNNUEネットのファイル。
    #[arg(long)]
    pub(super) eval_file: PathBuf,
    /// 塊と組み直した教師を置く出力先ディレクトリ。
    #[arg(long, required = true)]
    pub(super) output_dir: PathBuf,
    /// 1塊に割り当てる対局数。
    #[arg(long, required = true, value_parser = parse_nonzero_u32)]
    pub(super) chunk_games: NonZeroU32,
    /// 生成する対局数。
    #[arg(long, required_unless_present = "openings", conflicts_with = "openings", value_parser = parse_positive_u32)]
    pub(super) games: Option<u32>,
    /// 実戦開始の局面一覧。1行につき1局を生成する。
    #[arg(long)]
    pub(super) openings: Option<PathBuf>,
    /// 対局シードの派生元。
    #[arg(long, required = true)]
    pub(super) seed: u64,
    /// 本探索と開始局面の選別のノード上限。間引かない場合はすべての探索に使う。
    #[arg(long, default_value_t = DEFAULT_NODES, value_parser = parse_positive_u32)]
    pub(super) nodes: u32,
    /// 本探索で値を記録する手の割合を1/kにする。kは2以上。`--cheap-nodes`と併用する。
    /// 採用する教師データの標準の生成では使わない。
    /// 理由は`docs/adr/do-not-play-unrecorded-teacher-moves-with-cheap-searches.md`にある。
    #[arg(long)]
    pub(super) record_one_in: Option<u64>,
    /// 値を記録しない手の探索のノード上限。1以上`--nodes`未満。`--record-one-in`と併用する。
    #[arg(long, value_parser = parse_nonzero_u32)]
    pub(super) cheap_nodes: Option<NonZeroU32>,
    /// 1局に注入するランダム着手の上限回数。
    /// 採用する教師データの生成では常に0を指定する。
    /// 理由は`docs/adr/skip-random-move-injection-in-teacher-games.md`にある。
    #[arg(long, required = true, value_parser = clap::value_parser!(u8).range(0..=80))]
    pub(super) random_moves: u8,
    /// 同時に走らせる自己対局数。
    #[arg(long, default_value = "1", value_parser = parse_positive_usize)]
    pub(super) concurrency: NonZeroUsize,
    /// 1局の手数上限。
    #[arg(long, default_value_t = DEFAULT_MAX_PLY, value_parser = parse_positive_u16)]
    pub(super) max_ply: u16,
    /// ワーカーごとの置換表容量(MB)。
    #[arg(long, default_value_t = DEFAULT_HASH_MB, value_parser = parse_positive_usize)]
    pub(super) hash_mb: NonZeroUsize,
    /// 変更のある作業ツリーからの生成を許可する。
    #[arg(long)]
    pub(super) allow_dirty: bool,
}

/// `inspect`サブコマンドの引数。
#[derive(clap::Args)]
pub(super) struct InspectArguments {
    /// 検査する学習データファイル。
    pub(super) path: PathBuf,
    /// 全項目を表示する先頭対局数。
    #[arg(long, default_value_t = 0)]
    pub(super) dump: u64,
}

/// 0より大きい`u32`を解析する。
fn parse_positive_u32(text: &str) -> Result<u32, String> {
    let value = text
        .parse::<u32>()
        .map_err(|error| format!("invalid positive integer '{text}': {error}"))?;
    if value == 0 {
        Err("value must be greater than zero".to_owned())
    } else {
        Ok(value)
    }
}

/// 0より大きい`u32`を不変条件つきの値として解析する。
fn parse_nonzero_u32(text: &str) -> Result<NonZeroU32, String> {
    let value = text
        .parse::<u32>()
        .map_err(|error| format!("invalid positive integer '{text}': {error}"))?;
    NonZeroU32::new(value).ok_or_else(|| "value must be greater than zero".to_owned())
}

/// 0より大きい`u16`を解析する。
fn parse_positive_u16(text: &str) -> Result<u16, String> {
    let value = text
        .parse::<u16>()
        .map_err(|error| format!("invalid positive integer '{text}': {error}"))?;
    if value == 0 {
        Err("value must be greater than zero".to_owned())
    } else {
        Ok(value)
    }
}

/// 0より大きい`usize`を解析する。
fn parse_positive_usize(text: &str) -> Result<NonZeroUsize, String> {
    let value = text
        .parse::<usize>()
        .map_err(|error| format!("invalid positive integer '{text}': {error}"))?;
    NonZeroUsize::new(value).ok_or_else(|| "value must be greater than zero".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CLIはランダム着手上限の0と80だけを境界値として受理する。
    #[test]
    fn random_moves_accepts_only_zero_through_eighty() {
        let arguments = |value: Option<&str>| {
            let mut input = vec![
                "selfplay_gen",
                "generate",
                "--eval-file",
                "unused-network.bin",
                "--output-dir",
                "unused",
                "--chunk-games",
                "1",
                "--games",
                "1",
                "--seed",
                "1",
            ];
            if let Some(value) = value {
                input.extend(["--random-moves", value]);
            }
            Arguments::try_parse_from(input)
        };

        assert!(arguments(Some("0")).is_ok());
        assert!(arguments(Some("80")).is_ok());
        assert!(arguments(Some("81")).is_err());
        assert!(arguments(Some("-1")).is_err());
        assert!(arguments(None).is_err());
    }

    #[test]
    fn output_directory_and_positive_chunk_size_are_required_without_output_alias() {
        let base = [
            "selfplay_gen",
            "generate",
            "--eval-file",
            "unused-network.bin",
            "--output-dir",
            "unused",
            "--chunk-games",
            "2",
            "--games",
            "3",
            "--seed",
            "1",
            "--random-moves",
            "0",
        ];
        use clap::error::ErrorKind;

        let parsed = Arguments::try_parse_from(base).unwrap();
        let Operation::Generate(args) = parsed.command else {
            panic!("expected generate")
        };
        assert_eq!(args.output_dir, PathBuf::from("unused"));
        assert_eq!(args.chunk_games.get(), 2);
        assert_eq!(args.max_ply, 4000);
        for (option, index) in [("--output-dir", 4), ("--chunk-games", 6)] {
            let mut input = base.to_vec();
            input.drain(index..index + 2);
            let error = Arguments::try_parse_from(input).err().unwrap();
            assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
            assert!(error.to_string().contains(option), "{error}");
        }
        let error = Arguments::try_parse_from(base.into_iter().chain(["--output", "extra"]))
            .err()
            .unwrap();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
        let mut zero = base;
        zero[7] = "0";
        let error = Arguments::try_parse_from(zero).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::ValueValidation);
        assert!(error.to_string().contains("--chunk-games"), "{error}");
    }

    #[test]
    fn sparse_options_reject_overflow_and_a_zero_cheap_node_limit_at_parse_time() {
        let base = [
            "selfplay_gen",
            "generate",
            "--eval-file",
            "unused-network.bin",
            "--output-dir",
            "unused",
            "--games",
            "1",
            "--chunk-games",
            "1",
            "--seed",
            "7",
            "--random-moves",
            "0",
            "--nodes",
            "32",
        ];
        for (record_one_in, cheap_nodes, flag) in [
            ("18446744073709551616", "8", "--record-one-in"),
            ("4", "4294967296", "--cheap-nodes"),
            ("4", "0", "--cheap-nodes"),
        ] {
            let result = Arguments::try_parse_from(base.into_iter().chain([
                "--record-one-in",
                record_one_in,
                "--cheap-nodes",
                cheap_nodes,
            ]));
            let Err(error) = result else {
                panic!("{flag} must reject {record_one_in}, {cheap_nodes}");
            };
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{flag}"
            );
            assert!(error.to_string().contains(flag), "{error}");
        }
    }

    #[test]
    fn generation_and_import_require_eval_file() {
        for args in [
            vec![
                "minase",
                "data",
                "selfplay",
                "generate",
                "--output-dir",
                "unused",
                "--games",
                "1",
                "--chunk-games",
                "1",
                "--seed",
                "7",
                "--random-moves",
                "0",
            ],
            vec![
                "minase", "data", "lishogi", "games", "--input", "unused", "--output", "unused",
                "--report", "unused", "--seed", "7",
            ],
            vec![
                "minase", "data", "lishogi", "openings", "--input", "unused", "--output", "unused",
                "--report", "unused",
            ],
        ] {
            let error = crate::Arguments::try_parse_from(args).err().unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
            assert!(
                error.to_string().contains("--eval-file <EVAL_FILE>"),
                "{error}"
            );
        }
    }
}
