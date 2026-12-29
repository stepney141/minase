//! Chess Engine Communication Protocol (CECP / XBoard) adapter for chu shogi.
//!
//! In CECP, White moves first and maps internally to [`Color::Black`], whereas Black moves second
//! and maps to [`Color::White`]. All side-to-move and result-sign conversions remain encapsulated
//! in this module.
//!
//! Commands received while idle are handled as follows:
//!
//! | Command | Response and behavior |
//! | --- | --- |
//! | `xboard`, `accepted` | Ignored without output. |
//! | `protover` | Emits the supported `feature` declarations ending with `feature done=1`. |
//! | `rejected` | If `setboard`, `usermove`, or `ping` is rejected, emits `tellusererror minase requires the <feature> feature` and terminates the session; all other features are ignored. |
//! | `variant` | Accepts `chu`; any other variant emits `Error (unsupported variant): <name>` and continues. |
//! | `new` | Verifies `RuleSet`, prepares the `EvalFile` evaluation network, and starts a new game from the initial position. Missing rules or preparation failures emit an error and terminate the session. |
//! | `force`, `go` | Updates whether the engine replies automatically and which side it plays; `go` starts a search immediately when a game is active. |
//! | `setboard`, `usermove` | Loads a board position or applies a player move, starting a search automatically if it becomes the engine's turn. |
//! | `ping N` | Replies with `pong N`. |
//! | `result` | Dispatches [`EngineCommand::EndGame`] to return to [`EngineLifecycle::AwaitingStart`] without disputing host adjudication. |
//! | `option`, `memory`, `cores` | Validates and applies `RuleSet`, `RulesFile`, `EvalFile`, transposition table capacity (up to 65,536 MiB), and thread count (1 to 256). `option RulesFile=<path>` reads the file immediately; `option EvalFile=<path>` defers loading until the next preparation step. |
//! | `time`, `otim`, `level`, `st`, `sd` | Updates both clocks and search depth or fixed move-time limits. |
//! | `?` | Ignored while idle; while searching, stops the search and plays the current best move. |
//! | `quit` | Ends the session without output. |
//! | `easy`, `hard`, `post`, `nopost`, `random`, `computer`, `name`, `hint`, `draw` | Accepted and ignored without modifying state. |
//! | `undo`, `remove`, `analyze` | Emits `Error (command not supported): <command>` because ignoring them would desynchronize board state or mode. |
//! | Anything else | Emits `Error (unknown command): <first token>`. |
//!
//! Until rules have been set through `RuleSet` or `RulesFile`, `new`, `go`, `setboard`, and
//! `usermove` emit `Error (required option RuleSet is not set): <command>` ahead of
//! command-specific checks, and `new` also flushes and returns an error wrapping [`RuleSetNotSet`].
//! The first valid setting configures both active and pending rules. Later successful settings
//! through either option replace the pending rules for the next game. `result` and `quit` remain
//! silent before rules are set, while game-independent options are applied immediately.
//!
//! Pondering, draw offers, thinking output, and interactive XBoard highlighting are not
//! implemented.

use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use crate::rules_file;
use crate::search::{
    self, ClockLimits, SearchEvent, SearchHandle, SearchLimits, SearchOptionValue, SearchSnapshot,
    Searcher,
};
use minase_core::Rules;
use minase_core::game::{DrawReason, GameResult, IllegalMoveCause, WinReason};
use minase_core::notation::cecp;
use minase_core::notation::sfen::{SetupPosition, parse_extended_sfen};
use minase_core::piece::Color;
use minase_core::position::Position;

use super::engine::{Engine, EngineCommand, EngineLifecycle, EngineReply, RejectReason};
use super::{Protocol, RuleSetNotSet};

/// CECPから設定できる置換表容量の上限(MiB)。
const MAX_MEMORY_MB: usize = 65_536;

/// CECP (XBoard) protocol adapter for chu shogi.
pub struct CecpProtocol {
    /// 最初の有効な規則指定を受けた後に存在する対局状態。
    engine: Option<Engine>,
    /// CECPの着手応答モード。
    play_mode: PlayMode,
    /// 対局内で持ち越す探索器。探索スレッドへ貸し出している間は`None`。
    searcher: Option<Searcher>,
    /// 次に開始する探索へ割り当てる識別子。
    next_search_id: u64,
    /// CECPの時間コマンドをミリ秒へ正規化した値。
    time_control: TimeControl,
}

/// 担当手番と、自動で応手するかどうかを表す状態。
///
/// `new`は担当を後手として`Playing`へ移る。
/// `force`は`Force`へ移り、以後は両陣営の`usermove`を適用するだけで着手を出さない。
/// `go`は対局中だけ受理し、現在手番を担当とする`Playing`へ移って探索を始める。
/// 対局中以外の`go`は`Error (command not legal now): go`で拒否する。
/// `usermove`の後は、`Playing`で対局が続き、手番が担当と一致するときだけ探索する。
/// 探索の手が拒否された場合は`tellusererror engine move rejected: <理由>`を出して`Force`へ移る。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayMode {
    /// 両陣営の着手を受信するだけで、エンジンは応手しない。
    Force,
    /// 指定された手番をエンジンが担当する。
    Playing { engine_side: Color },
}

/// CECPの時間と深さを、探索層の単位に正規化して保持する。
///
/// `time`と`otim`は1/100秒を10倍してミリ秒にする。
/// `level MPS BASE INC`のBASEは分または`分:秒`で、秒は60未満とする。
/// INCは秒として小数第3位までをミリ秒へ写し、第4位以下は切り捨てる。
/// エンジン側の残り時間をBASE、加算をINCにし、保持していた相手の残り時間は消す。
/// MPSは区切り手数として構文だけ検査し、探索制限に残り手数の欄がないため使わない。
/// `st`は小数を許す1手の固定秒数、`sd`は1〜256の深さ上限である。
/// 不正な値は`Error (invalid command): <コマンド>`を返す。
/// `otim`は相手の残り時間として保持し、`time`との受信順にかかわらず探索へ渡す。
/// 新規対局では時計と深さの制限を初期化する。探索への変換は[`Self::search_limits`]に従う。
#[derive(Default)]
struct TimeControl {
    /// `level`が設定したエンジン側の初期持ち時間(ms)。
    level_base_ms: Option<u64>,
    /// `time`が通知した、または`level`が初期化したエンジン側の残り時間(ms)。
    engine_remaining_ms: Option<u64>,
    /// `otim`が通知した相手側の残り時間(ms)。
    opponent_remaining_ms: Option<u64>,
    /// `level`が通知した1手ごとの加算時間(ms)。
    increment_ms: u64,
    /// `st`が通知した1手の固定時間(ms)。
    movetime_ms: Option<u64>,
    /// `sd`が通知した最大深さ。
    depth: Option<u32>,
}

/// 実行中の探索に対応する識別子。
struct SearchContext {
    /// 探索イベントの照合に使う探索識別子。
    id: u64,
}

/// 実行中の探索と操作ハンドル。
struct ActiveSearch {
    /// 探索開始時の識別情報。
    context: SearchContext,
    /// 探索スレッドへのハンドル。
    handle: SearchHandle,
}

/// 待機中に1コマンドを処理した後の動作。
enum LineAction {
    /// 待機状態を継続する。
    Continue,
    /// 新しい探索を開始する。
    Start(Box<ActiveSearch>),
    /// セッションを終了する。
    Quit,
}

impl Default for CecpProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl CecpProtocol {
    /// Creates a CECP session with no rule set configured yet.
    pub fn new() -> Self {
        Self {
            engine: None,
            play_mode: PlayMode::Force,
            searcher: Some(Searcher::alpha_beta()),
            next_search_id: 1,
            time_control: TimeControl::default(),
        }
    }

    /// 規則が設定済みの対局状態を参照する。
    fn engine(&self) -> Result<&Engine, RuleSetNotSet> {
        self.engine.as_ref().ok_or(RuleSetNotSet)
    }

    /// 規則が設定済みの対局状態を変更するための参照を返す。
    fn engine_mut(&mut self) -> Result<&mut Engine, RuleSetNotSet> {
        self.engine.as_mut().ok_or(RuleSetNotSet)
    }

    /// 探索していない待機状態で1コマンドを処理する。
    fn handle_idle_line(&mut self, line: &str, output: &mut dyn Write) -> io::Result<LineAction> {
        let tokens: Vec<_> = line.split_whitespace().collect();
        let Some(command) = tokens.first().copied() else {
            return Ok(LineAction::Continue);
        };

        if self.engine.is_none() && matches!(command, "new" | "go" | "setboard" | "usermove") {
            writeln!(output, "Error ({RuleSetNotSet}): {command}")?;
            output.flush()?;
            return if command == "new" {
                Err(RuleSetNotSet.into())
            } else {
                Ok(LineAction::Continue)
            };
        }

        match command {
            "xboard" | "accepted" => {}
            "protover" => self.write_features(output)?,
            "rejected" => {
                let feature = tokens.get(1).copied().unwrap_or("");
                if matches!(feature, "setboard" | "usermove" | "ping") {
                    writeln!(
                        output,
                        "tellusererror minase requires the {feature} feature"
                    )?;
                    return Ok(LineAction::Quit);
                }
            }
            "variant" => {
                let name = tokens.get(1).copied().unwrap_or("");
                if name != "chu" {
                    writeln!(output, "Error (unsupported variant): {name}")?;
                }
            }
            "new" => self.handle_new(output)?,
            "force" => {
                self.play_mode = PlayMode::Force;
            }
            "go" => {
                if self.engine()?.lifecycle() != EngineLifecycle::InGame {
                    writeln!(output, "Error (command not legal now): go")?;
                } else {
                    self.play_mode = PlayMode::Playing {
                        engine_side: self.engine()?.game().position().side_to_move(),
                    };
                    let Some(search) = self.start_search(output)? else {
                        output.flush()?;
                        return Ok(LineAction::Continue);
                    };
                    output.flush()?;
                    return Ok(LineAction::Start(Box::new(search)));
                }
            }
            "setboard" => self.handle_setboard(&tokens[1..], output)?,
            "usermove" => {
                let move_text = tokens.get(1).copied().unwrap_or("");
                if self.handle_usermove(move_text, output)? {
                    let Some(search) = self.start_search(output)? else {
                        output.flush()?;
                        return Ok(LineAction::Continue);
                    };
                    output.flush()?;
                    return Ok(LineAction::Start(Box::new(search)));
                }
            }
            "ping" => {
                let argument = tokens.get(1).copied().unwrap_or("");
                writeln!(output, "pong {argument}")?;
            }
            "result" => {
                if let Some(engine) = &mut self.engine {
                    let _ = engine.handle(EngineCommand::EndGame);
                }
            }
            "option" => self.handle_option(line, output)?,
            "memory" => self.handle_memory(&tokens[1..], output)?,
            "cores" => self.handle_cores(&tokens[1..], output)?,
            "time" => self.handle_centiseconds(&tokens[1..], true, output)?,
            "otim" => self.handle_centiseconds(&tokens[1..], false, output)?,
            "level" => self.handle_level(&tokens[1..], output)?,
            "st" => self.handle_st(&tokens[1..], output)?,
            "sd" => self.handle_sd(&tokens[1..], output)?,
            "?" => {}
            "quit" => {
                if let Some(engine) = &mut self.engine {
                    let _ = engine.handle(EngineCommand::Quit);
                }
                return Ok(LineAction::Quit);
            }
            "easy" | "hard" | "post" | "nopost" | "random" | "computer" | "name" | "hint"
            | "draw" => {}
            "undo" | "remove" | "analyze" => {
                writeln!(output, "Error (command not supported): {command}")?;
            }
            _ => writeln!(output, "Error (unknown command): {command}")?,
        }
        output.flush()?;
        Ok(LineAction::Continue)
    }

