//! 診断コマンドの引数を検査し、行ごとにフラッシュして診断結果を返す。

use std::fmt;
use std::num::ParseIntError;

use crate::diagnostics::{bench, bench_mcts, nn_eval, nn_fixture, perft, random_play};
use std::path::PathBuf;

use super::*;

/// 実行前に拒否できる診断コマンドの引数の誤り。
#[derive(Debug)]
enum ArgumentError {
    Missing(&'static str),
    Unknown(String),
    Duplicate(&'static str),
    Integer {
        name: &'static str,
        value: String,
        source: ParseIntError,
    },
    Perft(perft::ArgumentError),
    Bench(bench::ArgumentError),
    BenchMcts(bench_mcts::ArgumentError),
    RequiresAlphaBeta(&'static str),
    RandomPlay(random_play::ArgumentError),
}

impl fmt::Display for ArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(name) => write!(f, "{name} requires a value"),
            Self::Unknown(token) => write!(f, "unknown diagnostic argument '{token}'"),
            Self::Duplicate(name) => write!(f, "duplicate argument {name}"),
            Self::Integer {
                name,
                value,
                source,
            } => write!(f, "invalid {name} '{value}': {source}"),
            Self::Perft(error) => error.fmt(f),
            Self::Bench(error) => error.fmt(f),
            Self::BenchMcts(error) => error.fmt(f),
            Self::RequiresAlphaBeta(name) => write!(f, "{name} requires --search alphabeta"),
            Self::RandomPlay(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ArgumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Integer { source, .. } => Some(source),
            Self::Perft(error) => Some(error),
            Self::Bench(error) => Some(error),
            Self::BenchMcts(error) => Some(error),
            Self::RandomPlay(error) => Some(error),
            _ => None,
        }
    }
}

fn integer<T: std::str::FromStr<Err = ParseIntError>>(
    name: &'static str,
    value: &str,
) -> Result<T, ArgumentError> {
    value.parse().map_err(|source| ArgumentError::Integer {
        name,
        value: value.to_owned(),
        source,
    })
}

fn parse_perft(tokens: &[&str]) -> Result<perft::Arguments, ArgumentError> {
    let (depth, options) = tokens
        .split_first()
        .ok_or(ArgumentError::Missing("perft depth"))?;
    let depth = integer("perft depth", depth)?;
    let mut divide = false;
    for &option in options {
        if option != "divide" {
            return Err(ArgumentError::Unknown(option.to_owned()));
        }
        if divide {
            return Err(ArgumentError::Duplicate("divide"));
        }
        divide = true;
    }
    perft::Arguments::new(depth, divide).map_err(ArgumentError::Perft)
}

fn parse_bench(tokens: &[&str]) -> Result<bench::Arguments, ArgumentError> {
    let mut depth = bench::DEFAULT_DEPTH;
    let mut threads = search::DEFAULT_THREADS;
    let mut repetitions = std::num::NonZeroUsize::MIN;
    let mut seen = std::collections::HashSet::new();
    let mut tokens = tokens.iter().copied();
    while let Some(token) = tokens.next() {
        let name = match token {
            "depth" => "depth",
            "threads" => "threads",
            "repetitions" => "repetitions",
            _ => return Err(ArgumentError::Unknown(token.to_owned())),
        };
        if !seen.insert(name) {
            return Err(ArgumentError::Duplicate(name));
        }
        let value = tokens.next().ok_or(ArgumentError::Missing(name))?;
        match name {
            "depth" => depth = integer(name, value)?,
            "threads" => threads = integer(name, value)?,
            _ => repetitions = integer(name, value)?,
        }
    }
    bench::Arguments::new(depth, threads, repetitions).map_err(ArgumentError::Bench)
}

fn parse_bench_mcts(tokens: &[&str]) -> Result<bench_mcts::Arguments, ArgumentError> {
    let mut nodes = bench_mcts::DEFAULT_NODES;
    let mut batch = bench_mcts::DEFAULT_BATCH;
    let mut seen = std::collections::HashSet::new();
    let mut tokens = tokens.iter().copied();
    while let Some(token) = tokens.next() {
        let name = match token {
            "nodes" => "nodes",
            "batch" => "batch",
            "depth" => return Err(ArgumentError::RequiresAlphaBeta("depth")),
            "threads" => return Err(ArgumentError::RequiresAlphaBeta("threads")),
            "repetitions" => return Err(ArgumentError::RequiresAlphaBeta("repetitions")),
            _ => return Err(ArgumentError::Unknown(token.to_owned())),
        };
        if !seen.insert(name) {
            return Err(ArgumentError::Duplicate(name));
        }
        let value = tokens.next().ok_or(ArgumentError::Missing(name))?;
        match name {
            "nodes" => nodes = integer(name, value)?,
            _ => batch = integer(name, value)?,
        }
    }
    bench_mcts::Arguments::new(nodes, batch).map_err(ArgumentError::BenchMcts)
}

/// out以降はNnCacheDirと同じく、すべての語を1個の空白でつないだパスとする。
fn parse_out(tokens: &[&str]) -> Result<PathBuf, ArgumentError> {
    let (name, path) = tokens.split_first().ok_or(ArgumentError::Missing("out"))?;
    if *name != "out" {
        return Err(ArgumentError::Unknown((*name).to_owned()));
    }
    if path.is_empty() {
        return Err(ArgumentError::Missing("out"));
    }
    Ok(PathBuf::from(path.join(" ")))
}

fn parse_random_play(tokens: &[&str]) -> Result<random_play::Arguments, ArgumentError> {
    let mut games = None;
    let mut seed = None;
    let mut game = None;
    let mut max_ply = random_play::DEFAULT_MAX_PLY;
    let mut verify_all = false;
    let mut verbose = false;
    let mut seen = std::collections::HashSet::new();
    let mut tokens = tokens.iter().copied();
    while let Some(token) = tokens.next() {
        let name = match token {
            "games" => "games",
            "seed" => "seed",
            "game" => "game",
            "max-ply" => "max-ply",
            "verify-all" => "verify-all",
            "verbose" => "verbose",
            _ => return Err(ArgumentError::Unknown(token.to_owned())),
        };
        if !seen.insert(name) {
            return Err(ArgumentError::Duplicate(name));
        }
        if name == "verify-all" {
            verify_all = true;
        } else if name == "verbose" {
            verbose = true;
        } else {
            let value = tokens.next().ok_or(ArgumentError::Missing(name))?;
            match name {
                "games" => games = Some(integer(name, value)?),
                "seed" => seed = Some(integer(name, value)?),
                "game" => game = Some(integer(name, value)?),
                _ => max_ply = integer(name, value)?,
            }
        }
    }
    random_play::Arguments::new(games, seed, game, max_ply, verify_all, verbose)
        .map_err(ArgumentError::RandomPlay)
}

/// 出力先は行を受け取るたびに読み手へ届ける。
fn write_line(output: &mut dyn Write, line: &str) -> io::Result<()> {
    writeln!(output, "info string {line}")?;
    output.flush()
}

/// 成功時だけ終端行を出し、実行時の失敗は原因の型を保持してセッションへ返す。
fn finish<E: std::error::Error + Send + Sync + 'static>(
    result: Result<(), E>,
    output: &mut dyn Write,
) -> io::Result<()> {
    match result {
        Ok(()) => write_line(output, "end"),
        Err(error) => {
            write_error(output, &error.to_string())?;
            output.flush()?;
            Err(io::Error::other(error))
        }
    }
}

