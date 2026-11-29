//! 受信箱と時計を持つホストに接続する、スレッドを使わないUSIの入口。
//!
//! # Workerの受信箱と駆動
//!
//! ブラウザのWorkerは、画面から届いたUSIの行と受領時刻を受信箱に到着順で積む。
//! 時刻には、すべて同じ単調時計のミリ秒値（ブラウザでは`performance.now()`）を使う。
//!
//! | ホスト関数 | 役割 |
//! |---|---|
//! | [`now_ms`](LocalHost::now_ms) | 探索の時計が使う現在時刻を返す。 |
//! | [`emit_line`](LocalHost::emit_line) | USIの応答を1行、画面へ送る。 |
//! | [`take_line`](LocalHost::take_line) | 受信箱の先頭の行と受領時刻を取り出す。空なら`None`を返す。 |
//! | [`yield_to_host`](LocalHost::yield_to_host) | Workerのイベントループへ制御を譲り、届いた行を受信箱へ積めるようにする。引数は探索の根から数えた手数である。 |
//!
//! Workerは最初の3つを通常のインポート、`yield_to_host`をJSPIで中断できるインポートとして実装する。
//! `yield_to_host`では次のタスクまで制御を譲る。解決済みのPromiseを待つだけでは`message`イベントを処理できない。
//! Workerは行を積んだとき、セッションが実行中でも中断中でもなければJSPIで包んだ[`drive`](LocalUsiSession::drive)を呼ぶ。
//! 実行中も中断中も、Workerは受信箱への追加だけを行い、同じセッションへ再入しない。
//! `drive`は受信箱が空で探索が実行中でなくなれば[`Waiting`](DriveStatus::Waiting)で戻る。探索の結果を保留していてもよい。
//! `quit`を処理したときは残りの受信箱を消費せず[`Quit`](DriveStatus::Quit)で戻る。
//!
//! # 照会の位置と時刻
//!
//! 主ワーカーは4096ノードごとの時計検査`check_time`で、設定された実時間の間隔が経過していれば`yield_to_host`を呼び、再開後に受信箱を読む。
//! 照会は、持ち時間の上限がないときと先読みの的中前に早期に戻る2箇所よりも前に行う。
//! これにより`go infinite`への`stop`と`go ponder`への`ponderhit`も処理できる。
//! 照会間隔と4096ノードの探索時間の和は処理の遅れの目安であり、Workerのタスクの順序や背面タブでの停止を含む上限ではない。
//!
//! 探索時計の原点は`go`の受領時刻である。
//! 先読みが的中した時刻も、照会から再開して行を処理した時刻ではなく、Workerが`ponderhit`を受領した時刻とする。
//! 画面からWorkerへ行が届くまでの遅れには、秒読みから差し引く設定値`ByoyomiMargin`で余裕を取る。
//!
//! # 探索中に届く行の処理の順序
//!
//! 探索は受信箱から行を1つずつ取り出し、到着順に処理する。
//! `ponderhit`はその場で処理し、2つ目の`go`はその場で拒否する。
//! `stop`は探索を止めて結果を返す決定、`gameover`と`quit`は探索を止めて結果を捨てる決定である。
//! `gameover`と`quit`自体は、`isready`、`setoption`、`position`などと同様に、USIの保留列に積む。
//!
//! 停止を決めた時点で受信箱からの取り出しをやめる。
//! 探索関数が戻ったら探索器を回収し、結果を返すか捨てるかを決定どおりに完了してから、待機状態で保留列、受信箱の順に処理する。
//! 停止を受けていない`go infinite`や、的中も停止も受けていない`go ponder`が自然に終わったときは、探索関数から戻っても待機状態に移らず、結果を保留する。
//! 受信箱が空なら、その状態を次の`drive`に持ち越す。
//!
//! 以下の`go ponder`は、探索の制限を指定した先読みを指す。
//!
//! | 行の列 | 期待する結果 |
//! |---|---|
//! | `go ponder`の直後に`stop` | 止めた探索の結果か、すでに保留した結果を`bestmove`で1回だけ返す。 |
//! | `go ponder`の後に`ponderhit` | 実行中なら同じ探索を的中後の持ち時間で続ける。実行中でも結果を保留中でも、`bestmove`を1回だけ返す。 |
//! | `go ponder`の後に`stop`、`gameover`、`isready` | `stop`に対する`bestmove`を1回返してから`gameover`を処理し、`readyok`を1回返す。 |
//! | `go ponder`の後に`gameover`、`isready` | 探索結果を捨て、`bestmove`を返さず、`readyok`を1回返す。 |
//! | 時計つきの`go`の後に`gameover`、`isready` | 探索結果を捨て、`bestmove`を返さず、`readyok`を1回返す。 |
//! | `go infinite`の後に`isready`、`stop` | `bestmove`を1回返してから`readyok`を1回返す。 |
//! | 探索中の2つ目の`go` | `info string error: go is already running`で拒否し、実行中の探索を続ける。 |
//!
//! `gameover`を処理すると対局待ちの状態に移る。
//! 上の例で`readyok`の直後に`go depth 1`を送ると`go requires an active game`で拒否され、`position startpos`を送ってからであれば探索が始まる。
//!
//! # Web版の設定
//!
//! アプリは評価源、`USI_Hash`の既定値と上限、照会の間隔、および`ByoyomiMargin`の既定値を[`LocalSessionConfig`]で渡す。
//! `usi`への応答では`USI_Hash`と`ByoyomiMargin`を設定どおりに宣言し、`Threads`と`EvalFile`は宣言しない。
//! `setoption`で範囲外の値や未宣言のオプションを指定すると、置換表を確保する前にエラーで拒否する。
//! 置換表が未確保なら、`isready`または`go`が設定の既定容量で確保する。
//!
//! アプリの画面で使う`USI_Hash`の既定値と上限は、セッションが宣言した値に揃える。
//! 置換表は新しい表を確保してから古い表を捨て、wasmの線形メモリは一度広がると縮まない。
//! そのため、上限を決めるときは、置換表以外のピークに加えて上限の2倍までの置換表の容量を見込む。
//!
//! 評価源は構築時に読み込み、`isready`を繰り返しても同じものを使う。
//! NNUEを選んだときは渡されたネットのファイル全体のSHA-256を期待値と照合し、一致しなければセッションの構築に失敗する。
//! `embedded-pst-search`を有効にすると、このローカルセッションに限り、駒と升ごとの点数表に2駒の組の補正を足す埋め込みPST＋FMを明示的に選べる。
//! PST＋FMはNNUEの読み込みに失敗したときの代わりではなく、nativeの`EvalFile`を使う探索も変えない。
//! PST＋FMを選んだセッションは`isready`で`network_sha256`を報告せず、`eval`によるNNUEの診断はエラーを返す。
//!
//! ホスト依存の切り分けの理由は`docs/adr/gate-host-dependent-code-behind-the-default-native-feature.md`、
//! 探索をUSIから駆動する理由は`docs/adr/call-search-from-protocol-modules.md`にある。
//! 評価源の選択の理由は`docs/adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md`にある。

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::eval::nnue::{FormatError, decode_network_file};
#[cfg(feature = "embedded-pst-search")]
use crate::eval::pst;
use crate::eval::search::PreparedEvaluation;
use crate::search::{
    CurrentThreadSearchControl, SearchClock, SearchEvent, SearchProgress, Searcher, alphabeta,
};