    /// 未準備のネットを読み、失敗は通知して原因を保持したままセッションを終了する。
    fn prepare_network(&mut self, output: &mut dyn Write) -> io::Result<()> {
        let searcher = self
            .searcher
            .as_mut()
            .ok_or_else(|| io::Error::other("searcher is busy"))?;
        if searcher.network().is_none()
            && let Err(error) = searcher.prepare()
        {
            writeln!(output, "tellusererror {error}")?;
            output.flush()?;
            return Err(io::Error::other(error));
        }
        Ok(())
    }

    /// 当該局面と正規化済み制限から非同期探索を開始する。
    fn start_search(&mut self, output: &mut dyn Write) -> io::Result<Option<ActiveSearch>> {
        self.prepare_network(output)?;
        let limits = match self.time_control.search_limits(self.engine()?.ply()) {
            Ok(Some(limits)) => limits,
            Ok(None) => {
                writeln!(output, "tellusererror search limits are not set")?;
                return Ok(None);
            }
            Err(error) => {
                writeln!(output, "tellusererror {error}")?;
                return Ok(None);
            }
        };
        let game = self.engine()?.game();
        let snapshot = match SearchSnapshot::from_game(game) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                writeln!(output, "tellusererror {error}")?;
                return Ok(None);
            }
        };
        let search_id = self.next_search_id;
        self.next_search_id = self.next_search_id.wrapping_add(1);
        let searcher = self
            .searcher
            .take()
            .expect("idle protocol must own its searcher");
        let handle = match searcher.start(snapshot, limits, search_id, false) {
            Ok(handle) => handle,
            Err(failure) => {
                self.searcher = Some(failure.searcher);
                writeln!(output, "tellusererror {}", failure.error)?;
                return Ok(None);
            }
        };
        Ok(Some(ActiveSearch {
            context: SearchContext { id: search_id },
            handle,
        }))
    }

    /// Processes CECP commands from a reader-thread channel concurrently with search events.
    ///
    /// Each channel item is a command line without its line terminator. `RuleSet` and `RulesFile`
    /// values are used verbatim, including any trailing spaces. While a search is active, stop and abort
    /// commands (`?`, `force`, `result`, `new`, and `quit`) are
    /// checked before polling search completion, whereas other commands (including `ping`) are
    /// queued and processed in arrival order after the search finishes. When the channel sender is
    /// dropped, any active finite search runs to completion before this method returns.
    ///
    /// # Errors
    ///
    /// Returns any [`io::Error`] received from `input` or raised while writing to `output`.
    /// Receiving `new` before `RuleSet` is configured flushes the error line and returns an
    /// [`io::Error`] whose [`std::error::Error::source`] is [`RuleSetNotSet`]. Also returns an
    /// [`io::Error`] if evaluation network preparation fails or if the search thread terminates
    /// without emitting a finished event.
    pub fn run_channel(
        &mut self,
        input: &Receiver<io::Result<String>>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let mut active = None;
        let mut pending = VecDeque::new();
        let mut input_open = true;

        loop {
            if active.is_none() {
                let line = if let Some(line) = pending.pop_front() {
                    line
                } else if input_open {
                    match input.recv() {
                        Ok(Ok(line)) => line,
                        Ok(Err(error)) => return Err(error),
                        Err(_) => break,
                    }
                } else {
                    break;
                };
                match self.handle_idle_line(&line, output)? {
                    LineAction::Continue => {}
                    LineAction::Start(search) => active = Some(*search),
                    LineAction::Quit => break,
                }
                continue;
            }

            // CECPは探索中の停止コマンドを完了イベントより先に取り込む。
            if input_open {
                match input.try_recv() {
                    Ok(Ok(line)) => {
                        self.handle_searching_line(&mut active, &mut pending, &line, output)?;
                        continue;
                    }
                    Ok(Err(error)) => {
                        self.discard_search(&mut active)?;
                        return Err(error);
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => input_open = false,
                }
            }

            self.poll_search(&mut active, output)?;
            if active.is_none() {
                continue;
            }

            if input_open {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "入力がなくても探索の完了を確認する"
                )]
                let received = input.recv_timeout(Duration::from_millis(10));
                match received {
                    Ok(Ok(line)) => {
                        self.handle_searching_line(&mut active, &mut pending, &line, output)?
                    }
                    Ok(Err(error)) => {
                        self.discard_search(&mut active)?;
                        return Err(error);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => input_open = false,
                }
            } else {
                self.wait_search_event(&mut active, output)?;
            }
        }

        if active.is_some() {
            self.discard_search(&mut active)?;
        }
        Ok(())
    }

    /// 探索中の`?`で停止し、その時点の最善手を通常の着手処理へ渡す。
    ///
    /// `force`、`result`、`new`、`quit`は探索を止めて結果を捨て、`move`を出さずに通常の処理へ戻す。
    /// 他のコマンドは`ping`も含めて待ち行列に積み、探索解放後に受信順で処理する。
    /// 探索結果を着手として返す場合、探索中の`ping`への`pong`は`move`より後になる。
    fn handle_searching_line(
        &mut self,
        active: &mut Option<ActiveSearch>,
        pending: &mut VecDeque<String>,
        line: &str,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match line.split_whitespace().next() {
            Some("?") => self.finish_search(active, output, true)?,
            Some("force" | "result" | "new" | "quit") => {
                pending.push_back(line.to_owned());
                self.discard_search(active)?;
            }
            _ => pending.push_back(line.to_owned()),
        }
        output.flush()
    }

    /// 溜まっている探索イベントをブロックせずにすべて処理する。
    fn poll_search(
        &mut self,
        active: &mut Option<ActiveSearch>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        loop {
            let event = match active.as_ref() {
                Some(search) => match search.handle.events().try_recv() {
                    Ok(event) => event,
                    Err(TryRecvError::Empty) => return Ok(()),
                    Err(TryRecvError::Disconnected) => {
                        return self.handle_search_disconnect(active);
                    }
                },
                None => return Ok(()),
            };
            self.handle_search_event(active, event, output)?;
        }
    }

    /// 探索イベントを短時間待って処理する。
    fn wait_search_event(
        &mut self,
        active: &mut Option<ActiveSearch>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(search) = active.as_ref() else {
            return Ok(());
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "入力の切断後も探索イベントを短時間ずつ待つ"
        )]
        let received = search
            .handle
            .events()
            .recv_timeout(Duration::from_millis(50));
        match received {
            Ok(event) => self.handle_search_event(active, event, output),
            Err(RecvTimeoutError::Timeout) => Ok(()),
            Err(RecvTimeoutError::Disconnected) => self.handle_search_disconnect(active),
        }
    }

    /// 完了通知なしで探索チャネルが切断された異常を処理する。
    fn handle_search_disconnect(&mut self, active: &mut Option<ActiveSearch>) -> io::Result<()> {
        let Some(search) = active.take() else {
            return Ok(());
        };
        self.searcher = Some(join_search(search.handle)?);
        Err(io::Error::other("search ended without a finished event"))
    }

    /// 探索イベントを破棄または通常のエンジン着手へ変換する。
    fn handle_search_event(
        &mut self,
        active: &mut Option<ActiveSearch>,
        event: SearchEvent,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(search) = active.as_ref() else {
            return Ok(());
        };
        if event.search_id() != search.context.id {
            return Ok(());
        }
        match event {
            SearchEvent::Progress { .. } => Ok(()),
            SearchEvent::Finished { best_move, .. } => {
                let search = active.take().expect("active search must exist");
                self.searcher = Some(join_search(search.handle)?);
                self.apply_engine_move(best_move, output)
            }
        }
    }

    /// 探索の停止または自然完了を待ち、通常のエンジ着手を処理する。
    fn finish_search(
        &mut self,
        active: &mut Option<ActiveSearch>,
        output: &mut dyn Write,
        request_stop: bool,
    ) -> io::Result<()> {
        let Some(search) = active.take() else {
            return Ok(());
        };
        if request_stop {
            search.handle.request_stop();
        }
        let best_move = loop {
            let event = search
                .handle
                .events()
                .recv()
                .map_err(|_| io::Error::other("search ended without a finished event"))?;
            if event.search_id() != search.context.id {
                continue;
            }
            if let SearchEvent::Finished { best_move, .. } = event {
                break best_move;
            }
        };
        self.searcher = Some(join_search(search.handle)?);
        self.apply_engine_move(best_move, output)
    }

    /// 探索結果を出力せずに停止し、置換表だけを回収する。
    fn discard_search(&mut self, active: &mut Option<ActiveSearch>) -> io::Result<()> {
        let Some(search) = active.take() else {
            return Ok(());
        };
        search.handle.request_stop();
        self.searcher = Some(join_search(search.handle)?);
        Ok(())
    }

    /// 探索の手を現局へ適用してから、着手、終局結果の順に出す。
    ///
    /// `ApplyMove`を受理した後、[`cecp::legs`]に従う`move <レグ>`を送る。
    /// 2レグなら非最終レグの末尾にコンマを付け、じっとは`@@@@`、成りの`+`は最終レグだけに付ける。
    /// `newly_finished`があれば最後に結果行を1回送る。
    /// 審判層が確定したルート合法手から選ぶ契約なので、拒否は探索とプロトコルの契約違反である。
    /// 拒否時の応答と状態遷移は[`PlayMode`]に従う。
    fn apply_engine_move(
        &mut self,
        best_move: minase_core::Move,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match self
            .engine_mut()?
            .handle(EngineCommand::ApplyMove(best_move))
        {
            EngineReply::Accepted { newly_finished, .. } => {
                for leg in cecp::legs(best_move) {
                    writeln!(output, "move {leg}")?;
                }
                if let Some(result) = newly_finished {
                    write_result(output, result)?;
                }
            }
            EngineReply::Rejected(reason) => {
                writeln!(output, "tellusererror engine move rejected: {reason}")?;
                self.play_mode = PlayMode::Force;
            }
        }
        output.flush()
    }

    /// `protover`へ次の順でfeature宣言を返す。
    ///
    /// ```text
    /// feature myname="minase <CARGO_PKG_VERSION>"
    /// feature variants="chu"
    /// feature setboard=1
    /// feature usermove=1
    /// feature ping=1
    /// feature colors=0
    /// feature sigint=0
    /// feature sigterm=0
    /// feature analyze=0
    /// feature time=1
    /// feature memory=1
    /// feature draw=0
    /// feature option="RuleSet -string "
    /// feature option="EvalFile -file "
    /// feature option="RulesFile -file "
    /// feature smp=1
    /// feature done=1
    /// ```
    ///
    /// `RuleSet -string`の直後に`EvalFile -file`を宣言する。
    /// 時間と容量のコマンドを受けるため`time=1`と`memory=1`を宣言し、引き分け提案を扱わないため`draw=0`とする。
    /// 必須の`setboard`、`usermove`、`ping`が拒否された場合はセッションを続けない。
    fn write_features(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(
            output,
            "feature myname=\"minase {}\"",
            env!("CARGO_PKG_VERSION")
        )?;
        writeln!(output, "feature variants=\"chu\"")?;
        writeln!(output, "feature setboard=1")?;
        writeln!(output, "feature usermove=1")?;
        writeln!(output, "feature ping=1")?;
        writeln!(output, "feature colors=0")?;
        writeln!(output, "feature sigint=0")?;
        writeln!(output, "feature sigterm=0")?;
        writeln!(output, "feature analyze=0")?;
        writeln!(output, "feature time=1")?;
        writeln!(output, "feature memory=1")?;
        writeln!(output, "feature draw=0")?;
        writeln!(output, "feature option=\"RuleSet -string \"")?;
        writeln!(output, "feature option=\"EvalFile -file \"")?;
        writeln!(output, "feature option=\"RulesFile -file \"")?;
        writeln!(output, "feature smp=1")?;
        writeln!(output, "feature done=1")
    }

    /// 次局の規則を確認してネットを準備し、初期局面から対局を開始する。
    ///
    /// `NewGame`に続けて初形の`SetPosition`を適用し、`InGame`へ入る。
    /// CECPでは`new`の後に`setboard`なしで着手を受けるためである。
    /// 担当手番を後手にし、置換表とhistory表を空にする。
    /// 状態機械が拒否した場合は`Error (command not legal now): new`を返す。
    fn handle_new(&mut self, output: &mut dyn Write) -> io::Result<()> {
        self.engine()?;
        self.prepare_network(output)?;
        if !matches!(
            self.engine_mut()?.handle(EngineCommand::NewGame),
            EngineReply::Accepted { .. }
        ) {
            return writeln!(output, "Error (command not legal now): new");
        }

        let setup = SetupPosition::new(Position::initial(), None, 1)
            .expect("the standard initial setup is valid");
        if matches!(
            self.engine_mut()?.handle(EngineCommand::SetPosition {
                setup,
                moves: Vec::new(),
            }),
            EngineReply::Accepted { .. }
        ) {
            self.play_mode = PlayMode::Playing {
                engine_side: Color::White,
            };
            self.time_control.reset_for_new_game();
            self.searcher
                .as_mut()
                .expect("idle protocol must own its searcher")
                .clear();
            Ok(())
        } else {
            writeln!(output, "Error (command not legal now): new")
        }
    }

    /// 盤面とCECP手番の2欄を必須として局面を設定する。
    ///
    /// 盤面はSFENと同じパーサへ渡し、手番の`w`は先手、`b`は後手として読み替える。
    /// XBoardのFENにはキャスリングなどの欄もあるため、第3欄以降は無視する。
    /// `<盤面> <SFENの手番> - 1`として解析し、先獅子の状態と成り権の保留を持たず、
    /// 次の手番号1、空の反復履歴から始める。CECPが運ばない状態の独自拡張はしない。
    /// 制約は`docs/research/hachu.md`第12節にある。
    ///
    /// 解析や局面検証の失敗は`tellusererror Illegal position`で拒否する。
    /// 解析できても終局後なら`Error (command not legal now): setboard`で拒否する。
    /// 対局中は現局を置き換え、担当手番を変えない。
    fn handle_setboard(&mut self, fields: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let (Some(board), Some(side)) = (fields.first(), fields.get(1)) else {
            return writeln!(output, "tellusererror Illegal position");
        };
        // CECPの手番記号は白=先手でSFENと逆のため、読み替えて委譲する。
        let sfen_side = match *side {
            "w" => "b",
            "b" => "w",
            _ => return writeln!(output, "tellusererror Illegal position"),
        };
        let text = format!("{board} {sfen_side} - 1");
        let setup = match parse_extended_sfen(&text, self.engine()?.position_rules().moves) {
            Ok(setup) => setup,
            Err(_) => return writeln!(output, "tellusererror Illegal position"),
        };

        match self.engine_mut()?.handle(EngineCommand::SetPosition {
            setup,
            moves: Vec::new(),
        }) {
            EngineReply::Accepted { .. } => Ok(()),
            EngineReply::Rejected(RejectReason::GameAlreadyOver) => {
                writeln!(output, "Error (command not legal now): setboard")
            }
            EngineReply::Rejected(_) => writeln!(output, "tellusererror Illegal position"),
        }
    }

    /// 受信した着手を適用し、終局時だけ結果行を1回出す。
    ///
    /// 通常の着手は[`cecp::parse`]、`@@@@`は[`representative_jitto`]で解析する。
    /// 解析失敗または動きの規則違反は`Illegal move: <表記>`、
    /// 反復規則repetition:forbid-anyとrepetition:forbid-fourthの禁止は`Illegal move (repetition): <表記>`とする。
    /// 解析できても開始前や終局後なら`Error (command not legal now): usermove <表記>`を返す。
    /// 着手で終局したら探索を始めず、継続時の自動応手は[`PlayMode`]に従う。
    fn handle_usermove(&mut self, move_text: &str, output: &mut dyn Write) -> io::Result<bool> {
        let mv = if move_text == "@@@@" {
            let Some(mv) = representative_jitto(self.engine()?) else {
                writeln!(output, "Illegal move: {move_text}")?;
                return Ok(false);
            };
            mv
        } else {
            match cecp::parse(self.engine()?.game().position(), move_text) {
                Ok(mv) => mv,
                Err(_) => {
                    writeln!(output, "Illegal move: {move_text}")?;
                    return Ok(false);
                }
            }
        };

        match self.engine_mut()?.handle(EngineCommand::ApplyMove(mv)) {
            EngineReply::Accepted {
                newly_finished: Some(result),
                ..
            } => {
                write_result(output, result)?;
                Ok(false)
            }
            EngineReply::Accepted { .. } => Ok(matches!(
                self.play_mode,
                PlayMode::Playing { engine_side }
                    if self.engine()?.lifecycle() == EngineLifecycle::InGame
                        && engine_side == self.engine()?.game().position().side_to_move()
            )),
            EngineReply::Rejected(RejectReason::IllegalMove {
                cause: IllegalMoveCause::Movement,
                ..
            }) => {
                writeln!(output, "Illegal move: {move_text}")?;
                Ok(false)
            }
            EngineReply::Rejected(RejectReason::IllegalMove {
                cause: IllegalMoveCause::Repetition,
                ..
            }) => {
                writeln!(output, "Illegal move (repetition): {move_text}")?;
                Ok(false)
            }
            EngineReply::Rejected(_) => {
                writeln!(
                    output,
                    "Error (command not legal now): usermove {move_text}"
                )?;
                Ok(false)
            }
        }
    }

    /// `RuleSet`、`RulesFile`、`EvalFile`の`option`を処理し、他のオプション名は無視する。
    ///
    /// `EvalFile`はパスを保存し、ネットを破棄する。読み取りは準備時に行う。
    /// 確保済みの置換表とhistory表は、確保した領域を残して内容を消す。
    /// `RuleSet`は値を[`Rules`]として解析し、`RulesFile`は最初の`=`より後をパスとしてここで1回だけ読む。
    /// 最初の有効な指定で対局状態を生成し、以後は次局の規則だけを更新する。受理時は置換表とhistory表を空にする。
    /// 不正なら`Error (invalid option value): <受信行>`を返す。
    fn handle_option(&mut self, line: &str, output: &mut dyn Write) -> io::Result<()> {
        let Some(remainder) = line.trim_start().strip_prefix("option ") else {
            return Ok(());
        };
        let Some((name, value)) = remainder.split_once('=') else {
            return Ok(());
        };
        if name == "EvalFile" {
            let searcher = self
                .searcher
                .as_mut()
                .ok_or_else(|| io::Error::other("searcher is busy"))?;
            return searcher
                .set_option(
                    "EvalFile",
                    SearchOptionValue::String(value.trim_end().to_owned()),
                )
                .map_err(io::Error::other);
        }
        let rules = match name {
            "RuleSet" => value.parse::<Rules>().ok(),
            "RulesFile" if value.is_empty() => None,
            "RulesFile" => rules_file::read(Path::new(value))
                .map(|(_, rules)| rules)
                .ok(),
            _ => return Ok(()),
        };
        let Some(rules) = rules else {
            return writeln!(output, "Error (invalid option value): {line}");
        };
        if let Some(engine) = &mut self.engine {
            engine.handle(EngineCommand::SetRules(rules));
        } else {
            self.engine = Some(Engine::new(rules));
        }
        self.searcher
            .as_mut()
            .expect("idle protocol must own its searcher")
            .clear();
        Ok(())
    }

    /// `memory MB`を1〜65,536 MiBとして受理し、置換表を確保または作り直す。
    ///
    /// 成功時はhistory表を空にする。
    /// 不正な値は`Error (invalid command): memory`、確保失敗は`Error (cannot allocate memory): <MB>`とする。
    /// このコマンドを受けていなければ、ネットの準備時に既定の256 MiBで確保する。
    fn handle_memory(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let Some(size_mb) = parse_memory(tokens) else {
            return writeln!(output, "Error (invalid command): memory");
        };
        let result = self
            .searcher
            .as_mut()
            .expect("idle protocol must own its searcher")
            .set_option("USI_Hash", SearchOptionValue::Spin(size_mb));
        if result.is_err() {
            return writeln!(output, "Error (cannot allocate memory): {size_mb}");
        }
        Ok(())
    }

    /// `cores N`を1〜256の探索ワーカー数として受理する。
    /// 変更時は置換表を空にし、確保済みのhistory表をその数で作り直す。
    /// 不正な値は`Error (invalid command): cores`で拒否する。
    fn handle_cores(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let Some(threads) = tokens.first().and_then(|value| parse_cores(value)) else {
            return writeln!(output, "Error (invalid command): cores");
        };
        let searcher = self
            .searcher
            .as_mut()
            .expect("idle protocol must own its searcher");
        if searcher.threads() != threads {
            if searcher
                .set_option("Threads", SearchOptionValue::Spin(threads.get()))
                .is_err()
            {
                return writeln!(output, "Error (invalid command): cores");
            }
            searcher.clear();
        }
        Ok(())
    }

    /// [`TimeControl`]の契約に従い、`time`または`otim`の1/100秒値をミリ秒へ正規化する。
    fn handle_centiseconds(
        &mut self,
        tokens: &[&str],
        engine_clock: bool,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let command = if engine_clock { "time" } else { "otim" };
        let Some(milliseconds) = tokens
            .first()
            .and_then(|value| value.parse::<u64>().ok())
            .and_then(|value| value.checked_mul(10))
        else {
            return writeln!(output, "Error (invalid command): {command}");
        };
        if engine_clock {
            self.time_control.engine_remaining_ms = Some(milliseconds);
        } else {
            self.time_control.opponent_remaining_ms = Some(milliseconds);
        }
        Ok(())
    }

    /// [`TimeControl`]の`level`文法に従い、エンジン側の残り時間と加算をミリ秒で更新する。
    fn handle_level(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let parsed = (|| {
            let moves = tokens.first()?.parse::<u64>().ok()?;
            let base = parse_level_base_milliseconds(tokens.get(1)?)?;
            let increment = parse_seconds_milliseconds(tokens.get(2)?)?;
            Some((moves, base, increment))
        })();
        let Some((_moves_per_control, base_ms, increment_ms)) = parsed else {
            return writeln!(output, "Error (invalid command): level");
        };
        self.time_control.level_base_ms = Some(base_ms);
        self.time_control.engine_remaining_ms = Some(base_ms);
        self.time_control.opponent_remaining_ms = None;
        self.time_control.increment_ms = increment_ms;
        Ok(())
    }

    /// [`TimeControl`]の`st`文法に従い、1手の固定時間をミリ秒で保持する。
    fn handle_st(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let Some(milliseconds) = tokens
            .first()
            .and_then(|value| parse_seconds_milliseconds(value))
            .filter(|&milliseconds| milliseconds != 0)
        else {
            return writeln!(output, "Error (invalid command): st");
        };
        self.time_control.movetime_ms = Some(milliseconds);
        Ok(())
    }

    /// [`SearchLimits::new`]と同じ1〜256の深さ上限を検査して保持する。
    fn handle_sd(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let Some(depth) = tokens
            .first()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|&depth| (1..=search::MAX_PLY).contains(&depth))
        else {
            return writeln!(output, "Error (invalid command): sd");
        };
        self.time_control.depth = Some(depth);
        Ok(())
    }
}

