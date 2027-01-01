use std::cell::Cell;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};

use minase_core::{Color, Rules};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::clock::{ClockError, ClockSetting, GameClock, GoLimits, TurnClockOutcome};
use crate::kifu::{
    DiagramKind, Evaluation, Kifu, KifuError, KifuSession, MateSign, Perspective, RecordedOutcome,
    RecordedTermination, Score, normalize_score_to_black,
};
use crate::persistence::{
    self, MultiPvCount, PersistedTimeLimit, PlayerSideSelection, SettingsLoadOutcome,
};
use crate::persistence::{
    DesktopSettings, EngineHashMib, EngineThreads, Language, PersistenceError,
};
use crate::usi::{SearchRequest, UsiEvent, UsiPositionSpec, UsiSearchInfo};
use minase_core::{
    DrawReason, GameResult, WinReason,
    notation::{
        sfen::{SetupPosition, parse_extended_sfen, square_to_text, to_extended_sfen},
        usi,
    },
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMode {
    HumanVsAi,
    AiVsAi,
    FreePlay,
    EditorStandard,
    EditorMate,
    Analysis,
    Mate,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SeatSlot {
    Primary,
    Black,
    White,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MoveSoundKind {
    Move,
    Promote,
    GameEnd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineDirective {
    EnsureSession {
        slot: SeatSlot,
        threads: EngineThreads,
        hash_mib: EngineHashMib,
        rules: Rules,
    },
    Search {
        slot: SeatSlot,
        request: SearchRequest,
    },
    PonderHit {
        slot: SeatSlot,
    },
    Stop {
        slot: SeatSlot,
    },
    Gameover {
        slot: SeatSlot,
    },
    ShutdownSlot {
        slot: SeatSlot,
    },
    ShutdownAll,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SettingsStatusDto {
    Ready {
        settings: DesktopSettings,
    },
    Corrupted {
        path: String,
        error_kind: String,
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BranchChoiceDto {
    pub node: usize,
    pub usi: String,
    pub is_selected: bool,
    pub is_main_line: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveEntryDto {
    pub node: usize,
    pub ply: usize,
    pub usi: String,
    pub board_sfen: String,
    pub eval_for_graph: Option<String>,
    pub comment: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VariationDto {
    pub rank: u32,
    pub score: Option<String>,
    pub pv: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchDisplayDto {
    pub depth: Option<u32>,
    pub score: Option<String>,
    pub nodes: Option<u64>,
    pub nps: Option<u64>,
    pub variations: Vec<VariationDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClockSnapshotDto {
    pub black_ms: u64,
    pub white_ms: u64,
    pub byoyomi_ms: Option<u64>,
    pub active_side: Option<String>,
    pub pondering: bool,
    pub black_display_ms: u64,
    pub white_display_ms: u64,
    pub black_fixed: bool,
    pub white_fixed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MatchSummaryDto {
    pub active: bool,
    pub kind: Option<String>,
    pub human_side: Option<String>,
    pub result: Option<String>,
    pub termination: Option<String>,
    pub winner: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSnapshotDto {
    pub revision: u64,
    pub mode: WorkspaceMode,
    pub diagram_kind: String,
    pub rules: String,
    pub initial_sfen: String,
    pub current_sfen: String,
    pub usi_position: String,
    pub current_node: usize,
    pub displayed_ply: usize,
    pub is_live: bool,
    pub side_to_move: String,
    pub legal_moves: Vec<String>,
    pub entries: Vec<ActiveEntryDto>,
    pub branches_at_current: Vec<BranchChoiceDto>,
    pub is_dirty: bool,
    pub file_path: Option<String>,
    pub search_black: SearchDisplayDto,
    pub search_white: SearchDisplayDto,
    pub clock: Option<ClockSnapshotDto>,
    pub match_summary: MatchSummaryDto,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BootstrapDto {
    pub settings_status: SettingsStatusDto,
    pub snapshot: Option<SessionSnapshotDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PositionPreviewDto {
    pub sfen: String,
    pub boards: Vec<String>,
    pub canonical_moves: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum NavigationAction {
    SelectNode(usize),
    SelectPly(usize),
    StepBack,
    StepForward,
    Root,
    MainEnd,
    Live,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControllerTransitionDto {
    pub snapshot: SessionSnapshotDto,
    pub sound: Option<MoveSoundKind>,
}

#[derive(Debug, Error)]
pub enum ControllerError {
    #[error("settings are corrupted and require explicit recovery before continuing")]
    SettingsCorrupted,
    #[error("active match must be confirmed before aborting")]
    ConfirmAbortRequired,
    #[error("unsaved kifu changes must be confirmed before discarding")]
    ConfirmDiscardDirtyRequired,
    #[error("invalid rule specification: {0}")]
    InvalidRules(String),
    #[error("kifu error: {0}")]
    Kifu(#[from] KifuError),
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("clock error: {0}")]
    Clock(#[from] ClockError),
    #[error("no active match")]
    NotInActiveMatch,
    #[error("not the human player's turn")]
    WrongTurn,
    #[error("no save path has been chosen for this kifu")]
    MissingFilePath,
    #[error("active match prevents this operation")]
    MatchActive,
    #[error("settings do not require recovery")]
    SettingsReady,
    #[error("invalid square: {0}")]
    InvalidSquare(String),
}

fn score_text(score: Score, flip: bool) -> String {
    match score {
        Score::Cp { value } => format!(
            "cp {}",
            if flip {
                -i64::from(value)
            } else {
                i64::from(value)
            }
        ),
        Score::Mate { sign, plies } => format!(
            "mate {}{plies}",
            if (sign == MateSign::Positive) != flip {
                "+"
            } else {
                "-"
            }
        ),
    }
}

pub fn format_evaluation_for_mover_series(evaluation: &Evaluation, mover: Color) -> String {
    score_text(
        evaluation.score,
        match evaluation.perspective {
            Perspective::Black => mover == Color::White,
            Perspective::White => mover == Color::Black,
            Perspective::SideToMove => true,
        },
    )
}

pub type ClockTickOutcome = Option<(SessionSnapshotDto, MoveSoundKind, Vec<EngineDirective>)>;
pub type EngineEventOutcome = (
    Option<SessionSnapshotDto>,
    Option<MoveSoundKind>,
    Vec<EngineDirective>,
);

fn side(color: Color) -> String {
    match color {
        Color::Black => "black",
        Color::White => "white",
    }
    .into()
}

fn rules(input: &str) -> Result<Rules, ControllerError> {
    input
        .parse()
        .map_err(|_| ControllerError::InvalidRules(input.into()))
}

fn board_sfen(session: &KifuSession) -> Result<String, KifuError> {
    let pos = session.game().position();
    let start = parse_extended_sfen(session.kifu().start_sfen(), session.rules().moves)
        .map_err(KifuError::InvalidSfen)?;
    let number = start.next_move_number() + session.game().ply_count();
    let setup = SetupPosition::new(pos.clone(), pos.lion_capture_square(), number)
        .map_err(KifuError::InvalidSfen)?;
    Ok(to_extended_sfen(&setup))
}

fn clock_setting(limit: PersistedTimeLimit) -> ClockSetting {
    match limit {
        PersistedTimeLimit::FixedMovetime { movetime_ms } => {
            ClockSetting::FixedMovetime { movetime_ms }
        }
        PersistedTimeLimit::Byoyomi {
            main_time_ms,
            byoyomi_seconds,
        } => ClockSetting::Byoyomi {
            main_time_ms,
            byoyomi_seconds,
        },
    }
}

struct ActiveMatch {
    human: Option<Color>,
    started_at_ms: u64,
    generations: [u64; 2],
    clocks: [GameClock; 2],
    ponder: Option<String>,
    info: [Option<UsiSearchInfo>; 2],
    display: [SearchDisplayDto; 2],
}
impl ActiveMatch {
    fn display_time(&self, color: Color, turn: Color, now_ms: u64) -> u64 {
        let clock = &self.clocks[color.index()];
        match clock.setting() {
            ClockSetting::FixedMovetime { movetime_ms } => movetime_ms.get(),
            ClockSetting::Byoyomi { .. } => {
                let remaining = clock.remaining_ms(color);
                let elapsed = if color == turn {
                    now_ms.saturating_sub(self.started_at_ms)
                } else {
                    0
                };
                if remaining > elapsed {
                    remaining - elapsed
                } else {
                    clock
                        .setting()
                        .byoyomi_ms()
                        .expect("byoyomi")
                        .saturating_sub(elapsed - remaining)
                }
            }
        }
    }
    fn slot(&self, color: Color) -> SeatSlot {
        if self.human.is_some() {
            SeatSlot::Primary
        } else if color == Color::Black {
            SeatSlot::Black
        } else {
            SeatSlot::White
        }
    }
    fn slots(&self) -> Vec<SeatSlot> {
        if self.human.is_some() {
            vec![SeatSlot::Primary]
        } else {
            vec![SeatSlot::Black, SeatSlot::White]
        }
    }
}

pub struct DesktopController {
    settings_path: PathBuf,
    cores: Option<NonZeroUsize>,
    status: SettingsStatusDto,
    session: Option<KifuSession>,
    mode: WorkspaceMode,
    diagram: DiagramKind,
    active: Option<ActiveMatch>,
    summary: MatchSummaryDto,
    revision: Cell<u64>,
}

impl DesktopController {
    pub fn open(settings_path: PathBuf, logical_cores: Option<NonZeroUsize>) -> Self {
        let (status, session) =
            match persistence::load_or_init_settings(&settings_path, logical_cores) {
                Ok(SettingsLoadOutcome::Loaded(s) | SettingsLoadOutcome::InitializedDefault(s)) => {
                    let session = KifuSession::new_initial(s.rules.get());
                    (SettingsStatusDto::Ready { settings: s }, Some(session))
                }
                Err(e) => {
                    let error_kind = match &e {
                        PersistenceError::SchemaVersion(_) => "schema_version",
                        PersistenceError::Json(_) => "json",
                        _ => "io",
                    };
                    (
                        SettingsStatusDto::Corrupted {
                            path: settings_path.display().to_string(),
                            error_kind: error_kind.into(),
                            message: e.to_string(),
                        },
                        None,
                    )
                }
            };
        Self {
            settings_path,
            cores: logical_cores,
            status,
            session,
            mode: WorkspaceMode::HumanVsAi,
            diagram: DiagramKind::StandardGame,
            active: None,
            summary: MatchSummaryDto::default(),
            revision: Cell::new(0),
        }
    }

    fn session(&self) -> Result<&KifuSession, ControllerError> {
        self.session
            .as_ref()
            .ok_or(ControllerError::SettingsCorrupted)
    }
    fn session_mut(&mut self) -> Result<&mut KifuSession, ControllerError> {
        self.session
            .as_mut()
            .ok_or(ControllerError::SettingsCorrupted)
    }
    pub fn bootstrap(&self) -> BootstrapDto {
        BootstrapDto {
            settings_status: self.status.clone(),
            snapshot: self.snapshot().ok(),
        }
    }
    pub fn recover_corrupted_settings(
        &mut self,
        stamp: &str,
    ) -> Result<BootstrapDto, ControllerError> {
        if self.session.is_some() {
            return Err(ControllerError::SettingsReady);
        }
        let (_, settings) =
            persistence::backup_and_reset_settings(&self.settings_path, stamp, self.cores)?;
        self.session = Some(KifuSession::new_initial(settings.rules.get()));
        self.status = SettingsStatusDto::Ready { settings };
        Ok(self.bootstrap())
    }
    pub fn settings(&self) -> Result<&DesktopSettings, ControllerError> {
        match &self.status {
            SettingsStatusDto::Ready { settings } => Ok(settings),
            _ => Err(ControllerError::SettingsCorrupted),
        }
    }
    fn persist(&mut self, next: DesktopSettings) -> Result<(), ControllerError> {
        self.settings()?;
        persistence::save_settings(&self.settings_path, &next)?;
        self.status = SettingsStatusDto::Ready { settings: next };
        Ok(())
    }
    pub fn update_settings(
        &mut self,
        mut next: DesktopSettings,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.idle()?;
        let current = self.settings()?;
        next.rules = current.rules;
        next.language = current.language;
        self.persist(next)?;
        self.snapshot()
    }
    pub fn set_language(
        &mut self,
        language: Language,
        confirm_abort_match: bool,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        let mut next = self.settings()?.clone();
        self.confirm_abort(confirm_abort_match)?;
        next.language = language;
        self.persist(next)?;
        let directives = self.end_match(None, RecordedTermination::Aborted)?;
        Ok((self.snapshot()?, directives))
    }
    pub fn set_sound_enabled(&mut self, enabled: bool) -> Result<DesktopSettings, ControllerError> {
        let mut next = self.settings()?.clone();
        next.sound_enabled = enabled;
        self.persist(next.clone())?;
        Ok(next)
    }
    pub fn set_window_size(
        &mut self,
        width: NonZeroU32,
        height: NonZeroU32,
    ) -> Result<(), ControllerError> {
        let mut next = self.settings()?.clone();
        if next.window_width != width || next.window_height != height {
            next.window_width = width;
            next.window_height = height;
            self.persist(next)?;
        }
        Ok(())
    }
    pub fn needs_close_confirmation(&self) -> bool {
        self.active.is_some() || self.session.as_ref().is_some_and(KifuSession::is_dirty)
    }
    fn idle(&self) -> Result<(), ControllerError> {
        self.settings()?;
        if self.active.is_some() {
            return Err(ControllerError::MatchActive);
        }
        Ok(())
    }
    fn confirm_abort(&self, confirmed: bool) -> Result<(), ControllerError> {
        self.settings()?;
        if self.active.is_some() && !confirmed {
            return Err(ControllerError::ConfirmAbortRequired);
        }
        Ok(())
    }
    fn discard(&self, confirmed: bool) -> Result<(), ControllerError> {
        self.idle()?;
        if self.session()?.is_dirty() && !confirmed {
            return Err(ControllerError::ConfirmDiscardDirtyRequired);
        }
        Ok(())
    }
    pub fn set_rules(
        &mut self,
        rules_input: &str,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.idle()?;
        let rules = rules(rules_input)?;
        let session = self.session()?;
        if rules != session.rules() {
            let kifu = session.kifu();
            let occupied = session.is_dirty()
                || kifu.node_count() > 1
                || session.path().is_some()
                || kifu.metadata().is_some()
                || !kifu.bookmarks().is_empty()
                || !kifu.mate_records().is_empty();
            if occupied && !confirm_discard_dirty {
                return Err(ControllerError::ConfirmDiscardDirtyRequired);
            }
            let mut next = self.settings()?.clone();
            next.rules = rules.into();
            self.persist(next)?;
            self.session = Some(KifuSession::new_initial(rules));
            self.diagram = DiagramKind::StandardGame;
            self.summary = MatchSummaryDto::default();
        }
        self.snapshot()
    }
    fn active_line(&self) -> Result<Vec<usize>, ControllerError> {
        Ok(self.session()?.active_line_nodes())
    }
    pub fn snapshot(&self) -> Result<SessionSnapshotDto, ControllerError> {
        self.snapshot_at(self.active.as_ref().map_or(0, |m| m.started_at_ms))
    }
    pub fn snapshot_at(&self, now_ms: u64) -> Result<SessionSnapshotDto, ControllerError> {
        let session = self.session()?;
        let path = self.active_line()?;
        let displayed_ply = session.active_path_nodes().len() - 1;
        let start = parse_extended_sfen(session.kifu().start_sfen(), session.rules().moves)
            .map_err(KifuError::InvalidSfen)?;
        let start_number = start.next_move_number();
        let mut replay = minase_core::Game::from_position(
            session.rules(),
            start
                .restore_position()
                .map_err(KifuError::RestorePosition)?,
        );
        let mut entries = Vec::new();
        for (ply, &node) in path.iter().enumerate().skip(1) {
            let mover = replay.position().side_to_move();
            let view = session
                .kifu()
                .node(node)
                .ok_or(KifuError::NodeOutOfRange(node))?;
            let text = view.usi.ok_or(KifuError::Node(node))?;
            let mv = usi::parse(replay.position(), &text).map_err(KifuError::InvalidMove)?;
            replay.play(mv).map_err(KifuError::Game)?;
            let position = replay.position();
            let setup = SetupPosition::new(
                position.clone(),
                position.lion_capture_square(),
                start_number + replay.ply_count(),
            )
            .map_err(KifuError::InvalidSfen)?;
            entries.push(ActiveEntryDto {
                node,
                ply,
                usi: text,
                board_sfen: to_extended_sfen(&setup),
                eval_for_graph: view
                    .evaluations
                    .iter()
                    .rev()
                    .find(|e| e.multipv == MultiPvCount::MIN)
                    .map(|e| format_evaluation_for_mover_series(e, mover)),
                comment: view.comment,
            });
        }
        let branches_at_current = session
            .children_of(session.current_node())?
            .into_iter()
            .enumerate()
            .map(|(i, (node, usi))| BranchChoiceDto {
                node,
                usi,
                is_selected: path.get(displayed_ply + 1) == Some(&node),
                is_main_line: i == 0,
            })
            .collect();
        let turn = session.game().position().side_to_move();
        let (clock, search_black, search_white) = match &self.active {
            Some(m) => (
                Some(ClockSnapshotDto {
                    black_ms: m.clocks[0].remaining_ms(Color::Black),
                    white_ms: m.clocks[1].remaining_ms(Color::White),
                    byoyomi_ms: m.clocks[turn.index()].setting().byoyomi_ms(),
                    active_side: Some(side(turn)),
                    pondering: m.ponder.is_some(),
                    black_display_ms: m.display_time(Color::Black, turn, now_ms),
                    white_display_ms: m.display_time(Color::White, turn, now_ms),
                    black_fixed: m.clocks[0].setting().byoyomi_ms().is_none(),
                    white_fixed: m.clocks[1].setting().byoyomi_ms().is_none(),
                }),
                m.display[0].clone(),
                m.display[1].clone(),
            ),
            None => (
                None,
                SearchDisplayDto::default(),
                SearchDisplayDto::default(),
            ),
        };
        let revision = self.revision.get() + 1;
        self.revision.set(revision);
        let mut summary = self.summary.clone();
        if self.mode == WorkspaceMode::FreePlay {
            summary = MatchSummaryDto::default();
            if let Some(result) = session.game().result() {
                let (winner, termination) = game_outcome(result);
                summarize(&mut summary, winner, termination);
            }
        }
        Ok(SessionSnapshotDto {
            revision,
            mode: self.mode,
            diagram_kind: match self.diagram {
                DiagramKind::StandardGame => "standard_game",
                DiagramKind::MateProblem => "mate_problem",
            }
            .into(),
            rules: session.rules().to_string(),
            initial_sfen: session.kifu().start_sfen().into(),
            current_sfen: board_sfen(session)?,
            usi_position: session.to_usi_position_command(),
            current_node: session.current_node(),
            displayed_ply,
            is_live: displayed_ply == entries.len(),
            side_to_move: side(turn),
            legal_moves: session
                .game()
                .legal_moves()
                .into_iter()
                .map(|mv| usi::text_generated(session.game().position(), mv))
                .collect(),
            entries,
            branches_at_current,
            is_dirty: session.is_dirty(),
            file_path: session.path().map(|p| p.display().to_string()),
            search_black,
            search_white,
            clock,
            match_summary: summary,
        })
    }
    pub fn query_destinations(
        &self,
        board: &str,
        square: &str,
    ) -> Result<Vec<String>, ControllerError> {
        let rules = self.session()?.rules();
        let setup = parse_extended_sfen(board, rules.moves).map_err(KifuError::InvalidSfen)?;
        let pos = setup
            .restore_position()
            .map_err(KifuError::RestorePosition)?;
        let session = self.session()?;
        let legal_moves = if &pos == session.game().position() {
            session.game().legal_moves()
        } else {
            minase_core::Game::from_position(rules, pos).legal_moves()
        };
        let origin = (0..12)
            .flat_map(|r| (0..12).map(move |f| format!("{}{}", f + 1, char::from(b'a' + r))))
            .any(|s| s == square);
        if !origin {
            return Err(ControllerError::InvalidSquare(square.into()));
        }
        let mut dests: Vec<_> = legal_moves
            .into_iter()
            .filter(|mv| square_to_text(mv.from) == square)
            .map(|mv| square_to_text(mv.mid.unwrap_or(mv.to)))
            .collect();
        dests.sort();
        dests.dedup();
        Ok(dests)
    }
    pub fn preview_position(
        &self,
        base_sfen: &str,
        moves: &[String],
        rules_input: &str,
    ) -> Result<PositionPreviewDto, ControllerError> {
        self.settings()?;
        let rules = rules(rules_input)?;
        let kind = match self.mode {
            WorkspaceMode::EditorStandard => DiagramKind::StandardGame,
            WorkspaceMode::EditorMate => DiagramKind::MateProblem,
            _ => self.diagram,
        };
        let mut session = KifuSession::from_usi_or_sfen(
            &format!("position sfen {base_sfen} moves {}", moves.join(" ")),
            rules,
            kind,
        )?;
        let mut boards = Vec::new();
        let mut canonical_moves = Vec::new();
        for node in session.active_path_nodes().into_iter().skip(1) {
            session.select_node(node)?;
            boards.push(board_sfen(&session)?);
            canonical_moves.push(
                session
                    .kifu()
                    .node(node)
                    .and_then(|n| n.usi)
                    .ok_or(KifuError::Node(node))?,
            );
        }
        Ok(PositionPreviewDto {
            sfen: board_sfen(&session)?,
            boards,
            canonical_moves,
        })
    }
    pub fn apply_editor_position(
        &mut self,
        input: &str,
        kind: DiagramKind,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.import_sfen_or_usi(input, kind, confirm_discard_dirty)?;
        self.session_mut()?.mark_dirty();
        if kind == DiagramKind::StandardGame {
            self.mode = WorkspaceMode::FreePlay;
        }
        self.snapshot()
    }
    pub fn import_sfen_or_usi(
        &mut self,
        input: &str,
        kind: DiagramKind,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.discard(confirm_discard_dirty)?;
        self.session = Some(KifuSession::from_usi_or_sfen(
            input,
            self.session()?.rules(),
            kind,
        )?);
        self.diagram = kind;
        self.summary = MatchSummaryDto::default();
        self.snapshot()
    }
    pub fn export_current_sfen(&self) -> Result<String, ControllerError> {
        Ok(board_sfen(self.session()?)?)
    }
    pub fn export_usi_position(&self) -> Result<String, ControllerError> {
        Ok(self.session()?.to_usi_position_command())
    }
    pub fn new_kifu(
        &mut self,
        rules_input: Option<&str>,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.discard(confirm_discard_dirty)?;
        let rules = match rules_input {
            Some(input) => rules(input)?,
            None => self.settings()?.rules.get(),
        };
        self.session = Some(KifuSession::new_initial(rules));
        self.diagram = DiagramKind::StandardGame;
        self.summary = MatchSummaryDto::default();
        self.snapshot()
    }
    pub fn open_kifu(
        &mut self,
        path: &Path,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.discard(confirm_discard_dirty)?;
        let session = KifuSession::from_kifu(Kifu::load_file(path)?, Some(path.to_owned()))?;
        self.diagram = if session.validate_for_mode(DiagramKind::StandardGame).is_ok() {
            DiagramKind::StandardGame
        } else {
            session.validate_for_mode(DiagramKind::MateProblem)?;
            DiagramKind::MateProblem
        };
        self.session = Some(session);
        self.summary = MatchSummaryDto::default();
        self.snapshot()
    }
    pub fn save_kifu(
        &mut self,
        path: Option<&Path>,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        let path = path
            .or(self.session()?.path())
            .ok_or(ControllerError::MissingFilePath)?
            .to_owned();
        self.session_mut()?.save_to(&path)?;
        self.snapshot()
    }
    pub fn switch_mode(
        &mut self,
        target: WorkspaceMode,
        confirm_abort_match: bool,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.confirm_abort(confirm_abort_match)?;
        if matches!(
            target,
            WorkspaceMode::HumanVsAi
                | WorkspaceMode::AiVsAi
                | WorkspaceMode::FreePlay
                | WorkspaceMode::Analysis
        ) && self.diagram == DiagramKind::MateProblem
        {
            self.session()?
                .validate_for_mode(DiagramKind::StandardGame)?;
            self.diagram = DiagramKind::StandardGame;
        }
        let directives = self.end_match(None, RecordedTermination::Aborted)?;
        self.mode = target;
        Ok((self.snapshot()?, directives))
    }
    pub fn navigate(
        &mut self,
        action: NavigationAction,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.idle()?;
        let path = self.active_line()?;
        let session = self.session_mut()?;
        match action {
            NavigationAction::SelectNode(node) => session.select_node(node)?,
            NavigationAction::SelectPly(ply) => {
                session.select_node(*path.get(ply).ok_or(KifuError::NodeOutOfRange(ply))?)?
            }
            NavigationAction::StepBack => {
                session.step_back();
            }
            NavigationAction::StepForward => {
                session.step_forward_main();
            }
            NavigationAction::Root => session.go_to_root(),
            NavigationAction::MainEnd => session.go_to_main_end(),
            NavigationAction::Live => {
                session.select_node(*path.last().ok_or(KifuError::EmptyNodes)?)?
            }
        }
        self.snapshot()
    }
    pub fn start_human_vs_ai(
        &mut self,
        from_current_position: bool,
        now_ms: u64,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.start_match(true, from_current_position, now_ms)
    }
    pub fn start_ai_vs_ai(
        &mut self,
        from_current_position: bool,
        now_ms: u64,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.start_match(false, from_current_position, now_ms)
    }
    fn start_match(
        &mut self,
        human: bool,
        from_current: bool,
        now_ms: u64,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.idle()?;
        if from_current || self.diagram == DiagramKind::MateProblem {
            self.session()?
                .validate_for_mode(DiagramKind::StandardGame)?;
        }
        let settings = self.settings()?.clone();
        if !from_current {
            self.discard(false)?;
            self.session = Some(KifuSession::new_initial(self.session()?.rules()));
        }
        if self.session()?.game().result().is_some() {
            return Err(KifuError::Terminal.into());
        }
        let human_side = human.then_some(match settings.human_vs_ai.human_side {
            PlayerSideSelection::Black => Color::Black,
            PlayerSideSelection::White => Color::White,
        });
        let limits = if human {
            [settings.human_vs_ai.time_limit; 2]
        } else {
            [
                settings.ai_vs_ai.black.time_limit,
                settings.ai_vs_ai.white.time_limit,
            ]
        };
        let mut active = ActiveMatch {
            human: human_side,
            started_at_ms: now_ms,
            generations: [0; 2],
            clocks: limits.map(|l| GameClock::new(clock_setting(l))),
            ponder: None,
            info: [None, None],
            display: Default::default(),
        };
        let turn = self.session()?.game().position().side_to_move();
        active.clocks[turn.index()].start_turn(turn, now_ms)?;
        let rules = self.session()?.rules();
        let mut directives = if human {
            vec![EngineDirective::EnsureSession {
                slot: SeatSlot::Primary,
                threads: settings.human_vs_ai.engine_threads,
                hash_mib: settings.human_vs_ai.usi_hash_mib,
                rules,
            }]
        } else {
            [
                (SeatSlot::Black, settings.ai_vs_ai.black),
                (SeatSlot::White, settings.ai_vs_ai.white),
            ]
            .into_iter()
            .map(|(slot, s)| EngineDirective::EnsureSession {
                slot,
                threads: s.threads,
                hash_mib: s.usi_hash_mib,
                rules,
            })
            .collect()
        };
        self.mode = if human {
            WorkspaceMode::HumanVsAi
        } else {
            WorkspaceMode::AiVsAi
        };
        self.diagram = DiagramKind::StandardGame;
        self.summary = MatchSummaryDto {
            active: true,
            kind: Some(if human { "human_vs_ai" } else { "ai_vs_ai" }.into()),
            human_side: human_side.map(side),
            ..Default::default()
        };
        self.active = Some(active);
        if human_side != Some(turn) {
            directives.push(self.search(turn, None)?);
        }
        Ok((self.snapshot()?, directives))
    }
    fn search(
        &mut self,
        turn: Color,
        ponder: Option<String>,
    ) -> Result<EngineDirective, ControllerError> {
        let session = self.session()?;
        let active = self
            .active
            .as_ref()
            .ok_or(ControllerError::NotInActiveMatch)?;
        let settings = self.settings()?;
        let multipv = if active.human.is_some() {
            settings.human_vs_ai.multipv
        } else if turn == Color::Black {
            settings.ai_vs_ai.black.multipv
        } else {
            settings.ai_vs_ai.white.multipv
        };
        let mut moves: Vec<_> = session
            .active_path_nodes()
            .into_iter()
            .skip(1)
            .map(|n| {
                session
                    .kifu()
                    .node(n)
                    .and_then(|n| n.usi)
                    .ok_or(KifuError::Node(n))
            })
            .collect::<Result<_, _>>()?;
        let pondering = ponder.is_some();
        moves.extend(ponder);
        let position = UsiPositionSpec::sfen(session.kifu().start_sfen(), moves);
        let limits = match active.clocks[turn.index()].go_limits() {
            GoLimits::Byoyomi { byoyomi_ms, .. } => GoLimits::Byoyomi {
                btime_ms: active.clocks[0].remaining_ms(Color::Black),
                wtime_ms: active.clocks[1].remaining_ms(Color::White),
                byoyomi_ms,
            },
            limits => limits,
        };
        let rules = session.rules();
        let request = if pondering {
            SearchRequest::Ponder {
                rules,
                position,
                limits,
                multipv,
            }
        } else {
            SearchRequest::GameMove {
                rules,
                position,
                limits,
                multipv,
            }
        };
        let slot = active.slot(turn);
        let active = self
            .active
            .as_mut()
            .ok_or(ControllerError::NotInActiveMatch)?;
        active.generations[turn.index()] += 1;
        Ok(EngineDirective::Search { slot, request })
    }
    fn end_match(
        &mut self,
        winner: Option<Color>,
        termination: RecordedTermination,
    ) -> Result<Vec<EngineDirective>, ControllerError> {
        let Some(active) = self.active.take() else {
            return Ok(vec![]);
        };
        let result = summarize(&mut self.summary, winner, termination);
        let session = self.session_mut()?;
        let mut metadata = session.kifu().metadata().cloned().unwrap_or_default();
        metadata.result = result;
        metadata.termination = Some(termination);
        session.set_metadata(Some(metadata));
        Ok(active
            .slots()
            .into_iter()
            .flat_map(|slot| {
                [
                    EngineDirective::Stop { slot },
                    EngineDirective::Gameover { slot },
                    EngineDirective::ShutdownSlot { slot },
                ]
            })
            .collect())
    }
    pub fn abort_match(
        &mut self,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.settings()?;
        let directives = self.end_match(None, RecordedTermination::Aborted)?;
        Ok((self.snapshot()?, directives))
    }
    pub fn resign_human(
        &mut self,
    ) -> Result<(SessionSnapshotDto, MoveSoundKind, Vec<EngineDirective>), ControllerError> {
        self.settings()?;
        let human = self
            .active
            .as_ref()
            .and_then(|m| m.human)
            .ok_or(ControllerError::NotInActiveMatch)?;
        let directives = self.end_match(Some(human.opposite()), RecordedTermination::Resign)?;
        Ok((self.snapshot()?, MoveSoundKind::GameEnd, directives))
    }
    fn terminal(&mut self) -> Result<Option<Vec<EngineDirective>>, ControllerError> {
        let Some(result) = self.session()?.game().result() else {
            return Ok(None);
        };
        let (winner, termination) = game_outcome(result);
        Ok(Some(self.end_match(winner, termination)?))
    }
    pub fn play_move(
        &mut self,
        usi_move: &str,
        now_ms: u64,
    ) -> Result<(SessionSnapshotDto, MoveSoundKind, Vec<EngineDirective>), ControllerError> {
        let turn = self.session()?.game().position().side_to_move();
        if self.active.as_ref().is_some_and(|m| m.human != Some(turn)) {
            return Err(ControllerError::WrongTurn);
        }
        self.apply_move(usi_move, now_ms, None)
    }
    fn apply_move(
        &mut self,
        usi_move: &str,
        now_ms: u64,
        evaluation: Option<Evaluation>,
    ) -> Result<(SessionSnapshotDto, MoveSoundKind, Vec<EngineDirective>), ControllerError> {
        if let Some(outcome) = self.on_clock_tick(now_ms)? {
            return Ok(outcome);
        }
        let turn = self.session()?.game().position().side_to_move();
        let node = self.session_mut()?.play_usi_move(usi_move, None)?;
        if let Some(eval) = evaluation {
            self.session_mut()?.record_evaluation(node, eval)?;
        }
        if let Some(active) = self.active.as_mut() {
            let outcome = active.clocks[turn.index()].complete_turn(now_ms)?;
            if let TurnClockOutcome::TimeForfeit { loser, .. } = outcome {
                let directives =
                    self.end_match(Some(loser.opposite()), RecordedTermination::TimeForfeit)?;
                return Ok((self.snapshot()?, MoveSoundKind::GameEnd, directives));
            }
        }
        if let Some(directives) = self.terminal()? {
            return Ok((self.snapshot()?, MoveSoundKind::GameEnd, directives));
        }
        let next = turn.opposite();
        let mut directives = vec![];
        if let Some(active) = self.active.as_mut() {
            active.started_at_ms = now_ms;
            let clock = &mut active.clocks[next.index()];
            let hit = active.ponder.take().is_some_and(|mv| mv == usi_move);
            if hit {
                clock.ponder_hit(now_ms)?;
                directives.push(EngineDirective::PonderHit {
                    slot: active.slot(next),
                });
            } else {
                if clock.is_pondering() {
                    clock.cancel_ponder()?;
                }
                clock.start_turn(next, now_ms)?;
                if active.human != Some(next) {
                    active.info[next.index()] = None;
                    active.display[next.index()] = Default::default();
                    directives.push(self.search(next, None)?);
                }
            }
        }
        Ok((
            self.snapshot()?,
            if usi_move.ends_with('+') {
                MoveSoundKind::Promote
            } else {
                MoveSoundKind::Move
            },
            directives,
        ))
    }
    pub fn reset_active_turn_start(&mut self, now_ms: u64) -> Result<(), ControllerError> {
        let turn = self.session()?.game().position().side_to_move();
        if let Some(active) = &mut self.active {
            let clock = &mut active.clocks[turn.index()];
            clock.complete_turn(active.started_at_ms)?;
            clock.start_turn(turn, now_ms)?;
            active.started_at_ms = now_ms;
        }
        Ok(())
    }
    pub fn on_clock_tick(&mut self, now_ms: u64) -> Result<ClockTickOutcome, ControllerError> {
        let turn = self.session()?.game().position().side_to_move();
        if let Some(active) = &self.active
            && let Some(loser) = active.clocks[turn.index()].check_timeout(now_ms)?
        {
            let directives =
                self.end_match(Some(loser.opposite()), RecordedTermination::TimeForfeit)?;
            return Ok(Some((self.snapshot()?, MoveSoundKind::GameEnd, directives)));
        }
        Ok(None)
    }
    pub fn on_engine_event(
        &mut self,
        slot: SeatSlot,
        event: UsiEvent,
        now_ms: u64,
    ) -> Result<EngineEventOutcome, ControllerError> {
        self.process_engine_event(slot, event, now_ms, true)
    }
    pub(crate) fn process_engine_event(
        &mut self,
        slot: SeatSlot,
        event: UsiEvent,
        now_ms: u64,
        snapshot_info: bool,
    ) -> Result<EngineEventOutcome, ControllerError> {
        let turn = self.session()?.game().position().side_to_move();
        let Some(active) = self.active.as_mut() else {
            return Ok((None, None, vec![]));
        };
        let mover = if active.ponder.is_some() {
            turn.opposite()
        } else {
            turn
        };
        if active.slot(mover) != slot || active.human == Some(mover) {
            return Ok((None, None, vec![]));
        }
        match event {
            UsiEvent::SearchInfo { generation, info }
                if generation == active.generations[mover.index()] =>
            {
                let display = &mut active.display[mover.index()];
                let rank = info.multipv.unwrap_or(MultiPvCount::MIN);
                let score = info.score.map(|s| score_text(s, false));
                if rank == MultiPvCount::MIN {
                    display.depth = info.depth;
                    display.score = score.clone();
                    display.nodes = info.nodes;
                    display.nps = info.nps;
                    if info.score.is_some() {
                        active.info[mover.index()] = Some(info.clone());
                    }
                }
                let variation = VariationDto {
                    rank: rank.into(),
                    score,
                    pv: info.pv.join(" "),
                };
                display.variations.retain(|v| v.rank != variation.rank);
                display.variations.push(variation);
                display.variations.sort_by_key(|v| v.rank);
                Ok((
                    if snapshot_info {
                        Some(self.snapshot_at(now_ms)?)
                    } else {
                        None
                    },
                    None,
                    vec![],
                ))
            }
            UsiEvent::GameBestMove {
                generation,
                bestmove,
                ponder,
            } if active.human != Some(turn) && generation == active.generations[mover.index()] => {
                let evaluation = active.info[turn.index()].take().and_then(|info| {
                    let (score, bound) = normalize_score_to_black(info.score?, info.bound, turn);
                    Some(Evaluation {
                        score,
                        bound,
                        perspective: Perspective::Black,
                        depth: info.depth?,
                        nodes: info.nodes?,
                        multipv: info.multipv.unwrap_or(MultiPvCount::MIN),
                        pv: info.pv,
                        engine: "minase".into(),
                        net_sha256: None,
                    })
                });
                let (_, sound, mut directives) = self.apply_move(&bestmove, now_ms, evaluation)?;
                if self.active.as_ref().is_some_and(|m| m.human.is_some())
                    && self.settings()?.human_vs_ai.ponder
                    && let Some(predicted) = ponder
                {
                    let session = self.session()?;
                    let mut game = session.game().clone();
                    if let Ok(mv) = usi::parse(game.position(), &predicted)
                        && game.play(mv).is_ok()
                        && game.result().is_none()
                    {
                        let active = self
                            .active
                            .as_mut()
                            .ok_or(ControllerError::NotInActiveMatch)?;
                        active.clocks[turn.index()].start_ponder(turn)?;
                        active.ponder = Some(predicted.clone());
                        active.info[turn.index()] = None;
                        directives.push(self.search(turn, Some(predicted))?);
                    }
                }
                Ok((Some(self.snapshot()?), Some(sound), directives))
            }
            UsiEvent::GameResign { generation }
                if active.human != Some(turn)
                    && generation == active.generations[mover.index()] =>
            {
                let directives =
                    self.end_match(Some(turn.opposite()), RecordedTermination::Resign)?;
                Ok((
                    Some(self.snapshot()?),
                    Some(MoveSoundKind::GameEnd),
                    directives,
                ))
            }
            _ => Ok((None, None, vec![])),
        }
    }
}

fn summarize(
    summary: &mut MatchSummaryDto,
    winner: Option<Color>,
    termination: RecordedTermination,
) -> Option<RecordedOutcome> {
    let result = winner
        .map(|c| {
            if c == Color::Black {
                RecordedOutcome::BlackWin
            } else {
                RecordedOutcome::WhiteWin
            }
        })
        .or_else(|| (termination != RecordedTermination::Aborted).then_some(RecordedOutcome::Draw));
    summary.active = false;
    summary.winner = winner.map(side);
    summary.result = result.map(|r| {
        match r {
            RecordedOutcome::BlackWin => "black_win",
            RecordedOutcome::WhiteWin => "white_win",
            RecordedOutcome::Draw => "draw",
        }
        .into()
    });
    summary.termination = Some(
        match termination {
            RecordedTermination::Checkmate => "checkmate",
            RecordedTermination::RoyalCapture => "royal_capture",
            RecordedTermination::Exhaustion => "exhaustion",
            RecordedTermination::BareKing => "bare_king",
            RecordedTermination::RepetitionDraw => "repetition_draw",
            RecordedTermination::PerpetualAttackLoss => "perpetual_attack_loss",
            RecordedTermination::Resign => "resign",
            RecordedTermination::TimeForfeit => "time_forfeit",
            RecordedTermination::MaxPlies => "max_plies",
            RecordedTermination::Aborted => "aborted",
        }
        .into(),
    );
    result
}
fn game_outcome(result: GameResult) -> (Option<Color>, RecordedTermination) {
    match result {
        GameResult::Win { winner, reason } => (
            Some(winner),
            match reason {
                WinReason::RoyalCapture => RecordedTermination::RoyalCapture,
                WinReason::Repetition => RecordedTermination::PerpetualAttackLoss,
                WinReason::PieceExhaustion => RecordedTermination::Exhaustion,
                WinReason::BareKing => RecordedTermination::BareKing,
                WinReason::Mate | WinReason::Stalemate => RecordedTermination::Checkmate,
                WinReason::Resignation => RecordedTermination::Resign,
            },
        ),
        GameResult::Draw { reason } => (
            None,
            match reason {
                DrawReason::Repetition | DrawReason::Agreement => {
                    RecordedTermination::RepetitionDraw
                }
                DrawReason::PieceExhaustion => RecordedTermination::Exhaustion,
                DrawReason::BareKing => RecordedTermination::BareKing,
            },
        ),
    }
}