use super::{
    IdleAction, MAX_BYOYOMI_MARGIN_MS, SearchAction, SearchRequest, UsiProtocol, write_error,
};

/// USIの1行と、ホストがその行を受け付けた時刻。
pub struct ReceivedLine {
    /// 改行を含まないUSIの行。
    pub line: String,
    /// `LocalHost::now_ms`と同じ時計で表した受領時刻（ミリ秒）。
    pub received_ms: f64,
}

/// ローカルセッションが使う受信箱、出力、時計、および入力照会。
///
/// 時計を探索器と共有するため`Sync`を要求するが、メソッドは呼び出し元のスレッドでしか呼ばない。
/// 譲っている間は受信箱への追加だけを行い、同じセッションへ再入してはならない。
pub trait LocalHost: Sync {
    /// 受信箱の先頭を取り出す。空なら`None`を返す。
    fn take_line(&self) -> Option<ReceivedLine>;
    /// 改行を含まないUSIの出力を1行送る。
    fn emit_line(&self, line: &str);
    /// `performance.now()`のような、単調増加する有限の非負の時刻をミリ秒で返す。
    fn now_ms(&self) -> f64;
    /// ホストのイベントループへ制御を譲る。戻ってから受信箱を読む。
    /// `ply`は照会時点の探索の根から数えた手数である。
    fn yield_to_host(&self, ply: u32);
}

