//! Universal Shogi Interface (USI) protocol adapter for chu shogi.
//!
//! Commands received while idle are classified by their first whitespace-separated token (blank
//! lines are ignored):
//!
//! | Command | Response and behavior |
//! | --- | --- |
//! | `usi` | Emits engine identification (`id name`, `id author`), supported options, and `usiok`. |
//! | `isready` | Verifies `RuleSet`, prepares the searcher, reports the full-file SHA-256 of the loaded evaluation network as `info string network_sha256 <hex>` when applicable, and replies `readyok`. Missing rules, missing network, or preparation failures emit an error and end the session. |
//! | `setoption name EvalFile value <path>` | Selects the NNUE (Efficiently Updatable Neural Network) file for alpha-beta search. Even when given the same path, it discards the loaded network and search tables and reloads on the next `isready`. |
//! | `setoption name RulesFile value <path>` | Reads a rules file and sets its rules for the next game. Available with `native` in non-local sessions; path words are joined with single spaces as for `EvalFile`. |
//! | `setoption name NnCpPerLogit value <scale>` | Sets the centipawn-per-logit win-rate scale for MCTS (Monte Carlo Tree Search); `isready` verifies that it is finite and positive. |
//! | `setoption` | Validates and applies supported USI options (`RuleSet`, `USI_Variant`, `USI_Hash`, `Threads`, `ResignValue`, `ByoyomiMargin`, `DrawValueBlack`, `DrawValueWhite`, `MultiPV`, and searcher-specific options). |
//! | `usinewgame` | Dispatches [`EngineCommand::NewGame`]. |
//! | `position` | Synchronizes the board from `startpos` (the standard chu shogi initial position) or an extended SFEN (Shogi Forsyth-Edwards Notation) string plus optional moves. |
//! | `gameover` | Dispatches [`EngineCommand::EndGame`]. |
//! | `moves`, `state` | Custom read-only queries printing legal moves or the current game state. |
//! | `d`, `eval`, `tt` | Diagnostic commands displaying the board, static evaluation breakdown, or transposition table summary. |
//! | `perft <depth> [divide]` | (`native` feature, non-local sessions) Counts move paths under the active move rules, emitting `info string` lines terminated by `end`. |
//! | `bench` | (`native` feature, non-local sessions) Benchmarks the active search mode on fixed positions. Alpha-beta requires `isready` network preparation and accepts `[depth <N>] [threads <N>] [repetitions <N>]`; MCTS accepts `[nodes <N>] [batch <N>]` and runs PV-MCTS (Policy-Value Monte Carlo Tree Search) with a hash evaluator. |
//! | `nn-fixture out <path>` | (`native` feature, non-local sessions) Writes a 288-position JSON Lines fixture without requiring rules or network preparation, then prints a summary and `end`. |
//! | `nn-eval out <path>` | (`native` feature, non-local sessions) Evaluates the 288 fixture positions with the prepared MCTS evaluator, writes JSON output, and prints elapsed time and `end`. |
//! | `random-play [games <N>] [seed <S>] [game <K>] [max-ply <N>] [verify-all] [verbose]` | (`native` feature, non-local sessions) Runs independent random playouts under the last accepted rules and prints results followed by `end`. |
//! | `go mate <ms>\|infinite [nodes <N>]` | Starts a check-only mate search, returning [`IdleAction::StartMate`] when driven directly. The optional visit budget may precede the `mate` pair. |
//! | Any other `go` | Parses time controls and limits and starts a search (returning [`IdleAction::Start`] when driven directly). |
//! | `quit` | Terminates the session without output. |
//! | `debug`, `register`, `stop` | Ignored while idle without output. |
//! | `ponderhit` | Emits `info string error: ponderhit requires an active ponder search`. |
//! | Anything else | Emits `info string error: unknown command <first token>`. |
//!
//! Until rules have been set through `RuleSet` or `RulesFile`, `usinewgame`, `position`, `go`
//! (including `go mate`), `gameover`, `moves`, `state`, `d`, `eval`, `tt`, `perft`, and
//! `random-play` emit `info string error: required option RuleSet is not set` before
//! command-specific validation while keeping the session open. The first valid setting constructs
//! the [`Engine`] and initializes both active and pending rules. Later successful settings through
//! either option replace the pending rules. Game-independent options can be set before the rules.
//!
//! Command rejections emit a single `info string error: <message>` line without mutating game or
//! option state, except that a rejected `position` clears the synchronized-position state. Because
//! USI defines no standard unsolicited game-over adjudication message, the adapter never emits
//! spontaneous adjudication lines and does not apply searched moves to its internal [`Engine`].
//!
//! `go mate` checks for `RuleSet`, an active game and synchronized position, valid arguments,
//! and completed `isready` preparation, in that order. Both numeric limits must be positive
//! integers. Only the `mate` and optional `nodes` pairs are accepted. Changing evaluation
//! settings in a way that invalidates preparation requires another `isready`.
//!
//! A mate search starts from the complete current position, including lion-capture restrictions
//! and deferred promotion rights. It uses neither the earlier moves supplied by `position` nor
//! the repetition rule in `RuleSet`. If either side returns to the starting position or another
//! position already seen on the searched line, that line ends as the attacker's failure.
//! Replay a returned line from the complete starting position without earlier game history.
//!
//! Accepting a mate request releases the alpha-beta transposition table, discarding its contents
//! but retaining the evaluation and histories. `tt` reports that the table is unallocated until
//! it is recreated, for example by the next ordinary `go`. The MCTS tree is unaffected.
//!
//! A completed request emits `info string mate-stats`, then any `info string mate-shortest`
//! and `info string mate-note` and `info string mate-notes` lines, then `checkmate`.
//! A verified mate returns the move sequence. A verified no-mate result returns `nomate` after
//! explaining the check-only restriction: the attacker may only give check or capture all
//! remaining defending royals.
//! Unverified results and unsupported positions return `timeout` with a reason in the
//! statistics line. The visit budget applies to search and verification combined.
//!
//! # MultiPV
//!
//! `MultiPV` accepts values from `1` through `35,856` and snapshots the active value when `go` is
//! received. When `MultiPV` is 2 or greater, each `info depth` line includes a 1-based `multipv`
//! rank; at the default value `1`, `multipv` is omitted. Both alpha-beta search and PV-MCTS output
//! `min(MultiPV, root legal moves)` lines. In PV-MCTS, `depth` is the principal-variation length
//! and may vary across lines, and unvisited secondary edges omit score fields. Alpha-beta depth 0
//! outputs only the first candidate move.
//!
//! # Commands During Search
//!
//! During ordinary search, `stop` requests `bestmove`, and `ponderhit` releases an active or
//! completed ponder search. During mate search, `stop` requests `checkmate`, `ponderhit` is
//! rejected, and a natural completion is reported immediately, even for `go mate infinite`.
//! During either search, `gameover` and `quit` cancel the search without reporting its result
//! and are queued until the search has been reclaimed. A second `go` is rejected with
//! `info string error: go is already running`. All other commands are deferred in arrival order.
//!
//! On input closure, ordinary finite searches and mate searches with a time or visit limit
//! run to completion. Ordinary `go infinite` and `go ponder` searches are discarded. A
//! `go mate infinite` without a visit limit is discarded only if it is still running after
//! checking for completion.

// 診断のコマンドと未知コマンドの扱いの理由は docs/adr/show-position-evaluation-and-tt-as-usi-commands.md にある。
// position startpos が中将棋の初期局面を指す接続の根拠は docs/research/usi-lishogi.md の「lishogi-botブリッジ」にある。
// USI に終局裁定の標準手段がなく自発的な裁定通知を出さない理由は docs/adr/keep-searched-moves-out-of-the-usi-game.md にある。
// 将棋所は先読み中に相手が投了すると stop なしで gameover を送るが、対局待ちへ移る通知なので着手を返さない。

mod channel;
#[cfg(feature = "native")]
mod diagnostics;
pub mod local;
mod mate;

pub use mate::{MateRequest, MateSearchError};

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Write};
#[cfg(feature = "tuning")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::eval::nnue;
use crate::search::{
    self, ClockLimits, PvLine, SearchError, SearchEvent, SearchLimits, SearchOptionKind,
    SearchOptionValue, SearchSnapshot, Searcher, StopReason, TranspositionTable,
};
use minase_core::game::{DrawReason, Game, GameResult, GameStatus, WinReason};
use minase_core::mv::Move;
use minase_core::notation::sfen::{
    SetupPosition, parse_extended_sfen, square_to_text, to_extended_sfen, to_sfen,
};
use minase_core::notation::usi;
use minase_core::piece::{Color, PieceCode, PieceKind};
use minase_core::position::Position;
use minase_core::{MoveGenerator, Rules, Square};

use super::RuleSetNotSet;
use super::engine::{Engine, EngineCommand, EngineLifecycle, EngineReply, RejectReason};

/// 投了閾値の既定値20,000 cp。判定は[`UsiProtocol::should_resign`]に従う。
/// 通常の評価値がほとんど6,000 cpを超えないことを踏まえ、詰まされる読みを対象にする。
/// 理由は`docs/adr/decide-resignation-in-the-usi-layer.md`にある。
const DEFAULT_RESIGN_VALUE: i32 = 20_000;
const MAX_BYOYOMI_MARGIN_MS: u64 = 60_000;

/// プロセス内でgoを受信、またはbenchを実行したら調整係数を固定する。
#[cfg(feature = "tuning")]
static TUNING_LOCKED: AtomicBool = AtomicBool::new(false);

/// USI protocol state machine and adapter, including lishogi-compatible extensions.
///
/// Drive this type through [`UsiProtocol::run_channel`] for interactive threaded I/O, through
/// [`Protocol::run`](crate::protocol::Protocol::run) for sequential scripts, through
/// [`local::LocalUsiSession`] for single-threaded hosts, or directly via
/// [`UsiProtocol::handle_idle_line`], [`UsiProtocol::handle_searching_line`], and
/// [`UsiProtocol::handle_search_event`].
pub struct UsiProtocol {
    /// 最初の有効な規則指定を受けた後に存在する対局状態。
    engine: Option<Engine>,
    /// 対局内で持ち越す探索器。実行中の探索へ貸し出している間は`None`。
    searcher: Option<Searcher>,
    active: Option<ActiveSearch>,
    pending: VecDeque<String>,
    local: bool,
    /// 最後の`position`コマンドが受理され、局面が同期済みかどうか。
    position_synchronized: bool,
    isready_completed: bool,
    /// 最後に受理した`position`の開始局面と着手のトークン列。
    accepted_position: Option<AcceptedPosition>,
    /// 次に開始する探索へ割り当てる識別子。
    next_search_id: u64,
    mate_goal: mate::MateGoalOption,
    mate_check: search::mate::MateCheck,
    mate_extra_plies: u8,
    /// 根の手番側から見たcpに適用する投了閾値。条件は[`Self::should_resign`]に従う。
    resign_value: i32,
    /// 根が先手番のときに使う、根の手番側から見た引き分けの評価値(cp)。
    draw_value_black: i32,
    /// 根が後手番のときに使う、根の手番側から見た引き分けの評価値(cp)。
    draw_value_white: i32,
    /// 次の探索へ渡すMultiPVの設定値。
    multi_pv: usize,
    /// 秒読みつき時計の締切に残す余裕(ms)。
    byoyomi_margin_ms: u64,
    byoyomi_margin_default_ms: u64,
}

/// 最後に受理した`position`のトークン列。
struct AcceptedPosition {
    /// `startpos`または`sfen`から`moves`直前までのトークン列。
    setup_tokens: Vec<String>,
    /// `moves`以降の着手トークン列。
    move_tokens: Vec<String>,
}

/// 受理した`position`に応じたトークン履歴の更新方法。
enum PositionHistoryUpdate<'a> {
    /// 全再生後にトークン列全体を置き換える。
    Replace {
        /// 開始局面のトークン列。
        setup_tokens: &'a [&'a str],
        /// 着手のトークン列。
        move_tokens: &'a [&'a str],
    },
    /// 差分適用後に追加分だけを連結する。
    Extend(&'a [&'a str]),
    /// 末尾のトークンだけを交換する。
    Last(&'a str),
}

/// 実行中の探索に対応する局面と設定。
struct SearchContext {
    /// 探索イベントの照合に使う探索識別子。
    id: u64,
    /// 探索開始時の局面。`bestmove`と`info`の指し手表記に使う。
    position: Position,
    /// 探索開始時の採用規則。
    rules: minase_core::Rules,
    /// `go infinite`による探索かどうか。
    infinite: bool,
    /// 的中または停止まで結果を保留する先読みか。
    ponder: bool,
    /// 最後に`info`として出力した完了深さ。
    last_info_depth: Option<u32>,
    /// go受信時のMultiPV設定が2以上なら順位を出す。
    show_multipv: bool,
}

/// 実行中の探索、または結果を保持して停止や的中を待つ状態。
///
/// `go infinite`は`stop`まで、`go ponder`は`stop`か`ponderhit`まで`bestmove`を保留する。
/// USIの規定により、詰みを読み切っても先に返さない。
/// 深さ上限などで先に探索が終われば`AwaitingStop`へ移り、最善手、検査済みの予想手、
/// 評価値、完了深さ、および実際の停止理由を保持する。
enum ActiveSearch {
    /// 呼び出し側が探索器を実行中。
    Running {
        /// 探索の局面と設定。
        context: SearchContext,
        end: SearchEnd,
    },
    /// 詰み探索の実行中。完了後は結果を保留しない。
    RunningMate {
        id: u64,
        unbounded: bool,
        end: SearchEnd,
        goal: search::mate::MateGoal,
        rules: search::mate::MateRules,
    },
    /// 無限探索または先読みが完了し、停止または的中まで結果を保留する状態。
    AwaitingStop {
        /// 探索の局面と設定。
        context: SearchContext,
        /// `stop`受信時に返す最善手。
        reply: SearchReply,
    },
}

struct SearchReply {
    best_move: Move,
    ponder_move: Option<String>,
    score: i32,
    depth: u32,
    stop_reason: StopReason,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchEnd {
    Natural,
    Report,
    Discard,
}

/// Outcome of handling one USI command line while no search is active.
#[expect(
    clippy::large_enum_variant,
    reason = "探索依頼をヒープへ移さずに所有権を渡す。"
)]
pub enum IdleAction {
    /// Remain idle and wait for the next command.
    Continue,
    /// Start a search using the loaned searcher and inputs in [`SearchRequest`].
    Start(SearchRequest),
    /// Start a mate search with [`MateRequest`] without lending out the normal searcher.
    StartMate(MateRequest),
    /// Terminate the USI session.
    Quit,
}

/// Searcher ownership and inputs loaned to the caller when `go` is accepted.
pub struct SearchRequest {
    /// Searcher to return to the session when the search finishes or is abandoned.
    pub searcher: Searcher,
    /// Immutable root position and game history snapshot for the search.
    pub snapshot: SearchSnapshot,
    /// Depth, node, move-time, or clock limits parsed from `go`.
    pub limits: SearchLimits,
    /// Unique identifier attached to [`SearchEvent`] notifications for this search.
    pub search_id: u64,
    /// Whether the search begins in pondering mode until `ponderhit` or `stop`.
    pub ponder: bool,
}

/// Control action the caller must apply to a running searcher after
/// [`UsiProtocol::handle_searching_line`].
///
/// If the search has already completed and is only holding its result for `stop` or `ponderhit`,
/// releasing or discarding that held result completes inside `handle_searching_line` and
/// [`SearchAction::Continue`] is returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchAction {
    /// No control signal is needed for the running searcher.
    Continue,
    /// Notify the running searcher that the pondered move was played.
    PonderHit,
    /// Stop the search and report its result (`bestmove` or `checkmate`).
    Stop,
    /// Stop and reclaim the search without reporting its result.
    Discard,
}

#[derive(Debug)]
enum DriverError {
    IdleLineDuringSearch,
    SearchingLineWhileIdle,
    MissingSearchResult,
    MissingPrincipalVariation,
    MissingReturnedSearcher,
}

impl fmt::Display for DriverError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::IdleLineDuringSearch => "idle input is not accepted during a search",
            Self::SearchingLineWhileIdle => "search input requires an active search",
            Self::MissingSearchResult => "search ended without a finished event",
            Self::MissingPrincipalVariation => "a search event must include a principal variation",
            Self::MissingReturnedSearcher => "a finished search must return its searcher",
        })
    }
}

impl std::error::Error for DriverError {}

impl Default for UsiProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl UsiProtocol {
    /// Creates a USI session with the default alpha-beta [`Searcher`] and no rule set configured.
    pub fn new() -> Self {
        Self::with_searcher(Searcher::alpha_beta())
    }

    /// Creates a USI session backed by `searcher` with no rule set configured yet.
    pub fn with_searcher(searcher: Searcher) -> Self {
        Self {
            engine: None,
            searcher: Some(searcher),
            active: None,
            pending: VecDeque::new(),
            local: false,
            position_synchronized: false,
            isready_completed: false,
            accepted_position: None,
            next_search_id: 1,
            mate_goal: mate::MateGoalOption::Any,
            mate_check: search::mate::MateCheck::AllRoyals,
            mate_extra_plies: 0,
            resign_value: DEFAULT_RESIGN_VALUE,
            draw_value_black: search::DRAW_SCORE,
            draw_value_white: search::DRAW_SCORE,
            multi_pv: 1,
            byoyomi_margin_ms: ClockLimits::DEFAULT_BYOYOMI_MARGIN_MS,
            byoyomi_margin_default_ms: ClockLimits::DEFAULT_BYOYOMI_MARGIN_MS,
        }
    }

    /// Returns a shared reference to the underlying [`Engine`] once `RuleSet` has been configured.
    ///
    /// # Errors
    ///
    /// Returns [`RuleSetNotSet`] if no valid `RuleSet` option has been accepted yet.
    pub fn engine(&self) -> Result<&Engine, RuleSetNotSet> {
        self.engine.as_ref().ok_or(RuleSetNotSet)
    }

    /// 規則が設定済みの対局状態を変更するための参照を返す。
    fn engine_mut(&mut self) -> Result<&mut Engine, RuleSetNotSet> {
        self.engine.as_mut().ok_or(RuleSetNotSet)
    }

    /// Returns `true` if a search is running or holding a deferred result awaiting `stop` or
    /// `ponderhit`.
    pub fn has_active_search(&self) -> bool {
        self.active.is_some()
    }

    /// Pops the oldest deferred command line queued during a search once the session is idle.
    ///
    /// Returns `None` while [`Self::has_active_search`] is `true` or when no lines are queued.
    pub fn take_deferred_line(&mut self) -> Option<String> {
        if self.active.is_none() {
            self.pending.pop_front()
        } else {
            None
        }
    }

    /// Processes a single USI command line while idle without blocking on search or input.
    ///
    /// When [`IdleAction::Start`] is returned, the caller takes ownership of the loaned
    /// [`Searcher`], executes the search, and delivers events via [`Self::handle_search_event`]
    /// (or returns the searcher via [`Self::abandon_search`]). For [`IdleAction::StartMate`],
    /// execute the mate search and deliver [`Self::handle_mate_finished`] or
    /// [`Self::abandon_mate_search`] without returning a searcher. Callers should drain
    /// [`Self::take_deferred_line`] before passing newly arrived lines.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if called while a search is active, if `isready` arrives before
    /// `RuleSet` is set (wrapping [`RuleSetNotSet`] as [`std::error::Error::source`]), if searcher
    /// preparation fails during `isready`, or if writing to `output` fails.
    pub fn handle_idle_line(
        &mut self,
        line: &str,
        output: &mut dyn Write,
    ) -> io::Result<IdleAction> {
        if self.has_active_search() {
            return Err(io::Error::other(DriverError::IdleLineDuringSearch));
        }
        let tokens: Vec<_> = line.split_whitespace().collect();
        let Some(command) = tokens.first().copied() else {
            return Ok(IdleAction::Continue);
        };

        #[cfg(feature = "tuning")]
        if command == "go" {
            TUNING_LOCKED.store(true, Ordering::Relaxed);
        }

        if self.engine.is_none()
            && (matches!(
                command,
                "usinewgame"
                    | "position"
                    | "go"
                    | "gameover"
                    | "moves"
                    | "state"
                    | "d"
                    | "eval"
                    | "tt"
            ) || (cfg!(feature = "native")
                && !self.local
                && matches!(command, "perft" | "random-play")))
        {
            write_error(output, &RuleSetNotSet.to_string())?;
            output.flush()?;
            return Ok(IdleAction::Continue);
        }

        match command {
            "usi" => self.write_handshake(output)?,
            "isready" => {
                if self.engine.is_none() {
                    write_error(output, &RuleSetNotSet.to_string())?;
                    output.flush()?;
                    return Err(RuleSetNotSet.into());
                }
                self.isready_completed = false;
                let searcher = self
                    .searcher
                    .as_mut()
                    .expect("idle protocol must own its searcher");
                if let Err(error) = searcher.prepare() {
                    write_error(output, &error.to_string())?;
                    output.flush()?;
                    return Err(io::Error::other(error));
                }
                self.isready_completed = searcher.is_prepared();
                if let Some(checksum) = searcher.network_sha256() {
                    write!(output, "info string network_sha256 ")?;
                    for byte in checksum {
                        write!(output, "{byte:02x}")?;
                    }
                    writeln!(output)?;
                }
                writeln!(output, "readyok")?;
            }
            "setoption" => self.handle_setoption(&tokens[1..], output)?,
            "usinewgame" => {
                self.apply_silent(EngineCommand::NewGame, output)?;
            }
            "position" => self.handle_position(&tokens[1..], output)?,
            "gameover" => {
                self.apply_silent(EngineCommand::EndGame, output)?;
            }
            "moves" => self.handle_moves(output)?,
            "state" => self.handle_state(output)?,
            "d" | "eval" | "tt" => self.handle_diagnostic(command, output)?,
            #[cfg(feature = "native")]
            "perft" if !self.local => self.handle_perft(&tokens[1..], output)?,
            #[cfg(feature = "native")]
            "bench" if !self.local => self.handle_bench(&tokens[1..], output)?,
            #[cfg(feature = "native")]
            "nn-fixture" if !self.local => self.handle_nn_fixture(&tokens[1..], output)?,
            #[cfg(feature = "native")]
            "nn-eval" if !self.local => self.handle_nn_eval(&tokens[1..], output)?,
            #[cfg(feature = "native")]
            "random-play" if !self.local => self.handle_random_play(&tokens[1..], output)?,
            "ponderhit" => write_error(output, "ponderhit requires an active ponder search")?,
            "go" if tokens[1..].contains(&"mate") => {
                if let Some(request) = self.start_go_mate(&tokens[1..], output)? {
                    return Ok(IdleAction::StartMate(request));
                }
            }
            "go" => {
                if let Some(search) = self.start_go(&tokens[1..], output)? {
                    return Ok(IdleAction::Start(search));
                }
            }
            "quit" => {
                if let Some(engine) = &mut self.engine {
                    let _ = engine.handle(EngineCommand::Quit);
                }
                return Ok(IdleAction::Quit);
            }
            "debug" | "register" | "stop" => {}
            _ => write_error(output, &format!("unknown command {command}"))?,
        }
        output.flush()?;
        Ok(IdleAction::Continue)
    }

    /// Returns whether a game is active and its position is synchronized.
    pub fn has_synchronized_game(&self) -> bool {
        self.position_synchronized
            && self
                .engine
                .as_ref()
                .is_some_and(|engine| engine.lifecycle() == EngineLifecycle::InGame)
    }

    fn go_game(&self, output: &mut dyn Write) -> io::Result<Option<&Engine>> {
        let engine = self.engine()?;
        let error = if engine.lifecycle() != EngineLifecycle::InGame {
            GoError::InactiveGame
        } else if !self.has_synchronized_game() {
            GoError::UnsynchronizedPosition
        } else {
            return Ok(Some(engine));
        };
        write_error(output, &error.to_string())?;
        Ok(None)
    }

    fn allocate_search_id(&mut self) -> u64 {
        let search_id = self.next_search_id;
        self.next_search_id = search_id.wrapping_add(1);
        search_id
    }