impl TimeControl {
    fn reset_for_new_game(&mut self) {
        self.engine_remaining_ms = self.level_base_ms;
        self.opponent_remaining_ms = None;
        self.depth = None;
    }

    /// 自分と相手の残り時間、加算、秒読み0、および[`Engine::ply`]から探索の時計を作る。
    ///
    /// 残り時間がなければ時計は作らず、保持した`st`と`sd`を併せて制限にする。
    /// 制限が1つもなければ`None`を返し、呼び出し側は`tellusererror search limits are not set`を出す。
    /// 時計があり、相手の残り時間も`st`による固定時間もなければ、探索を始める時点で
    /// [`SearchLimits::new`]が拒否する。
    /// `level`の初期持ち時間を相手の残り時間として補わない。
    /// `st`または`sd`だけを設定した場合でも、`time 0`を受けると[`ClockLimits::new`]が時計を拒否し、
    /// 呼び出し側は探索を開始せずに`tellusererror search clock must contain non-zero time`を出す。
    fn search_limits(&self, ply: u32) -> Result<Option<SearchLimits>, search::SearchError> {
        let clock = self
            .engine_remaining_ms
            .map(|remaining_ms| {
                ClockLimits::new(
                    remaining_ms,
                    self.increment_ms,
                    0,
                    self.opponent_remaining_ms,
                    ply,
                )
            })
            .transpose()?;
        if self.depth.is_none() && self.movetime_ms.is_none() && clock.is_none() {
            return Ok(None);
        }
        SearchLimits::new(self.depth, None, self.movetime_ms, clock).map(Some)
    }
}

