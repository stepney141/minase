//! Protocol-independent game state machine.
//!
//! [`Engine`] tracks active rules for the current game separately from pending rules for the next
//! game and transitions according to the lifecycle table below:
//!
//! | Command | Acceptance and state update | Resulting lifecycle |
//! | --- | --- | --- |
//! | [`EngineCommand::NewGame`] | Accepted in all states; commits pending rules and creates a new initial game. | [`EngineLifecycle::AwaitingStart`] |
//! | [`EngineCommand::SetPosition`] | Commits pending rules when [`EngineLifecycle::AwaitingStart`], rebuilds under active rules when [`EngineLifecycle::InGame`], and is rejected with [`RejectReason::GameAlreadyOver`] when [`EngineLifecycle::Finished`]. | [`EngineLifecycle::Finished`] if terminal, otherwise [`EngineLifecycle::InGame`] |
//! | [`EngineCommand::ExtendPosition`], [`EngineCommand::ReplaceLastMove`], [`EngineCommand::ApplyMove`] | Accepted only in [`EngineLifecycle::InGame`]; rejected with [`RejectReason::GameNotStarted`] in [`EngineLifecycle::AwaitingStart`] and [`RejectReason::GameAlreadyOver`] in [`EngineLifecycle::Finished`]. | [`EngineLifecycle::Finished`] only if the move ends the game |
//! | [`EngineCommand::EndGame`] | Accepted in all states; keeps the current [`Game`] while clearing the base ply offset and the saved pre-last-move snapshot. | [`EngineLifecycle::AwaitingStart`] |
//! | [`EngineCommand::SetRules`] | Accepted in all states; validates and replaces only the pending rules. | Unchanged |
//! | [`EngineCommand::Quit`] | Accepted without modifying state, leaving session termination to the adapter. | Unchanged |
//!
//! Rejected commands never modify rules, game state, or lifecycle. Move sequences in
//! [`EngineCommand::SetPosition`] and [`EngineCommand::ExtendPosition`] are applied to a cloned
//! [`Game`] and swapped in only when every move succeeds. Single-move updates also preserve the
//! existing [`Game`] if [`Game::play`] rejects the move.
//!
//! In [`EngineReply::Accepted`], `newly_finished` is `Some(result)` only on the transition that
//! finishes the game for the first time. To support clients such as Lishogi-Bot that send
//! `position` without a preceding `usinewgame`, the first accepted [`EngineCommand::SetPosition`]
//! in [`EngineLifecycle::AwaitingStart`] commits pending rules as well.

// usinewgame を送らない Lishogi-Bot にも対応するため、AwaitingStart で最初に受理した SetPosition でも
// 次局の規則を確定する。理由は docs/adr/commit-pending-rules-on-first-position.md にある。

use core::fmt;

use minase_core::game::{Game, GameError, GameResult, GameStatus, IllegalMoveCause};
use minase_core::mv::Move;
use minase_core::notation::sfen::SetupPosition;
use minase_core::position::PositionError;
use minase_core::rules::{RuleCode, Rules, RulesError};

/// Lifecycle state of an [`Engine`] session.
///
/// Transition rules and rejection conditions are documented in the
/// [`crate::protocol::engine`] module table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngineLifecycle {
    /// Rules are configured, but no starting position has been received for the current game.
    AwaitingStart,
    /// A game is actively in progress.
    InGame,
    /// The game has ended according to internal rule adjudication.
    Finished,
}

// 探索の開始、停止、結果、および moves、state、d などの読み取り専用照会を EngineCommand に含めない
// 理由は docs/adr/call-search-from-protocol-modules.md にある。

