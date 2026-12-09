//! 明示されたプロトコルでエンジンを起動する。
//!
//! サブコマンドなしの起動では[`super::Arguments`]が`--protocol usi|cecp`を必須とし、
//! 既定値やプロトコルの自動判別を設けない。規則は起動後に`RuleSet`で指定する。
//! `--search`の既定は`alphabeta`で、MCTSはUSIだけで使える。
//! MCTSのネットは`NnModel`で指定し、読み込みと推論器の作成を`isready`で行う。
//! 指定不備、読み込み失敗、推論器の作成失敗は
//! `error: <理由>`を標準エラーへ出して終了コード1で終え、別のネットや実行プロバイダへ切り替えない。
//!
//! αβ探索のネットは`EvalFile`で指定する。未設定、読み取り、復号の失敗は
//! USIでは`isready`、CECPでは`new`か探索の開始で検出し、
//! `error: <理由>`を標準エラーへ出して終了コード1で終える。
//! 標準入力を専用スレッドで読み、チャネル経由で選んだプロトコルの`run_channel`へ渡す。
//! セッションの入出力エラーも標準エラーへ報告して終了コード1で終える。
//! 入出力ログの契約は[`super::io_log`]に従う。

use std::error::Error;
use std::fs::OpenOptions;
use std::io;
use std::path::PathBuf;
use std::process;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Instant;

use super::io_log::{IoLog, LoggedOutput, read_input};

use super::{ProtocolKind, SearchKind};
use minase::protocol::{CecpProtocol, UsiProtocol};
use minase::search::Searcher;

#[derive(Debug)]
enum SearchArgumentError {
    CecpUnsupported,
}

impl std::fmt::Display for SearchArgumentError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::CecpUnsupported => "--search mcts requires --protocol usi; CECP is not supported",
        })
    }
}

impl Error for SearchArgumentError {}

type RunProtocol = fn(&mpsc::Receiver<io::Result<String>>, &mut dyn io::Write) -> io::Result<()>;

/// 本モジュールの起動契約に従ってセッションを開始する。
/// 実行時のエラーは標準エラーへ報告し、終了コード1で終える。
pub(super) fn main(protocol: ProtocolKind, io_log: Option<PathBuf>, search: SearchKind) {
    #[expect(
        clippy::disallowed_methods,
        reason = "入出力ログの時刻の起点を記録する"
    )]
    let started = Instant::now();
    if let Err(error) = run(started, protocol, io_log, search) {
        eprintln!("error: {error}");
        process::exit(1);
    }
}

/// 指定プロトコルでセッションを実行する。
///
/// USIとCECPは探索中もコマンドを受けるため、標準入力を
/// reader threadで読んでチャネル経由で処理する。
fn run(
    started: Instant,
    protocol: ProtocolKind,
    io_log: Option<PathBuf>,
    search: SearchKind,
) -> Result<(), Box<dyn Error>> {
    let run_protocol: RunProtocol = match (protocol, search) {
        (ProtocolKind::Usi, SearchKind::Alphabeta) => {
            |input, output| UsiProtocol::new().run_channel(input, output)
        }
        (ProtocolKind::Usi, SearchKind::Mcts) => {
            |input, output| UsiProtocol::with_searcher(Searcher::mcts()).run_channel(input, output)
        }
        (ProtocolKind::Cecp, SearchKind::Alphabeta) => {
            |input, output| CecpProtocol::new().run_channel(input, output)
        }
        (ProtocolKind::Cecp, SearchKind::Mcts) => {
            return Err(SearchArgumentError::CecpUnsupported.into());
        }
    };
    let log = io_log
        .map(|path| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map(|file| Arc::new(IoLog::new(started, file)))
        })
        .transpose()?;
    let (sender, receiver) = mpsc::channel();
    let input_log = log.clone();
    thread::spawn(move || {
        read_input(io::stdin().lock(), sender, input_log.as_deref());
    });
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    let mut logged_output;
    let output: &mut dyn io::Write = if let Some(log) = log {
        logged_output = LoggedOutput::new(&mut stdout, log);
        &mut logged_output
    } else {
        &mut stdout
    };

    run_protocol(&receiver, output)?;
    Ok(())
}