impl Protocol for CecpProtocol {
    /// Runs a scripted CECP session sequentially, waiting for each search to finish before reading
    /// the next command line.
    fn run(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<()> {
        let mut active = None;
        let mut pending = VecDeque::new();
        let mut line = String::new();
        loop {
            let command = if active.is_none()
                && let Some(command) = pending.pop_front()
            {
                command
            } else {
                line.clear();
                if input.read_line(&mut line)? == 0 {
                    break;
                }
                let received = match line.strip_suffix('\n') {
                    Some(body) => body.strip_suffix('\r').unwrap_or(body),
                    None => &line,
                };
                received.to_owned()
            };

            if active.is_some() {
                self.handle_searching_line(&mut active, &mut pending, &command, output)?;
                self.poll_search(&mut active, output)?;
                continue;
            }

            match self.handle_idle_line(&command, output)? {
                LineAction::Continue => {}
                LineAction::Start(search) => {
                    active = Some(*search);
                    self.finish_search(&mut active, output, false)?;
                }
                LineAction::Quit => return Ok(()),
            }
        }
        self.discard_search(&mut active)
    }
}

/// 探索スレッドの終了を待ち、貸し出した探索器を回収する。
fn join_search(handle: SearchHandle) -> io::Result<Searcher> {
    handle
        .join()
        .map_err(|error| io::Error::other(error.to_string()))
}

/// 置換表の容量を1〜65,536 MiBに制限する。
fn parse_memory(tokens: &[&str]) -> Option<usize> {
    tokens
        .first()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|&size| (1..=MAX_MEMORY_MB).contains(&size))
}

/// 正の整数を解析する。受理する上限は探索器の設定で検査する。
fn parse_cores(value: &str) -> Option<NonZeroUsize> {
    value.parse::<usize>().ok().and_then(NonZeroUsize::new)
}

/// `level`の分または`分:秒`表記をミリ秒へ正規化する。
fn parse_level_base_milliseconds(input: &str) -> Option<u64> {
    let (minutes, seconds) = match input.split_once(':') {
        Some((minutes, seconds)) => {
            let minutes = minutes.parse::<u64>().ok()?;
            let seconds = seconds
                .parse::<u64>()
                .ok()
                .filter(|&seconds| seconds < 60)?;
            (minutes, seconds)
        }
        None => (input.parse::<u64>().ok()?, 0),
    };
    minutes
        .checked_mul(60)?
        .checked_add(seconds)?
        .checked_mul(1_000)
}

/// 非負の秒表記をミリ秒へ正規化し、小数第4位以下は切り捨てる。
fn parse_seconds_milliseconds(input: &str) -> Option<u64> {
    let (whole, fraction) = input.split_once('.').unwrap_or((input, ""));
    let whole_ms = whole.parse::<u64>().ok()?.checked_mul(1_000)?;
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut fraction_ms = 0_u64;
    let mut scale = 100_u64;
    for byte in fraction.bytes().take(3) {
        fraction_ms = fraction_ms.checked_add(u64::from(byte - b'0').checked_mul(scale)?)?;
        scale /= 10;
    }
    whole_ms.checked_add(fraction_ms)
}

/// `@@@@`へ割り当てる正準じっとを、移動元の内部密番号が最小の合法手から選ぶ。
///
/// 候補は`mid`なし、移動元と移動先が同じ、不成の手である。
/// 居喰いは駒を取って局面を変えるため含めない。
/// どの候補も同じ後続局面と反復キーを生むが、repetition:fourfold-drawの攻撃的着手の判定は動かした駒の到達升を見るため、
/// 代表の選び方が裁定に影響し得る。これは移動元と経由升を運ばないCECP表記に由来する、repetition:fourfold-draw対局の既知の制限である。
fn representative_jitto(engine: &Engine) -> Option<minase_core::Move> {
    engine
        .game()
        .legal_moves()
        .into_iter()
        .filter(|mv| mv.mid.is_none() && mv.to == mv.from && !mv.promote)
        .min_by_key(|mv| mv.from.dense_index())
}

/// `<符号> {<理由>}`の1行で確定した結果を出力する。
///
/// 先手勝ちは`1-0`、後手勝ちは`0-1`、引き分けは`1/2-1/2`とする。
/// 勝ちの理由は[`win_reason_text`]、引き分けは[`draw_reason_text`]で固定語へ写す。
/// 呼び出し側は`EngineReply::Accepted`の`newly_finished`がある場合だけ送信し、
/// 終局後の後続コマンドから結果を作り直さない。
fn write_result(output: &mut dyn Write, result: GameResult) -> io::Result<()> {
    let (code, reason) = match result {
        GameResult::Win { winner, reason } => {
            let code = match winner {
                Color::Black => "1-0",
                Color::White => "0-1",
            };
            (code, win_reason_text(reason))
        }
        GameResult::Draw { reason } => ("1/2-1/2", draw_reason_text(reason)),
    };
    writeln!(output, "{code} {{{reason}}}")
}

/// 勝利理由を結果行の固定語へ1対1に写す。
/// 王駒捕獲は`royal capture`、詰みは`checkmate`、合法手なしは`no legal moves`、
/// 反復は`repetition`、駒枯れは`piece exhaustion`、裸玉は`bare king`、投了は`resignation`である。
const fn win_reason_text(reason: WinReason) -> &'static str {
    match reason {
        WinReason::RoyalCapture => "royal capture",
        WinReason::Mate => "checkmate",
        WinReason::Stalemate => "no legal moves",
        WinReason::Repetition => "repetition",
        WinReason::PieceExhaustion => "piece exhaustion",
        WinReason::BareKing => "bare king",
        WinReason::Resignation => "resignation",
    }
}