/// Command that updates game state or signals session termination.
///
/// Search control and read-only queries (such as USI `moves`, `state`, and `d`) are intentionally
/// excluded; protocol adapters inspect [`Engine::game`] directly and drive [`crate::search`].
#[expect(
    clippy::large_enum_variant,
    reason = "確定設計の値型境界を保ち、未要求の間接化を避ける。"
)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EngineCommand {
    /// Validates `codes` with [`Rules::from_codes`] and replaces the pending rules for the next
    /// game.
    ///
    /// Duplicate codes, conflicting codes in the same exclusive group, or missing required groups
    /// (lion, promotion, repetition, and exhaustion) are rejected with
    /// [`RejectReason::InvalidRules`] without modifying the pending rules. Accepted codes are
    /// canonicalized in `L`, `P`, `R`, `E` group order and ascending code order within each group.
    SetRules(Vec<RuleCode>),
    /// Commits pending rules and resets the session to [`EngineLifecycle::AwaitingStart`].
    NewGame,
    /// Atomically loads a starting position and replays a sequence of moves.
    SetPosition {
        /// Starting position parsed from extended SFEN.
        setup: SetupPosition,
        /// Moves replayed from `setup`.
        moves: Vec<Move>,
    },
    /// Atomically appends moves to the current game.
    ExtendPosition {
        /// Moves appended to the current position.
        moves: Vec<Move>,
    },
    // 先読みが外れ、末尾1手だけが異なる position を受けた際の全手再生を省くための操作である。
    // 理由は docs/adr/apply-position-by-token-difference.md にある。
    /// Atomically replaces only the last move of the most recent move sequence.
    ///
    /// Uses the saved game state immediately prior to the final move of the last accepted
    /// [`EngineCommand::SetPosition`] or non-empty [`EngineCommand::ExtendPosition`]. An empty
    /// [`EngineCommand::ExtendPosition`] preserves this saved snapshot, whereas
    /// [`EngineCommand::ApplyMove`], [`EngineCommand::NewGame`], and [`EngineCommand::EndGame`]
    /// clear it. The saved baseline remains intact after replacement so repeated ponder misses can
    /// replace from the same snapshot. Returns [`RejectReason::NoPreviousMove`] if no baseline is
    /// stored.
    ReplaceLastMove(Move),
    /// Applies a single move to the current game.
    ApplyMove(Move),
    /// Handles a host-initiated game end and returns to [`EngineLifecycle::AwaitingStart`].
    EndGame,
    /// Acknowledges protocol session termination.
    Quit,
}

/// Reply returned by [`Engine::handle`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EngineReply {
    /// The command was accepted and applied.
    Accepted {
        /// Adjudication status of the game after handling the command.
        status: GameStatus,
        /// Adjudication result populated only when this command first transitions the game to
        /// [`GameStatus::Finished`].
        newly_finished: Option<GameResult>,
    },
    /// The command was rejected without modifying engine state.
    Rejected(RejectReason),
}

/// Reason an [`EngineCommand`] was rejected.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RejectReason {
    /// The supplied rule codes are invalid or incomplete.
    InvalidRules(RulesError),
    /// The starting position violates board invariants or rules.
    InvalidPosition(PositionError),
    /// A move or incremental position update arrived before a game started.
    GameNotStarted,
    /// [`EngineCommand::ReplaceLastMove`] was requested with no saved pre-last-move snapshot.
    NoPreviousMove,
    /// A move is illegal under piece movement or repetition rules.
    IllegalMove {
        /// The rejected move.
        mv: Move,
        /// Why the move was illegal.
        cause: IllegalMoveCause,
    },
    /// A move or position update arrived after the game had already finished.
    GameAlreadyOver,
}

impl fmt::Display for RejectReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRules(error) => error.fmt(formatter),
            Self::InvalidPosition(error) => error.fmt(formatter),
            Self::NoPreviousMove => formatter.write_str("there is no previous move to replace"),
            Self::GameNotStarted => formatter.write_str("the game has not started"),
            Self::IllegalMove { mv, cause } => write!(formatter, "illegal move {mv:?}: {cause}"),
            Self::GameAlreadyOver => formatter.write_str("the game is already over"),
        }
    }
}

impl std::error::Error for RejectReason {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidRules(error) => Some(error),
            Self::InvalidPosition(error) => Some(error),
            Self::GameNotStarted
            | Self::NoPreviousMove
            | Self::IllegalMove { .. }
            | Self::GameAlreadyOver => None,
        }
    }
}

/// 検証済みの規則コード列と、それが表す規則集合の組。
#[derive(Clone)]
struct RuleSelection {
    /// 正準順の規則コード列。option宣言などの表示に使う。
    codes: Vec<RuleCode>,
    /// コード列が表す規則集合。
    rules: Rules,
}