    /// 同期済みの対局から探索入力を組み立て、探索器を貸し出す。
    ///
    /// 対局中でなければ`go requires an active game`、未同期なら`go requires a synchronized position`を
    /// `info string error: `に続けて出し、`bestmove`は返さない。
    /// 引数の検査と単位変換は[`parse_go_config`]、時間予算の計算は[`crate::search`]が担う。
    /// 探索は対局の複製から作るスナップショットで行い、返す手を`Engine`へ適用しない。
    /// 理由は`docs/adr/keep-searched-moves-out-of-the-usi-game.md`にある。
    /// 引き分けの評価値は、根が先手番なら`DrawValueBlack`、後手番なら`DrawValueWhite`を使う。
    fn start_go(
        &mut self,
        tokens: &[&str],
        output: &mut dyn Write,
    ) -> io::Result<Option<SearchRequest>> {
        let Some(engine) = self.go_game(output)? else {
            return Ok(None);
        };
        let game = engine.game();
        let config = match parse_go_config(
            tokens,
            game.position().side_to_move(),
            engine.ply(),
            self.byoyomi_margin_ms,
        ) {
            Ok(config) => config,
            Err(error) => {
                write_error(output, &error.to_string())?;
                return Ok(None);
            }
        };
        let position = game.position().clone();
        let rules = engine.active_rules();
        let snapshot = match SearchSnapshot::from_game(game) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                write_error(output, &error.to_string())?;
                return Ok(None);
            }
        };
        let snapshot =
            match snapshot.with_draw_value(self.root_draw_value(game.position().side_to_move())) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    write_error(output, &error.to_string())?;
                    return Ok(None);
                }
            };
        let snapshot = match snapshot.with_multi_pv(self.multi_pv) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                write_error(output, &error.to_string())?;
                return Ok(None);
            }
        };
        let search_id = self.allocate_search_id();
        let ponder = tokens.contains(&"ponder");
        let searcher = self
            .searcher
            .take()
            .expect("idle protocol must own its searcher");
        self.active = Some(ActiveSearch::Running {
            context: SearchContext {
                id: search_id,
                position,
                rules,
                infinite: config.is_infinite(),
                ponder,
                last_info_depth: None,
                show_multipv: self.multi_pv >= 2,
            },
            end: SearchEnd::Natural,
        });
        Ok(Some(SearchRequest {
            searcher,
            snapshot,
            limits: config,
            search_id,
            ponder,
        }))
    }

    /// Processes one USI command line received while a search is active or holding a result,
    /// without blocking on input or search completion.
    ///
    /// `stop` schedules reporting the result, whereas `gameover` and `quit` schedule discarding
    /// it and enqueue themselves to run once the search has been reclaimed. After
    /// [`SearchAction::Stop`] or [`SearchAction::Discard`] is returned, callers must deliver or
    /// abandon the search before passing further lines.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if no search is currently active or if writing to `output` fails.
    pub fn handle_searching_line(
        &mut self,
        line: String,
        output: &mut dyn Write,
    ) -> io::Result<SearchAction> {
        let Some(active) = &mut self.active else {
            return Err(io::Error::other(DriverError::SearchingLineWhileIdle));
        };
        match line.split_whitespace().next() {
            Some("stop") => match active {
                ActiveSearch::Running { end, .. } | ActiveSearch::RunningMate { end, .. } => {
                    *end = SearchEnd::Report;
                    return Ok(SearchAction::Stop);
                }
                ActiveSearch::AwaitingStop { .. } => self.release_held_result(output)?,
            },
            Some("gameover" | "quit") => {
                self.pending.push_back(line);
                if let ActiveSearch::Running { end, .. } | ActiveSearch::RunningMate { end, .. } =
                    active
                {
                    *end = SearchEnd::Discard;
                    return Ok(SearchAction::Discard);
                }
                self.active = None;
            }
            Some("go") => write_error(output, "go is already running")?,
            Some("ponderhit") => match active {
                ActiveSearch::Running { context, .. } if context.ponder => {
                    context.ponder = false;
                    return Ok(SearchAction::PonderHit);
                }
                ActiveSearch::AwaitingStop { context, .. } if context.ponder => {
                    self.release_held_result(output)?;
                }
                _ => write_error(output, "ponderhit requires an active ponder search")?,
            },
            _ => self.pending.push_back(line),
        }
        output.flush()?;
        Ok(SearchAction::Continue)
    }

    /// Processes one [`SearchEvent`] for the active search, ignoring events from stale search IDs.
    ///
    /// Pass `None` for `returned_searcher` on [`SearchEvent::Progress`], and pass `Some(searcher)`
    /// with the reclaimed [`Searcher`] on [`SearchEvent::Finished`]. On completion, the session
    /// emits `bestmove`, holds the result until `stop` or `ponderhit` (for uninterrupted
    /// `go infinite` or `go ponder`), or discards the result according to any prior stop decision.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if a progress or finished event omits its principal variation, if
    /// `returned_searcher` is `None` for a matching [`SearchEvent::Finished`], or if writing to
    /// `output` fails.
    pub fn handle_search_event(
        &mut self,
        event: SearchEvent,
        returned_searcher: Option<Searcher>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let Some(ActiveSearch::Running { context, end }) = self.active.as_mut() else {
            return Ok(());
        };
        if event.search_id() != context.id {
            return Ok(());
        }
        match event {
            SearchEvent::Progress {
                lines,
                nodes,
                elapsed,
                ..
            } => {
                if *end != SearchEnd::Discard {
                    let first = lines
                        .first()
                        .ok_or_else(|| io::Error::other(DriverError::MissingPrincipalVariation))?;
                    write_pv_lines(output, context, nodes, elapsed, &lines)?;
                    context.last_info_depth = Some(first.depth);
                }
                Ok(())
            }
            SearchEvent::Finished {
                partial_score,
                best_move,
                score,
                depth,
                nodes,
                elapsed,
                lines,
                stop_reason,
                ..
            } => {
                self.searcher = Some(
                    returned_searcher
                        .ok_or_else(|| io::Error::other(DriverError::MissingReturnedSearcher))?,
                );
                let Some(ActiveSearch::Running { mut context, end }) = self.active.take() else {
                    unreachable!();
                };
                if end == SearchEnd::Discard {
                    return Ok(());
                }
                let first = lines
                    .first()
                    .ok_or_else(|| io::Error::other(DriverError::MissingPrincipalVariation))?;
                write_final_info_if_deeper(
                    output,
                    &mut context,
                    depth,
                    nodes,
                    elapsed,
                    &lines,
                    partial_score,
                )?;
                #[cfg(feature = "native")]
                self.write_move_stats(output, &context.position, elapsed)?;
                let reply = SearchReply {
                    best_move,
                    ponder_move: validated_ponder_move(
                        self.engine()?.game(),
                        best_move,
                        &first.moves,
                    ),
                    score,
                    depth,
                    stop_reason,
                };
                if end == SearchEnd::Natural && (context.infinite || context.ponder) {
                    self.active = Some(ActiveSearch::AwaitingStop { context, reply });
                    Ok(())
                } else {
                    self.write_search_reply(&context, &reply, output)
                }
            }
        }
    }

    /// Reclaims a loaned [`Searcher`] without delivering [`SearchEvent::Finished`], such as after
    /// a startup failure or forced discard.
    ///
    /// Does nothing if `search_id` does not match the currently running search.
    pub fn abandon_search(&mut self, search_id: u64, searcher: Searcher) {
        if self.running_search_id() == Some(search_id) {
            self.active = None;
            self.searcher = Some(searcher);
        }
    }

    fn running_search_id(&self) -> Option<u64> {
        match &self.active {
            Some(ActiveSearch::Running { context, .. }) => Some(context.id),
            _ => None,
        }
    }

    fn release_held_result(&mut self, output: &mut dyn Write) -> io::Result<()> {
        let Some(ActiveSearch::AwaitingStop { context, reply }) = self.active.take() else {
            unreachable!();
        };
        self.write_search_reply(&context, &reply, output)
    }

    fn write_search_reply(
        &self,
        context: &SearchContext,
        reply: &SearchReply,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        write_bestmove(
            output,
            &context.position,
            reply.best_move,
            reply.ponder_move.as_deref(),
            reply.stop_reason,
            self.should_resign(reply.score, reply.depth),
        )
    }

    /// 回収済みMCTSの統計を最後のinfoの後、stop行の前に出す。
    ///
    /// 各欄は[`search::mcts::move_stats::lines`]に従う。無効時とαβ探索では出さない。
    /// 保留結果の解放と探索の破棄では呼ばず、stop行とbestmoveの隣接を保つ。
    #[cfg(feature = "native")]
    fn write_move_stats(
        &self,
        output: &mut dyn Write,
        position: &Position,
        elapsed: Duration,
    ) -> io::Result<()> {
        if let Some(Searcher::Mcts(engine)) = &self.searcher
            && let Some(lines) = engine.move_stats(position, elapsed)
        {
            for line in lines {
                writeln!(output, "info string {line}")?;
            }
        }
        Ok(())
    }

    /// 根の手番に対応する引き分けの評価値を返す。
    fn root_draw_value(&self, side: Color) -> i32 {
        match side {
            Color::Black => self.draw_value_black,
            Color::White => self.draw_value_white,
        }
    }

    /// 完了深さが1以上で、完了した探索値が`-resign_value`以下なら投了する。
    ///
    /// 評価値は根の手番側から見たcpであり、詰み帯も同じ比較を使う。
    /// 負の専用の帯は`ResignValue`によらず投了から除く。
    /// 帯の値は1回の再現で判定する近似に基づく見込みであり、実際の裁定より早く負けを確定させないためである。
    /// 深さ0の静的評価や、途中結果として採用した手の下界は判定に使わない。
    /// 通常の完了、的中後の完了、および`stop`による無限探索や外れた先読みの解放に適用する。
    /// 投了しても`Engine`の対局状態は変えない。
    /// 既定の閾値は[`DEFAULT_RESIGN_VALUE`]に従う。
    fn should_resign(&self, score: i32, depth: u32) -> bool {
        depth >= 1 && score <= -self.resign_value && !search::in_repetition_band(score)
    }

    fn set_rules(&mut self, rules: Rules, output: &mut dyn Write) -> io::Result<()> {
        if self.engine.is_some() {
            self.apply_silent(EngineCommand::SetRules(rules), output)
        } else {
            self.engine = Some(Engine::new(rules));
            Ok(())
        }
    }

    /// 規則の未設定を表す握手列を、次の順に出力する。
    ///
    /// ```text
    /// id name minase <CARGO_PKG_VERSION>
    /// id author stepney141
    /// option name RuleSet type string default <empty>
    /// option name USI_Variant type string default chushogi
    /// option name USI_Hash type spin default 256 min 1 max 65536
    /// option name Threads type spin default 1 min 1 max 256
    /// option name ResignValue type spin default 20000 min 1 max 99999
    /// option name ByoyomiMargin type spin default 30 min 0 max 60000
    /// option name DrawValueBlack type spin default 0 min -28999 max 28999
    /// option name DrawValueWhite type spin default 0 min -28999 max 28999
    /// option name MultiPV type spin default 1 min 1 max 35856
    /// option name MateGoal type combo default any var any var shortest var examine
    /// option name MateCheck type combo default all_royals var all_royals var any_royal
    /// option name MateCookExtraPlies type spin default 0 min 0 max 255
    /// ```
    ///
    /// 上の探索オプションはαβ探索の場合である。MCTSは`Threads`の上限を1とし、
    /// `NnModel`、`NnBackend`、`NnCacheDir`、`NnBatchSize`、通常ビルドの`PolicyTemperature`、
    /// およびcheck型で既定値がfalseの`VerboseMoveStats`を続ける。
    /// 空の文字列は`<empty>`と表記する。
    /// `native`の非ローカルセッションでは`RuleSet`の直後に`RulesFile`を宣言する。
    /// `tuning`ビルドは起動した探索方式の係数表の順に`option name Tune_<名前> type spin default <既定値> min <最小> max <最大>`を続け、
    /// 最後に`usiok`を出す。オプション名と範囲の変更は互換性を壊す変更として扱う。
    /// 時間予算が値に依存しないため`USI_Ponder`は宣言しない。
    /// 理由は`docs/adr/measure-budget-from-ponderhit-and-add-a-quarter-after-pondering.md`にある。
    fn write_handshake(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "id name minase {}", env!("CARGO_PKG_VERSION"))?;
        writeln!(output, "id author stepney141")?;
        writeln!(output, "option name RuleSet type string default <empty>")?;
        #[cfg(feature = "native")]
        if !self.local {
            writeln!(output, "option name RulesFile type string default <empty>")?;
        }
        writeln!(
            output,
            "option name USI_Variant type string default chushogi"
        )?;
        for option in self
            .searcher
            .as_ref()
            .expect("idle protocol must own its searcher")
            .options()
        {
            match option.kind {
                SearchOptionKind::Check { default } => writeln!(
                    output,
                    "option name {} type check default {default}",
                    option.name
                )?,
                SearchOptionKind::Spin { default, min, max } => writeln!(
                    output,
                    "option name {} type spin default {default} min {min} max {max}",
                    option.name
                )?,
                SearchOptionKind::String { default } => writeln!(
                    output,
                    "option name {} type string default {}",
                    option.name,
                    if default.is_empty() {
                        "<empty>"
                    } else {
                        &default
                    }
                )?,
                SearchOptionKind::Combo { default, choices } => {
                    write!(
                        output,
                        "option name {} type combo default {default}",
                        option.name
                    )?;
                    for choice in choices {
                        write!(output, " var {choice}")?;
                    }
                    writeln!(output)?;
                }
            }
        }
        writeln!(
            output,
            "option name ResignValue type spin default {DEFAULT_RESIGN_VALUE} min 1 max 99999"
        )?;
        writeln!(
            output,
            "option name ByoyomiMargin type spin default {} min 0 max {MAX_BYOYOMI_MARGIN_MS}",
            self.byoyomi_margin_default_ms
        )?;
        for name in ["DrawValueBlack", "DrawValueWhite"] {
            writeln!(
                output,
                "option name {name} type spin default {} min {} max {}",
                search::DRAW_SCORE,
                -search::DRAW_VALUE_LIMIT,
                search::DRAW_VALUE_LIMIT
            )?;
        }
        writeln!(
            output,
            "option name MultiPV type spin default 1 min 1 max {}",
            search::MULTI_PV_LIMIT
        )?;
        writeln!(
            output,
            "option name MateGoal type combo default any var any var shortest var examine"
        )?;
        writeln!(
            output,
            "option name MateCheck type combo default all_royals var all_royals var any_royal"
        )?;
        writeln!(
            output,
            "option name MateCookExtraPlies type spin default 0 min 0 max 255"
        )?;
        #[cfg(feature = "tuning")]
        {
            let parameters = match self
                .searcher
                .as_ref()
                .expect("idle protocol owns its searcher")
            {
                Searcher::AlphaBeta(_) => search::params::PARAMETERS,
                #[cfg(feature = "native")]
                Searcher::Mcts(_) => search::mcts::params::PARAMETERS,
            };
            for &(name, default, min, max) in parameters {
                writeln!(
                    output,
                    "option name Tune_{name} type spin default {default} min {min} max {max}"
                )?;
            }
        }
        writeln!(output, "usiok")
    }

    /// `setoption name <名前> value <値>`の設定を検査して適用する。
    ///
    /// `name`と`value`、および標準のオプション名は大文字小文字を区別しない。
    /// 各キーワードの直後の1語を名前と値として読み、名前がなければ無応答で無視する。
    /// 探索器のstringオプションでは`value`以降を1つの空白でつなぎ、`<empty>`は空文字列にする。
    /// `RuleSet`は`name RuleSet value <規則>`の4語に限り、値を[`Rules`]として解析する。
    /// `RulesFile`は`name RulesFile value`に続く語を1つの空白でつなぎ、そのパスをここで1回だけ読む。
    /// どちらのオプションでも、最初の指定は現局と次局の規則になり、以後は次局の規則だけを変える。
    /// 受理時の置換表、history表、および局面トークン履歴の消去は[`Self::apply_silent`]に従う。
    /// `USI_Variant`は大小文字を区別せず`chushogi`だけを受理する。
    /// `USI_Hash`は1〜65,536 MiBで置換表を確保または作り直し、history表を空にする。
    /// `Threads`は1〜256で、変更時はhistory表をその数で作り直し、置換表は保つ。
    /// MCTSでは`USI_Hash`は探索木の容量MiBを表し、変更すると木を捨てる。`Threads`は1だけを受理する。
    /// `EvalFile`はαβ探索のネットのパスで、同じパスでもネット、置換表、history表を破棄する。
    /// `NnCpPerLogit`はMCTSの勝率尺度で、変更時は探索木を破棄する。両者の内容は`isready`で検査する。
    /// `NnModel`はONNXのパスで、変更するとネット、推論器、および探索木を捨てる。
    /// 次の`isready`が成功するまで`go`、`eval`、`nn-eval`を拒否する。同値の再設定では状態を保つ。
    /// `NnBackend`は大小文字を区別せず`tensorrt`、`cuda`、`cpu`を受理する。
    /// `NnCacheDir`または1〜1,024の`NnBatchSize`も含め、推論の設定が変わると次の`isready`で推論器を作り直す。
    /// 通常ビルドの`PolicyTemperature`は方策の温度の100倍を表す10〜1,000の整数で、変更すると木を捨てる。
    /// MCTSだけが宣言する`VerboseMoveStats`は大小文字を区別せずtrueとfalseを受理し、
    /// 有効なら探索終了時に根の統計を出す。変更しても探索木を保つ。
    /// `ResignValue`はASCII数字だけの1〜99,999、`ByoyomiMargin`はASCII数字だけの0〜60,000 msである。
    /// この2値は先頭ゼロを許すが、符号、小数点、指数表記を許さない。
    /// `MultiPV`は1〜35,856の整数を受け付け、次の探索へ渡す。置換表、history表、およびMCTSの探索木は保つ。
    /// `MateGoal`は大小文字を区別せず`any`、`shortest`、`examine`を受理する。
    /// `MateCheck`は大小文字を区別せず`all_royals`、`any_royal`を受理する。
    /// `MateCookExtraPlies`は0〜255の整数で、`examine`のときだけ適用する。
    /// `DrawValueBlack`と`DrawValueWhite`は先頭の`-`を1つ許すASCII数字の列で、絶対値が28,999以下である。
    /// 先頭ゼロを許す。
    /// 値が変わった受理では置換表とhistory表を空にする。
    /// 置換表のキーは根の手番とオプションの値を区別せず、引き分けの値を含めて求めた親の値が次の探索で再利用されるためである。
    ///
    /// 値の欠落または不正では直前の設定を保ち、次の内容を`info string error: `に続ける。
    ///
    /// | オプション | 欠落時 | 不正時 |
    /// | --- | --- | --- |
    /// | `RuleSet` | `RuleSet requires a value`を返す。 | 規則パーサまたは状態機械の拒否理由を返す。 |
    /// | `RulesFile` | `RulesFile requires a value`を返す。 | ファイル読み込み、規則パーサ、または状態機械の拒否理由を返す。 |
    /// | `USI_Variant` | `USI_Variant requires a value`を返す。 | `unsupported USI_Variant value '<値>'`を返す。 |
    /// | `USI_Hash` | `USI_Hash requires a value`を返す。 | `USI_Hash must be an integer from 1 to 65536`を返す。 |
    /// | `Threads` | `Threads requires a value`を返す。 | `Threads must be an integer from 1 to <上限>`を返す。上限はαβ探索で256、MCTSで1。 |
    /// | `EvalFile` | `EvalFile requires a value`を返す。 | 文字列として受理し、`isready`で検査する。 |
    /// | `NnCpPerLogit` | `NnCpPerLogit requires a value`を返す。 | 文字列として受理し、`isready`で有限の正数か検査する。 |
    /// | `NnModel` | `NnModel requires a value`を返す。 | 文字列として受理し、`isready`で検査する。 |
    /// | `NnBackend` | `NnBackend requires a value`を返す。 | `invalid NnBackend value '<値>'`を返す。 |
    /// | `NnCacheDir` | `NnCacheDir requires a value`を返す。 | 文字列として受理する。 |
    /// | `NnBatchSize` | `NnBatchSize requires a value`を返す。 | `NnBatchSize must be an integer from 1 to 1024`を返す。 |
    /// | `PolicyTemperature` | `PolicyTemperature requires a value`を返す。 | `PolicyTemperature must be an integer from 10 to 1000`を返す。 |
    /// | `VerboseMoveStats` | `VerboseMoveStats requires a value`を返す。 | `VerboseMoveStats must be true or false`を返す。 |
    /// | `ResignValue` | `missing ResignValue value`を返す。 | `invalid ResignValue value`を返す。 |
    /// | `ByoyomiMargin` | `missing ByoyomiMargin value`を返す。 | `invalid ByoyomiMargin value`を返す。 |
    /// | `DrawValueBlack` | `missing DrawValueBlack value`を返す。 | `invalid DrawValueBlack value`を返す。 |
    /// | `DrawValueWhite` | `missing DrawValueWhite value`を返す。 | `invalid DrawValueWhite value`を返す。 |
    /// | `MultiPV` | `MultiPV requires a value`を返す。 | `MultiPV must be an integer from 1 to 35856`を返す。 |
    /// | `MateGoal` | `MateGoal requires a value`を返す。 | `invalid MateGoal value '<値>'`を返す。 |
    /// | `MateCheck` | `MateCheck requires a value`を返す。 | `invalid MateCheck value '<値>'`を返す。 |
    /// | `MateCookExtraPlies` | `MateCookExtraPlies requires a value`を返す。 | `MateCookExtraPlies must be an integer from 0 to 255`を返す。 |
    ///
    /// `tuning`ビルドでは起動した探索方式の係数表だけを受け付け、`Tune_`名は大文字小文字を区別する。
    /// 最初の`go`を受信するか`bench`を実行すると変更を拒否する。係数表と変更の固定はプロセス全体で共有するため、1プロセスにつき1セッションを前提とする。
    /// MCTSでは、設定を受けたセッションの探索器が係数表を読み直し、探索木を捨てる。
    /// nativeは未知の名前（`USI_Ponder`を含む）を黙って無視し、ローカルセッションは拒否する。
    /// 探索中の設定は待ち行列へ入り、探索終了後に適用されるため次の探索から効く。
    fn handle_setoption(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        let name = token_after(tokens, "name");
        let value = token_after(tokens, "value");
        let Some(name) = name else {
            if self.local {
                return write_error(output, "setoption requires a name");
            }
            return Ok(());
        };

        #[cfg(feature = "tuning")]
        if let Some(parameter) = name.strip_prefix("Tune_") {
            if TUNING_LOCKED.load(Ordering::Relaxed) {
                return write_error(output, "tuning parameters cannot change after go");
            }
            let Some(value) = value else {
                return write_error(output, &format!("{name} requires a value"));
            };
            let Ok(value) = value.parse::<i32>() else {
                return write_error(output, &format!("{name} must be an integer"));
            };
            let result = match self
                .searcher
                .as_mut()
                .expect("idle protocol owns its searcher")
            {
                Searcher::AlphaBeta(_) => search::params::set(parameter, value),
                #[cfg(feature = "native")]
                Searcher::Mcts(engine) => search::mcts::params::set(parameter, value)
                    .map(|()| engine.refresh_tuning_parameters()),
            };
            return match result {
                Ok(()) => Ok(()),
                Err(error) => write_error(output, &error.to_string()),
            };
        }

        #[cfg(feature = "native")]
        if !self.local && name.eq_ignore_ascii_case("RulesFile") {
            use std::{borrow::Cow, path::Path};

            let path = match tokens {
                [_, _] => &[][..],
                [name_key, _, value_key, path @ ..]
                    if name_key.eq_ignore_ascii_case("name")
                        && value_key.eq_ignore_ascii_case("value") =>
                {
                    path
                }
                _ => return write_error(output, "expected 'name RulesFile value <path>'"),
            };
            let path = match path {
                [] | ["<empty>"] => return write_error(output, "RulesFile requires a value"),
                [path] => Cow::Borrowed(*path),
                words => Cow::Owned(words.join(" ")),
            };
            return match crate::rules_file::read(Path::new(path.as_ref())) {
                Ok((_, rules)) => self.set_rules(rules, output),
                Err(error) => writeln!(output, "info string error: {error}"),
            };
        }

        if name.eq_ignore_ascii_case("RuleSet") {
            if value.is_none() || value == Some("<empty>") {
                return write_error(output, "RuleSet requires a value");
            }
            let [name_key, _, value_key, value] = tokens else {
                return write_error(
                    output,
                    "RuleSet requires exactly one value immediately after 'value'",
                );
            };
            if !name_key.eq_ignore_ascii_case("name") || !value_key.eq_ignore_ascii_case("value") {
                return write_error(output, "expected 'name RuleSet value <rules>'");
            }
            let rules = match value.parse::<Rules>() {
                Ok(rules) => rules,
                Err(error) => return write_error(output, &error.to_string()),
            };
            self.set_rules(rules, output)
        } else if name.eq_ignore_ascii_case("USI_Variant") {
            match value {
                Some(value) if value.eq_ignore_ascii_case("chushogi") => Ok(()),
                Some(value) => {
                    write_error(output, &format!("unsupported USI_Variant value '{value}'"))
                }
                None => write_error(output, "USI_Variant requires a value"),
            }
        } else if name.eq_ignore_ascii_case("MateGoal") {
            self.set_mate_goal(value, output)
        } else if name.eq_ignore_ascii_case("MateCheck") {
            self.set_mate_check(value, output)
        } else if name.eq_ignore_ascii_case("MateCookExtraPlies") {
            self.set_mate_cook_extra_plies(value, output)
        } else if let Some(option) = self
            .searcher
            .as_ref()
            .expect("idle protocol must own its searcher")
            .options()
            .into_iter()
            .find(|option| name.eq_ignore_ascii_case(option.name))
        {
            let name = option.name;
            let Some(value) = value else {
                return write_error(output, &format!("{name} requires a value"));
            };
            let value = match option.kind {
                SearchOptionKind::Check { .. } => {
                    match value.to_ascii_lowercase().parse::<bool>() {
                        Ok(value) => SearchOptionValue::Check(value),
                        Err(_) => {
                            let error = search::SetOptionError::InvalidCheckValue {
                                name,
                                value: value.to_owned(),
                            };
                            return write_error(output, &error.to_string());
                        }
                    }
                }
                SearchOptionKind::Spin { min, max, .. } => {
                    let Some(value) = parse_spin(value, min, max) else {
                        return write_error(
                            output,
                            &format!("{name} must be an integer from {min} to {max}"),
                        );
                    };
                    SearchOptionValue::Spin(value)
                }
                SearchOptionKind::Combo { .. } => SearchOptionValue::Combo(value.to_owned()),
                SearchOptionKind::String { .. } => {
                    let index = tokens
                        .iter()
                        .position(|token| token.eq_ignore_ascii_case("value"))
                        .expect("a value token was found");
                    let value = tokens[index + 1..].join(" ");
                    SearchOptionValue::String(if value == "<empty>" {
                        String::new()
                    } else {
                        value
                    })
                }
            };
            let searcher = self
                .searcher
                .as_mut()
                .expect("idle protocol must own its searcher");
            match searcher.set_option(name, value) {
                Ok(()) => {
                    self.isready_completed &= searcher.is_evaluation_prepared();
                    Ok(())
                }
                Err(error) => write_error(output, &error.to_string()),
            }
        } else if name.eq_ignore_ascii_case("ResignValue") {
            let Some(value) = value else {
                return write_error(output, "missing ResignValue value");
            };
            let Some(value) = value
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| value.parse::<i32>().ok())
                .flatten()
                .filter(|value| (1..=99_999).contains(value))
            else {
                return write_error(output, "invalid ResignValue value");
            };
            self.resign_value = value;
            Ok(())
        } else if name.eq_ignore_ascii_case("ByoyomiMargin") {
            let Some(value) = value else {
                return write_error(output, "missing ByoyomiMargin value");
            };
            let Some(value) = value
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| value.parse::<u64>().ok())
                .flatten()
                .filter(|value| *value <= MAX_BYOYOMI_MARGIN_MS)
            else {
                return write_error(output, "invalid ByoyomiMargin value");
            };
            self.byoyomi_margin_ms = value;
            Ok(())
        } else if name.eq_ignore_ascii_case("MultiPV") {
            let Some(value) = value else {
                return write_error(output, "MultiPV requires a value");
            };
            let Some(value) = parse_spin(value, 1, search::MULTI_PV_LIMIT) else {
                return write_error(
                    output,
                    &format!(
                        "MultiPV must be an integer from 1 to {}",
                        search::MULTI_PV_LIMIT
                    ),
                );
            };
            self.multi_pv = value;
            Ok(())
        } else if name.eq_ignore_ascii_case("DrawValueBlack")
            || name.eq_ignore_ascii_case("DrawValueWhite")
        {
            let (name, current) = if name.eq_ignore_ascii_case("DrawValueBlack") {
                ("DrawValueBlack", &mut self.draw_value_black)
            } else {
                ("DrawValueWhite", &mut self.draw_value_white)
            };
            let Some(value) = value else {
                return write_error(output, &format!("missing {name} value"));
            };
            let Some(value) = parse_draw_value(value) else {
                return write_error(output, &format!("invalid {name} value"));
            };
            if *current != value {
                *current = value;
                self.searcher
                    .as_mut()
                    .expect("idle protocol must own its searcher")
                    .clear();
            }
            Ok(())
        } else if self.local {
            let error = search::SetOptionError::UnknownOption {
                name: name.to_owned(),
            };
            write_error(output, &error.to_string())
        } else {
            Ok(())
        }
    }

    /// `position startpos [moves <着手>...]`または
    /// `position sfen <4欄または5欄の拡張SFEN> [moves <着手>...]`で局面を同期する。
    ///
    /// `startpos`の余分な欄は`position startpos has unexpected fields`で拒否し、
    /// 種別の欠落や不正は`position requires startpos or sfen`で拒否する。
    /// SFENは[`Engine::position_rules`]に従い、開始前なら次局、それ以外なら現局の規則で解析する。
    ///
    /// 対局中で開始局面のトークン列が前回と同じなら、着手列の差分を使う。
    /// 着手数が同じで末尾1手だけが異なり、直前の対局があれば[`EngineCommand::ReplaceLastMove`]を選ぶ。
    /// 前回の列を接頭辞に持つ場合は、追加が0手でも[`EngineCommand::ExtendPosition`]を選ぶ。
    /// それ以外は[`EngineCommand::SetPosition`]で全手を再適用する。
    /// 理由は`docs/adr/apply-position-by-token-difference.md`にある。
    ///
    /// 処理開始時に未同期とし、受理した場合だけ同期済みにしてトークン履歴を更新する。
    /// 拒否時は`Engine`を保ち、不合法手なら`info string error: illegal move '<表記>': <原因>`を返す。
    /// 未同期の間は[`Self::start_go`]が探索を拒否する。
    /// 理由は`docs/adr/keep-searched-moves-out-of-the-usi-game.md`にある。
    /// SFENは反復履歴を運ばないため、着手列のない途中局面では履歴を空から始め、補完しない。
    fn handle_position(&mut self, tokens: &[&str], output: &mut dyn Write) -> io::Result<()> {
        self.position_synchronized = false;
        let Some(kind) = tokens.first().copied() else {
            self.accepted_position = None;
            return write_error(output, "position requires startpos or sfen");
        };
        let moves_index = tokens.iter().position(|token| *token == "moves");
        let move_tokens = moves_index.map(|index| &tokens[index + 1..]).unwrap_or(&[]);
        let position_tokens = &tokens[..moves_index.unwrap_or(tokens.len())];

        if self.engine()?.lifecycle() == EngineLifecycle::InGame
            && let Some(accepted) = &self.accepted_position
            && !move_tokens.is_empty()
            && move_tokens.len() == accepted.move_tokens.len()
            && accepted
                .setup_tokens
                .iter()
                .map(String::as_str)
                .eq(position_tokens.iter().copied())
            && accepted.move_tokens[..move_tokens.len() - 1]
                .iter()
                .map(String::as_str)
                .eq(move_tokens[..move_tokens.len() - 1].iter().copied())
            && accepted.move_tokens.last().map(String::as_str) != move_tokens.last().copied()
            && let Some(previous) = self.engine()?.before_last_move()
        {
            let text = move_tokens[move_tokens.len() - 1];
            let mv = match usi::parse(previous.position(), text) {
                Ok(mv) => mv,
                Err(error) => return write_error(output, &error.to_string()),
            };
            return self.apply_position(
                EngineCommand::ReplaceLastMove(mv),
                Some(text),
                PositionHistoryUpdate::Last(text),
                output,
            );
        }

        let extension_start = position_extension_start(
            self.accepted_position.as_ref(),
            self.engine()?.lifecycle(),
            position_tokens,
            move_tokens,
        );
        if let Some(extension_start) = extension_start {
            let parsed =
                match parse_moves_from_game(self.engine()?.game(), &move_tokens[extension_start..])
                {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.accepted_position = None;
                        return write_error(output, &error);
                    }
                };
            return self.apply_position(
                EngineCommand::ExtendPosition {
                    moves: parsed.moves,
                },
                parsed.first_rejected_text.as_deref(),
                PositionHistoryUpdate::Extend(&move_tokens[extension_start..]),
                output,
            );
        }

        let rules = self.engine()?.position_rules();
        let setup = match kind {
            "startpos" => {
                if position_tokens.len() != 1 {
                    self.accepted_position = None;
                    return write_error(output, "position startpos has unexpected fields");
                }
                SetupPosition::new(Position::initial(), None, 1)
                    .expect("the standard initial setup is valid")
            }
            "sfen" => match parse_sfen_fields(&position_tokens[1..], rules.moves) {
                Ok(setup) => setup,
                Err(error) => {
                    self.accepted_position = None;
                    return write_error(output, &error.to_string());
                }
            },
            _ => {
                self.accepted_position = None;
                return write_error(output, "position requires startpos or sfen");
            }
        };

        let parsed = match parse_moves(&setup, rules, move_tokens) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.accepted_position = None;
                return write_error(output, &error);
            }
        };
        self.apply_position(
            EngineCommand::SetPosition {
                setup,
                moves: parsed.moves,
            },
            parsed.first_rejected_text.as_deref(),
            PositionHistoryUpdate::Replace {
                setup_tokens: position_tokens,
                move_tokens,
            },
            output,
        )
    }

    /// `position`の状態機械コマンドを適用し、同期状態と履歴を更新する。
    fn apply_position(
        &mut self,
        command: EngineCommand,
        first_rejected_text: Option<&str>,
        history_update: PositionHistoryUpdate<'_>,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        match self.engine_mut()?.handle(command) {
            EngineReply::Accepted { .. } => {
                self.position_synchronized = true;
                match history_update {
                    PositionHistoryUpdate::Replace {
                        setup_tokens,
                        move_tokens,
                    } => {
                        self.accepted_position = Some(AcceptedPosition {
                            setup_tokens: setup_tokens
                                .iter()
                                .map(|token| (*token).to_owned())
                                .collect(),
                            move_tokens: move_tokens
                                .iter()
                                .map(|token| (*token).to_owned())
                                .collect(),
                        });
                    }
                    PositionHistoryUpdate::Last(text) => {
                        *self
                            .accepted_position
                            .as_mut()
                            .expect("replacement requires a position")
                            .move_tokens
                            .last_mut()
                            .expect("replacement requires a move") = text.to_owned();
                    }
                    PositionHistoryUpdate::Extend(move_tokens) => self
                        .accepted_position
                        .as_mut()
                        .expect("the extension path requires an accepted position")
                        .move_tokens
                        .extend(move_tokens.iter().map(|token| (*token).to_owned())),
                }
                Ok(())
            }
            EngineReply::Rejected(reason) => {
                self.accepted_position = None;
                write_error(
                    output,
                    &position_reject_reason_text(&reason, first_rejected_text),
                )
            }
        }
    }

    /// 独自照会`moves`へ、`moves <着手1> <着手2> ...`の1行を返す。
    ///
    /// [`Game::legal_moves`]の全要素を、2段階移動、居喰い、じっと、成りも含め`position`と同じUSI表記で出す。
    /// 順序は契約に含めない。対局中以外は`info string error: moves requires an active game`を返す。
    /// CECPに同等の照会はなく、Lishogi-BotとXBoardの経路も使わない。
    /// 用途は`docs/guides/usi-commands.md`の「独自のコマンド」にある。
    fn handle_moves(&self, output: &mut dyn Write) -> io::Result<()> {
        if self.engine()?.lifecycle() != EngineLifecycle::InGame {
            return write_error(output, "moves requires an active game");
        }

        let game = self.engine()?.game();
        write!(output, "moves")?;
        for mv in game.legal_moves() {
            write!(output, " {}", usi::text_generated(game.position(), mv))?;
        }
        writeln!(output)
    }

    /// 独自照会へ`state rules <正準規則列> board <2欄SFEN> status <状態>`の1行を返す。
    ///
    /// 対局中と終局後に応答し、起動直後や`gameover`後の開始待ちでは
    /// `info string error: state requires an active or finished game`を返す。
    /// 状態の表記と表現できない裁定は[`state_status_text`]に従う。
    /// 2欄SFENは先獅子の状態、成り権の保留、および反復履歴を運ばないため、
    /// GUIは着手列を保持して`position`を再送する。
    /// USIに標準の終局通知がないため、自作GUIがminaseを審判として使う際の照会である。
    fn handle_state(&self, output: &mut dyn Write) -> io::Result<()> {
        if self.engine()?.lifecycle() == EngineLifecycle::AwaitingStart {
            return write_error(output, "state requires an active or finished game");
        }

        let status = match state_status_text(self.engine()?.status()) {
            Ok(status) => status,
            Err(error) => return write_error(output, error),
        };
        writeln!(
            output,
            "state rules {} board {} status {status}",
            self.engine()?.active_rules(),
            to_sfen(self.engine()?.game().position()),
        )
    }

    /// 対局中または終局後に、独自照会`d`、`eval`、`tt`を処理する。
    ///
    /// 対局開始前は`info string error:`の1行で拒否する。
    /// 受理済みの局面を表示し、後続の`position`が失敗して未同期でも、保持している局面を照会できる。
    /// 探索中の照会は待ち行列に入り、探索終了後に処理する。
    /// `eval`と`tt`は各行に`info string`を付け、最後を`info string end`とする。
    /// `d`は接頭辞のない行を出し、最後の行を`rights-zobrist`とする。
    /// 表示は全行を組み立ててから出力し、構築の失敗時はエラー1行だけで終端行を付けない。
    /// 未知コマンドとUSIの既知の無応答コマンドは、本モジュールのコマンド表に従う。
    /// 理由は`docs/adr/show-position-evaluation-and-tt-as-usi-commands.md`にある。
    /// MCTSの`eval`は現局の合法手を準備済みの推論器で評価する。
    /// 未準備は1行で拒否し、推論の失敗はフラッシュしてセッションを終了する。
    /// PST＋FMではNNUEの内訳を表示できないため、`eval`をエラー1行で拒否する。
    fn handle_diagnostic(&mut self, command: &str, output: &mut dyn Write) -> io::Result<()> {
        #[cfg(feature = "native")]
        if command == "tt" && matches!(self.searcher, Some(Searcher::Mcts(_))) {
            return write_error(output, "tt requires --search alphabeta");
        }
        if self.engine()?.lifecycle() == EngineLifecycle::AwaitingStart {
            return write_error(
                output,
                &format!("{command} requires an active or finished game"),
            );
        }
        #[cfg(feature = "native")]
        if command == "eval"
            && let Some(searcher @ Searcher::Mcts(_)) = self.searcher.as_mut()
        {
            let engine = self.engine.as_ref().ok_or(RuleSetNotSet)?;
            return Self::handle_mcts_evaluation(engine.game(), searcher, output);
        }
        #[cfg(feature = "embedded-pst-search")]
        if command == "eval"
            && self
                .searcher
                .as_ref()
                .is_some_and(Searcher::uses_embedded_pst_fm)
        {
            return write_error(output, "eval requires NNUE; this session uses PST+FM");
        }
        let engine = self.engine()?;
        let lines = match command {
            "d" => diagnostic_position(engine),
            "eval" => self
                .searcher
                .as_ref()
                .and_then(Searcher::network)
                .ok_or_else(|| "eval requires isready".to_owned())
                .and_then(|network| diagnostic_evaluation(engine.game().position(), network)),
            "tt" => self
                .searcher
                .as_ref()
                .expect("idle protocol must own its searcher")
                .transposition_table()
                .ok_or_else(|| "tt requires an allocated transposition table".to_owned())
                .and_then(|table| diagnostic_table(engine, table)),
            _ => unreachable!("only diagnostic commands are dispatched here"),
        };
        match lines {
            Ok(lines) if command == "d" => {
                for line in lines {
                    writeln!(output, "{line}")?;
                }
                Ok(())
            }
            Ok(lines) => {
                for line in lines {
                    writeln!(output, "info string {line}")?;
                }
                writeln!(output, "info string end")
            }
            Err(error) => write_error(output, &error),
        }
    }

    /// 価値を1行、全合法手を事前確率の降順と着手表記の昇順で出し、終端行を付ける。
    /// 数値は小数点以下6桁とし、合法手がなくても価値を推論する。
    #[cfg(feature = "native")]
    fn handle_mcts_evaluation(
        game: &Game,
        searcher: &mut Searcher,
        output: &mut dyn Write,
    ) -> io::Result<()> {
        let position = game.position();
        let moves = game.legal_moves();
        let mut logits = Vec::new();
        let mut values = Vec::new();
        if let Err(error) = searcher.evaluate(
            &[crate::nn::Query {
                position,
                moves: &moves,
            }],
            &mut logits,
            &mut values,
        ) {
            write_error(output, &error.to_string())?;
            if matches!(error, search::EvaluationError::Inference(_)) {
                output.flush()?;
                return Err(io::Error::other(error));
            }
            return Ok(());
        }
        let priors = match searcher {
            Searcher::Mcts(engine) => engine.policy_priors(&logits),
            Searcher::AlphaBeta(_) => {
                return Err(io::Error::other(search::EvaluationError::UnsupportedSearch));
            }
        };
        let mut rows: Vec<_> = moves
            .into_iter()
            .zip(logits)
            .zip(priors)
            .map(|((mv, logit), prior)| (usi::text_generated(position, mv), logit, prior))
            .collect();
        rows.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        for value in values {
            writeln!(output, "info string value {value:.6}")?;
        }
        for (mv, logit, prior) in rows {
            writeln!(
                output,
                "info string move {mv} logit {logit:.6} prior {prior:.6}"
            )?;
        }
        writeln!(output, "info string end")
    }

    /// 受理時に何も出力しない対局コマンドを適用し、関連する探索状態を消去する。
    ///
    /// `SetRules`と`NewGame`では置換表とhistory表を空にし、前局や別規則の評価を持ち越さない。
    /// `EndGame`では両表を保つ。
    /// この3コマンドは`position`の差分履歴を捨て、`NewGame`と`EndGame`は局面を未同期にする。
    fn apply_silent(&mut self, command: EngineCommand, output: &mut dyn Write) -> io::Result<()> {
        // 新規対局と規則変更で置換表を空にし、前対局・別規則の評価を持ち越さない。
        let clears_transposition_table = matches!(
            &command,
            EngineCommand::NewGame | EngineCommand::SetRules(_)
        );
        let clears_position_history = matches!(
            &command,
            EngineCommand::NewGame | EngineCommand::SetRules(_) | EngineCommand::EndGame
        );
        let invalidates_position =
            matches!(&command, EngineCommand::NewGame | EngineCommand::EndGame);
        match self.engine_mut()?.handle(command) {
            EngineReply::Accepted { .. } => {
                if invalidates_position {
                    self.position_synchronized = false;
                }
                if clears_position_history {
                    self.accepted_position = None;
                }
                if clears_transposition_table {
                    self.searcher
                        .as_mut()
                        .expect("idle protocol must own its searcher")
                        .clear();
                }
                Ok(())
            }
            EngineReply::Rejected(reason) => write_error(output, &reason.to_string()),
        }
    }
}

