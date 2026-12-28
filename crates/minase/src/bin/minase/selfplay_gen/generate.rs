//! 自己対局データの生成条件を確定し、再開できる出力処理を起動する。

use super::{
    cli::GenerateArguments,
    opening::{OpeningError, read_openings},
    output::{GenerationConditions, generate_to_directory},
    play::SparseSearch,
};
use minase::datagen::git::{git_output, validate_commit_hash};
use minase::datagen::{data_error, hex, invalid_data};
use minase_core::Rules;
use sha2::{Digest, Sha256};
use std::{
    fmt, fs, io,
    num::{NonZeroU16, NonZeroU32, NonZeroU64},
};

#[derive(Debug, PartialEq, Eq)]
enum SparseSearchError {
    UnpairedOptions,
    RecordIntervalTooSmall,
    CheapBudgetNotSmaller,
}

impl fmt::Display for SparseSearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnpairedOptions => "--record-one-in and --cheap-nodes must be specified together",
            Self::RecordIntervalTooSmall => "--record-one-in must be at least 2",
            Self::CheapBudgetNotSmaller => "--cheap-nodes must be smaller than --nodes",
        })
    }
}

impl std::error::Error for SparseSearchError {}

/// 両方の指定があれば間引きの条件を検査し、どちらもなければ間引かない。
fn sparse_search(
    record_one_in: Option<u64>,
    cheap_nodes: Option<NonZeroU32>,
    nodes: u32,
) -> Result<Option<SparseSearch>, SparseSearchError> {
    match (record_one_in, cheap_nodes) {
        (None, None) => Ok(None),
        (Some(record_one_in), Some(cheap_nodes)) => {
            let record_one_in = NonZeroU64::new(record_one_in)
                .filter(|value| value.get() >= 2)
                .ok_or(SparseSearchError::RecordIntervalTooSmall)?;
            if cheap_nodes.get() >= nodes {
                return Err(SparseSearchError::CheapBudgetNotSmaller);
            }
            Ok(Some(SparseSearch {
                record_one_in,
                cheap_nodes,
            }))
        }
        _ => Err(SparseSearchError::UnpairedOptions),
    }
}