/// Protocol-independent state machine owning a [`Game`] together with active and pending rules.
///
/// # Examples
///
/// ```
/// use minase::protocol::{Engine, EngineCommand, EngineLifecycle, EngineReply};
/// use minase_core::notation::sfen::SetupPosition;
/// use minase_core::{GameStatus, MoveGenerator, Position, Rules};
///
/// let mut engine = Engine::new(Vec::from(Rules::JCSA))?;
/// assert_eq!(engine.lifecycle(), EngineLifecycle::AwaitingStart);
///
/// let setup = SetupPosition::new(Position::initial(), None, 1)?;
/// let reply = engine.handle(EngineCommand::SetPosition {
///     setup,
///     moves: Vec::new(),
/// });
/// assert_eq!(
///     reply,
///     EngineReply::Accepted {
///         status: GameStatus::Ongoing,
///         newly_finished: None,
///     }
/// );
/// assert_eq!(engine.lifecycle(), EngineLifecycle::InGame);
///
/// let movegen = MoveGenerator::new(engine.active_rules().moves);
/// let mut legal_moves = Vec::new();
/// movegen.generate_moves(engine.game().position(), &mut legal_moves);
///
/// let reply = engine.handle(EngineCommand::ApplyMove(legal_moves[0]));
/// assert_eq!(
///     reply,
///     EngineReply::Accepted {
///         status: GameStatus::Ongoing,
///         newly_finished: None,
///     }
/// );
/// assert_eq!(engine.ply(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct Engine {
    /// 現在保持している対局。
    game: Game,
    /// [`EngineCommand::ReplaceLastMove`]用に保存する、着手列の末尾を適用する直前の対局。
    before_last_move: Option<Game>,
    /// [`Self::ply`]の基底手数。`SetPosition`で受けたSFENの次の手番号から1を引いた値。
    base_ply: u32,
    /// 現局に適用中の規則。
    active: RuleSelection,
    /// 次局の開始時に適用する規則。
    pending: RuleSelection,
    /// 対局のライフサイクル。
    lifecycle: EngineLifecycle,
}

impl Engine {
    /// Constructs a state machine with `codes` configured as both active and pending rules.
    ///
    /// Because invalid rule combinations are rejected up front, an [`Engine`] instance always
    /// holds a valid rule set.
    ///
    /// # Errors
    ///
    /// Returns [`RejectReason::InvalidRules`] if `codes` contains duplicate codes, conflicting
    /// codes in the same exclusive group, or omits any required rule group.
    pub fn new(codes: Vec<RuleCode>) -> Result<Self, RejectReason> {
        let selection = validate_rules(codes)?;
        let game = Game::new(selection.rules);
        Ok(Self {
            game,
            before_last_move: None,
            base_ply: 0,
            active: selection.clone(),
            pending: selection,
            lifecycle: EngineLifecycle::AwaitingStart,
        })
    }

    /// Processes a single [`EngineCommand`].
    ///
    /// Acceptance rules, rule-commit timing, and atomic rejection guarantees follow the lifecycle
    /// table in [`crate::protocol::engine`].
    pub fn handle(&mut self, command: EngineCommand) -> EngineReply {
        match command {
            EngineCommand::SetRules(codes) => match validate_rules(codes) {
                Ok(selection) => {
                    self.pending = selection;
                    self.accepted(None)
                }
                Err(reason) => EngineReply::Rejected(reason),
            },
            EngineCommand::NewGame => self.new_game(),
            EngineCommand::SetPosition { setup, moves } => self.set_position(setup, &moves),
            EngineCommand::ExtendPosition { moves } => self.extend_position(&moves),
            EngineCommand::ReplaceLastMove(mv) => self.replace_last_move(mv),
            EngineCommand::ApplyMove(mv) => self.apply_move(mv),
            EngineCommand::EndGame => {
                self.before_last_move = None;
                self.base_ply = 0;
                self.lifecycle = EngineLifecycle::AwaitingStart;
                self.accepted(None)
            }
            EngineCommand::Quit => self.accepted(None),
        }
    }

    #[inline]
    /// Returns the current [`EngineLifecycle`] state.
    pub const fn lifecycle(&self) -> EngineLifecycle {
        self.lifecycle
    }

    #[inline]
    /// Returns the adjudication status of the current [`Game`].
    pub const fn status(&self) -> GameStatus {
        self.game.status()
    }

    #[inline]
    /// Returns a shared reference to the current [`Game`].
    pub const fn game(&self) -> &Game {
        &self.game
    }