/// ローカルセッションが起動時に選ぶ評価源。
pub enum LocalEvaluation<'a> {
    /// 外部で取得したNNUEのファイル全体と、その期待SHA-256。
    Nnue {
        /// ネットのヘッダと重みを含むファイル全体。
        bytes: &'a [u8],
        /// ファイル全体の期待SHA-256。
        expected_sha256: [u8; 32],
    },
    /// minaseに埋め込んだ重みによるPST＋FM。
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFm,
}

/// ローカルセッションの構築に必要な設定。
pub struct LocalSessionConfig<'a> {
    /// 構築時に検証して読み込む評価源。
    pub evaluation: LocalEvaluation<'a>,
    /// 置換表の既定容量（MiB）。1以上、上限以下とする。
    pub hash_default_mib: usize,
    /// 置換表の許容上限（MiB）。
    pub hash_max_mib: usize,
    /// 入力照会の実時間の間隔。0なら時計を検査するたびに照会する。
    pub poll_interval: Duration,
    /// 秒読みの時間から差し引く既定の余裕（0〜60,000 ms）。
    pub byoyomi_margin_ms: u64,
}

/// ローカルセッションの初期化を完了できなかった理由。
#[derive(Debug)]
pub enum LocalSessionConfigError {
    /// 既定容量と上限が有効な範囲になっていない。
    InvalidHashRange {
        /// 指定された既定容量（MiB）。
        default_mib: usize,
        /// 指定された上限（MiB）。
        max_mib: usize,
    },
    /// 秒読みの余裕が宣言可能な範囲に入っていない。
    InvalidByoyomiMargin(u64),
    /// ネットの復号に失敗した。
    NetworkFormat(FormatError),
    /// 復号したネットのファイル全体のSHA-256が期待値と異なる。
    NetworkChecksum {
        /// 呼び出し側が期待した値。
        expected: [u8; 32],
        /// 実際に渡されたファイル全体の値。
        actual: [u8; 32],
    },
    /// 埋め込みPST＋FMの重みの復号に失敗した。
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFormat(pst::Error),
}

impl fmt::Display for LocalSessionConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHashRange {
                default_mib,
                max_mib,
            } => write!(
                formatter,
                "invalid USI_Hash configuration: default {default_mib} MiB, maximum {max_mib} MiB"
            ),
            Self::InvalidByoyomiMargin(ms) => write!(
                formatter,
                "ByoyomiMargin default must be between 0 and {MAX_BYOYOMI_MARGIN_MS} ms, got {ms}"
            ),
            Self::NetworkFormat(error) => error.fmt(formatter),
            Self::NetworkChecksum { expected, actual } => {
                formatter.write_str("network SHA-256 mismatch: expected ")?;
                for byte in expected {
                    write!(formatter, "{byte:02x}")?;
                }
                formatter.write_str(", got ")?;
                for byte in actual {
                    write!(formatter, "{byte:02x}")?;
                }
                Ok(())
            }
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFormat(error) => write!(formatter, "embedded PST+FM: {error}"),
        }
    }
}

impl std::error::Error for LocalSessionConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NetworkFormat(error) => Some(error),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFormat(error) => Some(error),
            _ => None,
        }
    }
}

/// ホストが探索時計に使えない時刻を渡した理由。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostTimeError {
    /// 時刻が有限の非負の値でないか、ナノ秒で表現できる上限を超えた。
    InvalidMilliseconds(f64),
    /// `now_ms`が前回の読み取りより前の時刻を返した。
    ClockWentBackwards,
    /// 行の受領時刻がホストの現在時刻より後になっている。
    ReceiptAfterClock,
    /// `ponderhit`の受領時刻が`go`より前になっている。
    PonderHitBeforeGo,
}