/// git、外部ファイルのネット、および引数から生成条件を確定して教師を生成する。
pub(super) fn generate(arguments: &GenerateArguments) -> io::Result<()> {
    let sparse_search = sparse_search(
        arguments.record_one_in,
        arguments.cheap_nodes,
        arguments.nodes,
    )
    .map_err(data_error)?;
    let opening_bytes = arguments.openings.as_ref().map(fs::read).transpose()?;
    let openings = opening_bytes.as_deref().map(read_openings).transpose()?;
    if openings.is_some() && arguments.random_moves != 0 {
        return Err(data_error(OpeningError::RandomMoves));
    }
    let game_count = match &openings {
        Some(openings) => u32::try_from(openings.len()).map_err(data_error)?,
        None => arguments
            .games
            .ok_or_else(|| data_error(OpeningError::MissingGames))?,
    };
    let games = NonZeroU32::new(game_count).ok_or_else(|| data_error(OpeningError::Empty))?;
    let nodes = NonZeroU32::new(arguments.nodes)
        .ok_or_else(|| invalid_data("node count must be greater than zero"))?;
    let max_ply = NonZeroU16::new(arguments.max_ply)
        .ok_or_else(|| invalid_data("maximum ply must be greater than zero"))?;
    let rules = Rules::LISHOGI;
    let generation_commit = git_output(&["rev-parse", "HEAD"])?;
    validate_commit_hash(&generation_commit)?;
    let dirty = !git_output(&["status", "--porcelain"])?.is_empty();
    if dirty && !arguments.allow_dirty {
        return Err(invalid_data(
            "the working tree is dirty; commit changes or pass --allow-dirty",
        ));
    }
    let network =
        minase::eval::nnue::read_network_file(&arguments.eval_file).map_err(data_error)?;
    let openings_sha256 = opening_bytes
        .as_deref()
        .map(|bytes| hex(&Sha256::digest(bytes)));
    let conditions = GenerationConditions::new(
        rules,
        generation_commit,
        *network.sha256(),
        arguments.seed,
        games,
        arguments.chunk_games,
        nodes,
        sparse_search,
        arguments.random_moves,
        max_ply,
        arguments.hash_mb,
        openings_sha256,
        dirty,
    )
    .map_err(data_error)?;
    let report = generate_to_directory(
        &arguments.output_dir,
        &conditions,
        network.network().as_ref(),
        openings.as_deref(),
        arguments.concurrency,
    )?;
    report
        .write_summary(&mut io::stdout().lock(), &conditions, arguments.concurrency)
        .unwrap_or_else(|error| panic!("failed printing to stdout: {error}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfplay_gen::{
        cli::{Arguments, Operation},
        test_support::{TemporaryDirectory, royal_capture_position},
    };
    use clap::Parser;
    use minase::eval::nnue::NetworkFileError;
    use minase::training::records::Reader;
    use std::path::Path;

    const NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");

    fn arguments(directory: &Path) -> GenerateArguments {
        let Operation::Generate(mut args) = Arguments::try_parse_from([
            "selfplay_gen",
            "generate",
            "--eval-file",
            NETWORK,
            "--output-dir",
            "unused",
            "--games",
            "1",
            "--chunk-games",
            "1",
            "--seed",
            "7",
            "--nodes",
            "1",
            "--random-moves",
            "0",
            "--max-ply",
            "1",
            "--hash-mb",
            "1",
            "--concurrency",
            "1",
            "--allow-dirty",
        ])
        .unwrap()
        .command
        else {
            panic!("generate arguments")
        };
        args.output_dir = directory.join("output");
        args
    }

    #[test]
    fn sparse_search_accepts_omitted_options_and_valid_paired_values() {
        for (interval, cheap, expected) in [
            (None, None, None),
            (Some(2), Some(1), Some((2, 1))),
            (Some(4), Some(8), Some((4, 8))),
            (Some(4), Some(31), Some((4, 31))),
        ] {
            let result =
                sparse_search(interval, cheap.and_then(NonZeroU32::new), 32).map(|sparse| {
                    sparse.map(|sparse| (sparse.record_one_in.get(), sparse.cheap_nodes.get()))
                });
            assert_eq!(
                result,
                Ok(expected),
                "interval={interval:?}, cheap={cheap:?}"
            );
        }
    }

    #[test]
    fn sparse_search_rejects_missing_partner_and_out_of_range_values() {
        use SparseSearchError::*;
        for (interval, cheap, expected) in [
            (Some(4), None, UnpairedOptions),
            (None, Some(8), UnpairedOptions),
            (Some(1), Some(8), RecordIntervalTooSmall),
            (Some(0), Some(8), RecordIntervalTooSmall),
            (Some(4), Some(32), CheapBudgetNotSmaller),
            (Some(4), Some(33), CheapBudgetNotSmaller),
            (Some(1), Some(32), RecordIntervalTooSmall),
        ] {
            let result = sparse_search(interval, cheap.and_then(NonZeroU32::new), 32).map(drop);
            assert_eq!(
                result,
                Err(expected),
                "interval={interval:?}, cheap={cheap:?}"
            );
        }
    }

    /// 型付きのエラーに移す前のCLI診断を保つ。
    #[test]
    fn sparse_search_errors_keep_the_cli_diagnostics() {
        use SparseSearchError::*;
        for (error, expected) in [
            (
                UnpairedOptions,
                "--record-one-in and --cheap-nodes must be specified together",
            ),
            (RecordIntervalTooSmall, "--record-one-in must be at least 2"),
            (
                CheapBudgetNotSmaller,
                "--cheap-nodes must be smaller than --nodes",
            ),
        ] {
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }

    /// 指定ファイル全体の識別子を生成条件と教師ヘッダの両方に記録する。
    #[test]
    fn generation_carries_external_digest_into_config_and_header() {
        let temporary = TemporaryDirectory::new();
        let opening = temporary.0.join("opening.txt");
        let start = royal_capture_position(5);
        fs::write(
            &opening,
            format!("forced 60 {} - 61\n", minase_core::to_sfen(&start)),
        )
        .unwrap();
        let mut args = arguments(&temporary.0);
        args.openings = Some(opening);
        args.nodes = 100;
        args.max_ply = 61;

        generate(&args).unwrap();

        let expected: [u8; 32] = Sha256::digest(fs::read(NETWORK).unwrap()).into();
        let config: serde_json::Value =
            serde_json::from_reader(fs::File::open(args.output_dir.join("config.json")).unwrap())
                .unwrap();
        let reader =
            Reader::new(fs::File::open(args.output_dir.join("teacher.mnsd")).unwrap()).unwrap();
        assert_eq!(config["network_checksum"], hex(&expected));
        assert_eq!(reader.header().network_checksum(), &expected);
        assert_eq!(reader.header().game_count(), 1);
    }

    /// 読めないファイルと復号できないファイルの原因を型のまま保持し、出力を作らない。
    #[test]
    fn generation_preserves_network_file_errors_without_output() {
        let temporary = TemporaryDirectory::new();
        let mut args = arguments(&temporary.0);
        args.eval_file = temporary.0.join("network.bin");
        for exists in [false, true] {
            if exists {
                fs::write(&args.eval_file, b"invalid network").unwrap();
            }
            let error = generate(&args).unwrap_err();
            let cause = error
                .get_ref()
                .unwrap()
                .downcast_ref::<NetworkFileError>()
                .unwrap();
            match cause {
                NetworkFileError::Read { path, .. } => {
                    assert!(!exists);
                    assert_eq!(path, &args.eval_file);
                }
                NetworkFileError::Decode { path, .. } => {
                    assert!(exists);
                    assert_eq!(path, &args.eval_file);
                }
            }
            assert!(!args.output_dir.exists());
        }
    }
}