/// 前回受理した`position`との差分を適用できる場合に追加開始位置を返す。
fn position_extension_start(
    accepted: Option<&AcceptedPosition>,
    lifecycle: EngineLifecycle,
    setup_tokens: &[&str],
    move_tokens: &[&str],
) -> Option<usize> {
    let accepted = accepted?;
    let same_setup = accepted
        .setup_tokens
        .iter()
        .map(String::as_str)
        .eq(setup_tokens.iter().copied());
    let extends_moves = move_tokens.len() >= accepted.move_tokens.len()
        && accepted
            .move_tokens
            .iter()
            .map(String::as_str)
            .eq(move_tokens[..accepted.move_tokens.len()].iter().copied());
    (lifecycle == EngineLifecycle::InGame && same_setup && extends_moves)
        .then_some(accepted.move_tokens.len())
}

#[derive(Debug)]
enum GoError {
    InactiveGame,
    UnsynchronizedPosition,
    MissingArguments,
    InvalidMateLimit,
    Repeated(&'static str),
    InvalidNumber { name: &'static str, positive: bool },
    DepthTooLarge,
    UnsupportedArgument(String),
    InfiniteWithFiniteLimits,
    Search(SearchError),
}

impl fmt::Display for GoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InactiveGame => formatter.write_str("go requires an active game"),
            Self::UnsynchronizedPosition => {
                formatter.write_str("go requires a synchronized position")
            }
            Self::MissingArguments => formatter.write_str("go requires depth or nodes"),
            Self::InvalidMateLimit => {
                formatter.write_str("go mate requires a positive integer or infinite")
            }
            Self::Repeated(name) => write!(formatter, "go {name} must be specified once"),
            Self::InvalidNumber { name, positive } => {
                let range = if *positive {
                    "positive"
                } else {
                    "non-negative"
                };
                write!(formatter, "go {name} must be a {range} integer")
            }
            Self::DepthTooLarge => {
                write!(formatter, "go depth must not exceed {}", search::MAX_PLY)
            }
            Self::UnsupportedArgument(name) => {
                write!(formatter, "unsupported go argument '{name}'")
            }
            Self::InfiniteWithFiniteLimits => {
                formatter.write_str("go infinite cannot be combined with finite limits")
            }
            Self::Search(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for GoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Search(error) => Some(error),
            _ => None,
        }
    }
}

/// USIの`go`引数を単位の正規化を伴う探索制限へ変換する。
///
/// `depth`は1〜256、`nodes`は1以上、`movetime`、`btime`、`wtime`、`binc`、`winc`、
/// `byoyomi`は整数ミリ秒として解析する。時間の負値は拒否し、`movetime`は0も拒否する。
/// `ponder`と`infinite`を含め、同じ引数の重複はすべて拒否する。
/// 未知の語は`unsupported go argument '<語>'`、引数なしは`go requires depth or nodes`とする。
///
/// `infinite`は他の制限とも`ponder`とも併用できず、制限のない`go ponder`も拒否する。
/// 深さの範囲は[`SearchLimits::new`]でも検査する。
///
/// 時計は手番側の残り時間と加算を選び、省略値を0、秒読みを共通値とする。
/// 手番でない側の残り時間は`Option`のまま保持する。秒読みが0で`movetime`を併用しない時計では、
/// 相手との残り時間の差による目安時間の補正に必要なため、省略を拒否する。
/// 秒読みが正の時計と`movetime`を併用する時計ではこの補正を使わないため、省略を受理する。
/// 手番側の時計の3値がすべて0なら拒否し、[`Engine::ply`]と`ByoyomiMargin`を[`ClockLimits`]へ渡す。
/// 先読みの時計引数は、的中後に自分が使える時間としてそのまま渡す。
fn parse_go_config(
    tokens: &[&str],
    side_to_move: Color,
    ply: u32,
    byoyomi_margin_ms: u64,
) -> Result<SearchLimits, GoError> {
    if tokens.is_empty() {
        return Err(GoError::MissingArguments);
    }

    let mut depth = None;
    let mut nodes = None;
    let mut movetime_ms = None;
    let mut btime = None;
    let mut wtime = None;
    let mut binc = None;
    let mut winc = None;
    let mut byoyomi = None;
    let mut infinite = false;
    let mut ponder = false;
    let mut index = 0;
    while index < tokens.len() {
        let name = tokens[index];
        let value = tokens.get(index + 1).copied();
        match name {
            "depth" => {
                if depth.is_some() {
                    return Err(GoError::Repeated("depth"));
                }
                let parsed = value
                    .and_then(|value| value.parse::<u32>().ok())
                    .filter(|&value| value > 0)
                    .ok_or(GoError::InvalidNumber {
                        name: "depth",
                        positive: true,
                    })?;
                if parsed > search::MAX_PLY {
                    return Err(GoError::DepthTooLarge);
                }
                depth = Some(parsed);
            }
            "nodes" => {
                if nodes.is_some() {
                    return Err(GoError::Repeated("nodes"));
                }
                nodes = Some(
                    value
                        .and_then(|value| value.parse::<u64>().ok())
                        .filter(|&value| value > 0)
                        .ok_or(GoError::InvalidNumber {
                            name: "nodes",
                            positive: true,
                        })?,
                );
            }
            "movetime" => {
                movetime_ms = Some(parse_go_milliseconds("movetime", value, movetime_ms)?);
            }
            "btime" => btime = Some(parse_go_milliseconds("btime", value, btime)?),
            "wtime" => wtime = Some(parse_go_milliseconds("wtime", value, wtime)?),
            "binc" => binc = Some(parse_go_milliseconds("binc", value, binc)?),
            "winc" => winc = Some(parse_go_milliseconds("winc", value, winc)?),
            "byoyomi" => {
                byoyomi = Some(parse_go_milliseconds("byoyomi", value, byoyomi)?);
            }
            "ponder" => {
                if ponder {
                    return Err(GoError::Repeated("ponder"));
                }
                ponder = true;
                index += 1;
                continue;
            }
            "infinite" => {
                if infinite {
                    return Err(GoError::Repeated("infinite"));
                }
                infinite = true;
                index += 1;
                continue;
            }
            unsupported => return Err(GoError::UnsupportedArgument(unsupported.to_owned())),
        }
        index += 2;
    }

    let clock_specified =
        btime.is_some() || wtime.is_some() || binc.is_some() || winc.is_some() || byoyomi.is_some();
    let clock = clock_specified
        .then(|| {
            let (remaining_ms, increment_ms, opponent_remaining_ms) = match side_to_move {
                Color::Black => (btime.unwrap_or(0), binc.unwrap_or(0), wtime),
                Color::White => (wtime.unwrap_or(0), winc.unwrap_or(0), btime),
            };
            ClockLimits::new(
                remaining_ms,
                increment_ms,
                byoyomi.unwrap_or(0),
                opponent_remaining_ms,
                ply,
            )
            .map(|clock| clock.with_byoyomi_margin_ms(byoyomi_margin_ms))
        })
        .transpose()
        .map_err(GoError::Search)?;

    if infinite {
        if ponder || depth.is_some() || nodes.is_some() || movetime_ms.is_some() || clock.is_some()
        {
            return Err(GoError::InfiniteWithFiniteLimits);
        }
        Ok(SearchLimits::infinite())
    } else {
        SearchLimits::new(depth, nodes, movetime_ms, clock).map_err(GoError::Search)
    }
}

/// `go`の時間引数1個をミリ秒として解析する。重複指定は拒否する。
fn parse_go_milliseconds(
    name: &'static str,
    value: Option<&str>,
    previous: Option<u64>,
) -> Result<u64, GoError> {
    if previous.is_some() {
        return Err(GoError::Repeated(name));
    }
    value
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or(GoError::InvalidNumber {
            name,
            positive: false,
        })
}

/// `position sfen`の欄列を4欄または5欄の拡張SFENとして解析する。
fn parse_sfen_fields(
    fields: &[&str],
    rules: minase_core::MoveRules,
) -> Result<SetupPosition, minase_core::notation::sfen::SfenError> {
    parse_extended_sfen(&fields.join(" "), rules)
}

impl ActiveSearch {
    /// 台本で後続の入力を先に読み、切断時には未完了の探索を打ち切るかを返す。
    fn waits_for_input(&self) -> bool {
        match self {
            Self::Running { context, .. } | Self::AwaitingStop { context, .. } => {
                context.infinite || context.ponder
            }
            Self::RunningMate { unbounded, .. } => *unbounded,
        }
    }
}

/// 採用した読み筋の2手目だけから、検査済みの予想手を得る。
///
/// 読み筋が1手以下なら付けない。対局の複製へ最善手Xと予想手Yを順に適用し、
/// 両方が受理され、Yの後も対局が続く場合だけXの後の局面での表記を返す。
/// 反復規則repetition:forbid-anyとrepetition:forbid-fourthで禁止されるYや、Yで終局する場合は除く。
/// これによりGUIが送る`position`や`go ponder`を自ら拒否し、Lishogi-Botの待ちが終わらなくなることを防ぐ。
/// GUIの先読み設定によらず予想手を出力する。
/// 理由は`docs/adr/take-ponder-move-from-the-pv.md`にある。
fn validated_ponder_move(game: &Game, best_move: Move, pv: &[Move]) -> Option<String> {
    let &prediction = pv.get(1)?;
    let mut game = game.clone();
    game.play(best_move).ok()?;
    let position = game.position().clone();
    (game.play(prediction).ok()? == GameStatus::Ongoing)
        .then(|| usi::text_generated(&position, prediction))
}

/// `info string stop <理由>`に続けて`bestmove <着手>[ ponder <予想手>]`を出す。
///
/// 投了時は`bestmove resign`とし、予想手を付けない。
/// 停止理由は[`StopReason::as_str`]で表し、先読み用に上書きしない。
/// 理由の行は対局ハーネスが手ごとの停止理由を保存するために使う。
/// 正常に開始して結果を返す`go`ごとに`bestmove`は1回であり、
/// `gameover`、`quit`、または入力の切断で捨てた探索には出さない。
fn write_bestmove(
    output: &mut dyn Write,
    position: &Position,
    mv: Move,
    ponder_move: Option<&str>,
    stop_reason: StopReason,
    resign: bool,
) -> io::Result<()> {
    writeln!(output, "info string stop {}", stop_reason.as_str())?;
    if resign {
        writeln!(output, "bestmove resign")?;
    } else {
        write!(output, "bestmove {}", usi::text_generated(position, mv))?;
        if let Some(prediction) = ponder_move {
            write!(output, " ponder {prediction}")?;
        }
        writeln!(output)?;
    }
    output.flush()
}

/// 読み筋を順位順に出し、全行に同じノード数と経過時間を付ける。
fn write_pv_lines(
    output: &mut dyn Write,
    context: &SearchContext,
    nodes: u64,
    elapsed: Duration,
    lines: &[PvLine],
) -> io::Result<()> {
    for (index, line) in lines.iter().enumerate() {
        write_info(
            output,
            context,
            line.depth,
            line.score,
            nodes,
            elapsed,
            &line.moves,
            index + 1,
            false,
        )?;
    }
    Ok(())
}

/// `info depth <d> [multipv <k>] [score <評価>] nodes <n> nps <nps> time <ms> pv <着手>...`を出す。
///
/// `MultiPV`の設定値が2以上なら、深さの直後に1始まりの順位を付ける。
/// 評価値があれば[`score_text`]の表記で出し、途中結果の下界には`lowerbound`を添える。
/// 主ワーカーの完了反復ごとに出力する。経過時間は探索開始からのミリ秒で、先読み時間を含む。
/// 経過時間0なら毎秒ノード数（nps）は0とする。
/// 読み筋は探索開始時の局面から順に進めながらlishogi系のUSI表記へ変換する。
/// 完了時の追加出力は[`write_final_info_if_deeper`]に従う。
#[expect(
    clippy::too_many_arguments,
    reason = "反復中・完了時のどちらからも、読み筋を借用したままUSIの出力項目と下界の有無を指定する"
)]
fn write_info(
    output: &mut dyn Write,
    context: &SearchContext,
    depth: u32,
    score: Option<i32>,
    nodes: u64,
    elapsed: Duration,
    pv: &[Move],
    rank: usize,
    lowerbound: bool,
) -> io::Result<()> {
    write!(output, "info depth {depth}")?;
    if context.show_multipv {
        write!(output, " multipv {rank}")?;
    }
    if let Some(score) = score {
        write!(output, " score {}", score_text(score))?;
        if lowerbound {
            write!(output, " lowerbound")?;
        }
    }
    write!(
        output,
        " nodes {nodes} nps {} time {} pv",
        nodes_per_second(nodes, elapsed),
        elapsed.as_millis()
    )?;
    let mut position = context.position.clone();
    for &mv in pv {
        write!(output, " {}", usi::text_generated(&position, mv))?;
        let _ = position.make_move_unchecked(mv, context.rules.moves);
    }
    writeln!(output)?;
    output.flush()
}

/// 完了した採用結果が最後の進捗より深ければ、読み筋を全順位分出す。
///
/// 判定には完了反復の深さを使う。深さ1の完了前に停止し、途中結果もなければ出さない。
/// 途中結果を採用した場合は、`info string partial`に続けて先頭の読み筋を1行だけ出し、
/// 完了深さ+1と`partial_score`の下界を`lowerbound`つきで示す。
/// この行にも、MultiPVの設定値が2以上なら`multipv 1`を付ける。
fn write_final_info_if_deeper(
    output: &mut dyn Write,
    context: &mut SearchContext,
    depth: u32,
    nodes: u64,
    elapsed: Duration,
    lines: &[PvLine],
    partial_score: Option<i32>,
) -> io::Result<()> {
    if let Some(partial_score) = partial_score {
        writeln!(output, "info string partial")?;
        return write_info(
            output,
            context,
            depth + 1,
            Some(partial_score),
            nodes,
            elapsed,
            &lines[0].moves,
            1,
            true,
        );
    }
    if depth <= context.last_info_depth.unwrap_or(0) {
        return Ok(());
    }
    write_pv_lines(output, context, nodes, elapsed, lines)?;
    context.last_info_depth = Some(depth);
    Ok(())
}