    #[inline]
    /// [`EngineCommand::ReplaceLastMove`]の解析に使う直前の対局を返す。
    /// 保存と消去の条件は同コマンドの契約に従う。
    pub(crate) fn before_last_move(&self) -> Option<&Game> {
        self.before_last_move.as_ref()
    }

    // USI と CECP が探索履歴の長さではなくこの絶対手数を ClockLimits へ渡す理由は
    // docs/adr/estimate-moves-to-go-from-ply.md にある。
    /// Returns the absolute ply count from the initial position (`base_ply + Game::ply_count()`).
    ///
    /// `base_ply` is initialized to `setup.next_move_number() - 1` when
    /// [`EngineCommand::SetPosition`] is accepted, preserved by [`EngineCommand::ExtendPosition`]
    /// and [`EngineCommand::ReplaceLastMove`], and reset to `0` by [`EngineCommand::NewGame`] and
    /// [`EngineCommand::EndGame`]. Protocol adapters pass this value to
    /// [`crate::search::ClockLimits`].
    pub const fn ply(&self) -> u32 {
        self.base_ply + self.game.ply_count()
    }

    #[inline]
    /// Returns the [`Rules`] applied to the active game.
    pub fn active_rules(&self) -> Rules {
        self.active.rules
    }

    #[inline]
    /// Returns the [`Rules`] queued for the next game.
    pub fn pending_rules(&self) -> Rules {
        self.pending.rules
    }

    #[inline]
    /// Returns the canonicalized rule codes applied to the active game.
    pub fn active_rule_codes(&self) -> &[RuleCode] {
        &self.active.codes
    }

    #[inline]
    /// Returns the canonicalized rule codes queued for the next game.
    pub fn pending_rule_codes(&self) -> &[RuleCode] {
        &self.pending.codes
    }

    /// Returns the [`Rules`] that will be used to parse the next [`EngineCommand::SetPosition`].
    #[inline]
    pub fn position_rules(&self) -> Rules {
        match self.lifecycle {
            EngineLifecycle::AwaitingStart => self.pending.rules,
            EngineLifecycle::InGame | EngineLifecycle::Finished => self.active.rules,
        }
    }

    /// pending規則をcommitして初期局面の対局を作り、開始待ちへ戻る。
    fn new_game(&mut self) -> EngineReply {
        let game = Game::new(self.pending.rules);
        self.active = self.pending.clone();
        self.game = game;
        self.before_last_move = None;
        self.base_ply = 0;
        self.lifecycle = EngineLifecycle::AwaitingStart;
        self.accepted(None)
    }

    /// 開始局面と指し手列から対局を再構成する。
    ///
    /// 指し手列の途中で拒否された場合は保持中の対局を変更しない。
    fn set_position(&mut self, setup: SetupPosition, moves: &[Move]) -> EngineReply {
        if self.lifecycle == EngineLifecycle::Finished {
            return EngineReply::Rejected(RejectReason::GameAlreadyOver);
        }

        let selection = match self.lifecycle {
            EngineLifecycle::AwaitingStart => &self.pending,
            EngineLifecycle::InGame => &self.active,
            EngineLifecycle::Finished => unreachable!(),
        };
        let base_ply = setup.next_move_number() - 1;
        let position = match setup.restore_position() {
            Ok(position) => position,
            Err(error) => return EngineReply::Rejected(RejectReason::InvalidPosition(error)),
        };
        let mut game = Game::from_position(selection.rules, position);

        let mut before_last_move = None;
        for (index, &mv) in moves.iter().enumerate() {
            if index + 1 == moves.len() {
                before_last_move = Some(game.clone());
            }
            if let Err(error) = game.play(mv) {
                return EngineReply::Rejected(reject_game_error(error));
            }
        }

        let status = game.status();
        let newly_finished = match status {
            GameStatus::Ongoing => None,
            GameStatus::Finished(result) => Some(result),
        };
        if self.lifecycle == EngineLifecycle::AwaitingStart {
            self.active = self.pending.clone();
        }
        self.game = game;
        self.before_last_move = before_last_move;
        self.base_ply = base_ply;
        self.lifecycle = match status {
            GameStatus::Ongoing => EngineLifecycle::InGame,
            GameStatus::Finished(_) => EngineLifecycle::Finished,
        };
        EngineReply::Accepted {
            status,
            newly_finished,
        }
    }