impl UsiProtocol {
    /// 準備や規則を要求せずに固定局面集を書き出す。
    pub(super) fn handle_nn_fixture(
        &self,
        tokens: &[&str],
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let path = match parse_out(tokens) {
            Ok(path) => path,
            Err(error) => return write_error(output, &error.to_string()),
        };
        let result = nn_fixture::run(&path, &mut |line| write_line(output, line));
        finish(result, output)
    }

    /// セッションの推論器を使い、固定局面の評価値と合法手のlogitを書き出す。
    pub(super) fn handle_nn_eval(
        &mut self,
        tokens: &[&str],
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let path = match parse_out(tokens) {
            Ok(path) => path,
            Err(error) => return write_error(output, &error.to_string()),
        };
        let Some(searcher) = self.searcher.as_mut() else {
            return finish(Err(search::EvaluationError::NotPrepared), output);
        };
        match searcher {
            Searcher::AlphaBeta(_) => return write_error(output, "nn-eval requires --search mcts"),
            Searcher::Mcts(engine) => {
                if engine.evaluation_metadata().is_err() {
                    return write_error(output, "nn-eval requires isready");
                }
            }
        }
        let result = nn_eval::run(&path, searcher, &mut |line| write_line(output, line));
        finish(result, output)
    }

    /// 最後に受理した規則で、セッションとは独立したランダム対局を検査する。
    pub(super) fn handle_random_play(
        &self,
        tokens: &[&str],
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let arguments = match parse_random_play(tokens) {
            Ok(arguments) => arguments,
            Err(error) => return write_error(output, &error.to_string()),
        };
        let result = random_play::run(
            arguments,
            self.engine()?.pending_rule_codes(),
            &mut |line| write_line(output, line),
        );
        if let Err(error @ random_play::Error::Invariant(_)) = result {
            write_error(output, &error.to_string())?;
            output.flush()?;
            if let random_play::Error::Invariant(ref failure) = error {
                failure.write_context(&mut |line| write_line(output, line))?;
            }
            return Err(io::Error::other(error));
        }
        finish(result, output)
    }