impl fmt::Display for HostTimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMilliseconds(ms) => write!(formatter, "invalid host timestamp: {ms} ms"),
            Self::ClockWentBackwards => formatter.write_str("host clock went backwards"),
            Self::ReceiptAfterClock => formatter.write_str("host received a line in the future"),
            Self::PonderHitBeforeGo => formatter.write_str("ponderhit timestamp precedes go"),
        }
    }
}

impl std::error::Error for HostTimeError {}

/// ローカルセッションの駆動が戻った理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveStatus {
    /// 受信箱は空で、探索は実行中でない。保留中の結果は次の呼び出しに持ち越す。
    Waiting,
    /// `quit`で終了した。残りの受信箱は消費しない。
    Quit,
}

/// ホストの受信箱に届くUSIの行で、呼び出したスレッドのαβ探索を駆動する。
///
/// 駆動、探索中の行の順序、および設定は[モジュールの契約](crate::protocol::usi::local)を参照。
pub struct LocalUsiSession {
    protocol: UsiProtocol,
    poll_interval: Duration,
    output_buffer: Vec<u8>,
    quit: bool,
}

impl LocalUsiSession {
    /// 設定と評価源を検査し、規則が未設定のセッションを構築する。
    /// `USI_Hash`の既定値と上限は正で、上限はバイト単位で表現できる範囲に限る。
    pub fn new(config: LocalSessionConfig<'_>) -> Result<Self, LocalSessionConfigError> {
        if !(1..=config.hash_max_mib).contains(&config.hash_default_mib)
            || config.hash_max_mib.checked_mul(1024 * 1024).is_none()
        {
            return Err(LocalSessionConfigError::InvalidHashRange {
                default_mib: config.hash_default_mib,
                max_mib: config.hash_max_mib,
            });
        }
        if config.byoyomi_margin_ms > MAX_BYOYOMI_MARGIN_MS {
            return Err(LocalSessionConfigError::InvalidByoyomiMargin(
                config.byoyomi_margin_ms,
            ));
        }
        let evaluation = match config.evaluation {
            LocalEvaluation::Nnue {
                bytes,
                expected_sha256,
            } => {
                let network =
                    decode_network_file(bytes).map_err(LocalSessionConfigError::NetworkFormat)?;
                let actual = *network.sha256();
                if actual != expected_sha256 {
                    return Err(LocalSessionConfigError::NetworkChecksum {
                        expected: expected_sha256,
                        actual,
                    });
                }
                PreparedEvaluation::Nnue(network)
            }
            #[cfg(feature = "embedded-pst-search")]
            LocalEvaluation::EmbeddedPstFm => PreparedEvaluation::EmbeddedPstFm(
                pst::weights().map_err(LocalSessionConfigError::EmbeddedPstFormat)?,
            ),
        };
        let searcher = Searcher::AlphaBeta(alphabeta::Engine::with_evaluation(
            evaluation,
            config.hash_default_mib,
            config.hash_max_mib,
        ));
        let mut protocol = UsiProtocol::with_searcher(searcher);
        protocol.local = true;
        protocol.byoyomi_margin_ms = config.byoyomi_margin_ms;
        protocol.byoyomi_margin_default_ms = config.byoyomi_margin_ms;
        Ok(Self {
            protocol,
            poll_interval: config.poll_interval,
            output_buffer: Vec::new(),
            quit: false,
        })
    }

    /// 受信箱と探索を駆動する。実行中や照会で中断中は同じセッションに再入しない。
    /// ホストの時計やUSIの準備に失敗した場合は、元の原因を持つ入出力エラーを返す。
    pub fn drive(&mut self, host: &dyn LocalHost) -> io::Result<DriveStatus> {
        if self.quit {
            return Ok(DriveStatus::Quit);
        }
        let mut output = HostOutput {
            host,
            pending: &mut self.output_buffer,
        };
        loop {
            while let Some(line) = self.protocol.take_deferred_line() {
                match self.protocol.handle_idle_line(&line, &mut output)? {
                    IdleAction::Continue => {}
                    IdleAction::Quit => {
                        self.quit = true;
                        return Ok(DriveStatus::Quit);
                    }
                    IdleAction::Start(_) => unreachable!("go cannot be deferred during search"),
                }
            }
            let Some((line, received_ns)) = take_line(host)? else {
                return Ok(DriveStatus::Waiting);
            };
            if self.protocol.has_active_search() {
                // この位置では探索の関数は走っておらず、結果の保留だけが残り得る。
                self.protocol.handle_searching_line(line, &mut output)?;
                continue;
            }
            match self.protocol.handle_idle_line(&line, &mut output)? {
                IdleAction::Continue => {}
                IdleAction::Start(request) => run_search(
                    &mut self.protocol,
                    &mut output,
                    host,
                    received_ns,
                    self.poll_interval,
                    request,
                )?,
                IdleAction::Quit => {
                    self.quit = true;
                    return Ok(DriveStatus::Quit);
                }
            }
        }
    }
}