/// 引き分け理由を結果行の固定語へ1対1に写す。
/// 反復は`repetition`、駒枯れは`piece exhaustion`、裸玉は`bare kings`、合意は`agreement`である。
const fn draw_reason_text(reason: DrawReason) -> &'static str {
    match reason {
        DrawReason::Repetition => "repetition",
        DrawReason::PieceExhaustion => "piece exhaustion",
        DrawReason::BareKing => "bare kings",
        DrawReason::Agreement => "agreement",
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::protocol::UsiProtocol;
    use minase_core::rules::RuleOption;
    use minase_core::{Game, Rules};

    /// chu-shogi.md第5条の初期配置に対応するSFEN盤面部（setboard・position共用）。
    const INITIAL_BOARD: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL";

    /// 先手玉d4・後手玉i9の2王局面。反復系台本の基底に使う。
    const KINGS: &str = "12/12/12/8k3/12/12/12/12/3K8/12/12/12";

    /// KINGSから開始局面へ戻る4手（同一局面の出現を1回増やす）。
    const KINGS_CYCLE: &str = "usermove d4d5\nusermove i9i8\nusermove d5d4\nusermove i8i9\n";

    /// 先手（White視点）が f6f9 で後手の最後の王駒を取れる局面。
    const ROYAL_BLACK_WINS: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11";

    /// 後手（CECPのBlack、内部White）が f6f4 で先手の最後の王駒を取れる局面。
    const ROYAL_WHITE_WINS: &str = "k11/12/12/12/12/12/5r6/12/5K6/12/12/12";

    /// 先手番で先手飛車f6の唯一の勝ち手（f6f5）が王駒捕獲になる局面。
    const ROOK_MATE: &str = "12/12/12/12/12/12/5R6/5k6/12/12/12/K11";

    /// 先手獅子e6が第1段階で後手歩兵d6を取りc6へ進める2段階移動局面。
    const LION_TWO_STAGE: &str = "11k/12/12/12/12/12/3pN7/12/12/12/12/K11";

    /// 先手獅子f6が隣接する後手歩兵g7を居喰いできる局面。
    const LION_IGUI: &str = "11k/12/12/12/12/6p5/5N6/12/12/12/12/K11";

    /// じっと可能なf5とe6の獅子のうち、f5だけがh3の歩兵を狙う（第31条repetition:fourfold-draw）。
    const LIONS_JITTO: &str = "11k/12/12/12/12/12/4N7/5N6/12/7p4/12/K11";

    /// じっと可能な駒が存在しない2王局面。
    const KINGS_ONLY: &str = "11k/12/12/12/12/12/12/12/12/12/12/K11";

    /// 先手歩兵e8が次の前進e9で敵陣（chu-shogi.md第18条）へ入る局面。
    const PAWN_PROMO: &str = "11k/12/12/12/4P7/12/12/12/12/12/12/K11";

    fn rules_from_options(codes: &[RuleOption]) -> Rules {
        let mut complete = codes.to_vec();
        if !complete.iter().any(|code| {
            matches!(
                code,
                RuleOption::LionCounterProtected
                    | RuleOption::LionCounterProtectedNonLion
                    | RuleOption::LionCounterUnconditionalNonLion
            )
        }) {
            complete.push(RuleOption::LionCounterProtected);
        }
        if !complete.iter().any(|code| {
            matches!(
                code,
                RuleOption::PromotionStandard
                    | RuleOption::PromotionOneMoveRecovery
                    | RuleOption::PromotionZoneWithEntryDelay
            )
        }) {
            complete.push(RuleOption::PromotionStandard);
        }
        if !complete.iter().any(|code| {
            matches!(
                code,
                RuleOption::ExhaustionStandard
                    | RuleOption::ExhaustionNone
                    | RuleOption::ExhaustionImmediateBareKing
            )
        }) {
            complete.push(RuleOption::ExhaustionStandard);
        }
        complete
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("+")
            .parse()
            .unwrap()
    }

    fn test_protocol() -> CecpProtocol {
        CecpProtocol::new()
    }

    const TEST_NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");

    fn configure_search(protocol: &mut CecpProtocol) {
        assert_eq!(
            run(protocol, &format!("option EvalFile={TEST_NETWORK}\n")),
            ""
        );
        protocol
            .searcher
            .as_mut()
            .unwrap()
            .set_option("USI_Hash", SearchOptionValue::Spin(1))
            .unwrap();
    }

    fn search_session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, codes);
        run(&mut protocol, input)
    }

    fn assert_unprepared(protocol: &CecpProtocol) {
        let searcher = protocol.searcher.as_ref().unwrap();
        assert!(searcher.network().is_none());
        assert!(searcher.transposition_table().is_none());
        assert!(!searcher.has_histories_for_test());
    }

    fn run(protocol: &mut CecpProtocol, input: &str) -> String {
        let mut input = Cursor::new(input.as_bytes());
        let mut output = Vec::new();
        protocol.run(&mut input, &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn new_without_ruleset_fails_with_typed_source() {
        use std::error::Error;
        for channel in [false, true] {
            let mut protocol = test_protocol();
            let mut output = Vec::new();
            let result = if channel {
                let (sender, receiver) = std::sync::mpsc::channel();
                sender.send(Ok("new".to_owned())).unwrap();
                drop(sender);
                protocol.run_channel(&receiver, &mut output)
            } else {
                protocol.run(&mut Cursor::new("new\n"), &mut output)
            };
            assert!(result.unwrap_err().source().unwrap().is::<RuleSetNotSet>());
            assert_eq!(
                String::from_utf8(output).unwrap(),
                "Error (required option RuleSet is not set): new\n"
            );
            assert_unprepared(&protocol);
        }
    }

    #[test]
    fn ruleset_rejections_keep_session_alive_except_new() {
        let mut protocol = test_protocol();
        for (input, command) in [
            ("go".to_owned(), "go"),
            (format!("setboard {INITIAL_BOARD} w"), "setboard"),
            ("setboard invalid".to_owned(), "setboard"),
            ("usermove g4g5".to_owned(), "usermove"),
            ("usermove invalid".to_owned(), "usermove"),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("{input}\nping 1\n")),
                format!("Error (required option RuleSet is not set): {command}\npong 1\n"),
                "{input}"
            );
        }
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "option RuleSet=JCSA\nsetboard {INITIAL_BOARD} w\nforce\nusermove g4g5\nping 7\n"
                )
            ),
            "pong 7\n"
        );
        assert_unprepared(&protocol);
        assert_eq!(run(&mut test_protocol(), "result 1-0\nquit\n"), "");
    }

    // 第19条と第33条: lishogiのlance-last-rank-rescueは香車にも最奥段での追加の成りを認める。
    #[test]
    fn article_33_ruleset_rejects_trailing_space_without_preparing_search() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "option RuleSet=hachu\r\n"), "");
        assert_eq!(
            run(&mut protocol, "option RuleSet=JCSA \r\n"),
            "Error (invalid option value): option RuleSet=JCSA \n"
        );
        assert_eq!(
            protocol.engine.as_ref().unwrap().pending_rules(),
            Rules::HACHU
        );
        let text = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
        assert_eq!(run(&mut protocol, &format!("option RuleSet={text}\n")), "");
        assert_eq!(
            protocol.engine.as_ref().unwrap().pending_rules(),
            Rules::JCSA
        );
        assert_unprepared(&protocol);
    }

    #[test]
    fn rules_file_sets_pending_rules_without_preparing_search() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let path = directory.path().join("custom  rules=1.txt");
        std::fs::write(&path, "JCSA\nexhaustion:none\n").unwrap();
        let mut protocol = test_protocol();

        assert_eq!(
            run(
                &mut protocol,
                &format!("option RulesFile={}\r\n", path.display())
            ),
            ""
        );
        assert_eq!(
            protocol
                .engine
                .as_ref()
                .unwrap()
                .pending_rules()
                .to_string(),
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none"
        );
        assert_unprepared(&protocol);
    }

    #[cfg(unix)]
    #[test]
    fn rules_file_path_keeps_trailing_whitespace_before_crlf() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let path = directory.path().join("rules \t\r");
        std::fs::write(&path, "JCSA\n").unwrap();
        let mut protocol = test_protocol();

        assert_eq!(
            run(
                &mut protocol,
                &format!("option RulesFile={}\r\n", path.display())
            ),
            ""
        );
        assert_eq!(
            protocol.engine.as_ref().unwrap().pending_rules(),
            Rules::JCSA
        );
        assert_unprepared(&protocol);
    }

    #[test]
    fn rules_file_rejections_echo_the_command_and_keep_pending_rules() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let valid = directory.path().join("valid.txt");
        let invalid = directory.path().join("invalid.txt");
        std::fs::write(&valid, "hachu\n").unwrap();
        std::fs::write(&invalid, "made-up\n").unwrap();
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "option RuleSet=JCSA\n"), "");
        assert_eq!(
            run(
                &mut protocol,
                &format!("option RulesFile={}\n", valid.display())
            ),
            ""
        );

        for line in [
            "option RulesFile=".to_owned(),
            format!("option RulesFile= {}", valid.display()),
            format!(
                "option RulesFile={}",
                directory.path().join("missing.txt").display()
            ),
            format!("option RulesFile={}", invalid.display()),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("{line}\r\n")),
                format!("Error (invalid option value): {line}\n")
            );
            assert_eq!(
                protocol.engine.as_ref().unwrap().pending_rules(),
                Rules::HACHU
            );
        }
        assert_unprepared(&protocol);
    }

    #[test]
    fn rejected_first_rules_file_leaves_rules_unset() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let path = directory.path().join("invalid.txt");
        std::fs::write(&path, "made-up\n").unwrap();
        let line = format!("option RulesFile={}", path.display());
        let mut protocol = test_protocol();

        assert_eq!(
            run(&mut protocol, &format!("{line}\n")),
            format!("Error (invalid option value): {line}\n")
        );
        assert!(protocol.engine.is_none());
        assert_unprepared(&protocol);
    }

    #[test]
    fn rules_file_and_ruleset_use_the_last_accepted_value_in_either_order() {
        let directory = crate::diagnostics::test_support::TempDir::new();
        let path = directory.path().join("rules.txt");
        std::fs::write(&path, "lishogi\n").unwrap();
        let file = format!("option RulesFile={}\n", path.display());
        let inline = "option RuleSet=JCSA\n";

        for (commands, rules) in [
            (format!("{inline}{file}"), Rules::LISHOGI),
            (format!("{file}{inline}"), Rules::JCSA),
        ] {
            let mut protocol = test_protocol();
            assert_eq!(run(&mut protocol, &commands), "");
            assert_eq!(protocol.engine.as_ref().unwrap().pending_rules(), rules);
            assert_unprepared(&protocol);
        }
    }

    #[test]
    fn article_33_first_ruleset_applies_lishogi_to_the_first_new() {
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        let board = "11k/4L7/9g2/12/12/12/12/12/12/12/12/K11";
        let output = run(
            &mut protocol,
            &format!(
                concat!(
                    "option RuleSet=lishogi\nnew\nforce\nsetboard {0} w\n",
                    "option RuleSet=JCSA\nusermove e11e12+\nping 1\n",
                    "new\nforce\nsetboard {0} w\nusermove e11e12+\nping 2\n",
                ),
                board
            ),
        );
        assert_eq!(output, "pong 1\nIllegal move: e11e12+\npong 2\n");
    }

    #[test]
    fn time_and_otim_are_stored_in_either_order_and_normalized() {
        // [`TimeControl`]の換算は出力に現れないため、内部時計を直接観測して係数10を検査する。
        for input in ["time 6000\notim 123\n", "otim 123\ntime 6000\n"] {
            let mut protocol = test_protocol();
            let rules = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
            let mut setup_output = Vec::new();
            protocol
                .run(
                    &mut Cursor::new(format!("option RuleSet={rules}\n")),
                    &mut setup_output,
                )
                .unwrap();
            assert!(setup_output.is_empty());
            let output = run(&mut protocol, input);

            assert!(output.is_empty());
            let clock = protocol
                .time_control
                .search_limits(37)
                .unwrap()
                .unwrap()
                .clock()
                .unwrap();
            assert_eq!(clock.remaining_ms(), 60_000);
            assert_eq!(clock.opponent_remaining_ms(), Some(1_230));
            assert_eq!(clock.ply(), 37);
        }
    }

    #[test]
    fn time_without_otim_is_rejected_by_search_limits() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "time 6000\n"), "");
        assert!(matches!(
            protocol.time_control.search_limits(0),
            Err(search::SearchError::MissingOpponentClock)
        ));
    }

    #[test]
    fn st_rejects_zero_milliseconds_without_overwriting_fixed_time() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "st 3.25\n"), "");
        for invalid in ["st 0\n", "st 0.0009\n"] {
            assert_eq!(run(&mut protocol, invalid), "Error (invalid command): st\n");
            assert_eq!(protocol.time_control.movetime_ms, Some(3_250), "{invalid}");
        }
    }

    #[test]
    fn new_game_restores_clocks_and_clears_depth_without_discarding_configuration() {
        for (settings, base, fixed, increment) in [
            ("level 40 5 2\n", Some(300_000), None, 2_000),
            ("st 3\n", None, Some(3_000), 0),
            ("", None, None, 0),
        ] {
            let mut protocol = test_protocol();
            assert_eq!(run(&mut protocol, settings), "");
            assert_eq!(run(&mut protocol, "sd 4\ntime 6000\notim 123\n"), "");
            protocol.time_control.reset_for_new_game();

            assert_eq!(protocol.time_control.depth, None, "{settings}");
            assert_eq!(
                protocol.time_control.opponent_remaining_ms, None,
                "{settings}"
            );
            assert_eq!(
                protocol.time_control.engine_remaining_ms, base,
                "{settings}"
            );
            assert_eq!(protocol.time_control.movetime_ms, fixed, "{settings}");
            assert_eq!(protocol.time_control.increment_ms, increment, "{settings}");
        }
    }

    #[test]
    fn new_and_level_clear_the_stored_opponent_time() {
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        let rules = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        let mut setup_output = Vec::new();
        protocol
            .run(
                &mut Cursor::new(format!("option RuleSet={rules}\n")),
                &mut setup_output,
            )
            .unwrap();
        assert!(setup_output.is_empty());
        let output = run(&mut protocol, "sd 4\ntime 6000\notim 123\nnew\n");

        assert!(output.is_empty());
        assert_eq!(protocol.time_control.engine_remaining_ms, None);
        assert_eq!(protocol.time_control.opponent_remaining_ms, None);
        assert_eq!(protocol.time_control.depth, None);

        let output = run(&mut protocol, "otim 456\nlevel 40 5 0\n");
        assert!(output.is_empty());
        assert_eq!(protocol.time_control.engine_remaining_ms, Some(300_000));
        assert_eq!(protocol.time_control.opponent_remaining_ms, None);
        assert!(matches!(
            protocol.time_control.search_limits(0),
            Err(search::SearchError::MissingOpponentClock)
        ));
    }

    fn run_queued(protocol: &mut CecpProtocol, input: &str) -> String {
        let (sender, receiver) = std::sync::mpsc::channel();
        for line in input.lines() {
            sender.send(Ok(line.to_owned())).unwrap();
        }
        drop(sender);
        let mut output = Vec::new();
        protocol.run_channel(&receiver, &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    fn session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = test_protocol();
        set_rules(&mut protocol, codes);
        run(&mut protocol, input)
    }

    fn set_rules(protocol: &mut CecpProtocol, codes: &[RuleOption]) {
        let rules = rules_from_options(codes).to_string();
        assert_eq!(run(protocol, &format!("option RuleSet={rules}\n")), "");
    }

    fn queued_session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, codes);
        run_queued(&mut protocol, input)
    }

    fn usi_session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = UsiProtocol::new();
        let rules = rules_from_options(codes).to_string();
        let mut setup_output = Vec::new();
        protocol
            .run(
                &mut Cursor::new(format!("setoption name RuleSet value {rules}\n")),
                &mut setup_output,
            )
            .unwrap();
        assert!(setup_output.is_empty());
        let mut input = Cursor::new(input.as_bytes());
        let mut output = Vec::new();
        protocol.run(&mut input, &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    fn move_lines(output: &str) -> Vec<&str> {
        output
            .lines()
            .filter(|line| line.starts_with("move "))
            .collect()
    }

    /// レグ分割されたmove行列を論理的なエンジン着手数へ数える（非最終レグは末尾コンマ）。
    fn logical_move_count(output: &str) -> usize {
        move_lines(output)
            .iter()
            .filter(|line| !line.ends_with(','))
            .count()
    }

    #[test]
    fn protover_declares_the_feature_set_with_done_last() {
        // [`CecpProtocol::write_features`]の宣言値を検査する。
        // 一般の宣言は集合として検査し、外部ネットの契約が指定する2オプションの順とdone=1の終端を検査する。
        let output = run(&mut test_protocol(), "xboard\nprotover 2\nquit\n");
        let lines: Vec<_> = output.lines().collect();

        assert!(lines.iter().all(|line| line.starts_with("feature ")));
        assert_eq!(*lines.last().unwrap(), "feature done=1");
        for expected in [
            "feature variants=\"chu\"",
            "feature setboard=1",
            "feature usermove=1",
            "feature ping=1",
            "feature colors=0",
            "feature sigint=0",
            "feature sigterm=0",
            "feature analyze=0",
            "feature time=1",
            "feature memory=1",
            "feature draw=0",
            "feature option=\"RuleSet -string \"",
            "feature option=\"EvalFile -file \"",
            "feature option=\"RulesFile -file \"",
            "feature smp=1",
        ] {
            assert!(lines.contains(&expected), "missing: {expected}");
        }
        assert!(lines.windows(2).any(|pair| pair
            == [
                "feature option=\"RuleSet -string \"",
                "feature option=\"EvalFile -file \"",
            ]));
        // 文字列値は二重引用符で囲む（[`CecpProtocol::write_features`]の契約）。
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("feature myname=\"minase ") && line.ends_with('"'))
        );
        // debug・highlight・san・reuseは宣言しない（[`CecpProtocol::write_features`]）。
        for absent in ["debug=", "highlight=", "san=", "reuse="] {
            assert!(!output.contains(absent), "unexpected: {absent}");
        }
    }

    #[test]
    fn cores_accepts_boundaries_and_rejects_invalid_values() {
        // [`CecpProtocol::handle_cores`]に従い、coresは1..=256だけを受理し、不正値は固定CECPエラーを
        // 返す。正当値は無応答である。
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "cores 256\n"), "");
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 256);
        assert_unprepared(&protocol);

        set_rules(&mut protocol, &[RuleOption::RepetitionFourfoldDraw]);
        assert_unprepared(&protocol);
        // 探索開始へ渡す値を受信後に観測し、設定の無視や丸めを検出する。
        for threads in [2, 1, 2] {
            assert_eq!(
                run(&mut protocol, &format!("cores {threads}\n")),
                "",
                "cores {threads}"
            );
            assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), threads);
        }
        for args in ["", "nope", "0", "257", "-1", "18446744073709551616"] {
            assert_eq!(
                run(&mut protocol, &format!("cores {args}\n")),
                "Error (invalid command): cores\n",
                "cores {args}"
            );
            assert_eq!(
                protocol.searcher.as_ref().unwrap().threads().get(),
                2,
                "cores {args}"
            );
            assert_unprepared(&protocol);
        }
    }

    #[test]
    fn explicit_memory_allocates_tt_before_new_without_allocating_history() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "memory 2\n"), "");
        let searcher = protocol.searcher.as_ref().unwrap();
        assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 2);
        assert!(searcher.network().is_none());
        assert!(!searcher.has_histories_for_test());
    }

    fn prepared_protocol(threads: usize) -> CecpProtocol {
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!("option RuleSet=JCSA\ncores {threads}\noption EvalFile={TEST_NETWORK}\n")
            ),
            ""
        );
        assert_unprepared(&protocol);
        assert_eq!(run(&mut protocol, "memory 1\nnew\nping 1\n"), "pong 1\n");
        protocol
    }

    #[test]
    fn new_allocates_configured_history_before_go() {
        let protocol = prepared_protocol(2);
        let searcher = protocol.searcher.as_ref().unwrap();
        assert!(searcher.network().is_some());
        crate::search::history_test_support::assert_initial_history_samples(
            searcher.histories_for_test(),
            2,
        );
    }

    #[test]
    fn changed_cecp_cores_clear_tt_and_rebuild_history() {
        use crate::search::history_test_support::{
            assert_initial_history_samples, seed_histories, seed_tt, tt_sample,
        };
        let mut protocol = prepared_protocol(1);
        let searcher = protocol.searcher.as_mut().unwrap();
        seed_histories(searcher.histories_mut_for_test());
        seed_tt(searcher);
        assert_eq!(run(&mut protocol, "cores 2\n"), "");
        let searcher = protocol.searcher.as_ref().unwrap();
        assert_eq!(searcher.threads().get(), 2);
        assert_initial_history_samples(searcher.histories_for_test(), 2);
        assert_eq!(tt_sample(searcher), None);
    }

    #[test]
    fn unchanged_and_rejected_cecp_cores_keep_history_and_tt() {
        use crate::search::history_test_support::{
            TT_SENTINEL, history_samples, seed_histories, seed_tt, tt_sample,
        };
        let mut protocol = prepared_protocol(2);
        let searcher = protocol.searcher.as_mut().unwrap();
        let before = seed_histories(searcher.histories_mut_for_test());
        seed_tt(searcher);
        for (command, response) in [
            ("cores 2\n", ""),
            ("cores 257\n", "Error (invalid command): cores\n"),
        ] {
            assert_eq!(run(&mut protocol, command), response, "{command}");
            let searcher = protocol.searcher.as_ref().unwrap();
            assert_eq!(searcher.threads().get(), 2);
            assert_eq!(history_samples(searcher.histories_for_test()), before);
            assert_eq!(tt_sample(searcher), Some(TT_SENTINEL));
        }
    }

    #[test]
    fn required_feature_rejections_terminate_the_session() {
        // モジュールdocのコマンド表: 必須feature（setboard・usermove・ping）の拒否は
        // tellusererrorを出して終了し、他の拒否は無視する。
        for feature in ["setboard", "usermove", "ping"] {
            let mut protocol = test_protocol();
            run(&mut protocol, "protover 2\n");
            assert_eq!(
                run(&mut protocol, &format!("rejected {feature}\nping 9\n")),
                format!("tellusererror minase requires the {feature} feature\n")
            );
            assert_unprepared(&protocol);
        }

        let mut protocol = test_protocol();
        run(&mut protocol, "protover 2\n");
        assert_eq!(
            run(
                &mut protocol,
                "rejected time\nrejected memory\nrejected debug\naccepted setboard\nping 1\n",
            ),
            "pong 1\n"
        );
        assert_unprepared(&protocol);
    }

    #[test]
    fn variant_accepts_only_exact_chu() {
        // モジュールdocのコマンド表: variantはchuだけを受理する。
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!("option RuleSet=JCSA\nsetboard {INITIAL_BOARD} w\nforce\n")
            ),
            ""
        );
        let before = protocol.engine().unwrap().game().position().clone();
        for (command, output) in [
            ("variant chu", ""),
            ("variant Chu", "Error (unsupported variant): Chu\n"),
            ("variant shogi", "Error (unsupported variant): shogi\n"),
            ("variant dai", "Error (unsupported variant): dai\n"),
            ("variant", "Error (unsupported variant): \n"),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("{command}\nping 3\n")),
                format!("{output}pong 3\n"),
                "{command}"
            );
            assert_eq!(protocol.engine().unwrap().game().position(), &before);
        }
        assert_eq!(run(&mut protocol, "force\nusermove g4g5\n"), "");
    }

    #[test]
    fn cecp_white_matches_the_usi_first_player() {
        // モジュールdocの色の読み替えと[`CecpProtocol::handle_setboard`]の契約を検査する。
        // 同一盤面をCECPのwとUSIのbで設定すると、先手の同じ着手が双方で受理される。
        assert_eq!(
            session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("setboard {INITIAL_BOARD} w\nusermove g4g5\n"),
            ),
            ""
        );
        assert_eq!(
            usi_session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("position sfen {INITIAL_BOARD} b - 1 moves 6i6h\n"),
            ),
            ""
        );

        // 逆の手番文字では同じ先手の着手が双方で拒否される。
        assert_eq!(
            session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("setboard {INITIAL_BOARD} b\nusermove g4g5\n"),
            ),
            "Illegal move: g4g5\n"
        );
        let output = usi_session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("position sfen {INITIAL_BOARD} w - 1 moves 6i6h\n"),
        );
        assert_eq!(output.lines().count(), 1);
        assert!(output.starts_with("info string error: "));
    }

    #[test]
    fn result_lines_take_the_white_viewpoint_and_appear_once() {
        // モジュールdocの色の読み替えと[`write_result`]の理由表、
        // [`CecpProtocol::handle_usermove`]の結果通知順を検査する。
        let output = session(
            &[
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionNone,
            ],
            &format!("setboard {ROYAL_BLACK_WINS} w\nusermove f6f9\nping 3\n"),
        );
        // usermoveでの終局はmove行なしのRESULT1回であり、後続コマンドで再生成されない。
        assert_eq!(output, "1-0 {royal capture}\npong 3\n");

        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {ROYAL_WHITE_WINS} b\nusermove f6f4\n"),
            ),
            "0-1 {royal capture}\n"
        );

        // repetition:fourfold-drawの4回目の同一局面は引き分け裁定でありIllegal moveではない（chu-shogi.md第31条repetition:fourfold-draw）。
        // force相当（起動直後）の棋譜再生中でも裁定は生きている。
        let cycles = KINGS_CYCLE.repeat(3);
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {KINGS} w\n{cycles}"),
            ),
            "1/2-1/2 {repetition}\n"
        );
    }

    #[test]
    fn usermove_legs_must_be_continuous() {
        // [`minase_core::notation::cecp::parse`]の契約: 受信はコンマ区切り単一文字列、第2レグの始点不一致は拒否。
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {LION_TWO_STAGE} w\nusermove e6d6,d6c6\nusermove l12k12\n"),
            ),
            "" // 2段階捕獲が受理され、後続の後手の着手も受理される
        );
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {LION_TWO_STAGE} w\nusermove e6d6,b6a6\n"),
            ),
            "Illegal move: e6d6,b6a6\n"
        );
        // 居喰い（chu-shogi.md第12条）は@@@@ではなく明示レグで送る。
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {LION_IGUI} w\nusermove f6g7,g7f6\nusermove l12k12\n"),
            ),
            ""
        );
    }

    #[test]
    fn article_9_18_26_promotion_suffixes_are_interpreted_on_the_final_leg_only() {
        // [`minase_core::notation::cecp::parse`]の契約: 成否の接尾辞は最終レグの末尾に限る。
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!(
                    "setboard {LION_TWO_STAGE} w\nusermove e6d6=,d6c6\nusermove e6d6+,d6c6\nusermove e6d6,d6c6=\nusermove l12k12\n"
                ),
            ),
            "Illegal move: e6d6=,d6c6\nIllegal move: e6d6+,d6c6\n"
        );

        // 成りの成立は、成駒（歩兵→金将の動き、chu-shogi.md第9条）の横移動の受理で観測する。
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!(
                    "setboard {PAWN_PROMO} w\nusermove e8e9+\nusermove l12k12\nusermove e9f9\n"
                ),
            ),
            ""
        );
        // 無印と=はどちらも不成であり、歩兵は横へ動けない。
        for unpromoted in ["e8e9", "e8e9="] {
            assert_eq!(
                session(
                    &[
                        RuleOption::RepetitionFourfoldDraw,
                        RuleOption::ExhaustionNone
                    ],
                    &format!(
                        "setboard {PAWN_PROMO} w\nusermove {unpromoted}\nusermove l12k12\nusermove e9f9\n"
                    ),
                ),
                "Illegal move: e9f9\n"
            );
        }
        // 成れない着手への+も拒否する（chu-shogi.md第26条）。
        assert_eq!(
            session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("setboard {INITIAL_BOARD} w\nforce\nusermove g4g5+\n")
            ),
            "Illegal move: g4g5+\n"
        );
    }

    #[test]
    fn article_12_31_at_at_plays_a_canonical_jitto_or_is_rejected() {
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "option RuleSet=lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none\nsetboard {LIONS_JITTO} w\n"
                )
            ),
            ""
        );
        let game = protocol.engine().unwrap().game();
        use minase_core::test_util::sq;
        let moves = game.legal_moves();
        let jitto_at = |square| {
            moves
                .iter()
                .copied()
                .find(|mv| mv.from == square && mv.from == mv.to && mv.mid.is_none())
                .unwrap()
        };
        let low = jitto_at(sq(5, 4));
        let high = jitto_at(sq(4, 5));
        for (mv, expected) in [(low, 1), (high, 0)] {
            let mut game = game.clone();
            game.play(mv).unwrap();
            assert_eq!(game.consecutive_attacking_moves(), Some([expected, 0]));
        }
        assert_eq!(run(&mut protocol, "usermove @@@@\n"), "");
        assert_eq!(
            protocol
                .engine()
                .unwrap()
                .game()
                .consecutive_attacking_moves(),
            Some([1, 0])
        );
        assert_eq!(run(&mut protocol, "usermove l12k12\n"), "");
        // じっと可能な駒がない局面では拒否する。
        assert_eq!(
            session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("setboard {KINGS_ONLY} w\nusermove @@@@\n"),
            ),
            "Illegal move: @@@@\n"
        );
    }

    #[test]
    fn engine_moves_are_emitted_as_move_lines_with_a_legal_payload() {
        // [`CecpProtocol::apply_engine_move`]と[`minase_core::notation::cecp::legs`]の契約を検査する。
        // 探索の具体的な着手は評価依存のため固定せず、レグ連結をparseへ往復して合法手集合への所属だけを検証する。
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("sd 1\nsetboard {INITIAL_BOARD} w\ngo\n"),
        );
        assert_single_legal_move(&output, &Game::new(Rules::JCSA));
    }

    fn assert_single_legal_move(output: &str, game: &Game) -> String {
        let lines = move_lines(output);
        assert_eq!(output.lines().count(), lines.len(), "{output}");
        let payload: String = lines
            .iter()
            .map(|line| line.strip_prefix("move ").unwrap())
            .collect();
        assert_eq!(logical_move_count(output), 1, "{output}");
        let legal = game.legal_moves();
        let is_legal = if payload == "@@@@" {
            legal
                .iter()
                .any(|mv| mv.mid.is_none() && mv.to == mv.from && !mv.promote)
        } else {
            cecp::parse(game.position(), &payload).is_ok_and(|mv| legal.contains(&mv))
        };
        assert!(is_legal, "illegal engine move: {payload}");
        payload
    }

    #[test]
    fn article_27_31_illegal_moves_use_the_two_canonical_forms() {
        // [`CecpProtocol::handle_usermove`]の拒否形式: Movementは省略形、Repetitionは注記付き
        // である。chu-shogi.md第27条第4項により、repetition:forbid-anyの禁止手は不合法な着手として扱う。
        let output = session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("setboard {INITIAL_BOARD} w\nforce\nusermove a1b1\nusermove g4g5\n"),
        );
        // 拒否後も同じ局面で別の合法手が受理される（状態不変）。
        assert_eq!(output, "Illegal move: a1b1\n");

        let output = session(
            &[RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone],
            &format!(
                "setboard {KINGS} w\nusermove d4d5\nusermove i9i8\nusermove d5d4\nusermove i8i9\nusermove i8i7\n"
            ),
        );
        // 既出局面を再現する4手目だけが拒否され、続く別の合法手i8i7は受理される。
        assert_eq!(output, "Illegal move (repetition): i8i9\n");
    }

    #[test]
    fn usermove_triggers_exactly_one_automatic_reply() {
        // [`PlayMode`]とモジュールdocのコマンド表: usermove後、¬force∧継続中∧手番=担当なら探索する。
        // [`CecpProtocol::handle_new`]の契約: newは初期局面でInGameへ入り、エンジンは着手を自発しない。
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "new\nsd 1\nping 1\nusermove g4g5\n",
        );
        let (after_new, reply) = output.split_once('\n').unwrap_or((&output, ""));
        assert_eq!(after_new, "pong 1");

        let mut game = Game::new(Rules::JCSA);
        game.play(cecp::parse(game.position(), "g4g5").unwrap())
            .unwrap();
        assert_single_legal_move(reply, &game);
    }

    #[test]
    fn force_applies_both_sides_without_replies() {
        // [`PlayMode`]とモジュールdocのコマンド表: forceは着手を出さずusermoveを両陣営分適用する。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, &[RuleOption::RepetitionFourfoldDraw]);
        assert_eq!(
            run(
                &mut protocol,
                "new\nsd 1\nforce\nusermove g4g5\nusermove g9g8\n"
            ),
            ""
        );
        let mut expected = Game::new(Rules::JCSA);
        for text in ["g4g5", "g9g8"] {
            expected
                .play(cecp::parse(expected.position(), text).unwrap())
                .unwrap();
        }
        assert_eq!(
            protocol.engine().unwrap().game().position(),
            expected.position()
        );
    }

    #[test]
    fn go_adopts_the_current_side_and_rejects_out_of_game_states() {
        // [`PlayMode`]とモジュールdocのコマンド表: goは継続中に限りforceを解除し現在手番を担当して探索する。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, &[RuleOption::RepetitionFourfoldDraw]);
        let output = run(
            &mut protocol,
            &format!("sd 1\nsetboard {INITIAL_BOARD} w\nforce\nusermove g4g5\ngo\n"),
        );
        let mut game = Game::new(Rules::JCSA);
        game.play(cecp::parse(game.position(), "g4g5").unwrap())
            .unwrap();
        // 後手の初期配置ではじっとがないので、応手を座標表記として再生する。
        let engine_move = assert_single_legal_move(&output, &game);
        game.play(cecp::parse(game.position(), &engine_move).unwrap())
            .unwrap();

        let player_move = game
            .legal_moves()
            .into_iter()
            .find(|mv| mv.mid.is_none() && mv.from != mv.to)
            .expect("先手に通常の合法手がある");
        let player_move_text = cecp::legs(player_move).concat();
        game.play(player_move).unwrap();
        let reply = run(&mut protocol, &format!("usermove {player_move_text}\n"));
        assert_single_legal_move(&reply, &game);

        let output = session(&[RuleOption::RepetitionFourfoldDraw], "sd 1\ngo\n");
        assert_eq!(output, "Error (command not legal now): go\n");
        // Finished後のgo拒否はarticle_21_an_engine_finishing_move_emits_move_then_result_onceが検証する。
    }

    #[test]
    fn go_without_search_limits_is_a_tellusererror() {
        // [`TimeControl::search_limits`]の契約: 探索制限のないgoは暗黙の既定値でフォールバック
        // せずtellusererrorを返す（暗黙フォールバックは禁止）。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        let rules = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        let mut setup_output = Vec::new();
        protocol
            .run(
                &mut Cursor::new(format!("option RuleSet={rules}\n")),
                &mut setup_output,
            )
            .unwrap();
        assert!(setup_output.is_empty());

        let output = run(&mut protocol, &format!("setboard {INITIAL_BOARD} w\ngo\n"));
        assert_eq!(output, "tellusererror search limits are not set\n");
    }

    #[test]
    fn article_21_an_engine_finishing_move_emits_move_then_result_once() {
        // [`CecpProtocol::apply_engine_move`]の契約: ApplyMove→move行→newly_finished時のみRESULT1回。
        // RESULT後のgoは拒否される。
        let output = search_session(
            &[
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionNone,
            ],
            &format!("sd 1\nsetboard {ROOK_MATE} w\ngo\nping 5\ngo\n"),
        );
        assert_eq!(logical_move_count(&output), 1);
        assert_eq!(
            output,
            "move f6f5\n1-0 {royal capture}\npong 5\nError (command not legal now): go\n"
        );
    }

    #[test]
    fn result_is_accepted_as_the_external_verdict() {
        // [`PlayMode`]とモジュールdocのコマンド表: resultは外部要因を含む確定通知であり、エンジンは異議を唱えず
        // AwaitingStartへ戻る。
        let mut protocol = test_protocol();
        let rules = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        let mut setup_output = Vec::new();
        protocol
            .run(
                &mut Cursor::new(format!("option RuleSet={rules}\n")),
                &mut setup_output,
            )
            .unwrap();
        assert!(setup_output.is_empty());

        let output = run(
            &mut protocol,
            &format!(
                "setboard {INITIAL_BOARD} w\nforce\nusermove g4g5\nresult 1-0 {{time forfeit}}\nusermove g9g8\n"
            ),
        );
        assert_eq!(output, "Error (command not legal now): usermove g9g8\n");

        // setboardで次局を開始できる。
        assert_eq!(
            run(
                &mut protocol,
                &format!("setboard {INITIAL_BOARD} w\nforce\nusermove g4g5\n")
            ),
            ""
        );
    }

    #[test]
    fn stop_class_commands_discard_the_running_search() {
        // [`CecpProtocol::handle_searching_line`]の契約: 探索中のforce・result・new・quitは停止・破棄で、遅延した
        // move行が漏れない。
        assert_eq!(
            queued_session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!(
                    "sd 256\nsetboard {INITIAL_BOARD} w\ngo\nresult 1-0 {{external}}\nusermove g4g5\nping 1\n"
                )
            ),
            "Error (command not legal now): usermove g4g5\npong 1\n"
        );
        assert_eq!(
            queued_session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("sd 256\nsetboard {INITIAL_BOARD} w\ngo\nquit\nping 2\n")
            ),
            ""
        );
        assert_eq!(
            queued_session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!(
                    "sd 256\nsetboard {INITIAL_BOARD} w\ngo\nforce\nusermove g4g5\nusermove g9g8\n"
                ),
            ),
            ""
        );

        // g4g5は開始局面では合法だが、探索を始めた2王局面にはg4の駒がない。
        assert_eq!(
            queued_session(
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone
                ],
                &format!("sd 256\nsetboard {KINGS} w\ngo\nnew\nforce\nusermove g4g5\nping 3\n")
            ),
            "pong 3\n"
        );
    }

    #[test]
    fn move_now_and_queued_commands_complete_in_order() {
        // [`CecpProtocol::handle_searching_line`]の停止とpingの順序、および探索中のcoresを次の探索に適用する契約を検査する。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, &[RuleOption::RepetitionFourfoldDraw]);
        assert_eq!(run(&mut protocol, "?\nping 42\n"), "pong 42\n");
        assert_eq!(run(&mut protocol, "cores 1\n"), "");
        let output = run_queued(
            &mut protocol,
            &format!(
                "sd 256\nsetboard {INITIAL_BOARD} w\ngo\ncores 2\nping 7\n?\nsd 1\nsetboard {INITIAL_BOARD} w\ngo\n"
            ),
        );
        let sections = output.split_once("pong 7\n");
        assert!(sections.is_some(), "ping 7への応答がない: {output}");
        let (before_pong, after_pong) = sections.unwrap();
        let initial = Game::new(Rules::JCSA);
        assert_single_legal_move(before_pong, &initial);
        assert_single_legal_move(after_pong, &initial);
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 2);
    }

    #[test]
    fn time_commands_are_accepted_and_normalized_to_milliseconds() {
        // [`TimeControl`]の単位: time/otimは1/100秒、levelは分・分:秒・加算秒、
        // stは秒、sdは深さで、正規化先はミリ秒のSearchLimits。
        let mut protocol = test_protocol();
        let read_limits =
            |protocol: &CecpProtocol| protocol.time_control.search_limits(0).unwrap().unwrap();
        for (commands, remaining, increment, fixed, depth) in [
            ("level 40 5 0\notim 123\nst 5\nsd 3\n", 300_000, 0, 5_000, 3),
            ("level 0 0:30 1\notim 123\n", 30_000, 1_000, 5_000, 3),
            (
                "level 40 5:30 2.5\notim 123\nst 3.25\n",
                330_000,
                2_500,
                3_250,
                3,
            ),
            (
                "level 40 5:30 3.2109\notim 123\nst 4.3219\nsd 1\n",
                330_000,
                3_210,
                4_321,
                1,
            ),
            ("sd 256\n", 330_000, 3_210, 4_321, 256),
        ] {
            assert_eq!(run(&mut protocol, commands), "", "{commands:?}");
            let limits = read_limits(&protocol);
            assert_eq!(limits.depth(), Some(depth), "{commands:?}");
            assert_eq!(limits.movetime_ms(), Some(fixed), "{commands:?}");
            assert_eq!(
                limits.clock(),
                Some(ClockLimits::new(remaining, increment, 0, Some(1230), 0).unwrap()),
                "{commands:?}"
            );
        }
        let before = read_limits(&protocol);
        for (command, args) in [
            ("level", "40 5:60 0"),
            ("level", "40 5:30"),
            ("level", "40 18446744073709551615 1"),
            ("level", "40 5 0.5x"),
            ("sd", "0"),
            ("sd", "257"),
            ("sd", ""),
            ("st", "18446744073709551615"),
            ("st", ""),
            ("st", "1.5x"),
            ("time", ""),
            ("time", "-1"),
            ("time", "18446744073709551615"),
            ("otim", "18446744073709551615"),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("{command} {args}\n")),
                format!("Error (invalid command): {command}\n"),
                "{command} {args}"
            );
            assert_eq!(read_limits(&protocol), before, "{command} {args}");
        }
    }

    fn memory_capacity_mib(protocol: &CecpProtocol) -> usize {
        protocol
            .searcher
            .as_ref()
            .unwrap()
            .transposition_table()
            .unwrap()
            .capacity_mib()
    }

    #[test]
    fn memory_parses_only_sizes_from_one_through_65536() {
        assert_eq!(parse_memory(&["1"]), Some(1));
        assert_eq!(parse_memory(&["65536"]), Some(65_536));
        assert_eq!(parse_memory(&[]), None);
        for value in [
            "0",
            "65537",
            &usize::MAX.to_string(),
            "99999999999999999999",
            "nope",
        ] {
            assert_eq!(parse_memory(&[value]), None, "{value}");
        }
    }

    #[test]
    fn memory_rejects_invalid_values_without_changing_capacity() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "memory 2\n"), "");
        assert_eq!(memory_capacity_mib(&protocol), 2);

        assert_eq!(
            run(&mut protocol, "memory 0\nping 1\n"),
            "Error (invalid command): memory\npong 1\n",
        );
        assert_eq!(memory_capacity_mib(&protocol), 2);
        let searcher = protocol.searcher.as_ref().unwrap();
        assert!(searcher.network().is_none());
        assert!(!searcher.has_histories_for_test());

        assert_eq!(run(&mut protocol, "memory 1\nping 2\n"), "pong 2\n");
        assert_eq!(memory_capacity_mib(&protocol), 1);
    }

    #[test]
    fn oversized_memory_is_rejected_and_the_session_continues() {
        // 極大の外部設定値を拒否した後も、同じセッションで容量を変更して探索できる。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        set_rules(&mut protocol, &[RuleOption::RepetitionFourfoldDraw]);
        assert_eq!(
            run(&mut protocol, &format!("memory {}\nping 1\n", usize::MAX)),
            "Error (invalid command): memory\npong 1\n"
        );
        assert_eq!(memory_capacity_mib(&protocol), 1);

        assert_eq!(run(&mut protocol, "memory 2\n"), "");
        assert_eq!(memory_capacity_mib(&protocol), 2);
        let output = run(
            &mut protocol,
            &format!("sd 1\nsetboard {INITIAL_BOARD} w\ngo\n"),
        );
        assert_single_legal_move(&output, &Game::new(Rules::JCSA));
    }

    #[test]
    fn setboard_takes_two_fields_ignores_extras_and_fails_atomically() {
        // [`CecpProtocol::handle_setboard`]の契約: 2欄必須・3欄目以降は無視・解析失敗はtellusererror
        // Illegal positionで状態不変。
        let output = session(
            &[
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionNone,
            ],
            &format!(
                concat!(
                    "setboard {} w\nforce\n",
                    "setboard 13/12/12/12/12/12/12/12/12/12/12/12 w\n", // 壊れた盤面部
                    "usermove g4g5\n",       // 直前の初期局面が保持されている
                    "setboard {} w - 0 1\n", // 余剰欄は無視して現局を置換
                    "usermove d4e5\n",       // 新局面基準の合法判定（初期局面では不合法な手）
                    "setboard {} x\n",       // 不正な手番文字
                    "usermove i9i8\n",       // 失敗後も置換されていない（後手番のまま）
                    "setboard {}\n",         // 手番欄の欠如
                    "usermove e5e6\n",       // 欠落での拒否後も先手玉はe5にいる
                    "ping 4\n",
                ),
                INITIAL_BOARD, KINGS, KINGS, KINGS
            ),
        );

        assert_eq!(
            output,
            concat!(
                "tellusererror Illegal position\n",
                "tellusererror Illegal position\n",
                "tellusererror Illegal position\n",
                "pong 4\n",
            )
        );
    }

    #[test]
    fn article_31_33_ruleset_option_latches_until_new_and_rejects_invalid_values() {
        // [`CecpProtocol::handle_option`]の契約: option NAME=VALUEで検証し、正当ならpendingのみ更新、不正なら
        // Error (invalid option value): <受信行>。commitはnew。
        let mut protocol = test_protocol();
        configure_search(&mut protocol);
        let rules = rules_from_options(&[
            RuleOption::RepetitionFourfoldDraw,
            RuleOption::ExhaustionNone,
        ])
        .to_string();
        let mut setup_output = Vec::new();
        protocol
            .run(
                &mut Cursor::new(format!("option RuleSet={rules}\n")),
                &mut setup_output,
            )
            .unwrap();
        assert!(setup_output.is_empty());
        let cycle = KINGS_CYCLE;
        let output = run(
            &mut protocol,
            &format!(
                concat!(
                    "setboard {} w\n",
                    "{}", // repetition:fourfold-drawでは2回目の同一局面は合法
                    "option RuleSet=lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:none\n",
                    "{}", // 変更は対局中に反映されない（3回目の出現も合法のまま）
                    "option RuleSet=XX9\n",
                    "option RuleSet=lion-counter:unconditional-non-lion+royal-capture-only\n", // 反復規則欠如も受信時に拒否
                    "new\nforce\n",
                    "setboard {} w\n",
                    "usermove d4d5\nusermove i9i8\nusermove d5d4\n",
                    "usermove i8i9\n", // repetition:forbid-anyがcommit済みなら反復禁止手になる
                ),
                KINGS, cycle, cycle, KINGS
            ),
        );

        assert_eq!(
            output,
            concat!(
                "Error (invalid option value): option RuleSet=XX9\n",
                "Error (invalid option value): option RuleSet=lion-counter:unconditional-non-lion+royal-capture-only\n",
                "Illegal move (repetition): i8i9\n",
            )
        );
    }

    // モジュールdocのコマンド表: 無視、未対応、未知コマンド、quitの応答。
    #[test]
    fn commands_return_the_documented_response() {
        for (input, expected) in [
            (
                "ping a\neasy\nhard\npost\nnopost\nrandom\ncomputer\nname foo\nhint\ndraw\nping b\n",
                "pong a\npong b\n",
            ),
            (
                "undo\nremove\nanalyze\nping 1\n",
                "Error (command not supported): undo\nError (command not supported): remove\nError (command not supported): analyze\npong 1\n",
            ),
            (
                "foobar baz qux\nping 2\n",
                "Error (unknown command): foobar\npong 2\n",
            ),
            ("xboard\nquit\nping 1\n", ""),
        ] {
            let mut protocol = test_protocol();
            assert_eq!(run(&mut protocol, input), expected, "input={input:?}");
            assert_unprepared(&protocol);
        }
    }

    #[test]
    fn result_reason_table_matches_the_documented_mapping() {
        // [`write_result`]と[`draw_reason_text`]の固定語に従い、
        // 裸玉の引き分けはbare kingsと表す。
        let wins = [
            (WinReason::RoyalCapture, "royal capture"),
            (WinReason::Mate, "checkmate"),
            (WinReason::Stalemate, "no legal moves"),
            (WinReason::Repetition, "repetition"),
            (WinReason::PieceExhaustion, "piece exhaustion"),
            (WinReason::BareKing, "bare king"),
            (WinReason::Resignation, "resignation"),
        ];
        for (reason, text) in wins {
            assert_eq!(win_reason_text(reason), text);
        }
        let draws = [
            (DrawReason::Repetition, "repetition"),
            (DrawReason::PieceExhaustion, "piece exhaustion"),
            (DrawReason::BareKing, "bare kings"),
            (DrawReason::Agreement, "agreement"),
        ];
        for (reason, text) in draws {
            assert_eq!(draw_reason_text(reason), text);
        }
    }
}