    /// 現局面を変更せず、適用中の着手規則でperftを実行する。
    pub(super) fn handle_perft(&self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let arguments = match parse_perft(tokens) {
            Ok(arguments) => arguments,
            Err(error) => return write_error(output, &error.to_string()),
        };
        let engine = self.engine()?;
        if engine.lifecycle() == EngineLifecycle::AwaitingStart {
            return write_error(output, "perft requires an active or finished game");
        }
        let result = perft::run(
            arguments,
            engine.game().position(),
            engine.active_rules().moves,
            &mut |line| write_line(output, line),
        );
        finish(result, output)
    }

    /// 起動した探索方式で固定局面を測る。セッションの探索器や対局は変更しない。
    /// αβ探索は準備済みのネットを使う。局面と規則は専用のJCSAに固定するが、
    /// `isready`のために`RuleSet`と`EvalFile`を先に設定する。
    /// αβ探索はdepth・threads・repetitions、PV-MCTSはnodes・batchを受け付ける。
    /// PV-MCTSはハッシュの評価器で固定回数探索し、ネットの準備を要求しない。
    pub(super) fn handle_bench(&self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        if matches!(self.searcher, Some(Searcher::Mcts(_))) {
            let arguments = match parse_bench_mcts(tokens) {
                Ok(arguments) => arguments,
                Err(error) => return write_error(output, &error.to_string()),
            };
            #[cfg(feature = "tuning")]
            TUNING_LOCKED.store(true, Ordering::Relaxed);
            return finish(
                bench_mcts::run(arguments, &mut |line| write_line(output, line)),
                output,
            );
        }
        let arguments = match parse_bench(tokens) {
            Ok(arguments) => arguments,
            Err(error) => return write_error(output, &error.to_string()),
        };
        let Some(network) = self.searcher.as_ref().and_then(Searcher::network) else {
            return write_error(output, "bench requires isready");
        };
        #[cfg(feature = "tuning")]
        TUNING_LOCKED.store(true, Ordering::Relaxed);
        let result = bench::run(network, arguments, &mut |line| write_line(output, line));
        finish(result, output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Protocol;
    use std::num::{NonZeroU32, NonZeroUsize};

    /// 引数の既定値、順不同、フラグおよび各数値の上限はUSIの契約で定める。
    #[test]
    fn random_play_defaults_flags_and_numeric_bounds_follow_the_contract() {
        use std::num::NonZeroU64;
        let defaults = random_play::Arguments::new(
            Some(NonZeroU64::MIN),
            None,
            None,
            NonZeroU32::new(4096).unwrap(),
            false,
            false,
        )
        .unwrap();
        assert_eq!(parse_random_play(&[]).unwrap(), defaults);
        let full = random_play::Arguments::new(
            NonZeroU64::new(30),
            Some(7),
            None,
            NonZeroU32::new(64).unwrap(),
            true,
            true,
        )
        .unwrap();
        assert_eq!(
            parse_random_play(&[
                "verbose",
                "games",
                "30",
                "verify-all",
                "seed",
                "7",
                "max-ply",
                "64"
            ])
            .unwrap(),
            full
        );
        for tokens in [
            vec![
                "games",
                "18446744073709551615",
                "seed",
                "0",
                "max-ply",
                "4294967295",
            ],
            vec![
                "game",
                "18446744073709551615",
                "seed",
                "18446744073709551615",
            ],
        ] {
            assert!(parse_random_play(&tokens).is_ok());
        }
    }

    #[test]
    fn mcts_bench_defaults_and_boundaries_follow_the_contract() {
        let defaults = bench_mcts::Arguments::new(
            NonZeroU32::new(800).unwrap(),
            NonZeroUsize::new(256).unwrap(),
        )
        .unwrap();
        assert_eq!(parse_bench_mcts(&[]).unwrap(), defaults);
        for nodes in [1, u32::MAX] {
            for batch in [1, 1024] {
                assert_eq!(
                    parse_bench_mcts(&["batch", &batch.to_string(), "nodes", &nodes.to_string()])
                        .unwrap(),
                    bench_mcts::Arguments::new(
                        NonZeroU32::new(nodes).unwrap(),
                        NonZeroUsize::new(batch).unwrap()
                    )
                    .unwrap()
                );
            }
        }
    }

    #[test]
    fn bench_defaults_order_and_boundaries_follow_the_contract() {
        let expected = |depth, threads, repetitions| {
            bench::Arguments::new(
                NonZeroU32::new(depth).unwrap(),
                NonZeroUsize::new(threads).unwrap(),
                NonZeroUsize::new(repetitions).unwrap(),
            )
            .unwrap()
        };
        assert_eq!(parse_bench(&[]).unwrap(), expected(3, 1, 1));
        for (depth, threads, repetitions) in
            [(1, 2, 5), (search::MAX_PLY, 256, 2), (3, 1, usize::MAX)]
        {
            assert_eq!(
                parse_bench(&[
                    "threads",
                    &threads.to_string(),
                    "depth",
                    &depth.to_string(),
                    "repetitions",
                    &repetitions.to_string()
                ])
                .unwrap(),
                expected(depth, threads, repetitions)
            );
        }
        assert!(parse_perft(&[&u32::MAX.to_string()]).is_ok());
    }

    #[test]
    fn diagnostics_flush_every_line() {
        #[derive(Default)]
        struct FlushedLines {
            bytes: Vec<u8>,
            offsets: Vec<usize>,
        }
        impl Write for FlushedLines {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.bytes.write(bytes)
            }

            fn flush(&mut self) -> io::Result<()> {
                self.offsets.push(self.bytes.len());
                Ok(())
            }
        }
        let mut output = FlushedLines::default();
        write_line(&mut output, "first result").unwrap();
        write_line(&mut output, "second result").unwrap();
        finish(Ok::<(), io::Error>(()), &mut output).unwrap();
        assert_eq!(
            output.bytes,
            b"info string first result\ninfo string second result\ninfo string end\n"
        );
        assert_eq!(output.offsets, [25, 51, 67]);
    }

    #[test]
    fn finish_preserves_runtime_failure_source_without_end() {
        let cause = Vec::<u8>::new().try_reserve_exact(usize::MAX).unwrap_err();
        let mut output = Vec::new();
        let error = finish(Err(bench::Error::Allocation(cause)), &mut output).unwrap_err();
        assert!(matches!(
            error.get_ref().unwrap().downcast_ref::<bench::Error>(),
            Some(bench::Error::Allocation(_))
        ));
        assert_allocation_error_line(output);
    }

    #[test]
    fn bench_allocation_failure_retains_its_cause_and_stops_the_session() {
        let mut protocol = UsiProtocol::new();
        super::super::tests::prepare_test_searcher(&mut protocol);
        let mut output = Vec::new();
        let error = protocol
            .run(
                &mut io::Cursor::new(format!("bench depth 1 repetitions {}\nusi\n", usize::MAX)),
                &mut output,
            )
            .unwrap_err();
        assert!(matches!(
            error.get_ref().unwrap().downcast_ref::<bench::Error>(),
            Some(bench::Error::Allocation(_))
        ));
        assert_allocation_error_line(output);
    }

    fn assert_allocation_error_line(output: Vec<u8>) {
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.lines().count(), 1);
        assert!(
            output.starts_with("info string error: bench allocation failed: "),
            "{output}"
        );
    }
}