fn take_line(host: &dyn LocalHost) -> io::Result<Option<(String, u64)>> {
    host.take_line()
        .map(|input| timestamp_ns(input.received_ms).map(|received_ns| (input.line, received_ns)))
        .transpose()
        .map_err(io::Error::other)
}

fn timestamp_ns(milliseconds: f64) -> Result<u64, HostTimeError> {
    if milliseconds < 0.0 {
        return Err(HostTimeError::InvalidMilliseconds(milliseconds));
    }
    Duration::try_from_secs_f64(milliseconds / 1000.0)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_nanos()).ok())
        .filter(|&ns| ns < u64::MAX)
        .ok_or(HostTimeError::InvalidMilliseconds(milliseconds))
}

struct HostClock<'a> {
    host: &'a dyn LocalHost,
    control: &'a CurrentThreadSearchControl,
    origin_ns: u64,
    last_now_ns: AtomicU64,
    error: OnceLock<HostTimeError>,
}

impl<'a> HostClock<'a> {
    fn new(
        host: &'a dyn LocalHost,
        control: &'a CurrentThreadSearchControl,
        origin_ns: u64,
    ) -> Result<Self, HostTimeError> {
        let now_ns = timestamp_ns(host.now_ms())?;
        if now_ns < origin_ns {
            return Err(HostTimeError::ReceiptAfterClock);
        }
        Ok(Self {
            host,
            control,
            origin_ns,
            last_now_ns: AtomicU64::new(now_ns),
            error: OnceLock::new(),
        })
    }

    fn checked_elapsed(&self) -> Result<Duration, HostTimeError> {
        let now_ns = timestamp_ns(self.host.now_ms())?;
        if now_ns < self.last_now_ns.load(Ordering::Relaxed) {
            return Err(HostTimeError::ClockWentBackwards);
        }
        self.last_now_ns.store(now_ns, Ordering::Relaxed);
        Ok(Duration::from_nanos(now_ns - self.origin_ns))
    }

    fn ponderhit(&self, received_ns: u64) -> Result<(), HostTimeError> {
        let hit = Duration::from_nanos(
            received_ns
                .checked_sub(self.origin_ns)
                .ok_or(HostTimeError::PonderHitBeforeGo)?,
        );
        if hit > self.checked_elapsed()? {
            return Err(HostTimeError::ReceiptAfterClock);
        }
        self.control.ponderhit(hit);
        Ok(())
    }
}

impl SearchClock for HostClock<'_> {
    fn elapsed(&self) -> Duration {
        if self.error.get().is_none() {
            match self.checked_elapsed() {
                Ok(elapsed) => return elapsed,
                Err(error) => {
                    let _ = self.error.set(error);
                    self.control.request_stop();
                }
            }
        }
        // 探索が停止判定を通って戻るまで時計の型を保つ。結果は捨て、記録した原因を返す。
        Duration::from_nanos(self.last_now_ns.load(Ordering::Relaxed) - self.origin_ns)
    }
}