    /// 現局の複製へ指し手列を適用し、全手が成功した場合だけ置き換える。
    fn extend_position(&mut self, moves: &[Move]) -> EngineReply {
        match self.lifecycle {
            EngineLifecycle::AwaitingStart => {
                return EngineReply::Rejected(RejectReason::GameNotStarted);
            }
            EngineLifecycle::Finished => {
                return EngineReply::Rejected(RejectReason::GameAlreadyOver);
            }
            EngineLifecycle::InGame => {}
        }

        let mut game = self.game.clone();
        let mut before_last_move = None;
        for (index, &mv) in moves.iter().enumerate() {
            if index + 1 == moves.len() {
                before_last_move = Some(game.clone());
            }
            if let Err(error) = game.play(mv) {
                return EngineReply::Rejected(reject_game_error(error));
            }
        }

        let status = game.status();
        let newly_finished = match status {
            GameStatus::Ongoing => None,
            GameStatus::Finished(result) => Some(result),
        };
        self.game = game;
        if !moves.is_empty() {
            self.before_last_move = before_last_move;
        }
        self.lifecycle = match status {
            GameStatus::Ongoing => EngineLifecycle::InGame,
            GameStatus::Finished(_) => EngineLifecycle::Finished,
        };
        EngineReply::Accepted {
            status,
            newly_finished,
        }
    }

    /// 保存した直前の対局から1手だけを適用し、成功時だけ交換する。
    fn replace_last_move(&mut self, mv: Move) -> EngineReply {
        match self.lifecycle {
            EngineLifecycle::AwaitingStart => {
                return EngineReply::Rejected(RejectReason::GameNotStarted);
            }
            EngineLifecycle::Finished => {
                return EngineReply::Rejected(RejectReason::GameAlreadyOver);
            }
            EngineLifecycle::InGame => {}
        }
        let Some(previous) = &self.before_last_move else {
            return EngineReply::Rejected(RejectReason::NoPreviousMove);
        };
        let mut game = previous.clone();
        let status = match game.play(mv) {
            Ok(status) => status,
            Err(error) => return EngineReply::Rejected(reject_game_error(error)),
        };
        self.game = game;
        let newly_finished = match status {
            GameStatus::Ongoing => None,
            GameStatus::Finished(result) => {
                self.lifecycle = EngineLifecycle::Finished;
                Some(result)
            }
        };
        EngineReply::Accepted {
            status,
            newly_finished,
        }
    }

    /// 対局中の1手を適用し、終局すればライフサイクルを進める。
    fn apply_move(&mut self, mv: Move) -> EngineReply {
        match self.lifecycle {
            EngineLifecycle::AwaitingStart => {
                return EngineReply::Rejected(RejectReason::GameNotStarted);
            }
            EngineLifecycle::Finished => {
                return EngineReply::Rejected(RejectReason::GameAlreadyOver);
            }
            EngineLifecycle::InGame => {}
        }

        match self.game.play(mv) {
            Ok(status) => {
                // 1手ずつの適用は置き換えの対象にしないので、古い状態を残さない。
                self.before_last_move = None;
                let newly_finished = match status {
                    GameStatus::Ongoing => None,
                    GameStatus::Finished(result) => {
                        self.lifecycle = EngineLifecycle::Finished;
                        Some(result)
                    }
                };
                EngineReply::Accepted {
                    status,
                    newly_finished,
                }
            }
            Err(error) => EngineReply::Rejected(reject_game_error(error)),
        }
    }

    /// 現在の裁定状態を添えた受理応答を作る。
    fn accepted(&self, newly_finished: Option<GameResult>) -> EngineReply {
        EngineReply::Accepted {
            status: self.game.status(),
            newly_finished,
        }
    }
}

/// 規則コードをL、P、R、Eの順と同一カテゴリ内番号順へ正準化する。
pub(crate) fn canonical_rule_codes(codes: &[RuleCode]) -> Vec<RuleCode> {
    RuleCode::ALL
        .into_iter()
        .filter(|code| codes.contains(code))
        .collect()
}