/// 評価値を`info score`用の文字列へ変換する。
///
/// 詰み帯では`MATE − |score|`が王駒の捕獲までの手数を表す。
/// 中将棋では詰んだ後も詰まされた側の1手と王駒を取る1手が続くため、2を引いて0以上に切り詰める。
/// 0手にも勝敗の符号を付ける`mate +0`と`mate -0`は、やねうら王とShogiGUIの慣行に倣う。
/// 詰み帯の外は内部の評価値を換算せず`cp`として出力する。
fn score_text(score: i32) -> String {
    if score >= search::MATE_THRESHOLD {
        let moves = (search::MATE - score - 2).max(0);
        if moves == 0 {
            "mate +0".to_owned()
        } else {
            format!("mate {moves}")
        }
    } else if score <= -search::MATE_THRESHOLD {
        let moves = (search::MATE + score - 2).max(0);
        format!("mate -{moves}")
    } else {
        format!("cp {score}")
    }
}

/// 1秒あたりの探索ノード数を計算する。経過0では0を返す。
fn nodes_per_second(nodes: u64, elapsed: Duration) -> u64 {
    let nanoseconds = elapsed.as_nanos();
    if nanoseconds == 0 {
        return 0;
    }
    (u128::from(nodes) * 1_000_000_000 / nanoseconds).min(u128::from(u64::MAX)) as u64
}

/// 指定キーの直後のトークンを返す。
fn token_after<'a>(tokens: &'a [&str], key: &str) -> Option<&'a str> {
    tokens
        .iter()
        .position(|token| token.eq_ignore_ascii_case(key))
        .and_then(|index| tokens.get(index + 1).copied())
}

/// 先頭の`-`を1つ許すASCII数字の列を、引き分けの評価値の範囲内で解析する。
fn parse_draw_value(value: &str) -> Option<i32> {
    let digits = match value.strip_prefix('-') {
        Some(digits) => digits,
        None => value,
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value
        .parse::<i32>()
        .ok()
        .filter(|value| (-search::DRAW_VALUE_LIMIT..=search::DRAW_VALUE_LIMIT).contains(value))
}

/// 宣言された範囲の整数オプションを解析する。
fn parse_spin(value: &str, min: usize, max: usize) -> Option<usize> {
    value
        .parse::<usize>()
        .ok()
        .filter(|value| (min..=max).contains(value))
}

/// `moves`以降の指し手列を解析し、局面を進めながら検証する。
///
/// 不合法な指し手が現れても解析済みの列は返し、拒否理由の報告用に
/// その表記を保持する。合否の最終判定は状態機械側の再適用が行う。
fn parse_moves(
    setup: &SetupPosition,
    rules: minase_core::Rules,
    move_tokens: &[&str],
) -> Result<ParsedMoves, String> {
    let position = setup
        .restore_position()
        .map_err(|error| error.to_string())?;
    let game = Game::from_position(rules, position);
    parse_moves_from_game(&game, move_tokens)
}

/// 現在の対局を起点に着手列を解析し、局面を進めながら検証する。
fn parse_moves_from_game(game: &Game, move_tokens: &[&str]) -> Result<ParsedMoves, String> {
    let mut game = game.clone();
    let mut moves = Vec::with_capacity(move_tokens.len());

    for &text in move_tokens {
        let mv = usi::parse(game.position(), text).map_err(|error| error.to_string())?;
        moves.push(mv);
        if game.play(mv).is_err() {
            return Ok(ParsedMoves {
                moves,
                first_rejected_text: Some(text.to_owned()),
            });
        }
    }
    Ok(ParsedMoves {
        moves,
        first_rejected_text: None,
    })
}

/// `position`の指し手列の解析結果。
struct ParsedMoves {
    /// 解析できた指し手列。
    moves: Vec<Move>,
    /// 最初に拒否された指し手の入力表記。
    first_rejected_text: Option<String>,
}

/// 筋と段の見出しを付け、SFENと同じ向きの12行12列を作る。
fn diagnostic_grid(width: usize, mut cell: impl FnMut(Square) -> String) -> Vec<String> {
    let mut lines = vec![format!(
        "  {}",
        (1..=12)
            .rev()
            .map(|file| format!("{file:>width$}"))
            .collect::<Vec<_>>()
            .join(" ")
    )];
    for rank in (0..12).rev() {
        let cells = (0..12)
            .map(|file| {
                let square = Square::new(file, rank).expect("board coordinates must be valid");
                format!("{:>width$}", cell(square))
            })
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!("{} {cells}", char::from(b'a' + 11 - rank)));
    }
    lines
}

/// chu-shogi.md第5条・第9条・第10条に従い、現在の駒種を漢字1文字にする。
fn diagnostic_piece_kanji(piece: PieceCode) -> char {
    match piece.kind().expect("a board piece must have a kind") {
        PieceKind::Pawn => '歩',
        PieceKind::GoBetween => '仲',
        PieceKind::Lance => '香',
        PieceKind::ReverseChariot => '反',
        PieceKind::SideMover => '横',
        PieceKind::VerticalMover => '竪',
        PieceKind::Bishop => '角',
        PieceKind::Rook => '飛',
        PieceKind::DragonHorse => '馬',
        PieceKind::DragonKing => '龍',
        PieceKind::FreeKing => '奔',
        PieceKind::King => match piece.color().expect("a board piece must have a color") {
            Color::Black => '王',
            Color::White => '玉',
        },
        PieceKind::DrunkElephant => '象',
        PieceKind::FerociousLeopard => '豹',
        PieceKind::BlindTiger => '虎',
        PieceKind::CopperGeneral => '銅',
        PieceKind::SilverGeneral => '銀',
        PieceKind::GoldGeneral => '金',
        PieceKind::Kirin => '麒',
        PieceKind::Phoenix => '鳳',
        PieceKind::Lion => '獅',
        PieceKind::CrownPrince => '太',
        PieceKind::WhiteHorse => '白',
        PieceKind::Whale => '鯨',
        PieceKind::FlyingOx => '牛',
        PieceKind::FreeBoar => '猪',
        PieceKind::FlyingStag => '鹿',
        PieceKind::HornedFalcon => '鷹',
        PieceKind::SoaringEagle => '鷲',
    }
}