fn run_search(
    protocol: &mut UsiProtocol,
    output: &mut dyn Write,
    host: &dyn LocalHost,
    origin_ns: u64,
    poll_interval: Duration,
    request: SearchRequest,
) -> io::Result<()> {
    let SearchRequest {
        mut searcher,
        snapshot,
        limits,
        search_id,
        ponder,
    } = request;
    let control = CurrentThreadSearchControl::new(ponder);
    let clock = match HostClock::new(host, &control, origin_ns) {
        Ok(clock) => clock,
        Err(error) => {
            protocol.abandon_search(search_id, searcher);
            return Err(io::Error::other(error));
        }
    };
    let (completion, callback_error) = {
        let callbacks = RefCell::new(SearchCallbacks {
            protocol,
            output,
            clock: &clock,
            search_id,
            poll_interval,
            last_poll: Duration::ZERO,
            stop_requested: false,
            error: None,
        });
        let completion = match &mut searcher {
            Searcher::AlphaBeta(engine) => engine.run_on_current_thread(
                &snapshot,
                &limits,
                &clock,
                &control,
                &mut |progress| callbacks.borrow_mut().progress(progress),
                &mut |ply| callbacks.borrow_mut().poll(ply),
            ),
            #[cfg(feature = "native")]
            Searcher::Mcts(_) => unreachable!("the local session only starts alpha-beta search"),
        };
        (completion, callbacks.into_inner().error)
    };
    if let Some(error) = callback_error.or_else(|| clock.error.get().copied().map(io::Error::other))
    {
        protocol.abandon_search(search_id, searcher);
        return Err(error);
    }
    let completion = match completion {
        Ok(completion) => completion,
        Err(error) => {
            protocol.abandon_search(search_id, searcher);
            return write_error(output, &error.to_string());
        }
    };
    protocol.handle_search_event(
        SearchEvent::Finished {
            search_id,
            partial_score: completion.partial_score,
            best_move: completion.result.best_move,
            score: completion.result.score,
            depth: completion.result.depth,
            nodes: completion.result.nodes,
            elapsed: completion.elapsed,
            lines: completion.lines,
            stop_reason: completion.stop_reason,
        },
        Some(searcher),
        output,
    )
}

struct SearchCallbacks<'a, 'host> {
    protocol: &'a mut UsiProtocol,
    output: &'a mut dyn Write,
    clock: &'a HostClock<'host>,
    search_id: u64,
    poll_interval: Duration,
    last_poll: Duration,
    stop_requested: bool,
    error: Option<io::Error>,
}

impl SearchCallbacks<'_, '_> {
    fn poll(&mut self, ply: u32) {
        if self.error.is_none()
            && self.clock.error.get().is_none()
            && let Err(error) = self.poll_input(ply)
        {
            self.error = Some(error);
            self.clock.control.request_stop();
        }
    }

    fn poll_input(&mut self, ply: u32) -> io::Result<()> {
        if self.stop_requested {
            return Ok(());
        }
        if !self.poll_interval.is_zero() {
            let elapsed = self.clock.checked_elapsed().map_err(io::Error::other)?;
            if elapsed - self.last_poll < self.poll_interval {
                return Ok(());
            }
            self.last_poll = elapsed;
        }
        let host = self.clock.host;
        host.yield_to_host(ply);
        while let Some((line, received_ns)) = take_line(host)? {
            match self.protocol.handle_searching_line(line, self.output)? {
                SearchAction::Continue => {}
                SearchAction::PonderHit => self
                    .clock
                    .ponderhit(received_ns)
                    .map_err(io::Error::other)?,
                SearchAction::Stop | SearchAction::Discard => {
                    self.stop_requested = true;
                    self.clock.control.request_stop();
                    break;
                }
            }
        }
        Ok(())
    }

    fn progress(&mut self, progress: SearchProgress) {
        if self.error.is_none()
            && self.clock.error.get().is_none()
            && let Err(error) = self.protocol.handle_search_event(
                SearchEvent::Progress {
                    search_id: self.search_id,
                    nodes: progress.nodes,
                    elapsed: progress.elapsed,
                    lines: progress.lines,
                },
                None,
                self.output,
            )
        {
            self.error = Some(error);
            self.clock.control.request_stop();
        }
    }
}

struct HostOutput<'a> {
    host: &'a dyn LocalHost,
    pending: &'a mut Vec<u8>,
}

impl Write for HostOutput<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut tail = bytes;
        while let Some(index) = tail.iter().position(|&byte| byte == b'\n') {
            let (line, rest) = tail.split_at(index);
            if self.pending.is_empty() {
                self.host
                    .emit_line(std::str::from_utf8(line).map_err(io::Error::other)?);
            } else {
                self.pending.extend_from_slice(line);
                self.host
                    .emit_line(std::str::from_utf8(self.pending).map_err(io::Error::other)?);
                self.pending.clear();
            }
            tail = &rest[1..];
        }
        self.pending.extend_from_slice(tail);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