/// 規則コードを正準順のコンマ区切りで返す。
pub(crate) fn canonical_rules_text(codes: &[RuleCode]) -> String {
    canonical_rule_codes(codes)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// 規則コード列の重複・矛盾と実行可能な反復規則の存在を検証する。
fn validate_rules(codes: Vec<RuleCode>) -> Result<RuleSelection, RejectReason> {
    let rules = Rules::from_codes(&codes).map_err(RejectReason::InvalidRules)?;
    Ok(RuleSelection {
        codes: canonical_rule_codes(&codes),
        rules,
    })
}

/// 対局管理層のエラーを拒否理由へ写す。
fn reject_game_error(error: GameError) -> RejectReason {
    match error {
        GameError::GameAlreadyOver => RejectReason::GameAlreadyOver,
        GameError::IllegalMove { mv, cause } => RejectReason::IllegalMove { mv, cause },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::WinReason;
    use minase_core::piece::{Color, PieceCode, PieceKind};
    use minase_core::position::{Position, PositionBuilder};
    use minase_core::test_util::sq;

    // 本モジュールの検査対象はEngineReply（公開境界）までとする。
    // 状態の不変・遷移は後続コマンドへの応答差で観測し、内部フィールドへは触れない。

    fn setup(position: Position) -> SetupPosition {
        SetupPosition::new(position, None, 1).unwrap()
    }

    fn step(from: minase_core::Square, to: minase_core::Square) -> Move {
        Move {
            from,
            mid: None,
            to,
            promote: false,
        }
    }

    /// 先手玉(3,3)・後手玉(8,8)の2王局面。反復系の基底に使う。
    fn kings_position() -> Position {
        let mut builder = PositionBuilder::new(Color::Black);
        builder
            .put(
                sq(3, 3),
                PieceCode::new(Color::Black, PieceKind::King).unwrap(),
            )
            .unwrap();
        builder
            .put(
                sq(8, 8),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            )
            .unwrap();
        builder.finish().unwrap()
    }

    /// 開始局面へ戻る4手。末尾の1手が同一局面の出現を1回増やす。
    fn kings_cycle() -> Vec<Move> {
        vec![
            step(sq(3, 3), sq(3, 4)),
            step(sq(8, 8), sq(8, 7)),
            step(sq(3, 4), sq(3, 3)),
            step(sq(8, 7), sq(8, 8)),
        ]
    }

    /// 先手が飛車で後手の最後の王駒を取る1手前の局面。
    fn royal_position() -> Position {
        let mut builder = PositionBuilder::new(Color::Black);
        for (square, color, kind) in [
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(5, 8), Color::White, PieceKind::King),
        ] {
            builder
                .put(
                    square,
                    PieceCode::new(color, kind).expect("fixture uses an unpromoted-capable kind"),
                )
                .unwrap();
        }
        builder.finish().unwrap()
    }

    /// royal_position上の王駒捕獲手（chu-shogi.md第21条）。
    fn royal_capture() -> Move {
        step(sq(5, 5), sq(5, 8))
    }

    #[test]
    fn failed_commit_is_atomic_and_keeps_active_pending_and_lifecycle() {
        // [`crate::protocol::engine`]のライフサイクル表: commitは複製上の全適用が成功した場合に限りactive規則・Game・
        // ライフサイクルを同時に交換する原子的操作。
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E2]).unwrap();
        assert!(matches!(
            engine.handle(EngineCommand::SetRules(vec![
                RuleCode::L0,
                RuleCode::P0,
                RuleCode::R2,
                RuleCode::E2,
            ])),
            EngineReply::Accepted { .. }
        ));

        // 初期配置の(0,0)香車は自駒のある(0,1)へ動けない（chu-shogi.md第26条）。
        let illegal = step(sq(0, 0), sq(0, 1));
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(Position::initial()),
                moves: vec![illegal],
            }),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: illegal,
                cause: IllegalMoveCause::Movement,
            })
        );
        // ライフサイクルは遷移していないため、AwaitingStartでの着手として拒否される。
        assert!(matches!(
            engine.handle(EngineCommand::ApplyMove(illegal)),
            EngineReply::Rejected(RejectReason::GameNotStarted)
        ));
        // pendingは失敗をまたいで保持され、次のcommitの検証にはpending規則(repetition:forbid-any)が使われる。
        // repetition:forbid-anyは既出局面の再現を禁止する（chu-shogi.md第31条repetition:forbid-any、第27条第4項）。
        let moves = kings_cycle();
        let repeated = moves[3];
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(kings_position()),
                moves,
            }),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: repeated,
                cause: IllegalMoveCause::Repetition,
            })
        );
        // 成功するcommitは通常どおり受理される。
        assert!(matches!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(Position::initial()),
                moves: Vec::new(),
            }),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                ..
            }
        ));
    }

    #[test]
    fn lifecycle_reports_each_finishing_transition_once_and_rejects_invalid_moves() {
        // [`crate::protocol::engine`]のライフサイクル表: newly_finishedはOngoingからFinishedへ遷移した応答だけが持つ。
        // 終局通知は状態遷移イベントであって状態述語ではない。
        let result = GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        };
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E2]).unwrap();

        assert_eq!(
            engine.handle(EngineCommand::ApplyMove(royal_capture())),
            EngineReply::Rejected(RejectReason::GameNotStarted)
        );
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(royal_position()),
                moves: Vec::new(),
            }),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        );
        assert_eq!(
            engine.handle(EngineCommand::ApplyMove(royal_capture())),
            EngineReply::Accepted {
                status: GameStatus::Finished(result),
                newly_finished: Some(result),
            }
        );
        // chu-shogi.md第26条第12項により終局後の着手は成立せず、GameAlreadyOverを返す。
        assert_eq!(
            engine.handle(EngineCommand::ApplyMove(royal_capture())),
            EngineReply::Rejected(RejectReason::GameAlreadyOver)
        );
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(Position::initial()),
                moves: Vec::new(),
            }),
            EngineReply::Rejected(RejectReason::GameAlreadyOver)
        );
        // EndGameはAwaitingStartへ戻るだけで、終局通知を再生成しない。
        assert_eq!(
            engine.handle(EngineCommand::EndGame),
            EngineReply::Accepted {
                status: GameStatus::Finished(result),
                newly_finished: None,
            }
        );
        // 終局局面を含む再構成では、その応答が「新たに終局を確定した」応答になる。
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(royal_position()),
                moves: vec![royal_capture()],
            }),
            EngineReply::Accepted {
                status: GameStatus::Finished(result),
                newly_finished: Some(result),
            }
        );
        assert_eq!(
            engine.handle(EngineCommand::NewGame),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        );
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(Position::initial()),
                moves: Vec::new(),
            }),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        );
        // ApplyMoveの拒否後も、同じ局面の合法手が受理される。
        let illegal = step(sq(0, 0), sq(0, 1));
        assert_eq!(
            engine.handle(EngineCommand::ApplyMove(illegal)),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: illegal,
                cause: IllegalMoveCause::Movement,
            })
        );
        assert_eq!(
            engine.handle(EngineCommand::ApplyMove(step(sq(0, 3), sq(0, 4)))),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        );
    }

    #[test]
    fn extend_position_is_atomic_and_preserves_base_ply() {
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E2]).unwrap();
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition { moves: Vec::new() }),
            EngineReply::Rejected(RejectReason::GameNotStarted)
        );

        let setup = SetupPosition::new(Position::initial(), None, 41).unwrap();
        assert!(matches!(
            engine.handle(EngineCommand::SetPosition {
                setup,
                moves: Vec::new(),
            }),
            EngineReply::Accepted { .. }
        ));
        let initial = engine.game().position().clone();
        assert_eq!(engine.ply(), 40);
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition { moves: Vec::new() }),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        );
        assert_eq!(engine.game().position(), &initial);
        assert_eq!(engine.ply(), 40);

        let legal = step(sq(0, 3), sq(0, 4));
        let illegal = step(sq(0, 0), sq(0, 1));
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: vec![legal, illegal],
            }),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: illegal,
                cause: IllegalMoveCause::Movement,
            })
        );
        assert_eq!(engine.game().position(), &initial);
        assert_eq!(engine.ply(), 40);

        assert!(matches!(
            engine.handle(EngineCommand::ExtendPosition { moves: vec![legal] }),
            EngineReply::Accepted {
                status: GameStatus::Ongoing,
                newly_finished: None,
            }
        ));
        assert_eq!(engine.ply(), 41);
    }

    #[test]
    fn extend_position_reports_the_finishing_transition_once() {
        let result = GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture,
        };
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E2]).unwrap();
        assert!(matches!(
            engine.handle(EngineCommand::SetPosition {
                setup: SetupPosition::new(royal_position(), None, 12).unwrap(),
                moves: Vec::new(),
            }),
            EngineReply::Accepted { .. }
        ));
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: vec![royal_capture()],
            }),
            EngineReply::Accepted {
                status: GameStatus::Finished(result),
                newly_finished: Some(result),
            }
        );
        assert_eq!(engine.ply(), 12);
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition { moves: Vec::new() }),
            EngineReply::Rejected(RejectReason::GameAlreadyOver)
        );
    }

    #[test]
    fn set_rules_validates_on_receipt_and_keeps_pending_on_failure() {
        // [`crate::protocol::engine`]のライフサイクル表: SetRulesの検証はfrom_codesで反復規則を含む各群の存在を検査し、
        // commit時ではなく受信時に弾く。chu-shogi.md第33条第5項（反復規則は常にいずれか1つ）・
        // 第9項（矛盾する組合せは無効）。
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E0]).unwrap();
        assert!(matches!(
            engine.handle(EngineCommand::SetRules(vec![
                RuleCode::L0,
                RuleCode::P0,
                RuleCode::R2,
                RuleCode::E2,
            ])),
            EngineReply::Accepted { .. }
        ));

        // 反復規則を含まない列・排他違反・重複はいずれも受信時に拒否される。
        for codes in [
            vec![RuleCode::P3],
            vec![RuleCode::R1, RuleCode::R2],
            vec![RuleCode::L1, RuleCode::L1, RuleCode::R1],
        ] {
            assert!(matches!(
                engine.handle(EngineCommand::SetRules(codes)),
                EngineReply::Rejected(RejectReason::InvalidRules(_))
            ));
        }

        // 拒否はpendingを変えない: commitすると直前の正当なpending(repetition:forbid-any,exhaustion:none)が反映され、
        // repetition:forbid-anyの反復禁止として観測できる。
        assert!(matches!(
            engine.handle(EngineCommand::NewGame),
            EngineReply::Accepted { .. }
        ));
        let moves = kings_cycle();
        let repeated = moves[3];
        assert_eq!(
            engine.handle(EngineCommand::SetPosition {
                setup: setup(kings_position()),
                moves,
            }),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: repeated,
                cause: IllegalMoveCause::Repetition,
            })
        );
    }
    // [`Engine::before_last_move`]と`docs/adr/apply-position-by-token-difference.md`の契約を検査する。
    #[test]
    fn ponder_replacement_preserves_history_and_failed_extensions_are_atomic() {
        let mut engine =
            Engine::new(vec![RuleCode::L0, RuleCode::P0, RuleCode::R2, RuleCode::E2]).unwrap();
        let cycle = kings_cycle();
        assert_eq!(
            engine.handle(EngineCommand::ReplaceLastMove(cycle[0])),
            EngineReply::Rejected(RejectReason::GameNotStarted)
        );
        assert!(matches!(
            engine.handle(EngineCommand::SetPosition {
                setup: SetupPosition::new(kings_position(), None, 41).unwrap(),
                moves: vec![],
            }),
            EngineReply::Accepted { .. }
        ));
        assert_eq!(
            engine.handle(EngineCommand::ReplaceLastMove(cycle[0])),
            EngineReply::Rejected(RejectReason::NoPreviousMove)
        );
        assert!(matches!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: cycle[..2].to_vec()
            }),
            EngineReply::Accepted { .. }
        ));
        let alternate = step(sq(8, 8), sq(7, 8));
        assert!(matches!(
            engine.handle(EngineCommand::ReplaceLastMove(alternate)),
            EngineReply::Accepted { .. }
        ));
        assert_eq!(engine.ply(), 42);
        // 途中の1手が成功して末尾で失敗しても、置換に使う履歴まで不変である。
        assert!(matches!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: vec![cycle[2], cycle[2]]
            }),
            EngineReply::Rejected(_)
        ));
        assert!(matches!(
            engine.handle(EngineCommand::ReplaceLastMove(cycle[1])),
            EngineReply::Accepted { .. }
        ));
        assert!(matches!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: vec![cycle[2]]
            }),
            EngineReply::Accepted { .. }
        ));
        assert_eq!(
            engine.handle(EngineCommand::ExtendPosition {
                moves: vec![cycle[3]]
            }),
            EngineReply::Rejected(RejectReason::IllegalMove {
                mv: cycle[3],
                cause: IllegalMoveCause::Repetition
            })
        );
        assert_eq!(engine.ply(), 43);
    }
}