/// `d`用に、漢字の駒と筋・段の見出しを持つ罫線付きの盤を作る。
fn diagnostic_board(position: &Position) -> Vec<String> {
    let border = format!("{}+", "+----".repeat(12));
    let mut lines = vec![
        format!(
            " {}",
            (1..=12)
                .rev()
                .map(|file| format!("{file:>4}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        border.clone(),
    ];
    for rank in (0..12).rev() {
        let mut row = String::from("|");
        for file in 0..12 {
            let square = Square::new(file, rank).expect("board coordinates must be valid");
            if let Some(piece) = position.piece_at(square) {
                row.push(
                    match piece.color().expect("a board piece must have a color") {
                        Color::Black => ' ',
                        Color::White => '^',
                    },
                );
                row.push(if piece.is_promoted() { '+' } else { ' ' });
                row.push(diagnostic_piece_kanji(piece));
            } else {
                row.push_str("  ・");
            }
            row.push('|');
        }
        row.push(' ');
        row.push(char::from(b'a' + 11 - rank));
        lines.push(row);
        lines.push(border.clone());
    }
    lines
}

/// 盤面、拡張SFEN、対局状態、およびキーを表示用の行へ変換する。
///
/// 先に[`Position::validate`]を呼び、失敗時はキーを表示せず理由を返す。
/// 駒の表示は[`diagnostic_board`]に従い、後手に`^`、成駒に`+`を付ける。
/// 漢字は[`diagnostic_piece_kanji`]が成った後の駒種から選ぶ。
fn diagnostic_position(engine: &Engine) -> Result<Vec<String>, String> {
    let position = engine.game().position();
    position.validate().map_err(|error| error.to_string())?;
    let next_move = engine
        .ply()
        .checked_add(1)
        .ok_or_else(|| "move number overflow".to_owned())?;
    let setup = SetupPosition::new(position.clone(), position.lion_capture_square(), next_move)
        .map_err(|error| error.to_string())?;
    let status = state_status_text(engine.status())?;
    let mut lines = diagnostic_board(position);
    lines.push(String::new());
    lines.push(format!("sfen {}", to_extended_sfen(&setup)));
    lines.push(format!(
        "side {}",
        match position.side_to_move() {
            Color::Black => "black",
            Color::White => "white",
        }
    ));
    lines.push(format!("move {next_move}"));
    lines.push(format!("status {status}"));
    lines.push(format!(
        "lion {}",
        position
            .lion_capture_square()
            .map_or_else(|| "none".to_owned(), square_to_text)
    ));
    let deferred = Square::all()
        .filter(|&square| position.promotion_deferred().contains(square))
        .map(square_to_text)
        .collect::<Vec<_>>();
    lines.push(format!(
        "promotion-deferred {}",
        if deferred.is_empty() {
            "none".to_owned()
        } else {
            deferred.join(",")
        }
    ));
    lines.push(format!("zobrist {:016x}", position.zobrist()));
    lines.push(format!("rights-zobrist {:016x}", position.rights_zobrist()));
    Ok(lines)
}

/// 本体と同じ整数の演算順で評価値と経路ごとの寄与を表示する。
fn diagnostic_evaluation(
    position: &Position,
    network: &nnue::Network,
) -> Result<Vec<String>, String> {
    position.validate().map_err(|error| error.to_string())?;
    match network {
        nnue::Network::LayerStack(net) => {
            let d = net.breakdown(position);
            let mut lines = vec![
                format!("evaluation {}", d.value),
                "structure LayerStack".to_owned(),
                "feature-set A".to_owned(),
            ];
            lines.extend(diagnostic_grid(7, |square| {
                d.squares[square.dense_index()].to_string()
            }));
            lines.push(format!("lion {}", d.lion));
            lines.push(format!("psqt {}", d.psqt));
            lines.push(format!("dense {}", d.dense));
            lines.push(format!("fv-scale {}", d.fv_scale));
            lines.push("note evaluation = clamp((dense + psqt) / fv-scale, -28999, 28999) with division truncated toward zero; psqt = (sum of square contributions + lion) / 2 truncated toward zero".to_owned());
            Ok(lines)
        }
        nnue::Network::Direct(net) => {
            let d = net.breakdown(&net.refresh(position), position.side_to_move());
            Ok(vec![
                format!("evaluation {}", d.value),
                "structure Direct".to_owned(),
                "feature-set A".to_owned(),
                format!("linear {}", d.linear),
                format!("nonlinear {}", d.nonlinear),
                "note evaluation = clamp(linear + nonlinear, -28999, 28999)".to_owned(),
            ])
        }
        nnue::Network::Simple(net) => {
            let d = net.breakdown(position).map_err(|error| error.to_string())?;
            Ok(vec![format!("evaluation {}", d.value), "structure Simple".to_owned(), "feature-set HalfKPVm".to_owned(), format!("dense {}", d.out), format!("fv-scale {}", d.fv_scale), "note evaluation = clamp(dense / fv-scale, -28999, 28999) with division truncated toward zero".to_owned()])
        }
    }
}

/// 置換表の項目を、詰み手数補正後の探索値、静的評価、および記録手のUSI表記へ変換する。
fn diagnostic_hit(
    position: &Position,
    generator: &MoveGenerator,
    hit: Option<search::Hit>,
) -> Result<String, String> {
    let Some(hit) = hit else {
        return Ok("none".to_owned());
    };
    let best_move = match hit.best_move {
        None => "none".to_owned(),
        Some(mv) if mv.from == mv.to && mv.mid.is_none() => {
            // 助言手は別の保存操作に由来し得る。じっとの中間升を補う前に検証する。
            usi::text(position, mv, generator).map_err(|error| error.to_string())?
        }
        Some(mv) => usi::text_generated(position, mv),
    };
    let static_eval = hit
        .static_eval
        .map_or_else(|| "none".to_owned(), |value| value.to_string());
    let Some(value) = hit.value else {
        return Ok(format!(
            "search none bestmove {best_move} static-eval {static_eval}"
        ));
    };
    let bound = match value.bound {
        search::Bound::Exact => "exact",
        search::Bound::Lower => "lower",
        search::Bound::Upper => "upper",
    };
    Ok(format!(
        "depth {} bound {bound} score {} bestmove {best_move} static-eval {static_eval}",
        value.depth, value.score
    ))
}

/// 置換表を変更せず、現局面と全合法手の子局面を照会する。
///
/// 探索と同じ照会関数で検証キーを照合し、現局面は根から0手、子局面は1手として詰みの値を補正する。
/// 子局面の評価値は子局面の手番側の視点である。
/// 最善手は評価値と別の語に保存されるため、同じ探索や保存操作に由来するとは限らない。
fn diagnostic_table(engine: &Engine, table: &TranspositionTable) -> Result<Vec<String>, String> {
    let game = engine.game();
    let position = game.position();
    let generator = MoveGenerator::new(game.rules().moves);
    let mut lines = vec![format!(
        "current {}",
        diagnostic_hit(position, &generator, table.inspect(position, 0))?
    )];
    for mv in game.legal_moves() {
        let mut child = position.clone();
        child
            .try_make_move(mv, &generator)
            .map_err(|error| error.to_string())?;
        lines.push(format!(
            "{} {}",
            usi::text_generated(position, mv),
            diagnostic_hit(&child, &generator, table.inspect(&child, 1))?
        ));
    }
    lines.push(
        "note bestmove and static-eval may come from a different store operation than the score"
            .to_owned(),
    );
    Ok(lines)
}

/// `position`拒否の理由文を、拒否された指し手の表記を添えて作る。
fn position_reject_reason_text(reason: &RejectReason, rejected_text: Option<&str>) -> String {
    if let (RejectReason::IllegalMove { cause, .. }, Some(text)) = (reason, rejected_text) {
        format!("illegal move '{text}': {cause}")
    } else {
        reason.to_string()
    }
}

/// 状態を`ongoing`、`win <勝者> <理由>`、`draw <理由>`へ変換する。
///
/// 勝者は`black`か`white`である。
/// 勝ちの理由は`royal-capture`、`repetition`、`piece-exhaustion`、`bare-king`、`stalemate`、`mate`、
/// 引き分けの理由は`repetition`、`piece-exhaustion`、`bare-king`である。
/// `piece-exhaustion`はchu-shogi.md第22条の駒枯れ、`bare-king`は第32条exhaustion:immediate-bare-kingの裸玉裁定に対応する。
/// 投了は`state cannot represent resignation`、合意引き分けは`state cannot represent agreement`として拒否する。
fn state_status_text(status: GameStatus) -> Result<String, &'static str> {
    match status {
        GameStatus::Ongoing => Ok("ongoing".to_owned()),
        GameStatus::Finished(GameResult::Win { winner, reason }) => {
            let winner = match winner {
                Color::Black => "black",
                Color::White => "white",
            };
            let reason = match reason {
                WinReason::RoyalCapture => "royal-capture",
                WinReason::Repetition => "repetition",
                WinReason::PieceExhaustion => "piece-exhaustion",
                WinReason::BareKing => "bare-king",
                WinReason::Stalemate => "stalemate",
                WinReason::Mate => "mate",
                WinReason::Resignation => return Err("state cannot represent resignation"),
            };
            Ok(format!("win {winner} {reason}"))
        }
        GameStatus::Finished(GameResult::Draw { reason }) => {
            let reason = match reason {
                DrawReason::Repetition => "repetition",
                DrawReason::PieceExhaustion => "piece-exhaustion",
                DrawReason::BareKing => "bare-king",
                DrawReason::Agreement => return Err("state cannot represent agreement"),
            };
            Ok(format!("draw {reason}"))
        }
    }
}

/// エラーを`info string`行として出力する。
fn write_error(output: &mut dyn Write, message: &str) -> io::Result<()> {
    writeln!(output, "info string error: {message}")
}

#[cfg(any(test, feature = "test-util"))]
#[doc(hidden)]
pub mod test_util;

#[cfg(test)]
mod tests {
    fn start_test_search(
        protocol: &mut UsiProtocol,
        limits: &[&str],
        output: &mut dyn Write,
    ) -> Option<RunningThread> {
        let request = protocol.start_go(limits, output).unwrap().unwrap();
        protocol.start_threaded(request, output).unwrap()
    }

    use super::channel::RunningThread;
    use crate::protocol::Protocol;
    use crate::search::test_support::TtValue;
    use crate::test_util::receive;
    use std::io::{BufRead, Cursor};
    use std::sync::mpsc::Receiver;
    #[cfg(feature = "native")]
    mod diagnostics;
    mod history;
    mod mate;
    #[cfg(feature = "native")]
    mod mcts_options;
    mod multipv;
    #[cfg(feature = "native")]
    mod nn_diagnostics;
    #[cfg(feature = "native")]
    mod rules_file;
    mod tuning;
    use std::collections::HashSet;

    use super::*;
    use minase_core::Rules;
    use minase_core::rules::RuleOption;

    /// chu-shogi.md第5条の初期配置に対応する2欄SFEN（盤面部と手番部）。
    const INITIAL_BOARD: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b";

    /// 王駒捕獲1手前の局面。7g7dで先手が後手の最後の王駒を取る。
    const ROYAL_SFEN: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11 b - 1";

    /// [`UsiProtocol::handle_state`]に従う、7g7d適用後のFinished局面のstate行。
    const ROYAL_FINISHED_STATE: &str = "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none board 12/12/12/5R6/12/12/12/12/12/12/12/K11 w status win black royal-capture";

    /// [`UsiProtocol::handle_moves`]に従う、開始前と終局後のmovesエラー行。
    const MOVES_ERROR: &str = "info string error: moves requires an active game";

    /// [`UsiProtocol::handle_state`]に従う、AwaitingStartのstateエラー行。
    const STATE_ERROR: &str = "info string error: state requires an active or finished game";

    /// 通常版では調整用オプションを宣言せず、未知オプションとして無視する。
    #[cfg(not(feature = "tuning"))]
    #[test]
    fn normal_build_does_not_expose_tuning_options() {
        let output = run(
            &mut test_protocol(),
            "usi\nsetoption name Tune_DeltaMargin value nope\n",
        );
        assert!(
            !output
                .lines()
                .any(|line| line.starts_with("option name Tune_"))
        );
        assert!(error_lines(&output).is_empty());
    }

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

    const TEST_NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");

    fn ready_response() -> String {
        use sha2::{Digest, Sha256};
        format!(
            "info string network_sha256 {:x}\nreadyok\n",
            Sha256::digest(std::fs::read(TEST_NETWORK).unwrap())
        )
    }

    fn test_protocol() -> UsiProtocol {
        UsiProtocol::new()
    }

    fn prepared_test_protocol() -> UsiProtocol {
        let mut protocol = test_protocol();
        prepare_test_searcher(&mut protocol);
        protocol
    }

    pub(super) fn prepare_test_searcher(protocol: &mut UsiProtocol) {
        let searcher = protocol.searcher.as_mut().unwrap();
        searcher
            .set_option("USI_Hash", SearchOptionValue::Spin(1))
            .unwrap();
        searcher
            .set_option(
                "EvalFile",
                SearchOptionValue::String(TEST_NETWORK.to_owned()),
            )
            .unwrap();
        searcher.prepare().unwrap();
    }

    fn run(protocol: &mut UsiProtocol, input: &str) -> String {
        let (sender, receiver) = std::sync::mpsc::channel();
        for line in input.lines() {
            sender.send(Ok(line.to_owned())).unwrap();
        }
        drop(sender);
        let mut output = Vec::new();
        protocol.run_channel(&receiver, &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    fn go_request(protocol: &mut UsiProtocol, line: &str) -> SearchRequest {
        let mut output = Vec::new();
        let action = protocol.handle_idle_line(line, &mut output).unwrap();
        assert!(
            output.is_empty(),
            "{line}: {}",
            String::from_utf8_lossy(&output)
        );
        let IdleAction::Start(request) = action else {
            panic!("expected a search request for {line}");
        };
        request
    }

    fn inspect_go<T>(
        protocol: &mut UsiProtocol,
        line: &str,
        inspect: impl FnOnce(&SearchRequest) -> T,
    ) -> T {
        let request = go_request(protocol, line);
        let value = inspect(&request);
        protocol.abandon_search(request.search_id, request.searcher);
        value
    }

    /// 試験で指定した採用結果と、貸し出された実際の探索器をセッションへ戻す。
    fn deliver_finished(
        protocol: &mut UsiProtocol,
        request: SearchRequest,
        output: &mut Vec<u8>,
        best_move: Move,
        lines: Vec<PvLine>,
        score: i32,
        partial_score: Option<i32>,
    ) {
        protocol
            .handle_search_event(
                SearchEvent::Finished {
                    search_id: request.search_id,
                    partial_score,
                    best_move,
                    score,
                    depth: lines[0].depth,
                    nodes: 20,
                    elapsed: Duration::ZERO,
                    lines,
                    stop_reason: StopReason::DepthCompleted,
                },
                Some(request.searcher),
                output,
            )
            .unwrap();
    }

    #[test]
    fn search_driver_ignores_stale_events_and_requires_the_matching_searcher() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "position startpos\n"), "");
        let mv = usi::parse(&Position::initial(), "6i6h").unwrap();
        let first = go_request(&mut protocol, "go depth 1");
        let stale = first.search_id;
        protocol.abandon_search(stale, first.searcher);
        let request = go_request(&mut protocol, "go depth 1");
        assert_ne!(request.search_id, stale);
        let mut output = Vec::new();
        protocol.abandon_search(stale, Searcher::alpha_beta());
        assert!(protocol.has_active_search());
        protocol
            .handle_search_event(
                SearchEvent::Progress {
                    search_id: stale,
                    nodes: 10,
                    elapsed: Duration::ZERO,
                    lines: fixed_pv(mv, 1, 0),
                },
                None,
                &mut output,
            )
            .unwrap();
        let finished = |search_id| SearchEvent::Finished {
            search_id,
            best_move: mv,
            score: 0,
            depth: 1,
            partial_score: None,
            nodes: 20,
            elapsed: Duration::ZERO,
            lines: fixed_pv(mv, 1, 0),
            stop_reason: StopReason::DepthCompleted,
        };
        protocol
            .handle_search_event(finished(stale), None, &mut output)
            .unwrap();
        assert_eq!(output, b"");
        assert!(protocol.has_active_search());
        let error = protocol
            .handle_search_event(finished(request.search_id), None, &mut output)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(output, b"");
        assert!(protocol.has_active_search());
        protocol
            .handle_search_event(
                finished(request.search_id),
                Some(request.searcher),
                &mut output,
            )
            .unwrap();
        protocol
            .handle_search_event(finished(request.search_id), None, &mut output)
            .unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "info depth 1 score cp 0 nodes 20 nps 0 time 0 pv 6i6h\ninfo string stop depth\nbestmove 6i6h\n"
        );
    }

    fn reject_go(protocol: &mut UsiProtocol, line: &str, error: &str) {
        let mut output = Vec::new();
        assert!(
            matches!(
                protocol.handle_idle_line(line, &mut output).unwrap(),
                IdleAction::Continue
            ),
            "{line} returned a search request"
        );
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("info string error: {error}\n"),
            "{line}"
        );
    }

    fn rules_only_protocol() -> UsiProtocol {
        let mut protocol = UsiProtocol::new();
        assert_eq!(
            run(&mut protocol, "setoption name RuleSet value JCSA\n"),
            ""
        );
        protocol
    }

    fn session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = test_protocol();
        set_test_rules(&mut protocol, codes);
        run(&mut protocol, input)
    }

    fn search_session(codes: &[RuleOption], input: &str) -> String {
        let mut protocol = prepared_test_protocol();
        set_test_rules(&mut protocol, codes);
        run(&mut protocol, input)
    }

    fn set_test_rules(protocol: &mut UsiProtocol, codes: &[RuleOption]) {
        let rules_text = rules_from_options(codes).to_string();
        assert_eq!(
            run(
                protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
    }

    fn lishogi_search_session(input: &str) -> String {
        let mut protocol = prepared_test_protocol();
        let rules_text = "lishogi".parse::<Rules>().unwrap().to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        run(&mut protocol, input)
    }

    fn bestmoves(output: &str) -> Vec<&str> {
        output
            .lines()
            .filter(|line| line.starts_with("bestmove "))
            .collect()
    }

    /// 最後の`info`の主変化と`bestmove`を照合し、予想手があれば最善手との組を返す。
    fn assert_bestmove_matches_final_pv(output: &str) -> Option<(&str, &str)> {
        let bestmoves = bestmoves(output);
        assert_eq!(bestmoves.len(), 1, "{output}");
        let bestmove: Vec<_> = bestmoves[0].split_whitespace().collect();
        let pv: Vec<_> = output
            .lines()
            .filter_map(|line| line.split_once(" pv ").map(|(_, pv)| pv))
            .next_back()
            .unwrap_or_else(|| panic!("missing final PV: {output}"))
            .split_whitespace()
            .collect();
        let first = *pv
            .first()
            .unwrap_or_else(|| panic!("empty final PV: {output}"));
        let ponder = pv.get(1).copied();
        let mut expected = vec!["bestmove", first];
        if let Some(ponder) = ponder {
            expected.extend(["ponder", ponder]);
        }
        assert_eq!(bestmove, expected, "{output}");
        ponder.map(|ponder| (first, ponder))
    }

    /// 開始局面で最善手を指した後の`moves`に予想手が含まれるかを返す。
    fn startpos_ponder_is_legal(best_move: &str, ponder_move: &str) -> bool {
        let output = session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("position startpos moves {best_move}\nmoves\n"),
        );
        matches!(moves_sets(&output).as_slice(), [replies] if replies.contains(ponder_move))
            && error_lines(&output).is_empty()
    }

    fn error_lines(output: &str) -> Vec<&str> {
        output
            .lines()
            .filter(|line| line.starts_with("info string error: "))
            .collect()
    }

    fn state_lines(output: &str) -> Vec<&str> {
        output
            .lines()
            .filter(|line| line.starts_with("state "))
            .collect()
    }

    fn state_rules(line: &str) -> &str {
        line.split_whitespace().nth(2).unwrap()
    }

    fn moves_sets(output: &str) -> Vec<HashSet<String>> {
        output
            .lines()
            .filter(|line| line.starts_with("moves"))
            .map(|line| line.split_whitespace().skip(1).map(str::to_owned).collect())
            .collect()
    }

    // 規則の欠落は準備の失敗として通知し、逐次とチャネルの両方の実行経路で原因の型を保つ。
    #[test]
    fn isready_without_ruleset_fails_with_typed_source() {
        use std::error::Error;
        for channel in [false, true] {
            let mut protocol = test_protocol();
            let mut output = Vec::new();
            let result = if channel {
                let (sender, receiver) = std::sync::mpsc::channel();
                sender.send(Ok("isready".to_owned())).unwrap();
                drop(sender);
                protocol.run_channel(&receiver, &mut output)
            } else {
                protocol.run(&mut Cursor::new("isready\n"), &mut output)
            };
            let error = result.unwrap_err();
            assert!(error.source().unwrap().is::<RuleSetNotSet>());
            assert_eq!(
                String::from_utf8(output).unwrap(),
                "info string error: required option RuleSet is not set\n"
            );
        }
    }

    #[test]
    fn commands_requiring_ruleset_reject_before_their_own_checks_and_continue() {
        let mut protocol = test_protocol();
        for command in [
            "usinewgame",
            "position startpos",
            "position",
            "go depth 1",
            "go depth invalid",
            "go mate 1000",
            "gameover win",
            "moves",
            "state",
            "d",
            "eval",
            "tt",
        ] {
            assert_eq!(
                run(&mut protocol, command),
                "info string error: required option RuleSet is not set\n",
                "{command}"
            );
        }
        for (command, name) in [("perft 1", "perft"), ("random-play", "random-play")] {
            let expected = if cfg!(feature = "native") {
                "info string error: required option RuleSet is not set\n".to_owned()
            } else {
                format!("info string error: unknown command {name}\n")
            };
            assert_eq!(run(&mut protocol, command), expected, "{command}");
        }
        assert_eq!(
            run(
                &mut protocol,
                "setoption name RuleSet value JCSA\nposition startpos\nstate\n"
            ),
            format!(
                "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard board {INITIAL_BOARD} status ongoing\n"
            )
        );
    }

    #[test]
    fn article_33_invalid_first_ruleset_keeps_the_session_unset() {
        for (command, error) in [
            ("setoption name RuleSet", "RuleSet requires a value"),
            ("setoption name RuleSet value", "RuleSet requires a value"),
            (
                "setoption name RuleSet value <empty>",
                "RuleSet requires a value",
            ),
            (
                "setoption name RuleSet value engine-default",
                "unknown rule option: \"engine-default\"",
            ),
            (
                "setoption name RuleSet value lion-counter:protected+lion-counter:unconditional-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
                "conflicting rule options: lion-counter:protected and lion-counter:unconditional-non-lion",
            ),
        ] {
            let mut protocol = test_protocol();
            assert_eq!(
                run(&mut protocol, &format!("{command}\nstate\n")),
                format!(
                    "info string error: {error}\ninfo string error: required option RuleSet is not set\n"
                )
            );
        }
    }

    #[test]
    fn article_33_first_ruleset_sets_current_rules_and_later_values_wait_for_next_game() {
        let mut protocol = test_protocol();
        let output = run(
            &mut protocol,
            concat!(
                "setoption name RuleSet value lishogi\nposition startpos\nstate\n",
                "setoption name RuleSet value JCSA\nstate\n",
                "usinewgame\nposition startpos\nstate\n",
            ),
        );
        assert!(error_lines(&output).is_empty(), "{output}");
        let states = state_lines(&output);
        assert_eq!(states.len(), 3);
        assert_eq!(
            state_rules(states[0]),
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only"
        );
        assert_eq!(states[0], states[1]);
        assert_eq!(
            state_rules(states[2]),
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"
        );
    }

    #[test]
    fn unprepared_native_commands_do_not_allocate_tables() {
        let mut protocol = test_protocol();
        test_util::assert_unprepared_alpha_beta(&protocol);
        let output = run(
            &mut protocol,
            "usi\nsetoption name RuleSet value JCSA\nposition startpos\nd\n",
        );
        assert!(output.lines().any(|line| line == "usiok"), "{output}");
        assert!(
            output.lines().any(|line| line.starts_with("sfen ")),
            "{output}"
        );
        test_util::assert_unprepared_alpha_beta(&protocol);
        let output = run(&mut protocol, "go depth 1\n");
        assert_eq!(
            error_lines(&output),
            ["info string error: go requires isready"]
        );
        assert!(bestmoves(&output).is_empty());
        test_util::assert_unprepared_alpha_beta(&protocol);
    }

    #[test]
    fn explicit_hash_allocates_tt_before_ready_without_allocating_history() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "setoption name USI_Hash value 2\n"), "");
        let searcher = protocol.searcher.as_ref().unwrap();
        assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 2);
        assert!(searcher.network().is_none());
        assert!(!searcher.has_histories_for_test());
    }

    #[test]
    fn isready_allocates_configured_history_before_go() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "setoption name Threads value 2\n"), "");
        test_util::assert_unprepared_alpha_beta(&protocol);
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name USI_Hash value 1\nsetoption name EvalFile value {TEST_NETWORK}\nisready\n"
                ),
            ),
            ready_response()
        );
        let searcher = protocol.searcher.as_ref().unwrap();
        assert!(searcher.network().is_some());
        crate::search::history_test_support::assert_initial_history_samples(
            searcher.histories_for_test(),
            2,
        );
    }

    #[test]
    fn handshake_declares_ruleset_before_variant_and_ends_with_usiok() {
        let output = run(&mut test_protocol(), "usi\nquit\n");
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(
            lines.first().copied(),
            Some(concat!("id name minase ", env!("CARGO_PKG_VERSION")))
        );
        assert_eq!(lines.get(1).copied(), Some("id author stepney141"));
        assert_eq!(lines.last().copied(), Some("usiok"));
        let ordered = [
            "option name RuleSet type string default <empty>",
            #[cfg(feature = "native")]
            "option name RulesFile type string default <empty>",
            "option name USI_Variant type string default chushogi",
            "option name USI_Hash type spin default 256 min 1 max 65536",
            "option name Threads type spin default 1 min 1 max 256",
            "option name ResignValue type spin default 20000 min 1 max 99999",
            "option name ByoyomiMargin type spin default 30 min 0 max 60000",
            "option name DrawValueBlack type spin default 0 min -28999 max 28999",
            "option name DrawValueWhite type spin default 0 min -28999 max 28999",
            "option name MultiPV type spin default 1 min 1 max 35856",
            "option name MateGoal type combo default any var any var shortest var examine",
            "option name MateCheck type combo default all_royals var all_royals var any_royal",
            "option name MateCookExtraPlies type spin default 0 min 0 max 255",
        ];
        let names: HashSet<_> = ordered
            .iter()
            .filter_map(|line| line.split_whitespace().nth(2))
            .collect();
        assert_eq!(
            lines
                .iter()
                .copied()
                .filter(|line| {
                    line.strip_prefix("option name ")
                        .and_then(|option| option.split_whitespace().next())
                        .is_some_and(|name| names.contains(name))
                })
                .collect::<Vec<_>>(),
            ordered
        );
        #[cfg(feature = "native")]
        assert!(
            lines.windows(2).any(|pair| pair == &ordered[..2]),
            "{output}"
        );
        // EvalFileは宣言内容だけが規定されている。
        assert_eq!(
            lines
                .iter()
                .copied()
                .filter(|line| line.starts_with("option name EvalFile "))
                .collect::<Vec<_>>(),
            ["option name EvalFile type string default <empty>"]
        );
        assert!(!output.contains("USI_Ponder"));
    }

    /// chu-shogi.md第31条repetition:fourfold-drawの引き分け値は、符号と範囲を検査し、もう一方の設定を保つ。
    #[test]
    fn draw_value_fourfold_parsing_accepts_signed_bounds_and_preserves_rejected_values() {
        for (name, position, other_name, other_position) in [
            (
                "DrawValueBlack",
                "position startpos",
                "DrawValueWhite",
                "position startpos moves 6i6h",
            ),
            (
                "DrawValueWhite",
                "position startpos moves 6i6h",
                "DrawValueBlack",
                "position startpos",
            ),
        ] {
            let mut protocol = rules_only_protocol();
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name {other_name} value 31\n")
                ),
                ""
            );
            let check = |protocol: &mut UsiProtocol, value| {
                for (position, expected) in [(position, value), (other_position, 31)] {
                    assert_eq!(run(protocol, position), "");
                    assert_eq!(
                        inspect_go(protocol, "go depth 1", |request| request
                            .snapshot
                            .draw_value()),
                        expected,
                        "{name}: {position}"
                    );
                }
            };
            assert!(
                protocol
                    .searcher
                    .as_ref()
                    .unwrap()
                    .transposition_table()
                    .is_none()
            );
            for (value, expected) in [
                ("-50", -50),
                ("50", 50),
                ("0", 0),
                ("-28999", -28_999),
                ("28999", 28_999),
                ("5 0", 5),
                ("5\t0", 5),
                ("-007", -7),
            ] {
                let output = run(
                    &mut protocol,
                    &format!(
                        "setoption NAME {} VALUE {value}\n",
                        name.to_ascii_lowercase()
                    ),
                );
                assert_eq!(output, "", "{name}: {value}");
                check(&mut protocol, expected);
            }
            for value in [
                "29000",
                "-29000",
                "+5",
                "--5",
                "1.5",
                "1e3",
                "abc",
                "-",
                "- 5",
                "５",
                "2147483648",
                "-2147483648",
                "-2147483649",
            ] {
                let output = run(
                    &mut protocol,
                    &format!("setoption name {name} value {value}\n"),
                );
                assert_eq!(
                    output,
                    format!("info string error: invalid {name} value\n"),
                    "{value}"
                );
                check(&mut protocol, -7);
            }
            for suffix in ["", " value", " value "] {
                assert_eq!(
                    run(&mut protocol, &format!("setoption name {name}{suffix}\n")),
                    format!("info string error: missing {name} value\n")
                );
                check(&mut protocol, -7);
            }
        }
    }

    /// chu-shogi.md第31条repetition:fourfold-drawの引き分け値が変わった受理だけが、置換表と全ワーカーの履歴を消す。
    #[test]
    fn draw_values_clear_tables_only_on_a_change() {
        use crate::search::history_test_support::{
            TT_SENTINEL, assert_initial_history_samples, history_samples, seed_histories, seed_tt,
            tt_sample,
        };
        let mut protocol = history::setup(2);
        for name in ["DrawValueBlack", "DrawValueWhite"] {
            let searcher = protocol.searcher.as_mut().unwrap();
            seed_histories(searcher.histories_mut_for_test());
            seed_tt(searcher);
            assert_eq!(
                run(&mut protocol, &format!("setoption name {name} value -50\n")),
                ""
            );
            let searcher = protocol.searcher.as_mut().unwrap();
            assert_initial_history_samples(searcher.histories_for_test(), 2);
            assert_eq!(tt_sample(searcher), None);
            let before = seed_histories(searcher.histories_mut_for_test());
            seed_tt(searcher);
            for (value, reply) in [
                ("-50", String::new()),
                (
                    "29000",
                    format!("info string error: invalid {name} value\n"),
                ),
            ] {
                assert_eq!(
                    run(
                        &mut protocol,
                        &format!("setoption name {name} value {value}\n")
                    ),
                    reply
                );
                let searcher = protocol.searcher.as_ref().unwrap();
                assert_eq!(history_samples(searcher.histories_for_test()), before);
                assert_eq!(tt_sample(searcher), Some(TT_SENTINEL));
            }
        }
    }

    /// chu-shogi.md第31条repetition:fourfold-drawの引き分け値は、根の手番に対応するオプションを選ぶ。
    #[test]
    fn draw_value_fourfold_selects_the_root_side_option() {
        let mut protocol = rules_only_protocol();
        let check = |protocol: &mut UsiProtocol, black, white| {
            for (position, expected) in [
                ("position startpos", black),
                ("position startpos moves 6i6h", white),
            ] {
                assert_eq!(run(protocol, position), "");
                assert_eq!(
                    inspect_go(protocol, "go depth 1", |request| request
                        .snapshot
                        .draw_value()),
                    expected,
                    "{position}"
                );
            }
        };
        check(&mut protocol, 0, 0);
        assert_eq!(
            run(
                &mut protocol,
                "setoption name DrawValueBlack value -50\nsetoption name DrawValueWhite value 70\n"
            ),
            ""
        );
        check(&mut protocol, -50, 70);
    }

    /// chu-shogi.md第31条repetition:fourfold-drawの既定値0では、新規対局を挟んだ同じ探索の最善手と最終評価値が一致する。
    #[test]
    fn draw_value_fourfold_default_search_is_deterministic_across_new_games() {
        let mut protocol = prepared_test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let first = run(&mut protocol, "position startpos\ngo depth 3\n");
        let second = run(&mut protocol, "usinewgame\nposition startpos\ngo depth 3\n");
        let final_score = |output: &str| -> i32 {
            assert!(error_lines(output).is_empty(), "{output}");
            let line = output
                .lines()
                .rev()
                .find(|line| line.starts_with("info depth "))
                .unwrap();
            assert!(line.starts_with("info depth 3 "), "{output}");
            line.split_once(" score cp ")
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        assert_eq!(bestmoves(&first).len(), 1);
        assert_eq!(bestmoves(&first), bestmoves(&second));
        assert_eq!(final_score(&first), final_score(&second));
    }

    // [`UsiProtocol::handle_setoption`]のByoyomiMarginの単位と受理範囲を検査する。
    #[test]
    fn byoyomi_margin_accepts_bounds_and_rejects_invalid_values_without_changing_it() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "position startpos\n"), "");
        let margin = |protocol: &mut UsiProtocol| {
            inspect_go(protocol, "go btime 0 wtime 0 byoyomi 1000", |request| {
                request.limits.clock().unwrap().byoyomi_margin_ms()
            })
        };
        assert_eq!(margin(&mut protocol), 30);
        for (value, expected) in [("0", 0), ("60000", 60_000), ("00123", 123)] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name byoyomimargin value {value}\n")
                ),
                ""
            );
            assert_eq!(margin(&mut protocol), expected);
        }
        for value in [
            "",
            "value",
            "value -1",
            "value +1",
            "value 60001",
            "value nope",
            "value 1.5",
            "value 999999999999999999999999999",
        ] {
            let output = run(
                &mut protocol,
                &format!("setoption name ByoyomiMargin {value}\n"),
            );
            assert_eq!(
                output,
                if value.is_empty() || value == "value" {
                    "info string error: missing ByoyomiMargin value\n"
                } else {
                    "info string error: invalid ByoyomiMargin value\n"
                }
            );
            assert_eq!(margin(&mut protocol), 123);
        }
    }

    #[test]
    fn threads_accepts_boundaries_and_rejects_invalid_values() {
        // [`UsiProtocol::handle_setoption`]に従い、Threadsは1..=256だけを受理し、
        // 不正値には固定エラーを返す。正当値は無応答である。
        let mut protocol = test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        assert_eq!(run(&mut protocol, "position startpos\n"), "");
        // 探索開始へ渡す値を受信後に観測し、設定の無視や丸めを検出する。
        for (value, threads) in [("2", 2), ("1", 1), ("+2", 2)] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name tHREADS value {value}\n")
                ),
                ""
            );
            assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), threads);
            test_util::assert_unprepared_alpha_beta(&protocol);
        }
        let output = run(
            &mut protocol,
            concat!(
                "setoption name Threads\n",
                "setoption name Threads value nope\n",
                "setoption name Threads value 0\n",
                "setoption name Threads value 257\n",
            ),
        );

        assert_eq!(
            output,
            concat!(
                "info string error: Threads requires a value\n",
                "info string error: Threads must be an integer from 1 to 256\n",
                "info string error: Threads must be an integer from 1 to 256\n",
                "info string error: Threads must be an integer from 1 to 256\n",
            )
        );
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 2);
        test_util::assert_unprepared_alpha_beta(&protocol);
    }

    #[test]
    fn native_usi_threads_256_reaches_the_searcher() {
        let mut protocol = test_protocol();
        assert_eq!(run(&mut protocol, "setoption name Threads value 256\n"), "");
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 256);
        test_util::assert_unprepared_alpha_beta(&protocol);
    }

    /// 王将の逃げ先が奔王、竪行、飛車に覆われ、反車でも捕獲を防げない局面。
    /// 投了判定と反復の照合に使う拡張SFEN。
    const RESIGN_MATE_SFEN: &str = "q10v/k11/12/12/12/6A5/12/12/12/12/12/r10K b - 1";

    /// 先手の王将と歩兵に対して後手が玉将と飛車を持つ通常の負評価局面。
    const RESIGN_MATERIAL_SFEN: &str = "k11/12/12/12/12/r11/12/12/12/12/11P/11K b - 1";

    /// SFENで投了テストの局面を同期する。実探索を使う場合は呼び出し元で準備する。
    fn resignation_engine(sfen: &str) -> UsiProtocol {
        let mut protocol = test_protocol();
        let rules_text = "lishogi".parse::<Rules>().unwrap().to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let output = run(&mut protocol, &format!("position sfen {sfen}\n"));
        assert!(output.is_empty(), "{output}");
        protocol
    }

    /// 非投了の応答が、同じ局面のmovesに含まれる着手を1つ返すことを確認する。
    fn assert_legal_bestmove(output: &str, legal: &HashSet<String>) {
        let best = bestmoves(output);
        assert_eq!(best.len(), 1, "{output}");
        assert!(
            legal.contains(best[0].split_whitespace().nth(1).unwrap()),
            "{output}"
        );
    }

    #[test]
    fn resign_value_validates_bounds_and_keeps_previous_value() {
        let mut protocol = fixed_resignation_position();
        for (value, score, resign) in [
            ("1", -1, true),
            ("99999", -29_999, false),
            ("00013", -13, true),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name rEsIgNvAlUe value {value}\n")
                ),
                "",
                "{value}"
            );
            assert_resignation(&mut protocol, score, 1, resign, None, false);
            assert_resignation(&mut protocol, score + 1, 1, false, None, false);
        }
        for (value, reason) in [
            ("", "missing"),
            ("value", "missing"),
            ("value 0", "invalid"),
            ("value -1", "invalid"),
            ("value +1", "invalid"),
            ("value 100000", "invalid"),
            ("value nope", "invalid"),
            ("value 1.5", "invalid"),
            ("value 999999999999999999999999999", "invalid"),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name rEsIgNvAlUe {value}\n"),
                ),
                format!("info string error: {reason} ResignValue value\n"),
                "{value}"
            );
            assert_resignation(&mut protocol, -13, 1, true, None, false);
            assert_resignation(&mut protocol, -12, 1, false, None, false);
        }
    }

    // [`UsiProtocol::should_resign`]の契約に従い、深さ0の静的評価では投了しない。
    #[test]
    fn resignation_depth_zero_returns_a_legal_move_without_search_info() {
        let output = lishogi_search_session(&format!(
            "setoption name USI_Hash value 1\nsetoption name ResignValue value 1\nposition sfen {RESIGN_MATERIAL_SFEN}\nmoves\ngo nodes 1\n"
        ));
        assert!(error_lines(&output).is_empty(), "{output}");
        assert!(
            !output.lines().any(|line| line.starts_with("info depth ")),
            "{output}"
        );
        assert!(output.contains("info string stop nodes\n"), "{output}");
        assert_legal_bestmove(&output, &moves_sets(&output)[0]);
    }

    // [`UsiProtocol::should_resign`]の既定閾値と投了の出力形式を検証する。
    #[test]
    fn resignation_default_emits_mate_info_then_stop_then_resign_once() {
        let output =
            lishogi_search_session(&format!("position sfen {RESIGN_MATE_SFEN}\ngo depth 2\n"));
        assert!(error_lines(&output).is_empty(), "{output}");
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(
            &lines[lines.len() - 2..],
            ["info string stop depth", "bestmove resign"]
        );
        assert!(
            lines[..lines.len() - 2]
                .iter()
                .all(|line| line.starts_with("info depth ") && line.contains(" score mate -")),
            "{output}"
        );
        assert_eq!(bestmoves(&output), ["bestmove resign"]);
        // 同じ完了深さを投了のために再出力しない。
        let depths: Vec<_> = lines[..lines.len() - 2]
            .iter()
            .map(|line| {
                line.split_whitespace()
                    .nth(2)
                    .unwrap()
                    .parse::<u32>()
                    .unwrap()
            })
            .collect();
        assert!(!depths.is_empty());
        assert!(depths.windows(2).all(|pair| pair[0] < pair[1]), "{output}");
    }

    #[test]
    fn fixed_scores_resign_at_signed_threshold_only() {
        let mut protocol = fixed_resignation_position();
        for (threshold, depth, score, resign) in [
            (100, 1, -101, true),
            (100, 1, -100, true),
            (100, 1, -99, false),
            (100, 1, 101, false),
            (100, 0, -101, false),
            (100, 2, -29_743, false), // 反復負けは投了の対象外。
            (29_998, 2, -29_998, true),
            (29_999, 2, -29_998, false),
            (99_999, 2, -29_998, false),
            (1, 1, 29_999, false),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name ResignValue value {threshold}\n")
                ),
                ""
            );
            assert_resignation(&mut protocol, score, depth, resign, None, false);
        }
    }

    // [`UsiProtocol::should_resign`]に従い、途中結果の下界が投了閾値を下回っても
    // 完了値で判定し、通常終了・保留後のstop・ponderhitのいずれでも着手を返す。
    #[test]
    fn fixed_completion_resigns_on_completed_score_not_partial_bound() {
        for (multi_pv, partial_score, score_text, release) in [
            (1, -1000, "cp -1000", None),
            (2, -search::MATE + 1, "mate -0", Some("stop")),
            (1, -1000, "cp -1000", Some("ponderhit")),
        ] {
            let mut protocol = fixed_resignation_position();
            assert_eq!(
                run(
                    &mut protocol,
                    &format!(
                        "setoption name ResignValue value 100\nsetoption name MultiPV value {multi_pv}\n"
                    ),
                ),
                ""
            );
            let mv = protocol.engine().unwrap().game().legal_moves()[0];
            let request = go_request(
                &mut protocol,
                if release.is_some() {
                    "go ponder depth 2"
                } else {
                    "go depth 2"
                },
            );
            let mut output = Vec::new();
            deliver_finished(
                &mut protocol,
                request,
                &mut output,
                mv,
                fixed_pv(mv, 2, 100),
                100,
                Some(partial_score),
            );
            if let Some(command) = release {
                assert!(bestmoves(std::str::from_utf8(&output).unwrap()).is_empty());
                assert_eq!(
                    protocol
                        .handle_searching_line(command.into(), &mut output)
                        .unwrap(),
                    SearchAction::Continue
                );
            }
            let output = String::from_utf8(output).unwrap();
            let rank = if multi_pv == 2 { " multipv 1" } else { "" };
            let word = usi::text_generated(protocol.engine().unwrap().game().position(), mv);
            assert_eq!(
                output,
                format!(
                    "info string partial\ninfo depth 3{rank} score {score_text} lowerbound nodes 20 nps 0 time 0 pv {word}\ninfo string stop depth\nbestmove {word}\n"
                )
            );
        }
    }

    fn fixed_resignation_position() -> UsiProtocol {
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!("position sfen {RESIGN_MATERIAL_SFEN}\n")
            ),
            ""
        );
        protocol
    }

    fn fixed_pv(mv: Move, depth: u32, score: i32) -> Vec<PvLine> {
        vec![PvLine {
            depth,
            score: Some(score),
            moves: vec![mv],
        }]
    }

    // chu-shogi.md第31条repetition:fourfold-drawの反復負けは、実際の裁定より早く投了しない。
    #[test]
    fn resignation_repetition_band_is_excluded_at_every_threshold() {
        for threshold in [1, 20_000, 29_487, 29_743, 99_999] {
            let mut protocol = fixed_resignation_position();
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name ResignValue value {threshold}\n")
                ),
                ""
            );
            for score in [-29_487, -29_740, -29_743] {
                for depth in [0, 2] {
                    assert_resignation(&mut protocol, score, depth, false, None, false);
                }
            }
        }
        let mut protocol = fixed_resignation_position();
        for (score, expected) in [
            (-29_744, true),
            (-29_999, true),
            (-29_486, true),
            (-20_000, true),
            (-19_999, false),
            (29_487, false),
            (29_743, false),
        ] {
            assert_resignation(&mut protocol, score, 2, expected, None, false);
            assert_resignation(&mut protocol, score, 0, false, None, false);
        }
    }

    /// 固定した採用結果を通常・保留・先読み中の各状態へ届ける。
    fn assert_resignation(
        protocol: &mut UsiProtocol,
        score: i32,
        depth: u32,
        resign: bool,
        release: Option<&str>,
        running_hit: bool,
    ) {
        let game = protocol.engine().unwrap().game();
        let mv = game.legal_moves()[0];
        let mv_text = usi::text_generated(game.position(), mv);
        let request = go_request(
            protocol,
            if release.is_some() || running_hit {
                "go ponder depth 2"
            } else {
                "go depth 2"
            },
        );
        let mut output = Vec::new();
        if running_hit {
            assert_eq!(
                protocol
                    .handle_searching_line("ponderhit".into(), &mut output)
                    .unwrap(),
                SearchAction::PonderHit
            );
            assert!(output.is_empty());
        }
        deliver_finished(
            protocol,
            request,
            &mut output,
            mv,
            fixed_pv(mv, depth, score),
            score,
            None,
        );
        if let Some(command) = release {
            assert!(bestmoves(std::str::from_utf8(&output).unwrap()).is_empty());
            assert_eq!(
                protocol
                    .handle_searching_line(command.into(), &mut output)
                    .unwrap(),
                SearchAction::Continue
            );
        }
        let text = String::from_utf8(output).unwrap();
        let expected = if resign { "resign" } else { &mv_text };
        assert_eq!(
            bestmoves(&text),
            [format!("bestmove {expected}")],
            "score={score}, depth={depth}, release={release:?}, running_hit={running_hit}: {text}"
        );
        if depth > 0 && (-29_743..=-29_487).contains(&score) {
            assert!(text.contains(&format!(" score cp {score} ")), "{text}");
        }
        if score == -29_744 && depth > 0 {
            assert!(text.contains(" score mate -254 "), "{text}");
        }
    }

    // chu-shogi.md第31条repetition:fourfold-draw: 反復負けの見込みでは投了せず、詰み帯の境界では投了する。
    #[test]
    fn article_31_resignation_repetition_band_returns_a_legal_move_or_resigns() {
        let mut protocol = fixed_resignation_position();
        for score in [-29_487, -29_740, -29_743, -29_744] {
            assert_resignation(&mut protocol, score, 2, score == -29_744, None, false);
        }
        for (release, running_hit) in [
            (Some("stop"), false),
            (Some("ponderhit"), false),
            (None, true),
        ] {
            for score in [-29_743, -29_744] {
                assert_resignation(
                    &mut protocol,
                    score,
                    2,
                    score == -29_744,
                    release,
                    running_hit,
                );
            }
        }
    }

    // [`UsiProtocol::should_resign`]の判定対象と投了の出力形式を検証する。
    // 探索イベント境界へ規範値を入力し、進捗と採用値が異なる場合を決定的に検証する。
    #[test]
    fn resignation_uses_adopted_score_without_repeating_info() {
        for (score, threshold, resign, release) in [
            (-100, 100, true, None),
            (0, 1, false, Some("stop")),
            (100, 1, false, None),
        ] {
            let mut protocol = fixed_resignation_position();
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name ResignValue value {threshold}\n")
                ),
                ""
            );
            let game = protocol.engine().unwrap().game();
            let mv = game.legal_moves()[0];
            let mv_text = usi::text_generated(game.position(), mv);
            let request = go_request(
                &mut protocol,
                if release.is_some() {
                    "go ponder depth 2"
                } else {
                    "go depth 2"
                },
            );
            let mut output = Vec::new();
            let (progress_score, progress_word) = if resign {
                (100, "cp 100")
            } else {
                (-29_999, "mate -0")
            };
            protocol
                .handle_search_event(
                    SearchEvent::Progress {
                        search_id: request.search_id,
                        nodes: 10,
                        elapsed: Duration::ZERO,
                        lines: fixed_pv(mv, 2, progress_score),
                    },
                    None,
                    &mut output,
                )
                .unwrap();
            assert_eq!(
                std::str::from_utf8(&output).unwrap(),
                format!("info depth 2 score {progress_word} nodes 10 nps 0 time 0 pv {mv_text}\n")
            );
            let before = output.len();
            deliver_finished(
                &mut protocol,
                request,
                &mut output,
                mv,
                fixed_pv(mv, 2, score),
                score,
                None,
            );
            if let Some(command) = release {
                assert_eq!(output.len(), before, "held result must not repeat info");
                assert_eq!(
                    protocol
                        .handle_searching_line(command.into(), &mut output)
                        .unwrap(),
                    SearchAction::Continue
                );
            }
            let released = std::str::from_utf8(&output[before..]).unwrap();
            let expected = if resign { "resign" } else { &mv_text };
            assert_eq!(
                released,
                format!("info string stop depth\nbestmove {expected}\n")
            );
        }
    }

    // [`UsiProtocol::should_resign`]の適用範囲を検査する。
    // Protocol::runの完了待ちもチャネル経路と同じ応答を返す。
    #[test]
    fn resignation_sequential_normal_and_ponderhit_return_resign() {
        for commands in ["go depth 2\n", "go ponder depth 2\nponderhit\n"] {
            let mut protocol = resignation_engine(RESIGN_MATE_SFEN);
            prepare_test_searcher(&mut protocol);
            let mut output = Vec::new();
            protocol
                .run(&mut std::io::Cursor::new(commands), &mut output)
                .unwrap();
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains(" score mate -"), "{output}");
            assert!(
                output.ends_with("info string stop depth\nbestmove resign\n"),
                "{output}"
            );
            assert_eq!(bestmoves(&output), ["bestmove resign"]);
        }
    }

    // [`UsiProtocol::should_resign`]と[`UsiProtocol::handle_state`]の契約を検査する。
    #[test]
    fn resignation_preserves_position_moves_and_gameover_lifecycle() {
        let mut protocol = resignation_engine(RESIGN_MATE_SFEN);
        prepare_test_searcher(&mut protocol);
        let mut output = run(&mut protocol, "state\nmoves\ngo depth 2\n");
        output.push_str(&run(&mut protocol, "state\nmoves\ngo depth 2\n"));
        output.push_str(&run(&mut protocol, &format!(
            "position sfen {RESIGN_MATERIAL_SFEN}\nstate\ngameover lose\nstate\nposition sfen {RESIGN_MATE_SFEN}\nstate\ngo depth 2\n"
        )));
        assert_eq!(error_lines(&output), [STATE_ERROR]);
        assert_eq!(bestmoves(&output), ["bestmove resign"; 3]);
        let states = state_lines(&output);
        assert_eq!(states.len(), 4);
        assert_eq!(states[0], states[1]);
        assert_eq!(states[0], states[3]);
        assert!(states.iter().all(|line| line.ends_with("status ongoing")));
        assert!(states[2].contains(RESIGN_MATERIAL_SFEN.strip_suffix(" - 1").unwrap()));
        let moves = moves_sets(&output);
        assert_eq!(moves.len(), 2);
        assert_eq!(moves[0], moves[1]);
    }

    /// 実行中の探索から深さ1の進捗だけを処理し、停止経路へ渡す。
    fn resignation_wait_for_iteration(
        protocol: &mut UsiProtocol,
        thread: &mut Option<RunningThread>,
        output: &mut Vec<u8>,
    ) {
        let Some(RunningThread::Normal(handle)) = thread.as_ref() else {
            panic!("search must be running")
        };
        let event = receive(handle.events(), Duration::from_secs(5)).unwrap();
        assert!(
            matches!(&event, SearchEvent::Progress { lines, .. } if lines[0].depth == 1 && lines[0].score.unwrap() < 0)
        );
        protocol
            .handle_threaded_event(thread, event, output)
            .unwrap();
    }

    // [`UsiProtocol::should_resign`]の適用範囲と[`write_bestmove`]の停止理由を検査する。
    // 完了イベントをまだ消費していないRunningからstopを処理する。
    #[test]
    fn resignation_running_stop_returns_resign_for_ponder_search() {
        let mut protocol = resignation_engine(RESIGN_MATERIAL_SFEN);
        prepare_test_searcher(&mut protocol);
        run(&mut protocol, "setoption name ResignValue value 1\n");
        let mut output = Vec::new();
        let mut thread = start_test_search(&mut protocol, &["ponder", "depth", "256"], &mut output);
        resignation_wait_for_iteration(&mut protocol, &mut thread, &mut output);
        protocol
            .handle_threaded_searching_line(&mut thread, "stop".to_owned(), &mut output)
            .unwrap();
        assert!(protocol.active.is_none());
        let output = String::from_utf8(output).unwrap();
        assert!(
            output.ends_with("info string stop external\nbestmove resign\n"),
            "{output}"
        );
        assert_eq!(bestmoves(&output), ["bestmove resign"]);
    }

    // [`UsiProtocol::should_resign`]と[`UsiProtocol::handle_searching_line`]の契約を検査する。
    #[test]
    fn resignation_running_ponderhit_continues_until_the_adopted_result() {
        let mut protocol = resignation_engine(RESIGN_MATERIAL_SFEN);
        prepare_test_searcher(&mut protocol);
        run(&mut protocol, "setoption name ResignValue value 1\n");
        let mut output = Vec::new();
        let mut thread = start_test_search(
            &mut protocol,
            &["ponder", "depth", "256", "nodes", "50000"],
            &mut output,
        );
        resignation_wait_for_iteration(&mut protocol, &mut thread, &mut output);
        protocol
            .handle_threaded_searching_line(&mut thread, "ponderhit".to_owned(), &mut output)
            .unwrap();
        assert!(matches!(
            protocol.active,
            Some(ActiveSearch::Running { .. })
        ));
        assert!(bestmoves(std::str::from_utf8(&output).unwrap()).is_empty());
        while protocol.active.is_some() {
            protocol
                .wait_search_event(&mut thread, &mut output)
                .unwrap();
        }
        let output = String::from_utf8(output).unwrap();
        assert!(
            output.ends_with("info string stop nodes\nbestmove resign\n"),
            "{output}"
        );
        assert_eq!(bestmoves(&output), ["bestmove resign"]);
    }

    #[test]
    fn resignation_held_depth_zero_does_not_resign_on_stop_or_ponderhit() {
        let mut protocol = fixed_resignation_position();
        assert_eq!(
            run(&mut protocol, "setoption name ResignValue value 1\n"),
            ""
        );
        for command in ["stop", "ponderhit"] {
            assert_resignation(&mut protocol, -29_998, 0, false, Some(command), false);
        }
    }

    // [`UsiProtocol::handle_setoption`]と[`UsiProtocol::should_resign`]の契約。待機列は現在のbestmoveより後に適用する。
    #[test]
    fn resignation_option_changes_wait_until_running_result_is_released() {
        let mut protocol = fixed_resignation_position();
        assert_eq!(
            run(&mut protocol, "setoption name ResignValue value 99999\n"),
            ""
        );
        let game = protocol.engine().unwrap().game();
        let mv = game.legal_moves()[0];
        let text = usi::text_generated(game.position(), mv);
        let request = go_request(&mut protocol, "go ponder depth 1");
        let mut output = Vec::new();
        assert_eq!(
            protocol
                .handle_searching_line("setoption name ResignValue value 1".into(), &mut output)
                .unwrap(),
            SearchAction::Continue
        );
        assert_eq!(output, b"");
        assert_eq!(protocol.take_deferred_line(), None);
        deliver_finished(
            &mut protocol,
            request,
            &mut output,
            mv,
            fixed_pv(mv, 1, -13),
            -13,
            None,
        );
        assert_eq!(
            bestmoves(std::str::from_utf8(&output).unwrap()),
            Vec::<&str>::new()
        );
        assert_eq!(
            protocol
                .handle_searching_line("stop".into(), &mut output)
                .unwrap(),
            SearchAction::Continue
        );
        assert_eq!(
            bestmoves(std::str::from_utf8(&output).unwrap()),
            [format!("bestmove {text}")]
        );
        let deferred = protocol.take_deferred_line();
        assert_eq!(
            deferred.as_deref(),
            Some("setoption name ResignValue value 1")
        );
        assert_eq!(protocol.take_deferred_line(), None);
        assert_eq!(run(&mut protocol, &deferred.unwrap()), "");
        assert_resignation(&mut protocol, -13, 1, true, None, false);
    }

    #[test]
    fn isready_allocates_the_default_transposition_table_before_the_first_go() {
        // 対局開始直後の手が置換表の確保を待たないよう、isreadyで既定容量の
        // [`UsiProtocol::handle_idle_line`]のisready分岐に従い、探索前に置換表を作る。
        let mut protocol = UsiProtocol::new();
        run(
            &mut protocol,
            &format!("setoption name EvalFile value {TEST_NETWORK}\n"),
        );
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let before = run(&mut protocol, "position startpos\nstate\n");
        assert!(
            protocol
                .searcher
                .as_ref()
                .unwrap()
                .transposition_table()
                .is_none()
        );
        let output = run(&mut protocol, "isready\nstate\n");
        let lines: Vec<_> = output.lines().collect();
        assert!(output.starts_with(&ready_response()));
        // モジュールdocのコマンド表に従い、isreadyは対局状態を変えない。
        assert_eq!(before.lines().collect::<Vec<_>>(), [lines[2]]);
        assert_eq!(
            protocol
                .searcher
                .as_ref()
                .unwrap()
                .transposition_table()
                .expect("isready must allocate a transposition table")
                .capacity_mib(),
            256
        );
    }

    // chu-shogi.md第33条とSetRulesの契約: 受信時に検証し、拒否時は直前の正当な次局規則を保つ。
    #[test]
    fn article_33_ruleset_values_are_validated_and_pending_survives_rejection() {
        let mut protocol = rules_only_protocol();
        for (accepted, rejected, expected_state) in [
            (
                "lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:standard",
                &[
                    (
                        "lion-counter:unconditional-non-lion+LION-COUNTER:UNCONDITIONAL-NON-LION",
                        "duplicate rule option: lion-counter:unconditional-non-lion",
                    ),
                    ("XX9", "unknown rule option: \"XX9\""),
                    (
                        "lion-counter:unconditional-non-lion+royal-capture-only",
                        "missing promotion rule",
                    ),
                    (
                        "JCSA trailing",
                        "RuleSet requires exactly one value immediately after 'value'",
                    ),
                ][..],
                "lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:standard",
            ),
            (
                "lishogi",
                &[("standard", "unknown rule option: \"standard\"")],
                "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
            ),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name RuleSet value {accepted}\n")
                ),
                ""
            );
            assert_eq!(
                run(&mut protocol, "setoption name RuleSet extra value JCSA\n"),
                "info string error: RuleSet requires exactly one value immediately after 'value'\n"
            );
            for (value, error) in rejected {
                assert_eq!(
                    run(
                        &mut protocol,
                        &format!("setoption name RuleSet value {value}\n")
                    ),
                    format!("info string error: {error}\n")
                );
            }
            assert_eq!(
                run(&mut protocol, "usinewgame\nposition startpos\nstate\n"),
                format!("state rules {expected_state} board {INITIAL_BOARD} status ongoing\n")
            );
        }
    }

    #[test]
    fn article_33_presets_expand_to_code_lists() {
        // [`UsiProtocol::handle_setoption`]と[`EngineCommand::SetRules`]の契約、およびchu-shogi.md第33条第5項と第6項に従う。
        let mut protocol = test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let output = run(
            &mut protocol,
            "setoption name RuleSet value LISHOGI\nusinewgame\nposition startpos\nstate\n",
        );
        assert_eq!(
            output,
            format!(
                "state rules lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only board {INITIAL_BOARD} status ongoing\n"
            )
        );
        let output = run(
            &mut protocol,
            "gameover win\nsetoption name RuleSet value JCSA\nposition startpos\nstate\n",
        );
        assert_eq!(
            state_rules(state_lines(&output)[0]),
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"
        );
    }

    #[test]
    fn ruleset_changes_latch_until_the_next_game() {
        // [`crate::protocol::engine`]の表に従い、対局中のSetPositionは現局の規則で再構成する。
        let mut protocol = test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );

        assert_eq!(
            run(
                &mut protocol,
                "position startpos moves 6i6h\nsetoption name RuleSet value lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:standard\n",
            ),
            ""
        );

        let mut expected = Game::new(Rules::JCSA);
        for text in ["6i6h", "1d1e"] {
            let mv = usi::parse(expected.position(), text).unwrap();
            assert_eq!(expected.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let accepted = "position startpos moves 6i6h 1d1e";
        let state = format!(
            "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard board {} status ongoing\n",
            to_sfen(expected.position())
        );
        assert_eq!(run(&mut protocol, accepted), "");
        assert_eq!(run(&mut protocol, "state\n"), state);

        // 接頭辞が異なる全列の再送でも、現局の規則のまま2手を適用する。
        assert_eq!(run(&mut protocol, "position startpos moves 5i5h"), "");
        assert_eq!(run(&mut protocol, accepted), "");
        assert_eq!(run(&mut protocol, "state\n"), state);
        assert_eq!(protocol.engine().unwrap().ply(), 2);

        // commit点（次局開始）で初めて反映される。
        assert_eq!(
            run(&mut protocol, "gameover win\nposition startpos\nstate\n"),
            format!(
                "state rules lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:standard board {INITIAL_BOARD} status ongoing\n"
            )
        );
    }

    #[test]
    fn usi_variant_accepts_only_chushogi() {
        // [`UsiProtocol::handle_setoption`]と[`EngineCommand::SetRules`]の契約: USI_Variantは値chushogiだけを受理し、他はエラー通知。
        let mut protocol = rules_only_protocol();
        let before = run(&mut protocol, "position startpos\nstate\n");
        assert_eq!(
            before,
            format!(
                "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard board {INITIAL_BOARD} status ongoing\n"
            )
        );
        for (suffix, expected) in [
            ("value chushogi", ""),
            ("value ChUsHoGi", ""),
            (
                "value shogi",
                "info string error: unsupported USI_Variant value 'shogi'\n",
            ),
            (
                "value standard",
                "info string error: unsupported USI_Variant value 'standard'\n",
            ),
            ("", "info string error: USI_Variant requires a value\n"),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name USI_Variant {suffix}\n")
                ),
                expected,
                "{suffix}"
            );
            assert_eq!(run(&mut protocol, "state\n"), before);
        }
    }

    #[test]
    fn article_5_startpos_is_read_as_the_chu_shogi_initial_position() {
        // モジュールdocのstartposの解釈とchu-shogi.md第5条に従う。
        let startpos = session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\nstate\nmoves\n",
        );
        let sfen = session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("position sfen {INITIAL_BOARD} - 1\nstate\nmoves\n"),
        );

        assert_eq!(
            state_lines(&startpos)[0],
            format!(
                "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard board {INITIAL_BOARD} status ongoing"
            )
        );
        assert_eq!(state_lines(&startpos), state_lines(&sfen));
        let moves = moves_sets(&startpos);
        assert_eq!(moves.len(), 1, "{startpos}");
        assert_eq!(moves, moves_sets(&sfen), "{sfen}");
    }

    // EngineCommand::SetPositionの原子性: 構文エラーも途中の不合法手も状態を変えない。
    #[test]
    fn invalid_positions_are_rejected_atomically() {
        use minase_core::notation::sfen::SfenError;
        for (input, reason) in [
            (
                "position startpos moves 6i6h 1a1b".to_owned(),
                "illegal move '1a1b': illegal movement".to_owned(),
            ),
            (
                "position sfen broken-input".to_owned(),
                SfenError::InvalidExtendedFieldCount { found: 1 }.to_string(),
            ),
            (
                "position startpos moves 1a1b".to_owned(),
                "illegal move '1a1b': illegal movement".to_owned(),
            ),
            (
                "position unknown".to_owned(),
                "position requires startpos or sfen".to_owned(),
            ),
            (
                "position startpos extra".to_owned(),
                "position startpos has unexpected fields".to_owned(),
            ),
            (
                format!("position sfen {INITIAL_BOARD} - 1 typo"),
                SfenError::PromotionDeferredRequiresRule.to_string(),
            ),
            (
                format!("position sfen {INITIAL_BOARD} - 1 - extra"),
                SfenError::InvalidExtendedFieldCount { found: 6 }.to_string(),
            ),
        ] {
            let mut protocol = test_protocol();
            set_test_rules(
                &mut protocol,
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone,
                ],
            );
            let valid = "position startpos moves 6i6h";
            assert_eq!(run(&mut protocol, valid), "");
            let before = run(&mut protocol, "state\nmoves\n");
            assert_eq!(state_lines(&before).len(), 1, "{input}: {before}");
            assert_eq!(moves_sets(&before).len(), 1, "{input}: {before}");
            assert_eq!(
                run(&mut protocol, &input),
                format!("info string error: {reason}\n"),
                "{input}"
            );
            assert_eq!(run(&mut protocol, "state\nmoves\n"), before, "{input}");
            reject_go(
                &mut protocol,
                "go depth 1",
                "go requires a synchronized position",
            );
            assert_eq!(run(&mut protocol, valid), "", "{input}");
            inspect_go(&mut protocol, "go depth 1", |request| {
                assert_eq!(
                    request.snapshot.position().side_to_move(),
                    Color::White,
                    "{input}"
                );
            });
        }
    }

    fn position_query_reply<'a>(
        output: &'a str,
        with_moves: bool,
        case: &str,
    ) -> (&'a str, Vec<&'a str>) {
        assert!(output.ends_with('\n'), "{case}: {output:?}");
        let mut lines = output.lines();
        let state = lines.next().unwrap_or_default();
        assert!(state.starts_with("state "), "{case}: {output}");
        let moves = lines.next();
        assert_eq!(
            moves.map(|line| line.starts_with("moves ")),
            with_moves.then_some(true),
            "{case}: {output}"
        );
        assert_eq!(lines.next(), None, "{case}: {output}");
        let mut words: Vec<_> = moves
            .into_iter()
            .flat_map(|line| line.split_whitespace().skip(1))
            .collect();
        words.sort_unstable();
        let count = words.len();
        words.dedup();
        assert_eq!(words.len(), count, "{case}: duplicate moves: {output}");
        (state, words)
    }

    // handle_positionの契約: 差分適用、再送、短縮、置換は全再生と一致する。
    #[test]
    fn article_31_incremental_and_replaced_positions_match_full_replay() {
        let changed_board = INITIAL_BOARD.replace("LFCSGKEGSCFL b", "LFCSGKEGSCF1 b");
        let mut cases = vec![
            (
                "article 31 fourfold repetition incremental",
                vec![RuleOption::RepetitionFourfoldDraw],
                vec![
                    "position startpos".to_owned(),
                    "position startpos moves 3i3h".to_owned(),
                    "position startpos moves 3i3h 5a4b".to_owned(),
                    "position startpos moves 3i3h 5a4b 8l9k".to_owned(),
                ],
                "position startpos moves 3i3h 5a4b 8l9k 8b9b".to_owned(),
            ),
            (
                "article 21 royal capture",
                vec![
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone,
                ],
                vec![format!("position sfen {ROYAL_SFEN}")],
                format!("position sfen {ROYAL_SFEN} moves 7g7d"),
            ),
        ];
        for command in [
            "position startpos moves 6i6h 1d1e".to_owned(),
            "position startpos moves 6i6h".to_owned(),
            "position startpos moves 3i3h 1d1e".to_owned(),
            format!("position sfen {changed_board} - 1 moves 6i6h 1d1e"),
        ] {
            cases.push((
                "article 31 fourfold repetition resend or replacement",
                vec![RuleOption::RepetitionFourfoldDraw],
                vec!["position startpos moves 6i6h 1d1e".to_owned()],
                command,
            ));
        }
        let mut prelude = Vec::new();
        for moves in [
            "6i6h",
            "5i5h",
            "6i6h",
            "6i6h 6d6e",
            "6i6h 5d5e",
            "6i6h 6d6e",
            "6i6h 6d6e 5i5h",
            "5i5h 5d5e 6i6h",
        ] {
            let command = format!("position startpos moves {moves}");
            cases.push((
                "article 31 repetition prohibition last move replacement",
                vec![RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone],
                prelude.clone(),
                command.clone(),
            ));
            prelude.push(command);
        }
        for (name, rules, prelude, command) in cases {
            let mut full_protocol = test_protocol();
            let rules_text = rules_from_options(&rules).to_string();
            assert_eq!(
                run(
                    &mut full_protocol,
                    &format!("setoption name RuleSet value {rules_text}\n")
                ),
                ""
            );
            let mut incremental_protocol = test_protocol();
            let rules_text = rules_from_options(&rules).to_string();
            assert_eq!(
                run(
                    &mut incremental_protocol,
                    &format!("setoption name RuleSet value {rules_text}\n")
                ),
                ""
            );
            for input in &prelude {
                let output = run(&mut incremental_protocol, input);
                assert!(output.is_empty(), "{name}: prelude={input}: {output}");
            }
            // 終局局面ではmovesは固定エラーとなるため、stateだけを照会する。
            let with_moves = name != "article 21 royal capture";
            let queries = if with_moves {
                "state\nmoves\n"
            } else {
                "state\n"
            };
            let input = format!("{command}\n{queries}");
            let expected = run(&mut full_protocol, &input);
            let actual = run(&mut incremental_protocol, &input);
            assert_eq!(
                position_query_reply(&actual, with_moves, name),
                position_query_reply(&expected, with_moves, name),
                "{name}: {command}"
            );
            assert_eq!(
                incremental_protocol.engine().unwrap().game().position(),
                full_protocol.engine().unwrap().game().position(),
                "{name}: {command}"
            );
            assert_eq!(
                incremental_protocol.engine().unwrap().ply(),
                full_protocol.engine().unwrap().ply(),
                "{name}: {command}"
            );
        }
    }

    #[test]
    fn article_31_fourfold_incremental_and_full_replay_draw_at_the_fourth_occurrence() {
        use minase_core::test_util::{position, sq};
        let board = position(
            Color::Black,
            &[
                (sq(3, 3), Color::Black, minase_core::PieceKind::King),
                (sq(8, 8), Color::White, minase_core::PieceKind::King),
            ],
        );
        let command = format!("position sfen {} - 1 moves", to_sfen(&board));
        let cycle = " 9i9h 4d4e 9h9i 4e4d";
        let final_position = format!("{command}{}", cycle.repeat(3));
        let expected = format!(
            "state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none board {} status draw repetition\n",
            to_sfen(&board)
        );
        let new_protocol = || {
            let mut protocol = test_protocol();
            set_test_rules(
                &mut protocol,
                &[
                    RuleOption::RepetitionFourfoldDraw,
                    RuleOption::ExhaustionNone,
                ],
            );
            protocol
        };
        let mut incremental = new_protocol();
        for rounds in [1, 2] {
            assert_eq!(
                run(
                    &mut incremental,
                    &format!("{command}{}", cycle.repeat(rounds))
                ),
                ""
            );
            assert!(run(&mut incremental, "state\n").ends_with(" status ongoing\n"));
        }
        for mut protocol in [new_protocol(), incremental] {
            assert_eq!(run(&mut protocol, &final_position), "");
            assert_eq!(run(&mut protocol, "state\n"), expected);
        }
    }

    #[test]
    fn invalid_position_replacement_leaves_game_but_blocks_search() {
        let mut protocol = rules_only_protocol();
        let valid = "position startpos moves 5i5h 5d5e 6i6h";
        assert_eq!(run(&mut protocol, valid), "");
        let before = run(&mut protocol, "state\n");
        let output = run(&mut protocol, "position startpos moves 5i5h 5d5e invalid");
        assert_eq!(error_lines(&output).len(), 1);
        assert_eq!(run(&mut protocol, "state\n"), before);
        reject_go(
            &mut protocol,
            "go depth 1",
            "go requires a synchronized position",
        );
        assert_eq!(run(&mut protocol, valid), "");
        inspect_go(&mut protocol, "go depth 1", |request| {
            assert_eq!(request.snapshot.position().side_to_move(), Color::White);
        });
        test_util::assert_unprepared_alpha_beta(&protocol);
    }

    #[test]
    fn go_time_arguments_are_accepted_and_normalized_per_side() {
        let mut protocol = rules_only_protocol();
        let (board, _) = INITIAL_BOARD.rsplit_once(' ').unwrap();
        let go = "go btime 1000 wtime 2000 binc 30 winc 40 byoyomi 500 nodes 1";
        for (side, remaining, increment, opponent) in [('b', 1000, 30, 2000), ('w', 2000, 40, 1000)]
        {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("position sfen {board} {side} - 38\n")
                ),
                ""
            );
            inspect_go(&mut protocol, go, |request| {
                assert!(!request.ponder);
                assert_eq!(request.limits.nodes(), Some(1));
                assert_eq!(
                    request.limits.clock(),
                    Some(ClockLimits::new(remaining, increment, 500, Some(opponent), 37).unwrap())
                );
            });
        }
    }

    #[test]
    fn go_clock_requires_opponent_time_only_when_time_advantage_applies() {
        let mut protocol = rules_only_protocol();
        let (board, _) = INITIAL_BOARD.rsplit_once(' ').unwrap();
        for (go, side) in [
            ("go btime 1000", 'b'),
            ("go wtime 1000", 'w'),
            ("go ponder btime 1000", 'b'),
        ] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("position sfen {board} {side} - 1\n")
                ),
                ""
            );
            reject_go(
                &mut protocol,
                go,
                "search clock without byoyomi requires the opponent's remaining time",
            );
        }
        inspect_go(&mut protocol, "go btime 1000 byoyomi 100", |request| {
            assert_eq!(
                request.limits.clock(),
                Some(ClockLimits::new(1000, 0, 100, None, 0).unwrap())
            );
        });
    }

    #[test]
    fn position_tracks_absolute_ply_from_sfen_and_moves() {
        // [`Engine::ply`]と[`ClockLimits::ply`]に従い、SFENの基底手数と適用した手数の和を時計へ渡す。
        let mut protocol = rules_only_protocol();
        for (position, ply) in [
            ("position startpos moves 6i6h 6d6e".to_owned(), 2),
            (
                format!("position sfen {INITIAL_BOARD} - 41 moves 6i6h 6d6e"),
                42,
            ),
        ] {
            assert_eq!(run(&mut protocol, &position), "");
            inspect_go(&mut protocol, "go btime 1000 wtime 2000", |request| {
                assert_eq!(request.limits.clock().unwrap().ply(), ply);
            });
        }
    }

    // parse_go_configとstart_goの契約: 不正な引数と非対局中の探索を拒否する。
    #[test]
    fn go_invalid_arguments_and_lifecycle_are_rejected_without_bestmove() {
        let mut protocol = UsiProtocol::new();
        assert_eq!(
            run(
                &mut protocol,
                "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none\n"
            ),
            ""
        );
        reject_go(&mut protocol, "go depth 1", "go requires an active game");
        assert_eq!(run(&mut protocol, "position startpos\n"), "");
        for (command, error) in [
            ("go", "go requires depth or nodes"),
            ("go foobar 3", "unsupported go argument 'foobar'"),
            ("go depth 0", "go depth must be a positive integer"),
            ("go depth 257", "go depth must not exceed 256"),
            ("go ponder", "search requires at least one limit"),
            ("ponderhit", "ponderhit requires an active ponder search"),
        ] {
            reject_go(&mut protocol, command, error);
        }
        assert_eq!(
            run(
                &mut protocol,
                &format!("position sfen {ROYAL_SFEN} moves 7g7d\n")
            ),
            ""
        );
        reject_go(&mut protocol, "go depth 1", "go requires an active game");
    }

    #[test]
    fn go_depth_returns_a_deterministic_legal_bestmove_without_applying_it() {
        // [`crate::protocol::engine`]の表に従い、usinewgameなしのpositionとgoを受理する。
        // 理由は`docs/adr/commit-pending-rules-on-first-position.md`にある。
        // [`UsiProtocol::start_go`]は複製で探索し、Engineの対局へ適用しない。
        // 理由は`docs/adr/keep-searched-moves-out-of-the-usi-game.md`にある。
        // 探索の具体的な着手は評価依存のため固定せず、合法手集合への所属で検証する。
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\nmoves\nstate\ngo depth 1\nstate\nmoves\n",
        );
        let states = state_lines(&output);
        let moves = moves_sets(&output);
        assert_eq!(states.len(), 2, "{output}");
        assert_eq!(moves.len(), 2, "{output}");
        let ponder = assert_bestmove_matches_final_pv(&output);
        assert!(
            ponder.is_none_or(|(best, ponder)| startpos_ponder_is_legal(best, ponder)),
            "{output}"
        );
        assert_legal_bestmove(&output, &moves[0]);
        // goはEngine.gameに対して読み取り専用である。
        assert_eq!(states[0], states[1]);
        assert_eq!(moves[0], moves[1]);

        // 同一局面・同一引数の再実行は同一のbestmoveを返す（決定性）。
        let again = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\ngo depth 1\n",
        );
        assert_eq!(bestmoves(&output), bestmoves(&again));
        assert_search_info(&again);
    }

    // モジュールdocのコマンド表に従い、固定応答、未知コマンド、無応答、quitを検査する。
    #[test]
    fn commands_return_the_documented_response() {
        for (input, expected) in [
            (
                "position startpos\ngo mate 10\ngo mate\n",
                concat!(
                    "info string error: go requires isready\n",
                    "info string error: go mate requires a positive integer or infinite\n",
                )
                .to_owned(),
            ),
            (
                "foobar baz\nposition startpos\nstate\nquit\nusi\n",
                format!(
                    "info string error: unknown command foobar\nstate rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard board {INITIAL_BOARD} status ongoing\n"
                ),
            ),
            ("debug on\nregister later\n", String::new()),
        ] {
            assert_eq!(
                session(&[RuleOption::RepetitionFourfoldDraw], input),
                expected,
                "input={input:?}"
            );
        }
    }

    /// 出力行を1行ずつチャネルへ流す観測用ライター。
    struct LineWriter {
        sender: std::sync::mpsc::Sender<String>,
        bytes: Vec<u8>,
    }

    impl std::io::Write for LineWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            while let Some(newline) = self.bytes.iter().position(|&byte| byte == b'\n') {
                let line: Vec<_> = self.bytes.drain(..=newline).collect();
                let line = String::from_utf8(line)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                self.sender
                    .send(line)
                    .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "reader closed"))?;
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn go_infinite_withholds_bestmove_until_stop() {
        // [`ActiveSearch`]に従い、go infiniteではstopまでbestmoveを保留する。
        let mut protocol = prepared_test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let (command_sender, command_receiver) = std::sync::mpsc::channel();
        let (line_sender, line_receiver) = std::sync::mpsc::channel();

        std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                let mut output = LineWriter {
                    sender: line_sender,
                    bytes: Vec::new(),
                };
                protocol.run_channel(&command_receiver, &mut output)
            });
            command_sender
                .send(Ok("position startpos".to_owned()))
                .unwrap();
            command_sender.send(Ok("go infinite".to_owned())).unwrap();

            // stop前にはbestmove行が現れない（info行は現れてよい）。
            loop {
                let line = receive(&line_receiver, Duration::from_secs(5)).unwrap();
                assert!(!line.starts_with("bestmove "));
                if line.starts_with("info depth ") {
                    break;
                }
            }

            command_sender.send(Ok("stop".to_owned())).unwrap();
            let mut stop_reason = None;
            loop {
                let line = receive(&line_receiver, Duration::from_secs(5)).unwrap();
                if line.starts_with("info string stop ") {
                    stop_reason = Some(line);
                    continue;
                }
                if line.starts_with("bestmove ") {
                    break;
                }
            }
            assert_eq!(stop_reason.as_deref(), Some("info string stop external\n"));
            drop(command_sender);
            worker.join().unwrap().unwrap();
        });
    }

    #[test]
    fn commands_arriving_during_search_apply_after_bestmove() {
        // モジュールdocの探索中の入力に従い、待ち行列の入力をbestmoveの後に処理する。
        let mut protocol = prepared_test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                "setoption name RuleSet value JCSA\nsetoption name Threads value 1\n"
            ),
            ""
        );
        let mut output = run(
            &mut protocol,
            concat!(
                "position startpos\ngo infinite\n",
                "setoption name Threads value 2\n",
                "position startpos moves 6i6h\nisready\nstate\n",
                "stop\n",
            ),
        );
        inspect_go(&mut protocol, "go depth 1", |request| {
            assert_eq!(request.searcher.threads().get(), 2);
        });
        output.push_str(&run(&mut protocol, "go depth 1\n"));
        assert!(error_lines(&output).is_empty());
        assert_eq!(bestmoves(&output).len(), 2);
        let lines: Vec<_> = output.lines().collect();
        let bestmove = lines
            .iter()
            .position(|line| line.starts_with("bestmove "))
            .unwrap();
        let readyok = lines.iter().position(|line| *line == "readyok").unwrap();
        let state = lines
            .iter()
            .position(|line| line.starts_with("state "))
            .unwrap();

        // 受信順の因果が出力順に保存される。
        assert!(bestmove < readyok);
        assert!(readyok < state);
        // join後に適用されたpositionが1手進んだ局面（手番w）を作っている。
        assert_eq!(lines[state].split_whitespace().nth(5), Some("w"));
    }

    #[test]
    fn multi_worker_search_places_info_immediately_before_one_bestmove() {
        // 補助ワーカーの採用深さは非決定的なので数値を固定せず、
        // 採用結果のinfoが必要な場合もbestmove直前の構造を保つことを確認する。
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            concat!(
                "setoption name Threads value 2\n",
                "position startpos\n",
                "go depth 4\n",
            ),
        );
        assert_search_info(&output);
    }

    // [`write_bestmove`]と[`write_info`]の形式を、1ワーカーと複数ワーカーで検査する。
    fn assert_search_info(output: &str) {
        let lines: Vec<_> = output.lines().collect();

        assert!(lines.last().unwrap().starts_with("bestmove "));
        assert_eq!(lines[lines.len() - 2], "info string stop depth");
        let info_lines = &lines[..lines.len() - 2];
        assert!(!info_lines.is_empty());
        // infoはbestmoveより前にだけ現れる。
        for line in info_lines {
            let tokens: Vec<_> = line.split_whitespace().collect();
            assert_eq!(tokens[0], "info");
            assert_eq!(tokens[1], "depth");
            tokens[2].parse::<u64>().unwrap();
            assert_eq!(tokens[3], "score");
            assert!(tokens[4] == "cp" || tokens[4] == "mate");
            tokens[5].parse::<i64>().unwrap();
            assert_eq!(tokens[6], "nodes");
            tokens[7].parse::<u64>().unwrap();
            assert_eq!(tokens[8], "nps");
            tokens[9].parse::<u64>().unwrap();
            assert_eq!(tokens[10], "time");
            tokens[11].parse::<u64>().unwrap();
            assert_eq!(tokens[12], "pv");
            assert!(tokens.len() > 13);
            // PVの各手はlishogi系USI指し手構文の文字だけからなる。
            for mv in &tokens[13..] {
                assert!(
                    mv.chars()
                        .all(|c| c.is_ascii_digit() || ('a'..='l').contains(&c) || c == '+')
                );
            }
        }
    }

    // usi-extensions.mdの停止理由は、完了イベントからbestmoveの直前へ伝える。
    #[test]
    fn stop_reasons_have_distinct_protocol_words() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "position startpos"), "");
        let mv = usi::parse(&Position::initial(), "6i6h").unwrap();
        for (reason, expected) in [
            (StopReason::DepthCompleted, "depth"),
            (StopReason::NodeLimit, "nodes"),
            (StopReason::SoftLimit, "soft"),
            (StopReason::HardLimit, "hard"),
            (StopReason::ExternalStop, "external"),
        ] {
            let request = go_request(&mut protocol, "go depth 1");
            let mut output = Vec::new();
            protocol
                .handle_search_event(
                    SearchEvent::Finished {
                        search_id: request.search_id,
                        partial_score: None,
                        best_move: mv,
                        score: 0,
                        depth: 0,
                        nodes: 20,
                        elapsed: Duration::ZERO,
                        lines: fixed_pv(mv, 0, 0),
                        stop_reason: reason,
                    },
                    Some(request.searcher),
                    &mut output,
                )
                .unwrap();
            assert_eq!(
                String::from_utf8(output).unwrap(),
                format!("info string stop {expected}\nbestmove 6i6h\n"),
                "reason={reason:?}"
            );
        }
    }

    #[test]
    fn hash_rejects_invalid_sizes_and_resizes_without_changing_the_game() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "position startpos"), "");
        let state = run(&mut protocol, "state\n");
        assert_eq!(state_lines(&state).len(), 1, "{state}");
        assert_eq!(run(&mut protocol, "setoption name USI_Hash value 1"), "");
        inspect_go(&mut protocol, "go depth 1", |request| {
            assert_eq!(request.searcher.hash_size_mib(), 1);
            request
                .searcher
                .transposition_table()
                .unwrap()
                .seed_test_entry(
                    request.snapshot.position(),
                    search::Hit {
                        best_move: None,
                        static_eval: Some(-321),
                        value: None,
                        is_pv: false,
                    },
                );
        });
        for (suffix, reason) in [
            ("", "USI_Hash requires a value"),
            ("value 0", "USI_Hash must be an integer from 1 to 65536"),
            ("value 65537", "USI_Hash must be an integer from 1 to 65536"),
            (
                &format!("value {}", usize::MAX),
                "USI_Hash must be an integer from 1 to 65536",
            ),
            (
                "value 18446744073709551616",
                "USI_Hash must be an integer from 1 to 65536",
            ),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("setoption name USI_Hash {suffix}")),
                format!("info string error: {reason}\n"),
                "{suffix}"
            );
        }
        let tt = run(&mut protocol, "tt\n");
        assert_eq!(
            tt.lines().next(),
            Some("info string current search none bestmove none static-eval -321")
        );
        assert_eq!(run(&mut protocol, "state\n"), state);
        assert_eq!(run(&mut protocol, "setoption name USI_Hash value 2"), "");
        inspect_go(&mut protocol, "go depth 1", |request| {
            assert_eq!(request.searcher.hash_size_mib(), 2);
            assert_eq!(
                request
                    .searcher
                    .transposition_table()
                    .unwrap()
                    .capacity_mib(),
                2
            );
        });
        assert_eq!(
            run(&mut protocol, "tt\n").lines().next(),
            Some("info string current none")
        );
        assert_eq!(run(&mut protocol, "state\n"), state);
    }

    #[test]
    fn hash_resize_after_isready_allows_search_without_preparing_again() {
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name USI_Hash value 1\nsetoption name EvalFile value {TEST_NETWORK}\nisready"
                )
            ),
            ready_response()
        );
        assert_eq!(run(&mut protocol, "position startpos"), "");
        let moves = run(&mut protocol, "moves");
        let legal = moves_sets(&moves);
        assert_eq!(legal.len(), 1, "{moves}");
        assert_eq!(run(&mut protocol, "setoption name USI_Hash value 2"), "");
        let output = run(&mut protocol, "go depth 1\n");
        assert!(error_lines(&output).is_empty(), "{output}");
        assert_legal_bestmove(&output, &legal[0]);
    }

    #[test]
    fn article_21_royal_capture_finishes_silently_and_state_reports_the_verdict() {
        // モジュールdocの契約に従い、USIは自発的な終局裁定を出力しない。
        let mut protocol = test_protocol();
        let rules_text = rules_from_options(&[
            RuleOption::RepetitionFourfoldDraw,
            RuleOption::ExhaustionNone,
        ])
        .to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );

        // 王駒捕獲（chu-shogi.md第21条）で終局しても、USI経路には自発出力が一切ない。
        assert_eq!(
            run(
                &mut protocol,
                &format!("position sfen {ROYAL_SFEN} moves 7g7d\n"),
            ),
            ""
        );
        // USIには自発的な裁定通知がないため、裁定はrun終了後のGameStatusで検証する。
        assert_eq!(
            protocol.engine().unwrap().status(),
            GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::RoyalCapture,
            })
        );

        // Finished局面への同一position全列の再送は終局通知や重複出力を生まない。
        let output = run(
            &mut protocol,
            &format!("state\nposition sfen {ROYAL_SFEN} moves 7g7d\n"),
        );
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(lines[0], ROYAL_FINISHED_STATE);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], "info string error: the game is already over");

        // gameoverは無応答でAwaitingStartへ戻る（後続movesのエラーで観測）。
        assert_eq!(
            run(&mut protocol, "gameover win\nmoves\n"),
            format!("{MOVES_ERROR}\n")
        );
    }

    /// [`UsiProtocol::handle_diagnostic`]の出力形式: d以外の成功は接頭辞と終端を持つ。
    #[test]
    fn diagnostics_frame_success_and_reject_uncommitted_positions() {
        for command in ["d", "eval", "tt"] {
            let mut protocol = test_protocol();
            let rules_text = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none".parse::<Rules>().unwrap().to_string();
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("setoption name RuleSet value {rules_text}\n")
                ),
                ""
            );
            let error = run(&mut protocol, &format!("{command}\n"));
            assert_eq!(
                error,
                format!("info string error: {command} requires an active or finished game\n")
            );
            assert_eq!(run(&mut protocol, "position startpos\n"), "");
            match command {
                "eval" => prepare_test_searcher(&mut protocol),
                "tt" => assert_eq!(run(&mut protocol, "setoption name USI_Hash value 1\n"), ""),
                _ => {}
            }
            let before = protocol.engine().unwrap().game().position().clone();
            let output = run(&mut protocol, &format!("{command}\n"));
            if command == "d" {
                assert!(output.lines().all(|line| !line.starts_with("info string")));
                assert!(
                    output
                        .lines()
                        .last()
                        .unwrap()
                        .starts_with("rights-zobrist ")
                );
            } else {
                assert!(output.lines().all(|line| line.starts_with("info string ")));
                assert_eq!(output.lines().last(), Some("info string end"));
            }
            assert!(!output.contains("error"));
            assert_eq!(protocol.engine().unwrap().game().position(), &before);
        }
        let mut protocol = UsiProtocol::new();
        let output = run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nposition startpos\ntt\n",
        );
        assert_eq!(
            output,
            "info string error: tt requires an allocated transposition table\n"
        );
    }

    /// [`UsiProtocol::handle_diagnostic`]の受付順序: 探索中の3コマンドは探索終了後に処理する。
    #[test]
    fn diagnostics_queued_during_search_follow_bestmove() {
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            concat!(
                "setoption name USI_Hash value 1\nposition startpos\n",
                "go ponder depth 1\nd\neval\ntt\nstop\n"
            ),
        );
        let bestmove = output.find("bestmove ").unwrap();
        for marker in ["\nsfen ", "info string evaluation ", "info string current "] {
            assert!(bestmove < output.find(marker).unwrap(), "{output}");
        }
        assert_eq!(
            output
                .lines()
                .filter(|line| *line == "info string end")
                .count(),
            2
        );
        assert!(!output.contains("error:"));
    }

    /// [`diagnostic_position`]の契約: 成り権保留と先獅子を含む拡張SFENがキーまで往復する。
    #[test]
    fn diagnostic_sfen_round_trips_all_position_state() {
        let mut protocol = test_protocol();
        let rules_text = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none".parse::<Rules>().unwrap().to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let sfen = "k11/12/4P7/12/9g2/5+o3n2/12/9R2/12/12/12/11K b 7f 41 8c";
        let output = run(&mut protocol, &format!("position sfen {sfen}\nd\n"));
        assert!(!output.contains("error:"), "{output}");
        let original = protocol.engine().unwrap().game().position().clone();
        for (name, key) in [
            ("zobrist", original.zobrist()),
            ("rights-zobrist", original.rights_zobrist()),
        ] {
            let expected = format!("{name} {key:016x}");
            let lines: Vec<_> = output
                .lines()
                .filter(|line| line.split_whitespace().next() == Some(name))
                .collect();
            assert_eq!(lines, [expected.as_str()]);
        }
        assert!(!original.promotion_deferred().is_empty());
        assert!(original.lion_capture_square().is_some());
        let emitted = output
            .lines()
            .find_map(|line| line.strip_prefix("sfen "))
            .unwrap();
        assert_eq!(emitted, sfen);
        assert!(output.contains("\nmove 41\n"));
        assert!(output.contains("\nlion 7f\n"));
        assert!(output.contains("\npromotion-deferred 8c\n"));
        drop(protocol);
        let mut protocol = UsiProtocol::new();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        assert_eq!(
            run(&mut protocol, &format!("position sfen {emitted}\n")),
            ""
        );
        let restored = protocol.engine().unwrap().game().position();
        assert_eq!(original, *restored);
        let rows: Vec<_> = output.lines().skip(2).step_by(2).take(12).collect();
        assert_eq!(rows.len(), 12);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.matches('|').count(), 13);
            assert!(row.ends_with(&format!("| {}", char::from(b'a' + index as u8))));
        }
    }

    /// debugging.mdの駒表記とchu-shogi.md第5条の初期配置を検証する。
    /// 枠線の幅と空白の数は契約ではない。
    #[test]
    fn article_5_diagnostic_startpos_board_matches_rules() {
        let output = session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\nd\n",
        );
        assert_eq!(
            output
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>(),
            [
                "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1"
            ]
        );
        let expected = [
            "^香 ^豹 ^銅 ^銀 ^金 ^象 ^玉 ^金 ^銀 ^銅 ^豹 ^香",
            "^反 ・ ^角 ・ ^虎 ^鳳 ^麒 ^虎 ・ ^角 ・ ^反",
            "^横 ^竪 ^飛 ^馬 ^龍 ^奔 ^獅 ^龍 ^馬 ^飛 ^竪 ^横",
            "^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩 ^歩",
            "・ ・ ・ ^仲 ・ ・ ・ ・ ^仲 ・ ・ ・",
            "・ ・ ・ ・ ・ ・ ・ ・ ・ ・ ・ ・",
            "・ ・ ・ ・ ・ ・ ・ ・ ・ ・ ・ ・",
            "・ ・ ・ 仲 ・ ・ ・ ・ 仲 ・ ・ ・",
            "歩 歩 歩 歩 歩 歩 歩 歩 歩 歩 歩 歩",
            "横 竪 飛 馬 龍 獅 奔 龍 馬 飛 竪 横",
            "反 ・ 角 ・ 虎 麒 鳳 虎 ・ 角 ・ 反",
            "香 豹 銅 銀 金 王 象 金 銀 銅 豹 香",
        ];
        let rows: Vec<_> = output.lines().filter(|line| line.contains('|')).collect();
        assert_eq!(rows.len(), 12);
        for (row, expected) in rows.iter().zip(expected) {
            let cells: Vec<String> = row
                .split('|')
                .skip(1)
                .take(12)
                .map(|cell| cell.chars().filter(|c| !c.is_whitespace()).collect())
                .collect();
            assert_eq!(cells, expected.split_whitespace().collect::<Vec<_>>());
        }
        assert!(output.lines().any(|line| line.starts_with("sfen ")));
    }

    /// docs/guides/debugging.mdの「診断の道具」は後手に^、成駒に+を付ける。
    #[test]
    fn diagnostic_board_shows_promoted_kinds_and_owners() {
        use minase_core::test_util::{position_from_codes, sq};
        let position = position_from_codes(
            Color::Black,
            &[
                (
                    sq(0, 11),
                    PieceCode::new(Color::White, PieceKind::King).unwrap(),
                ),
                (
                    sq(11, 0),
                    PieceCode::new(Color::Black, PieceKind::King).unwrap(),
                ),
                (
                    sq(0, 6),
                    PieceCode::new_promoted(Color::Black, PieceKind::Rook).unwrap(),
                ),
                (
                    sq(1, 6),
                    PieceCode::new_promoted(Color::White, PieceKind::GoldGeneral).unwrap(),
                ),
                (
                    sq(2, 6),
                    PieceCode::new_promoted(Color::Black, PieceKind::CrownPrince).unwrap(),
                ),
                (
                    sq(3, 6),
                    PieceCode::new_promoted(Color::White, PieceKind::DrunkElephant).unwrap(),
                ),
            ],
        );
        let sfen = minase_core::notation::sfen::to_sfen(&position);
        let output = session(
            &[RuleOption::RepetitionFourfoldDraw],
            &format!("position sfen {sfen} - 1\nd\n"),
        );
        assert!(!output.contains("error"), "{output}");
        let cells: Vec<String> = output
            .lines()
            .filter(|line| line.contains('|'))
            .flat_map(|row| row.split('|').skip(1).take(12))
            .map(|cell| cell.chars().filter(|c| !c.is_whitespace()).collect())
            .collect();
        for piece in ["+飛", "^+金", "+太", "^+象"] {
            assert_eq!(
                cells.iter().filter(|cell| cell.as_str() == piece).count(),
                1,
                "{output}"
            );
        }
    }

    struct DiagnosticNetworkFile(std::path::PathBuf);

    impl DiagnosticNetworkFile {
        fn new(bytes: &[u8]) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "minase-diagnostic-net-{}-{}.bin",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut file = std::fs::File::create_new(&path).unwrap();
            let fixture = Self(path);
            file.write_all(bytes).unwrap();
            fixture
        }
    }

    impl Drop for DiagnosticNetworkFile {
        fn drop(&mut self) {
            std::fs::remove_file(&self.0).unwrap();
        }
    }

    fn diagnostic_eval_protocol(path: &std::path::Path) -> UsiProtocol {
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name EvalFile value {}\nsetoption name USI_Hash value 1\n",
                    path.display()
                )
            ),
            ""
        );
        let ready = run(&mut protocol, "isready\n");
        assert_eq!(ready.lines().last(), Some("readyok"), "{ready}");
        protocol
    }

    fn diagnostic_eval_board() -> Position {
        use minase_core::{
            PieceKind,
            test_util::{position, sq},
        };
        position(
            Color::Black,
            &[
                (sq(3, 3), Color::Black, PieceKind::King),
                (sq(8, 9), Color::White, PieceKind::King),
            ],
        )
    }

    /// 直接出力の内訳は制限前の2項をセンチポーンで示す。
    #[test]
    fn direct_evaluation_displays_both_terms_in_centipawns() {
        // DSA1: 2枚の駒は終盤の重み8を1枚ずつ持ち、線形項は2 cp。
        // 第1層と出力の重みは0で、非線形項は出力バイアス7 cpのみ。
        let mut bytes = b"DSA1".to_vec();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(65_536_i32.to_le_bytes());
        bytes.extend((0xc40b_f6cc_u32 ^ 4).to_le_bytes());
        for (count, byte) in [(2_u32, 0), (27_360, 0), (27_360, 8), (4, 0)] {
            bytes.extend(b"COMPRESSED_LEB128");
            bytes.extend(count.to_le_bytes());
            bytes.extend(std::iter::repeat_n(byte, count as usize));
        }
        bytes.extend(7_i32.to_le_bytes());
        let network = nnue::Network::decode(&bytes).unwrap();
        let file = DiagnosticNetworkFile::new(&bytes);
        let mut protocol = diagnostic_eval_protocol(&file.0);
        let position = diagnostic_eval_board();
        let output = run(
            &mut protocol,
            &format!("position sfen {} - 1\neval\n", to_sfen(&position)),
        );
        assert_eq!(
            output,
            concat!(
                "info string evaluation 9\n",
                "info string structure Direct\n",
                "info string feature-set A\n",
                "info string linear 2\n",
                "info string nonlinear 7\n",
                "info string note evaluation = clamp(linear + nonlinear, -28999, 28999)\n",
                "info string end\n",
            )
        );
        assert_eq!(network.evaluate(&position).unwrap(), 9);
    }

    /// [`UsiProtocol::handle_diagnostic`]の契約: 評価の内訳は整数演算と全計算に一致する。
    #[test]
    fn diagnostic_evaluation_obeys_structure_order_and_integer_arithmetic() {
        use crate::eval::nnue::{
            LayerStackNetwork, Network,
            test_util::{fixed_layer_stack, fixed_simple, layer_stack_parameters},
        };
        let simple = Network::Simple(fixed_simple());
        let simple_file = DiagnosticNetworkFile::new(&simple.encode());
        let layer = Network::LayerStack(fixed_layer_stack());
        for (network, path) in [
            (&layer, std::path::Path::new(TEST_NETWORK)),
            (&simple, simple_file.0.as_path()),
        ] {
            let mut protocol = diagnostic_eval_protocol(path);
            for position in minase_core::test_util::bench_positions() {
                let output = run(
                    &mut protocol,
                    &format!("position sfen {} - 1\neval\n", to_sfen(&position)),
                );
                let mut lines: Vec<_> = output
                    .lines()
                    .map(|line| line.strip_prefix("info string ").unwrap())
                    .collect();
                assert_eq!(lines.pop(), Some("end"));
                let number = |index: usize, name: &str| -> i64 {
                    lines[index]
                        .strip_prefix(&format!("{name} "))
                        .unwrap()
                        .parse()
                        .unwrap()
                };
                let evaluation = number(0, "evaluation");
                assert_eq!(evaluation, i64::from(network.evaluate(&position).unwrap()));
                match network {
                    Network::LayerStack(_) => {
                        assert_eq!(lines[1], "structure LayerStack");
                        assert_eq!(lines[2], "feature-set A");
                        assert!(lines[3].split_whitespace().eq([
                            "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1"
                        ]));
                        let mut sum = 0_i64;
                        for (rank, line) in lines[4..16].iter().enumerate() {
                            let cells: Vec<_> = line.split_whitespace().collect();
                            assert_eq!(cells[0], char::from(b'a' + rank as u8).to_string());
                            assert_eq!(cells.len(), 13);
                            sum += cells[1..]
                                .iter()
                                .map(|x| x.parse::<i64>().unwrap())
                                .sum::<i64>();
                        }
                        let lion = number(16, "lion");
                        let psqt = number(17, "psqt");
                        let dense = number(18, "dense");
                        let scale = number(19, "fv-scale");
                        assert_eq!(psqt, (sum + lion) / 2);
                        assert_eq!(evaluation, ((dense + psqt) / scale).clamp(-28999, 28999));
                        assert_eq!(
                            lines[20],
                            "note evaluation = clamp((dense + psqt) / fv-scale, -28999, 28999) with division truncated toward zero; psqt = (sum of square contributions + lion) / 2 truncated toward zero"
                        );
                        assert_eq!(lines.len(), 21);
                    }
                    Network::Direct(_) => unreachable!("this test uses the two tatara fixtures"),
                    Network::Simple(_) => {
                        assert_eq!(lines[1], "structure Simple");
                        assert_eq!(lines[2], "feature-set HalfKPVm");
                        assert_eq!(
                            evaluation,
                            (number(3, "dense") / number(4, "fv-scale")).clamp(-28999, 28999)
                        );
                        assert_eq!(
                            lines[5],
                            "note evaluation = clamp(dense / fv-scale, -28999, 28999) with division truncated toward zero"
                        );
                        assert_eq!(lines.len(), 6);
                    }
                }
            }
        }

        use crate::eval::features::feature_index;
        use minase_core::test_util::sq;
        let position = diagnostic_eval_board();
        let king = position.piece_at(sq(3, 3)).unwrap();
        let mut parameters = layer_stack_parameters();
        parameters.psqt_weights.fill(0);
        for square in [sq(3, 3), sq(8, 3)] {
            parameters.psqt_weights[feature_index(Color::Black, king, square)] = 258;
        }
        let layer = Network::LayerStack(LayerStackNetwork::new(parameters).unwrap());
        let file = DiagnosticNetworkFile::new(&layer.encode());
        let mut protocol = diagnostic_eval_protocol(&file.0);
        let output = run(
            &mut protocol,
            &format!("position sfen {} - 1\neval\n", to_sfen(&position)),
        );
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(lines.len(), 22, "{output}");
        assert_eq!(
            lines[12].split_whitespace().collect::<Vec<_>>(),
            [
                "info", "string", "i", "0", "0", "0", "258", "0", "0", "0", "0", "0", "0", "0", "0"
            ]
        );
        assert_eq!(lines[17], "info string psqt 129");
    }

    /// [`diagnostic_table`]の契約: 空項目と全合法手を列挙し、終局後は現局面だけを表示する。
    #[test]
    fn diagnostic_table_lists_legal_children_and_no_finished_children() {
        let mut protocol = prepared_test_protocol();
        let rules_text =
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none"
                .parse::<Rules>()
                .unwrap()
                .to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        run(
            &mut protocol,
            "setoption name USI_Hash value 1\nposition startpos\n",
        );
        let expected: HashSet<_> = protocol
            .engine()
            .unwrap()
            .game()
            .legal_moves()
            .iter()
            .map(|&mv| {
                format!(
                    "info string {} none",
                    usi::text_generated(protocol.engine().unwrap().game().position(), mv)
                )
            })
            .collect();
        let output = run(&mut protocol, "tt\n");
        assert_eq!(output.lines().next(), Some("info string current none"));
        let actual: HashSet<_> = output
            .lines()
            .skip(1)
            .take(expected.len())
            .map(str::to_owned)
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(output.lines().count(), expected.len() + 3);
        assert_eq!(output, run(&mut protocol, "tt\n"));
        let output = run(
            &mut protocol,
            &format!("position sfen {ROYAL_SFEN} moves 7g7d\nd\neval\ntt\n"),
        );
        assert!(!output.contains("error:"));
        let tail = output.split("info string current none\n").nth(1).unwrap();
        assert_eq!(tail.lines().count(), 2);
    }

    /// `tt`は実表の探索値、静的評価、最善手、および項目なしを指定語彙で表示する。
    #[test]
    fn diagnostic_tt_formats_current_entry_fields() {
        let position = Position::initial();
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                "setoption name USI_Hash value 1\nposition startpos\n"
            ),
            ""
        );
        let assert_current = |protocol: &mut UsiProtocol, expected: &str| {
            let output = run(protocol, "tt\n");
            assert_eq!(
                output.lines().next().unwrap(),
                format!("info string current {expected}")
            );
        };
        let seed = |protocol: &UsiProtocol, hit| {
            protocol
                .searcher
                .as_ref()
                .unwrap()
                .transposition_table()
                .unwrap()
                .seed_test_entry(&position, hit);
        };
        assert_current(&mut protocol, "none");
        seed(
            &protocol,
            search::Hit {
                best_move: None,
                static_eval: Some(-321),
                value: None,
                is_pv: false,
            },
        );
        assert_current(&mut protocol, "search none bestmove none static-eval -321");
        let mv = usi::parse(&position, "6i6h").unwrap();
        for (bound, text, best_move) in [
            (search::Bound::Exact, "exact", Some(mv)),
            (search::Bound::Lower, "lower", Some(mv)),
            (search::Bound::Upper, "upper", Some(mv)),
            (search::Bound::Exact, "exact", None),
        ] {
            seed(
                &protocol,
                search::Hit {
                    best_move,
                    static_eval: None,
                    value: Some(TtValue {
                        score: 123,
                        depth: 7,
                        bound,
                    }),
                    is_pv: false,
                },
            );
            assert_current(
                &mut protocol,
                &format!(
                    "depth 7 bound {text} score 123 bestmove {} static-eval none",
                    if best_move.is_some() { "6i6h" } else { "none" }
                ),
            );
        }
    }

    #[test]
    fn moves_returns_the_legal_move_set_as_one_line() {
        // [`UsiProtocol::handle_moves`]の契約: Game::legal_moves()の全要素を既存USI表記で1行、順序は契約外。
        let output = session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\nmoves\nstate\nmoves\nstate\n",
        );
        let lines: Vec<_> = output.lines().collect();
        let [moves_1, state_1, moves_2, state_2] = lines.as_slice() else {
            panic!("expected two moves/state pairs: {output}");
        };
        assert!(state_1.starts_with("state ") && state_2.starts_with("state "));
        let moves = [moves_1, moves_2].map(|line| {
            let moves = line.strip_prefix("moves ").unwrap();
            let tokens = moves.split_whitespace();
            let set: HashSet<_> = tokens.clone().collect();
            assert_eq!(tokens.count(), set.len(), "{line}");
            set
        });

        // [`UsiProtocol::handle_moves`]の契約に従い、期待集合はGame::legal_moves()のUSI表記から作る。
        let game = Game::new(Rules::JCSA);
        let expected: HashSet<String> = game
            .legal_moves()
            .into_iter()
            .map(|mv| usi::text_generated(game.position(), mv))
            .collect();

        assert_eq!(moves[0], expected.iter().map(String::as_str).collect());
        // movesは読み取り専用（前後でstateもmovesも不変）。
        assert_eq!(moves[0], moves[1]);
        assert_eq!(state_1, state_2);
    }

    #[test]
    fn moves_requires_an_active_game() {
        // [`UsiProtocol::handle_moves`]と[`UsiProtocol::handle_state`]の契約: AwaitingStartとFinishedのmovesは固定エラー行、stateはFinishedで応答する非対称。
        assert_eq!(
            session(&[RuleOption::RepetitionFourfoldDraw], "moves\n"),
            format!("{MOVES_ERROR}\n")
        );

        let output = session(
            &[
                RuleOption::RepetitionFourfoldDraw,
                RuleOption::ExhaustionNone,
            ],
            &format!("position sfen {ROYAL_SFEN} moves 7g7d\nmoves\nstate\n"),
        );
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(lines[0], MOVES_ERROR);
        assert_eq!(lines[1], ROYAL_FINISHED_STATE);
    }

    #[test]
    fn state_status_vocabulary_matches_the_contract() {
        // [`UsiProtocol::handle_state`]のstatus語彙に従い、勝因の語彙と勝者の色を検査する。
        let win_reasons = [
            (WinReason::RoyalCapture, "royal-capture"),
            (WinReason::Repetition, "repetition"),
            (WinReason::PieceExhaustion, "piece-exhaustion"),
            (WinReason::BareKing, "bare-king"),
            (WinReason::Stalemate, "stalemate"),
            (WinReason::Mate, "mate"),
        ];
        for (reason, text) in win_reasons {
            assert_eq!(
                state_status_text(GameStatus::Finished(GameResult::Win {
                    winner: Color::White,
                    reason,
                })),
                Ok(format!("win white {text}"))
            );
        }

        let draw_reasons = [
            (DrawReason::Repetition, "repetition"),
            (DrawReason::PieceExhaustion, "piece-exhaustion"),
            (DrawReason::BareKing, "bare-king"),
        ];
        for (reason, text) in draw_reasons {
            assert_eq!(
                state_status_text(GameStatus::Finished(GameResult::Draw { reason })),
                Ok(format!("draw {text}"))
            );
        }

        assert_eq!(
            state_status_text(GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::RoyalCapture,
            })),
            Ok("win black royal-capture".to_owned())
        );
    }

    #[test]
    fn state_lifecycle_spans_finished_and_next_game_rules() {
        // [`UsiProtocol::handle_moves`]と[`UsiProtocol::handle_state`]の契約: stateはInGameとFinishedで応答し、AwaitingStartではエラー。次局はactive規則を返す。
        assert_eq!(
            session(&[RuleOption::RepetitionFourfoldDraw], "state\n"),
            format!("{STATE_ERROR}\n")
        );

        let mut protocol = test_protocol();
        let rules_text = rules_from_options(&[
            RuleOption::RepetitionFourfoldDraw,
            RuleOption::ExhaustionNone,
        ])
        .to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let output = run(
            &mut protocol,
            &format!("position sfen {ROYAL_SFEN} moves 7g7d\nstate\n"),
        );
        assert_eq!(output, format!("{ROYAL_FINISHED_STATE}\n"));

        // gameover後は終局済み局面を内部に保持していてもstateは応答しない。
        assert_eq!(
            run(&mut protocol, "gameover win\nstate\n"),
            format!("{STATE_ERROR}\n")
        );

        let output = run(
            &mut protocol,
            "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:none\nposition startpos\nstate\n",
        );
        assert_eq!(
            state_rules(state_lines(&output)[0]),
            "lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:none"
        );
    }

    // [`parse_go_config`]と[`UsiProtocol::write_handshake`]の先読みの契約を検査する。
    #[test]
    fn ponder_accepts_finite_limits() {
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!("position sfen {INITIAL_BOARD} - 18\n")
            ),
            ""
        );
        for (args, depth, nodes, movetime, clock) in [
            ("ponder depth 1", Some(1), None, None, None),
            ("ponder nodes 100", None, Some(100), None, None),
            (
                "ponder btime 1000 wtime 2000 binc 7 winc 9 byoyomi 50",
                None,
                None,
                None,
                Some((1000, 7, 50, Some(2000))),
            ),
            ("ponder movetime 20", None, None, Some(20), None),
            (
                "depth 2 ponder nodes 100 movetime 20 btime 1000",
                Some(2),
                Some(100),
                Some(20),
                Some((1000, 0, 0, None)),
            ),
        ] {
            let parsed = inspect_go(&mut protocol, &format!("go {args}"), |request| {
                assert!(request.ponder, "{args}");
                request.limits
            });
            assert!(!parsed.is_infinite(), "{args}");
            assert_eq!(parsed.depth(), depth, "{args}");
            assert_eq!(parsed.nodes(), nodes, "{args}");
            assert_eq!(parsed.movetime_ms(), movetime, "{args}");
            assert_eq!(
                parsed.clock().map(|c| {
                    (
                        c.remaining_ms(),
                        c.increment_ms(),
                        c.byoyomi_ms(),
                        c.opponent_remaining_ms(),
                    )
                }),
                clock,
                "{args}"
            );
            if let Some(clock) = parsed.clock() {
                assert_eq!(clock.ply(), 17);
                assert_eq!(clock.byoyomi_margin_ms(), 30);
            }
        }
        reject_go(
            &mut protocol,
            "go ponder infinite",
            "go infinite cannot be combined with finite limits",
        );
    }

    #[test]
    fn usi_ponder_false_does_not_suppress_a_legal_prediction() {
        let mut protocol = rules_only_protocol();
        assert_eq!(run(&mut protocol, "position startpos"), "");
        assert!(!run(&mut protocol, "usi\n").contains("option name USI_Ponder"));
        let mut game = Game::new(Rules::JCSA);
        let best = usi::parse(game.position(), "6i6h").unwrap();
        assert_eq!(game.play(best).unwrap(), GameStatus::Ongoing);
        let ponder = usi::parse(game.position(), "1d1e").unwrap();
        assert_eq!(game.play(ponder).unwrap(), GameStatus::Ongoing);
        for option in ["", "setoption name USI_Ponder value false"] {
            assert_eq!(run(&mut protocol, option), "");
            let request = go_request(&mut protocol, "go depth 2");
            let mut output = Vec::new();
            deliver_finished(
                &mut protocol,
                request,
                &mut output,
                best,
                vec![PvLine {
                    depth: 2,
                    score: Some(0),
                    moves: vec![best, ponder],
                }],
                0,
                None,
            );
            let text = std::str::from_utf8(&output).unwrap();
            assert_eq!(
                bestmoves(text),
                ["bestmove 6i6h ponder 1d1e"],
                "{option}: {text}"
            );
        }
    }

    /// 既存の観測用ライターで入力と出力を1行ずつ往復させる。
    fn ponder_dialogue(
        drive: impl FnOnce(&std::sync::mpsc::Sender<io::Result<String>>, &Receiver<String>),
    ) {
        let (commands, input) = std::sync::mpsc::channel();
        let (lines, output) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                let mut protocol = prepared_test_protocol();
                let rules_text =
                    rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
                assert_eq!(
                    run(
                        &mut protocol,
                        &format!("setoption name RuleSet value {rules_text}\n")
                    ),
                    ""
                );
                protocol
                    .run_channel(
                        &input,
                        &mut LineWriter {
                            sender: lines,
                            bytes: Vec::new(),
                        },
                    )
                    .unwrap();
            });
            drive(&commands, &output);
            drop(commands);
            worker.join().unwrap();
            assert!(output.try_iter().all(|line| !line.starts_with("bestmove ")));
        });
    }

    fn receive_line(lines: &Receiver<String>) -> String {
        receive(lines, Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn byoyomi_go_requests_keep_the_session_margin_and_workers() {
        let mut protocol = rules_only_protocol();
        assert_eq!(
            run(
                &mut protocol,
                "setoption name Threads value 4\nsetoption name ByoyomiMargin value 47\nposition startpos\n",
            ),
            ""
        );
        for (command, ponder) in [
            ("go btime 0 wtime 0 byoyomi 300", false),
            ("go ponder btime 0 wtime 0 byoyomi 300", true),
        ] {
            inspect_go(&mut protocol, command, |request| {
                assert_eq!(request.searcher.threads().get(), 4);
                let clock = request.limits.clock().unwrap();
                assert_eq!(clock.byoyomi_ms(), 300);
                assert_eq!(clock.byoyomi_margin_ms(), 47);
                assert_eq!(request.ponder, ponder);
            });
        }
    }

    // [`ActiveSearch`]の結果保留と[`write_bestmove`]の停止理由を検査する。
    #[test]
    fn ponder_channel_withholds_completed_result_until_hit() {
        ponder_dialogue(|commands, lines| {
            commands.send(Ok("position startpos".into())).unwrap();
            commands.send(Ok("go ponder depth 2".into())).unwrap();
            let final_pv = loop {
                let line = receive_line(lines);
                assert!(!line.starts_with("bestmove "));
                assert!(!line.starts_with("info string error:"));
                if line.starts_with("info depth 2 ") {
                    break line;
                }
            };
            commands.send(Ok("isready".into())).unwrap();
            // 重複goのエラーを入力処理の目印にする。readyokとbestmoveはまだ出ない。
            commands.send(Ok("go depth 1".into())).unwrap();
            let marker = receive_line(lines);
            assert_eq!(marker, "info string error: go is already running\n");
            commands.send(Ok("ponderhit".into())).unwrap();
            assert_eq!(receive_line(lines), "info string stop depth\n");
            let best = receive_line(lines);
            let result = format!("{final_pv}{best}");
            let ponder = assert_bestmove_matches_final_pv(&result);
            let checksum = receive_line(lines);
            let ready = receive_line(lines);
            assert_eq!(format!("{checksum}{ready}"), ready_response());
            // 外形でも予想手の合法性を確認する。
            if let Some((best_move, ponder_move)) = ponder {
                commands
                    .send(Ok(format!("position startpos moves {best_move}")))
                    .unwrap();
                commands.send(Ok("moves".into())).unwrap();
                assert!(
                    receive_line(lines)
                        .split_whitespace()
                        .any(|word| word == ponder_move)
                );
            }
        });
    }

    // 完了イベントを先に消費し、各入力とチャネル切断を保留状態から試す。
    #[test]
    fn ponder_held_results_release_once_or_are_discarded() {
        for (command, expected, deferred) in [
            (
                Some("ponderhit"),
                "info string stop depth\nbestmove 6i6h\n",
                None,
            ),
            (
                Some("stop"),
                "info string stop depth\nbestmove 6i6h\n",
                None,
            ),
            (Some("gameover win"), "", Some("gameover win")),
            (Some("quit"), "", Some("quit")),
            (None, "", None),
        ] {
            let mut protocol = rules_only_protocol();
            assert_eq!(run(&mut protocol, "position startpos"), "");
            let mv = usi::parse(&Position::initial(), "6i6h").unwrap();
            let request = go_request(&mut protocol, "go ponder depth 2");
            let mut output = Vec::new();
            deliver_finished(
                &mut protocol,
                request,
                &mut output,
                mv,
                fixed_pv(mv, 2, 100),
                100,
                None,
            );
            assert!(protocol.has_active_search(), "{command:?}");
            assert_eq!(
                std::str::from_utf8(&output).unwrap(),
                "info depth 2 score cp 100 nodes 20 nps 0 time 0 pv 6i6h\n"
            );
            output.clear();
            let action = match command {
                Some(line) => Some(
                    protocol
                        .handle_searching_line(line.into(), &mut output)
                        .unwrap(),
                ),
                None => {
                    let (sender, receiver) = std::sync::mpsc::channel();
                    drop(sender);
                    protocol.run_channel(&receiver, &mut output).unwrap();
                    None
                }
            };
            assert_eq!(
                action,
                command.map(|_| SearchAction::Continue),
                "{command:?}"
            );
            assert!(!protocol.has_active_search(), "{command:?}");
            assert_eq!(
                std::str::from_utf8(&output).unwrap(),
                expected,
                "{command:?}"
            );
            assert_eq!(
                protocol.take_deferred_line().as_deref(),
                deferred,
                "{command:?}"
            );
            assert_eq!(run(&mut protocol, "stop"), "", "{command:?}");
        }
    }

    // モジュールdocの探索中の入力の扱いを検査する。
    // [`UsiProtocol::handle_searching_line`]と[`UsiProtocol::should_resign`]に従う。
    // 探索結果の破棄ではbestmoveも投了も出力しない。
    #[test]
    fn ponder_invalid_hits_and_discard_commands_preserve_lifecycle_contracts() {
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\ngo infinite\nponderhit\nstop\n",
        );
        assert_eq!(
            error_lines(&output),
            ["info string error: ponderhit requires an active ponder search"]
        );
        assert_eq!(bestmoves(&output).len(), 1);
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "position startpos\ngo ponder depth 256 nodes 10000\nponderhit\nponderhit\n",
        );
        assert_eq!(
            error_lines(&output),
            ["info string error: ponderhit requires an active ponder search"]
        );
        assert_eq!(bestmoves(&output).len(), 1);
        for (tail, errors) in [
            ("gameover win\nmoves\n", &[MOVES_ERROR][..]),
            ("quit\n", &[][..]),
            ("", &[][..]),
        ] {
            let output = search_session(
                &[RuleOption::RepetitionFourfoldDraw],
                &format!("position startpos\ngo ponder depth 256\n{tail}"),
            );
            assert_eq!(bestmoves(&output), Vec::<&str>::new(), "{tail:?}: {output}");
            assert_eq!(error_lines(&output), errors, "{tail:?}: {output}");
            assert!(
                !output
                    .lines()
                    .any(|line| line.starts_with("info string stop ")),
                "{tail:?}: {output}"
            );
        }
    }

    // [`Protocol::run`]の逐次経路の契約を検査する。
    // 次の入力を読もうとする時点でbestmoveが既に出力済みであることを観測する。
    #[test]
    fn ponder_sequential_hit_finishes_before_reading_another_command() {
        struct Input {
            lines: std::collections::VecDeque<&'static str>,
            output: Receiver<String>,
        }
        impl std::io::Read for Input {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                unreachable!()
            }
        }
        impl BufRead for Input {
            fn fill_buf(&mut self) -> io::Result<&[u8]> {
                unreachable!()
            }
            fn consume(&mut self, _: usize) {
                unreachable!()
            }
            fn read_line(&mut self, buffer: &mut String) -> io::Result<usize> {
                let Some(line) = self.lines.pop_front() else {
                    return Ok(0);
                };
                if line == "isready\n" {
                    let output: String = self.output.try_iter().collect();
                    assert_eq!(bestmoves(&output).len(), 1, "{output}");
                }
                buffer.push_str(line);
                Ok(line.len())
            }
        }
        let mut protocol = prepared_test_protocol();
        let rules_text = rules_from_options(&[RuleOption::RepetitionFourfoldDraw]).to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let (sender, output) = std::sync::mpsc::channel();
        let mut input = Input {
            lines: [
                "position startpos\n",
                "go ponder depth 2\n",
                "ponderhit\n",
                "isready\n",
            ]
            .into(),
            output,
        };
        protocol
            .run(
                &mut input,
                &mut LineWriter {
                    sender,
                    bytes: Vec::new(),
                },
            )
            .unwrap();
        let output: String = input.output.try_iter().collect();
        assert_eq!(output, ready_response());
        let mut output = Vec::new();
        protocol
            .run(
                &mut std::io::Cursor::new("go ponder depth 2\n"),
                &mut output,
            )
            .unwrap();
        assert!(bestmoves(&String::from_utf8(output).unwrap()).is_empty());
    }

    // [`validated_ponder_move`]の出所と検査に従う。
    // 理由は`docs/adr/take-ponder-move-from-the-pv.md`にある。
    #[test]
    fn articles_21_and_31_ponder_prediction_uses_adopted_pv_and_rejects_illegal_or_finishing_moves()
    {
        let output = search_session(
            &[RuleOption::RepetitionFourfoldDraw],
            "setoption name Threads value 2\nposition startpos\ngo depth 2\n",
        );
        let best = bestmoves(&output);
        assert_eq!(best.len(), 1, "{output}");
        let best: Vec<_> = best[0].split_whitespace().collect();
        let pv: Vec<_> = output
            .lines()
            .filter_map(|line| line.split_once(" pv ").map(|(_, pv)| pv))
            .next_back()
            .unwrap()
            .split_whitespace()
            .collect();
        // 共有置換表による打ち切りでは、深さ2でもPVが1手になり得る。
        match pv.as_slice() {
            [first] => assert_eq!(best, ["bestmove", *first], "{output}"),
            [first, second, ..] => {
                assert_eq!(best, ["bestmove", *first, "ponder", *second], "{output}");
            }
            [] => panic!("empty PV: {output}"),
        }
        use minase_core::PieceKind;
        use minase_core::test_util::{position, sq};
        let step = |from, to| Move {
            from,
            to,
            mid: None,
            promote: false,
        };
        let kings = position(
            Color::Black,
            &[
                (sq(3, 3), Color::Black, PieceKind::King),
                (sq(8, 8), Color::White, PieceKind::King),
            ],
        );
        let check = |protocol: &mut UsiProtocol, best, pv: &[Move], expected| {
            let request = go_request(protocol, "go nodes 1");
            let mut output = Vec::new();
            // PVが壊れている場合も着手の検証を通す。深さ0なのでPVの表示はしない。
            deliver_finished(
                protocol,
                request,
                &mut output,
                best,
                vec![PvLine {
                    depth: 0,
                    score: None,
                    moves: pv.to_vec(),
                }],
                0,
                None,
            );
            assert_eq!(bestmoves(std::str::from_utf8(&output).unwrap()), [expected]);
        };
        let initial = format!("{} - 1", to_sfen(&kings));
        let mut protocol = UsiProtocol::new();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none\nposition sfen {initial}\n"
                )
            ),
            ""
        );
        let x = step(sq(3, 3), sq(3, 4));
        let y = step(sq(8, 8), sq(8, 7));
        let earlier = step(sq(8, 8), sq(7, 8));
        let request = go_request(&mut protocol, "go depth 2");
        let mut output = Vec::new();
        protocol
            .handle_search_event(
                SearchEvent::Progress {
                    search_id: request.search_id,
                    nodes: 10,
                    elapsed: Duration::ZERO,
                    lines: vec![PvLine {
                        depth: 2,
                        score: Some(0),
                        moves: vec![x, earlier],
                    }],
                },
                None,
                &mut output,
            )
            .unwrap();
        assert_eq!(
            std::str::from_utf8(&output).unwrap(),
            "info depth 2 score cp 0 nodes 10 nps 0 time 0 pv 9i9h 4d5d\n"
        );
        deliver_finished(
            &mut protocol,
            request,
            &mut output,
            x,
            vec![PvLine {
                depth: 2,
                score: Some(0),
                moves: vec![x, y],
            }],
            0,
            None,
        );
        assert_eq!(
            bestmoves(std::str::from_utf8(&output).unwrap()),
            ["bestmove 9i9h ponder 4d4e"]
        );
        check(&mut protocol, x, &[x, y], "bestmove 9i9h ponder 4d4e");
        check(&mut protocol, x, &[x], "bestmove 9i9h");
        check(&mut protocol, y, &[y, x], "bestmove 4d4e"); // Xが不合法。
        check(&mut protocol, x, &[x, x], "bestmove 9i9h"); // Yが不合法。
        // chu-shogi.md第31条repetition:forbid-any・repetition:forbid-fourthで禁止される予想手は付けない。
        for (rule, rounds) in [
            ("repetition:forbid-any", 0),
            ("repetition:forbid-fourth", 2),
        ] {
            let mut protocol = UsiProtocol::new();
            let cycle = " 9i9h 4d4e 9h9i 4e4d".repeat(rounds);
            assert_eq!(
                run(
                    &mut protocol,
                    &format!(
                        "setoption name RuleSet value lion-counter:protected+promotion:standard+{rule}+exhaustion:none\nposition sfen {initial} moves{cycle} 9i9h 4d4e\n"
                    )
                ),
                ""
            );
            let x = step(sq(3, 4), sq(3, 3));
            let y = step(sq(8, 7), sq(8, 8));
            check(&mut protocol, x, &[x, y], "bestmove 9h9i");
        }
        // chu-shogi.md第21条の王駒捕獲で終局する予想手も付けない。
        let board = position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(8, 8), Color::White, PieceKind::King),
                (sq(1, 8), Color::White, PieceKind::Rook),
            ],
        );
        let mut protocol = UsiProtocol::new();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only\nposition sfen {} - 1\n",
                    to_sfen(&board)
                )
            ),
            ""
        );
        let x = step(sq(0, 0), sq(1, 0));
        let y = step(sq(1, 8), sq(1, 0));
        let mut game = protocol.engine().unwrap().game().clone();
        assert_eq!(game.play(x).unwrap(), GameStatus::Ongoing);
        assert!(matches!(
            game.play(y),
            Ok(GameStatus::Finished(GameResult::Win {
                reason: WinReason::RoyalCapture,
                ..
            }))
        ));
        check(&mut protocol, x, &[x, y], "bestmove 12l11l");
    }

    // [`UsiProtocol::handle_position`]の末尾置換を検査する。
    // 理由は`docs/adr/apply-position-by-token-difference.md`にある。
    #[test]
    fn article_31_ponder_last_move_replacement_matches_replay_and_is_atomic() {
        let mut protocol = test_protocol();
        let rules_text =
            rules_from_options(&[RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone])
                .to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        let valid = "position startpos moves 5i5h 5d5e 6i6h";
        assert_eq!(run(&mut protocol, valid), "");
        let before = run(&mut protocol, "state\n");
        assert_eq!(state_lines(&before).len(), 1, "{before}");
        assert_eq!(
            run(&mut protocol, "position startpos moves 5i5h 5d5e 1a1b"),
            "info string error: illegal move '1a1b': illegal movement\n"
        );
        assert_eq!(run(&mut protocol, "state\n"), before);
        reject_go(
            &mut protocol,
            "go depth 1",
            "go requires a synchronized position",
        );
        assert_eq!(run(&mut protocol, valid), "");
        inspect_go(&mut protocol, "go depth 1", |request| {
            assert_eq!(request.snapshot.position().side_to_move(), Color::White);
        });
        drop(protocol);
        // 反復禁止の履歴も、末尾の交換とその後の延長を通じて全再生と一致する。
        let base = "12/12/12/8k3/12/12/12/12/3K8/12/12/12 b - 41";
        let mut protocol = test_protocol();
        let rules_text =
            rules_from_options(&[RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone])
                .to_string();
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name RuleSet value {rules_text}\n")
            ),
            ""
        );
        for moves in ["9i9h 4d4e", "9i9h 4d5d", "9i9h 4d4e", "9i9h 4d4e 9h9i"] {
            let input = format!("position sfen {base} moves {moves}\nstate\nmoves\n");
            let actual = run(&mut protocol, &input);
            assert_eq!(
                actual,
                session(
                    &[RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone],
                    &input
                )
            );
            assert!(error_lines(&actual).is_empty(), "{actual}");
            if moves.ends_with("9h9i") {
                assert!(!moves_sets(&actual)[0].contains("4e4d"));
            }
        }
    }
}
