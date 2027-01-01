//! Single-window desktop session controller and engine event adjudication.
//!
//! `HumanVsAi`, `AiVsAi`, `FreePlay`, `Analysis`, `Mate`, `EditorStandard`, and
//! `EditorMate` share one Rust-owned `KifuSession` containing the game tree,
//! selected position, file path, and dirty state. Standard game, free-play,
//! analysis, and standard editor diagrams require royals on both sides. Mate
//! search and mate editing allow diagrams with one or two defending royals even
//! if the attacker has no royal. Entering a standard play or analysis mode from
//! a mate diagram requires standard-game validation.
//!
//! Transitions that abort an active game or discard unsaved edits require user
//! confirmation. Language changes persist the setting, abort a game with
//! confirmation if needed, and stop workspace searches. The in-memory session
//! and its dirty state survive the subsequent WebView reload. The frontend
//! obtains its state from the controller's snapshot. Recorded engine evaluations
//! are normalized from the side-to-move perspective to Black's, reversing the
//! score sign and bound direction for White to move.

use std::cell::Cell;
use std::collections::HashMap;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};

use minase_core::{Color, Rules};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::clock::{ClockError, ClockSetting, GameClock, GoLimits, TurnClockOutcome};
use crate::kifu::{
    DiagramKind, Evaluation, Kifu, KifuError, KifuSession, MateCheck, MateGoal, MateShortest,
    MateSign, Perspective, RecordedOutcome, RecordedTermination, Score, normalize_score_to_black,
    validate_mate_summary,
};
use crate::persistence::{
    self, MultiPvCount, PersistedTimeLimit, PlayerSideSelection, SettingsLoadOutcome,
};
use crate::persistence::{
    DesktopSettings, EngineHashMib, EngineThreads, Language, PersistenceError,
};
use crate::usi::{
    MateCheckmateOutcome, MateLineStatus, MateNotesStatus, MateSearchSummary, MateSelectionKind,
    SearchRequest, UsiEvent, UsiPositionSpec, UsiSearchInfo,
};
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

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnalysisStatusDto {
    #[default]
    Inactive,
    Running {
        multipv: u32,
        target_ply: usize,
        side_to_move: String,
        played_move: Option<String>,
        search: SearchDisplayDto,
    },
    Terminal {
        reason: String,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MateSearchOptionsDto {
    pub goal: MateGoal,
    pub check: MateCheck,
    pub cook_extra_plies: u8,
    pub limit_ms: Option<std::num::NonZeroU64>,
}

impl Default for MateSearchOptionsDto {
    fn default() -> Self {
        Self {
            goal: MateGoal::Examine,
            check: MateCheck::AllRoyals,
            cook_extra_plies: 0,
            limit_ms: std::num::NonZeroU64::new(10_000),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MateNoteTrackDto {
    pub index: usize,
    pub ply: u32,
    pub alternative: String,
    pub continuation: Vec<String>,
    pub kind: String,
    pub detail: serde_json::Value,
    pub moves: Vec<String>,
    pub boards: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MateFinishedDto {
    pub options: MateSearchOptionsDto,
    pub outcome: String,
    pub principal_moves: Vec<String>,
    pub principal_boards: Vec<String>,
    pub shortest_exact: Option<u32>,
    pub shortest_upper_bound: Option<u32>,
    pub shortest_line: Option<String>,
    pub shortest_reason: Option<String>,
    pub notes_status: Option<String>,
    pub notes_selection: Option<String>,
    pub notes_reason: Option<String>,
    pub notes: Vec<MateNoteTrackDto>,
    pub stats_line: Option<String>,
    pub tt_released: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MateStatusDto {
    Idle {
        options: MateSearchOptionsDto,
        tt_released: bool,
    },
    Running {
        options: MateSearchOptionsDto,
        visits: Option<u64>,
        nps: Option<u64>,
        time_ms: Option<u64>,
        tt_released: bool,
    },
    Finished(Box<MateFinishedDto>),
}

impl Default for MateStatusDto {
    fn default() -> Self {
        Self::Idle {
            options: MateSearchOptionsDto::default(),
            tt_released: false,
        }
    }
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
    pub analysis: AnalysisStatusDto,
    pub mate: MateStatusDto,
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
    InvalidRules(#[source] minase_core::RuleSetParseError),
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
    #[error("search generation exhausted")]
    GenerationExhausted,
    #[error("invalid square: {0}")]
    InvalidSquare(String),
    #[error("board moves cannot be played directly in mate search mode")]
    MateModeMoveUnsupported,
    #[error("board moves cannot be played directly in this workspace mode")]
    ModeMoveUnsupported,
}

fn score_text(score: Score, flip: bool) -> String {
    match score {
        Score::Cp { value } => format!("cp {}", if flip { -value.get() } else { value.get() }),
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
    input.parse().map_err(ControllerError::InvalidRules)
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
    last_display: [SearchDisplayDto; 2],
    summary: MatchSummaryDto,
    revision: Cell<u64>,
    slot_generation: [u64; 3],
    slot_settings: [Option<(EngineThreads, EngineHashMib)>; 3],
    analysis_multipv: MultiPvCount,
    analysis_evals: HashMap<usize, String>,
    analysis: AnalysisStatusDto,
    mate: MateStatusDto,
    mate_problem: Option<(String, Rules)>,
    needs_gameover_on_primary: bool,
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
            last_display: Default::default(),
            summary: MatchSummaryDto::default(),
            revision: Cell::new(0),
            slot_generation: [0; 3],
            slot_settings: [None; 3],
            analysis_multipv: MultiPvCount::new(3).expect("valid default MultiPV"),
            analysis_evals: HashMap::new(),
            analysis: AnalysisStatusDto::Inactive,
            mate: MateStatusDto::default(),
            mate_problem: None,
            needs_gameover_on_primary: false,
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
        let mut directives = self.end_match(None, RecordedTermination::Aborted)?;
        self.stop_workspace_search(&mut directives);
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
    pub(crate) fn has_active_match(&self) -> bool {
        self.active.is_some()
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
            self.analysis_evals.clear();
            self.diagram = DiagramKind::StandardGame;
            self.summary = MatchSummaryDto::default();
        }
        self.last_display = Default::default();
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
            let saved_eval = || {
                view.evaluations
                    .iter()
                    .rev()
                    .find(|e| e.multipv == MultiPvCount::MIN)
                    .map(|e| format_evaluation_for_mover_series(e, mover))
            };
            let analysis_eval = || self.analysis_evals.get(&node).cloned();
            let eval_for_graph = if self.mode == WorkspaceMode::Analysis {
                analysis_eval().or_else(saved_eval)
            } else {
                saved_eval().or_else(analysis_eval)
            };
            entries.push(ActiveEntryDto {
                node,
                ply,
                usi: text,
                board_sfen: to_extended_sfen(&setup),
                eval_for_graph,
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
                self.last_display[0].clone(),
                self.last_display[1].clone(),
            ),
        };
        let revision = self.revision.get() + 1;
        self.revision.set(revision);
        let mut summary = self.summary.clone();
        if matches!(self.mode, WorkspaceMode::FreePlay | WorkspaceMode::Analysis) {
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
            analysis: self.analysis.clone(),
            mate: self.mate.clone(),
        })
    }

    fn ensure_session(
        &mut self,
        slot: SeatSlot,
        threads: EngineThreads,
        hash_mib: EngineHashMib,
        rules: Rules,
        directives: &mut Vec<EngineDirective>,
    ) {
        let index = slot as usize;
        let config = (threads, hash_mib);
        if self.slot_settings[index].is_some_and(|old| old != config) {
            directives.push(EngineDirective::ShutdownSlot { slot });
            self.slot_generation[index] = 0;
        }
        self.slot_settings[index] = Some(config);
        directives.push(EngineDirective::EnsureSession {
            slot,
            threads,
            hash_mib,
            rules,
        });
    }

    fn ensure_primary(
        &mut self,
        directives: &mut Vec<EngineDirective>,
    ) -> Result<(), ControllerError> {
        let settings = &self.settings()?.human_vs_ai;
        self.ensure_session(
            SeatSlot::Primary,
            settings.engine_threads,
            settings.usi_hash_mib,
            self.session()?.rules(),
            directives,
        );
        if self.needs_gameover_on_primary {
            directives.push(EngineDirective::Gameover {
                slot: SeatSlot::Primary,
            });
            self.needs_gameover_on_primary = false;
        }
        Ok(())
    }

    fn search_directive(
        &mut self,
        slot: SeatSlot,
        request: SearchRequest,
    ) -> Result<EngineDirective, ControllerError> {
        let generation = &mut self.slot_generation[slot as usize];
        *generation = generation
            .checked_add(1)
            .ok_or(ControllerError::GenerationExhausted)?;
        Ok(EngineDirective::Search { slot, request })
    }

    fn reset_mate(&mut self, tt_released: bool) {
        let options = match &self.mate {
            MateStatusDto::Idle { options, .. } | MateStatusDto::Running { options, .. } => {
                *options
            }
            MateStatusDto::Finished(finished) => finished.options,
        };
        self.mate_problem = None;
        self.mate = MateStatusDto::Idle {
            options,
            tt_released,
        };
    }

    fn mate_tt_released(&self) -> bool {
        match &self.mate {
            MateStatusDto::Idle { tt_released, .. }
            | MateStatusDto::Running { tt_released, .. } => *tt_released,
            MateStatusDto::Finished(finished) => finished.tt_released,
        }
    }

    fn stop_workspace_search(&mut self, directives: &mut Vec<EngineDirective>) {
        if matches!(self.analysis, AnalysisStatusDto::Running { .. })
            || matches!(self.mate, MateStatusDto::Running { .. })
        {
            directives.push(EngineDirective::Stop {
                slot: SeatSlot::Primary,
            });
        }
        self.analysis = AnalysisStatusDto::Inactive;
        self.reset_mate(self.mate_tt_released());
    }

    pub(crate) fn sessions_shutdown(&mut self) {
        self.slot_generation = [0; 3];
        self.slot_settings = [None; 3];
        self.analysis = AnalysisStatusDto::Inactive;
        self.reset_mate(false);
    }

    fn sync_analysis(
        &mut self,
        directives: &mut Vec<EngineDirective>,
    ) -> Result<(), ControllerError> {
        let session = self.session()?;
        if let Some(result) = session.game().result() {
            let (_, termination) = game_outcome(result);
            self.needs_gameover_on_primary = true;
            if matches!(self.analysis, AnalysisStatusDto::Running { .. }) {
                directives.push(EngineDirective::Stop {
                    slot: SeatSlot::Primary,
                });
            }
            self.analysis = AnalysisStatusDto::Terminal {
                reason: termination_text(termination).into(),
            };
            return Ok(());
        }
        let path = session.active_path_nodes();
        let target_ply = path.len() - 1;
        let moves = path
            .into_iter()
            .skip(1)
            .map(|node| {
                session
                    .kifu()
                    .node(node)
                    .and_then(|n| n.usi)
                    .ok_or(KifuError::Node(node))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let played_move = session
            .active_line_nodes()
            .get(target_ply + 1)
            .and_then(|&node| session.kifu().node(node))
            .and_then(|n| n.usi);
        let request = SearchRequest::Analysis {
            rules: session.rules(),
            position: UsiPositionSpec::sfen(session.kifu().start_sfen(), moves),
            multipv: self.analysis_multipv,
        };
        let side_to_move = side(session.game().position().side_to_move());
        self.ensure_primary(directives)?;
        directives.push(self.search_directive(SeatSlot::Primary, request)?);
        self.reset_mate(false);
        self.analysis = AnalysisStatusDto::Running {
            multipv: self.analysis_multipv.get(),
            target_ply,
            side_to_move,
            played_move,
            search: SearchDisplayDto::default(),
        };
        Ok(())
    }

    // Reconcile searches after successful position or settings replacement.
    pub fn refresh_workspace(
        &mut self,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        let mut directives = vec![];
        if self.mode == WorkspaceMode::Analysis {
            self.sync_analysis(&mut directives)?;
        } else {
            self.stop_workspace_search(&mut directives);
        }
        Ok((self.snapshot()?, directives))
    }

    pub fn refresh_after_settings_change(
        &mut self,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        let settings = &self.settings()?.human_vs_ai;
        let desired = (settings.engine_threads, settings.usi_hash_mib);
        let resources_changed = self.slot_settings[SeatSlot::Primary as usize] != Some(desired);
        let mut directives = vec![];
        match self.mode {
            WorkspaceMode::Analysis
                if resources_changed
                    || !matches!(
                        self.analysis,
                        AnalysisStatusDto::Running { .. } | AnalysisStatusDto::Terminal { .. }
                    ) =>
            {
                self.sync_analysis(&mut directives)?;
            }
            WorkspaceMode::Mate
                if resources_changed && matches!(self.mate, MateStatusDto::Running { .. }) =>
            {
                self.stop_workspace_search(&mut directives);
            }
            _ => {}
        }
        Ok((self.snapshot()?, directives))
    }

    pub fn navigate_with_directives(
        &mut self,
        action: NavigationAction,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        let before_node = self.session()?.current_node();
        let snapshot = self.navigate(action)?;
        let after_node = self.session()?.current_node();
        if after_node != before_node {
            self.refresh_workspace()
        } else {
            Ok((snapshot, vec![]))
        }
    }

    pub fn set_analysis_multipv(
        &mut self,
        multipv: MultiPvCount,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.idle()?;
        self.analysis_multipv = multipv;
        let mut directives = vec![];
        if self.mode == WorkspaceMode::Analysis {
            self.sync_analysis(&mut directives)?;
        }
        Ok((self.snapshot()?, directives))
    }

    pub fn start_mate_search(
        &mut self,
        options: MateSearchOptionsDto,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        self.idle()?;
        let session = self.session()?;
        session.validate_for_mode(DiagramKind::MateProblem)?;
        let problem_sfen = board_sfen(session)?;
        let rules = session.rules();
        let request = SearchRequest::Mate {
            rules,
            position: UsiPositionSpec::sfen(problem_sfen.clone(), vec![]),
            goal: options.goal,
            check: options.check,
            cook_extra_plies: options.cook_extra_plies,
            limit_ms: options.limit_ms,
        };
        let mut directives = vec![];
        self.stop_workspace_search(&mut directives);
        self.mode = WorkspaceMode::Mate;
        self.ensure_primary(&mut directives)?;
        directives.push(self.search_directive(SeatSlot::Primary, request)?);
        self.mate_problem = Some((problem_sfen, rules));
        self.mate = MateStatusDto::Running {
            options,
            visits: None,
            nps: None,
            time_ms: None,
            tt_released: true,
        };
        Ok((self.snapshot()?, directives))
    }

    pub fn stop_mate_search(
        &mut self,
    ) -> Result<(SessionSnapshotDto, Vec<EngineDirective>), ControllerError> {
        let directives = if matches!(self.mate, MateStatusDto::Running { .. }) {
            vec![EngineDirective::Stop {
                slot: SeatSlot::Primary,
            }]
        } else {
            vec![]
        };
        Ok((self.snapshot()?, directives))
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
        self.mode = match kind {
            DiagramKind::StandardGame => WorkspaceMode::FreePlay,
            DiagramKind::MateProblem => WorkspaceMode::Mate,
        };
        self.snapshot()
    }
    pub fn import_sfen_or_usi(
        &mut self,
        input: &str,
        kind: DiagramKind,
        confirm_discard_dirty: bool,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.discard(confirm_discard_dirty)?;
        let session = KifuSession::from_usi_or_sfen(input, self.session()?.rules(), kind)?;
        if self.mode == WorkspaceMode::Analysis && kind == DiagramKind::MateProblem {
            session.validate_for_mode(DiagramKind::StandardGame)?;
        }
        self.diagram = if kind == DiagramKind::MateProblem
            && session.validate_for_mode(DiagramKind::StandardGame).is_ok()
        {
            DiagramKind::StandardGame
        } else {
            kind
        };
        self.session = Some(session);
        self.session_mut()?.mark_dirty();
        self.analysis_evals.clear();
        self.last_display = Default::default();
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
        self.last_display = Default::default();
        self.analysis_evals.clear();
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
        session.validate_for_mode(DiagramKind::StandardGame)?;
        self.diagram = DiagramKind::StandardGame;
        self.session = Some(session);
        self.last_display = Default::default();
        self.analysis_evals.clear();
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
        let mut directives = self.end_match(None, RecordedTermination::Aborted)?;
        if self.mode != target {
            self.stop_workspace_search(&mut directives);
            self.last_display = Default::default();
        }
        self.mode = target;
        if target == WorkspaceMode::Analysis {
            self.sync_analysis(&mut directives)?;
        }
        Ok((self.snapshot()?, directives))
    }
    pub fn navigate(
        &mut self,
        action: NavigationAction,
    ) -> Result<SessionSnapshotDto, ControllerError> {
        self.idle()?;
        let was_terminal = self.session()?.game().result().is_some();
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
            NavigationAction::Live => {
                session.select_node(*path.last().ok_or(KifuError::EmptyNodes)?)?
            }
        }
        if was_terminal || session.game().result().is_some() {
            self.needs_gameover_on_primary = true;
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
            self.analysis_evals.clear();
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
            clocks: limits.map(|l| GameClock::new(clock_setting(l))),
            ponder: None,
            info: [None, None],
            display: Default::default(),
        };
        let turn = self.session()?.game().position().side_to_move();
        active.clocks[turn.index()].start_turn(turn, now_ms)?;
        let rules = self.session()?.rules();
        let mut directives = vec![];
        self.stop_workspace_search(&mut directives);
        if human {
            self.ensure_primary(&mut directives)?;
        } else {
            if self.slot_settings[SeatSlot::Primary as usize].is_some() {
                directives.push(EngineDirective::ShutdownSlot {
                    slot: SeatSlot::Primary,
                });
                self.slot_generation[SeatSlot::Primary as usize] = 0;
                self.slot_settings[SeatSlot::Primary as usize] = None;
                self.needs_gameover_on_primary = false;
                self.reset_mate(false);
            }
            for (slot, settings) in [
                (SeatSlot::Black, settings.ai_vs_ai.black),
                (SeatSlot::White, settings.ai_vs_ai.white),
            ] {
                self.ensure_session(
                    slot,
                    settings.threads,
                    settings.usi_hash_mib,
                    rules,
                    &mut directives,
                );
            }
        }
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
        self.last_display = Default::default();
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
        if slot == SeatSlot::Primary {
            self.reset_mate(false);
        }
        self.search_directive(slot, request)
    }
    fn end_match(
        &mut self,
        winner: Option<Color>,
        termination: RecordedTermination,
    ) -> Result<Vec<EngineDirective>, ControllerError> {
        let Some(active) = self.active.take() else {
            return Ok(vec![]);
        };
        self.last_display = active.display.clone();
        let result = summarize(&mut self.summary, winner, termination);
        let session = self.session_mut()?;
        let mut metadata = session.kifu().metadata().cloned().unwrap_or_default();
        metadata.result = result;
        metadata.termination = Some(termination);
        session.set_metadata(Some(metadata));
        self.needs_gameover_on_primary = true;
        for slot in active.slots() {
            self.slot_generation[slot as usize] = 0;
            self.slot_settings[slot as usize] = None;
        }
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
        if let Some(active) = &self.active {
            if self.mode != WorkspaceMode::HumanVsAi || active.human != Some(turn) {
                return Err(ControllerError::WrongTurn);
            }
        } else if !matches!(self.mode, WorkspaceMode::FreePlay | WorkspaceMode::Analysis) {
            return Err(if self.mode == WorkspaceMode::Mate {
                ControllerError::MateModeMoveUnsupported
            } else {
                ControllerError::ModeMoveUnsupported
            });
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
        } else {
            self.last_display = Default::default();
        }
        if self.mode == WorkspaceMode::Analysis {
            let mut directives = vec![];
            self.sync_analysis(&mut directives)?;
            let sound = if matches!(self.analysis, AnalysisStatusDto::Terminal { .. }) {
                MoveSoundKind::GameEnd
            } else if usi_move.ends_with('+') {
                MoveSoundKind::Promote
            } else {
                MoveSoundKind::Move
            };
            return Ok((self.snapshot()?, sound, directives));
        }
        if self.session()?.game().result().is_some() {
            self.needs_gameover_on_primary = true;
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
        let current_node = self.session()?.current_node();
        let active_generation = self.slot_generation[slot as usize];
        let Some(active) = self.active.as_mut() else {
            if slot != SeatSlot::Primary {
                return Ok((None, None, vec![]));
            }
            let updated = match event {
                UsiEvent::SearchInfo {
                    generation: g,
                    info,
                } if g == active_generation => match (&mut self.analysis, &mut self.mate) {
                    (AnalysisStatusDto::Running { search, .. }, _) => {
                        update_search_display(search, &info);
                        if self.mode == WorkspaceMode::Analysis
                            && current_node > 0
                            && info.multipv.unwrap_or(MultiPvCount::MIN) == MultiPvCount::MIN
                            && let Some(score) = info.score
                        {
                            self.analysis_evals
                                .insert(current_node, score_text(score, true));
                        }
                        true
                    }
                    (
                        _,
                        MateStatusDto::Running {
                            visits,
                            nps,
                            time_ms,
                            ..
                        },
                    ) => {
                        *visits = info.nodes;
                        *nps = info.nps;
                        *time_ms = info.time_ms;
                        true
                    }
                    _ => false,
                },
                UsiEvent::MateFinished {
                    generation: g,
                    summary,
                } if g == active_generation => {
                    if let MateStatusDto::Running { options, .. } = self.mate {
                        let (problem_sfen, rules) =
                            self.mate_problem.as_ref().ok_or(KifuError::MateResult)?;
                        self.mate = MateStatusDto::Finished(Box::new(finish_mate(
                            problem_sfen,
                            *rules,
                            options,
                            summary,
                        )?));
                        self.mate_problem = None;
                        return Ok((Some(self.snapshot()?), None, vec![]));
                    }
                    false
                }
                UsiEvent::SearchCancelled { generation: g }
                    if g == active_generation
                        && matches!(self.mate, MateStatusDto::Running { .. }) =>
                {
                    self.reset_mate(self.mate_tt_released());
                    return Ok((Some(self.snapshot()?), None, vec![]));
                }
                _ => false,
            };
            return Ok((
                if updated && snapshot_info {
                    Some(self.snapshot_at(now_ms)?)
                } else {
                    None
                },
                None,
                vec![],
            ));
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
            UsiEvent::SearchInfo { generation, info } if generation == active_generation => {
                update_search_display(&mut active.display[mover.index()], &info);
                if info.multipv.unwrap_or(MultiPvCount::MIN) == MultiPvCount::MIN
                    && info.score.is_some()
                {
                    active.info[mover.index()] = Some(info);
                }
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
            } if active.human != Some(turn) && generation == active_generation => {
                let evaluation = active.info[turn.index()].take().and_then(|info| {
                    let (score, bound) = normalize_score_to_black(info.score?, info.bound, turn);
                    Some(Evaluation {
                        score,
                        bound,
                        perspective: Perspective::Black,
                        depth: info.depth?,
                        nodes: info.nodes?,
                        multipv: info.multipv.unwrap_or(MultiPvCount::MIN),
                        pv: if info.pv.first().is_some_and(|first| first == &bestmove) {
                            info.pv[1..].to_vec()
                        } else {
                            Vec::new()
                        },
                        engine: format!("minase {}", crate::bundle::EXPECTED_ENGINE_VERSION),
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
                if active.human != Some(turn) && generation == active_generation =>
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
    summary.termination = Some(termination_text(termination).into());
    result
}
fn termination_text(termination: RecordedTermination) -> &'static str {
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

fn update_search_display(display: &mut SearchDisplayDto, info: &UsiSearchInfo) {
    let rank = info.multipv.unwrap_or(MultiPvCount::MIN);
    let score = info.score.map(|s| score_text(s, false));
    if rank == MultiPvCount::MIN {
        display.depth = info.depth.or(display.depth);
        display.nodes = info.nodes.or(display.nodes);
        display.nps = info.nps.or(display.nps);
        if score.is_some() {
            display.score = score.clone();
        }
    }
    if !info.pv.is_empty() {
        let variation = VariationDto {
            rank: rank.into(),
            score,
            pv: info.pv.join(" "),
        };
        display.variations.retain(|v| v.rank != variation.rank);
        display.variations.push(variation);
        display.variations.sort_by_key(|v| v.rank);
    }
}

fn finish_mate(
    problem_sfen: &str,
    rules: Rules,
    options: MateSearchOptionsDto,
    summary: MateSearchSummary,
) -> Result<MateFinishedDto, KifuError> {
    let (principal_boards, note_boards_list) = validate_mate_summary(
        problem_sfen,
        rules,
        options.goal,
        options.check,
        options.cook_extra_plies,
        &summary,
    )?;
    let (outcome, principal_moves) = match summary.outcome {
        MateCheckmateOutcome::Solved(moves) => ("solved", moves),
        MateCheckmateOutcome::NoMate => ("nomate", vec![]),
        MateCheckmateOutcome::Timeout => ("timeout", vec![]),
        MateCheckmateOutcome::NotImplemented => ("notimplemented", vec![]),
    };
    let mut notes = vec![];
    for (index, (note, boards)) in summary.notes.into_iter().zip(note_boards_list).enumerate() {
        let moves = std::iter::once(note.alternative.clone())
            .chain(note.continuation.iter().cloned())
            .collect::<Vec<_>>();
        let detail = serde_json::to_value(note.detail)?;
        let kind = detail
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .ok_or(KifuError::MateNote)?
            .to_owned();
        notes.push(MateNoteTrackDto {
            index,
            ply: note.ply,
            alternative: note.alternative,
            continuation: note.continuation,
            kind,
            detail,
            moves,
            boards,
        });
    }
    let notes_summary = summary.notes_summary;
    Ok(MateFinishedDto {
        options,
        outcome: outcome.into(),
        principal_moves,
        principal_boards,
        shortest_exact: match summary.shortest {
            MateShortest::Exact { plies } => Some(plies.get()),
            _ => None,
        },
        shortest_upper_bound: match summary.shortest {
            MateShortest::UpperBound { plies } => Some(plies.get()),
            _ => None,
        },
        shortest_line: summary.shortest_line.map(|line| {
            match line {
                MateLineStatus::Restored => "restored",
                MateLineStatus::UpperBound => "upper_bound",
            }
            .into()
        }),
        shortest_reason: summary.shortest_reason,
        notes_status: notes_summary.as_ref().map(|n| {
            match n.status {
                MateNotesStatus::Complete => "complete",
                MateNotesStatus::Partial => "partial",
                MateNotesStatus::NotStarted => "not_started",
            }
            .into()
        }),
        notes_selection: notes_summary.as_ref().and_then(|n| n.selection).map(|sel| {
            match sel {
                MateSelectionKind::Selected => "selected",
                MateSelectionKind::Provisional => "provisional",
            }
            .into()
        }),
        notes_reason: notes_summary
            .and_then(|n| n.reason.or(n.selection_reason).or(n.examined_reason)),
        notes,
        stats_line: summary.stats_line,
        tt_released: true,
    })
}
