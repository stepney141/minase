//! USI session state machine with at most one active search per engine process.
//!
//! Startup sends `usi`, verifies `id name` at `usiok`, configures `RuleSet`,
//! `EvalFile`, `Threads`, and `USI_Hash`, and sends `isready`. A matching
//! `info string network_sha256` report and `readyok` are required. An
//! `info string error:` during readiness fails the handshake. Subsequent
//! `RuleSet` changes send `setoption` and `usinewgame` before `position`, with
//! `gameover` sent first if the previous game ended.
//!
//! Replacing an ordinary, ponder, or analysis search sends `stop` and drains the
//! old generation's `bestmove` before sending new options or `position`.
//! `bestmove resign` is adjudicated as resignation in an active game search,
//! including a ponder search converted by `ponderhit`. Cancelled searches,
//! unconfirmed ponder searches, and analysis consume this response without
//! changing the game position or outcome.
//! A `go mate` search ends with `checkmate` after `stop` or on natural completion,
//! and this response must be drained before a pending search starts.
//! Starting mate search releases the engine's standard alpha-beta transposition
//! table, which is allocated again on return to ordinary search.
//!
//! `gameover` and `quit` immediately close the active search generation without
//! waiting for `bestmove` or `checkmate`. During a search, `gameover` uses an
//! `isready`/`readyok` barrier before starting another generation. `quit` closes
//! the session. `info string error:` can reject a search request before progress
//! is received. Errors rejecting duplicate `go` or invalid `ponderhit` requests
//! during a search, and errors received while searching or stopping after progress,
//! are protocol warnings that leave the current search active.

use std::num::{NonZeroU32, NonZeroU64};

use minase_core::Rules;
use thiserror::Error;

use crate::bundle::{BundleError, EngineManifest, EvalFileName};
use crate::clock::GoLimits;
use crate::kifu::{Bound, Centipawns, MateCheck, MateGoal, MateNote, MateShortest, Score};
use crate::persistence::{EngineHashMib, EngineThreads, MultiPvCount};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsiSearchInfo {
    pub depth: Option<u32>,
    pub seldepth: Option<u32>,
    pub multipv: Option<MultiPvCount>,
    pub score: Option<Score>,
    pub bound: Bound,
    pub nodes: Option<u64>,
    pub nps: Option<u64>,
    pub time_ms: Option<u64>,
    pub pv: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsiPositionSpec {
    pub start_sfen: Option<String>,
    pub moves: Vec<String>,
}

impl UsiPositionSpec {
    pub fn startpos(moves: Vec<String>) -> Self {
        Self {
            start_sfen: None,
            moves,
        }
    }

    pub fn sfen(start_sfen: impl Into<String>, moves: Vec<String>) -> Self {
        Self {
            start_sfen: Some(start_sfen.into()),
            moves,
        }
    }

    pub fn to_usi_command(&self) -> String {
        let mut out = match &self.start_sfen {
            Some(sfen) => format!("position sfen {sfen}"),
            None => "position startpos".to_owned(),
        };
        if !self.moves.is_empty() {
            out.push_str(" moves ");
            out.push_str(&self.moves.join(" "));
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchRequest {
    GameMove {
        rules: Rules,
        position: UsiPositionSpec,
        limits: GoLimits,
        multipv: MultiPvCount,
    },
    Ponder {
        rules: Rules,
        position: UsiPositionSpec,
        limits: GoLimits,
        multipv: MultiPvCount,
    },
    Analysis {
        rules: Rules,
        position: UsiPositionSpec,
        multipv: MultiPvCount,
    },
    Mate {
        rules: Rules,
        position: UsiPositionSpec,
        goal: MateGoal,
        check: MateCheck,
        cook_extra_plies: u8,
        limit_ms: Option<NonZeroU64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MateCheckmateOutcome {
    Solved(Vec<String>),
    NoMate,
    Timeout,
    NotImplemented,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateLineStatus {
    Restored,
    UpperBound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateNotesStatus {
    Complete,
    Partial,
    NotStarted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateSelectionKind {
    Selected,
    Provisional,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateNotesSummary {
    pub status: MateNotesStatus,
    pub selection: Option<MateSelectionKind>,
    pub reason: Option<String>,
    pub selection_reason: Option<String>,
    pub examined_from: Option<u32>,
    pub examined_reason: Option<String>,
    pub branches_complete: Option<bool>,
    pub longer_status: Option<String>,
    pub longer_from: Option<u32>,
    pub longer_reason: Option<String>,
    pub counts: Option<MateNoteCounts>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateNoteCounts {
    pub variation: u32,
    pub final_reply_variation: u32,
    pub cook: u32,
    pub non_limiting: u32,
    pub same_length_attack: u32,
    pub final_move_cook: u32,
    pub longer_cook: u32,
    pub undecided: u32,
    pub not_same_length: u32,
    pub shorter_variation: u32,
    pub final_unescaping: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MateSearchSummary {
    pub outcome: MateCheckmateOutcome,
    pub shortest: MateShortest,
    pub shortest_line: Option<MateLineStatus>,
    pub shortest_reason: Option<String>,
    pub notes_summary: Option<MateNotesSummary>,
    pub notes: Vec<MateNote>,
    pub stats_line: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsiEvent {
    HandshakeReady {
        id_name: String,
        network_sha256: String,
    },
    SearchInfo {
        generation: u64,
        info: UsiSearchInfo,
    },
    GameBestMove {
        generation: u64,
        bestmove: String,
        ponder: Option<String>,
    },
    GameResign {
        generation: u64,
    },
    SearchCancelled {
        generation: u64,
    },
    AnalysisStopped {
        generation: u64,
        last_bestmove: String,
    },
    MateFinished {
        generation: u64,
        summary: MateSearchSummary,
    },
    CommandRejected {
        message: String,
    },
    ProtocolWarning {
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum UsiProtocolError {
    #[error("invalid USI session state: {0}")]
    InvalidState(&'static str),
    #[error("bundle verification failed: {0}")]
    Bundle(#[from] BundleError),
    #[error("engine failed during isready: {0}")]
    ReadyFailed(String),
    #[error("engine rejected command: {0}")]
    CommandRejected(String),
    #[error("malformed USI response: {0}")]
    MalformedResponse(String),
}

use crate::bundle::{verify_handshake_id, verify_ready_network_sha256};
use crate::kifu::MateSign;
use serde_json::{Value, json};

#[derive(PartialEq, Eq)]
enum State {
    WaitingUsiOk,
    WaitingReadyOk,
    Idle,
    Searching,
    Stopping,
    Draining,
    Closed,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchKind {
    Game,
    Ponder,
    Analysis,
    Mate,
}

pub struct UsiSessionState {
    state: State,
    manifest: EngineManifest,
    eval_file_name: EvalFileName,
    threads: EngineThreads,
    hash_mib: EngineHashMib,
    rules: Rules,
    id_name: Option<String>,
    hashes: Vec<String>,
    generation: u64,
    next_generation: u64,
    kind: Option<SearchKind>,
    pending: Option<(u64, SearchRequest)>,
    cancelled_pending: Option<u64>,
    multipv: MultiPvCount,
    game_finished: bool,
    received_progress: bool,
    tt_released: bool,
    mate: MateSearchSummary,
}

impl UsiSessionState {
    pub fn new(
        manifest: EngineManifest,
        eval_file_name: EvalFileName,
        threads: EngineThreads,
        hash_mib: EngineHashMib,
        initial_rules: Rules,
    ) -> Result<(Self, Vec<String>), UsiProtocolError> {
        Ok((
            Self {
                state: State::WaitingUsiOk,
                manifest,
                eval_file_name,
                threads,
                hash_mib,
                rules: initial_rules,
                id_name: None,
                hashes: Vec::new(),
                generation: 0,
                next_generation: 0,
                kind: None,
                pending: None,
                cancelled_pending: None,
                multipv: MultiPvCount::MIN,
                game_finished: false,
                received_progress: false,
                tt_released: false,
                mate: empty_mate(),
            },
            vec!["usi".into()],
        ))
    }
    pub fn active_generation(&self) -> Option<u64> {
        self.kind.map(|_| self.generation)
    }
    pub fn is_searching(&self) -> bool {
        self.state == State::Searching
    }
    pub fn is_stopping(&self) -> bool {
        self.state == State::Stopping
    }
    pub fn alpha_beta_tt_released(&self) -> bool {
        self.tt_released
    }
    pub fn mark_game_finished(&mut self) {
        self.game_finished = true;
    }

    pub fn request_search(
        &mut self,
        request: SearchRequest,
    ) -> Result<Vec<String>, UsiProtocolError> {
        self.next_generation = self
            .next_generation
            .checked_add(1)
            .ok_or(UsiProtocolError::InvalidState("generation exhausted"))?;
        let next = (self.next_generation, request);
        match self.state {
            State::Idle => self.start_search(next),
            State::Searching => {
                self.pending = Some(next);
                self.state = State::Stopping;
                Ok(vec!["stop".into()])
            }
            State::Stopping | State::Draining => {
                self.pending = Some(next);
                Ok(Vec::new())
            }
            _ => Err(UsiProtocolError::InvalidState("not ready to search")),
        }
    }
    fn start_search(
        &mut self,
        (generation, request): (u64, SearchRequest),
    ) -> Result<Vec<String>, UsiProtocolError> {
        let (rules, position, multipv, kind, go, mate_options) = match request {
            SearchRequest::GameMove {
                rules,
                position,
                multipv,
                limits,
            } => (
                rules,
                position,
                Some(multipv),
                SearchKind::Game,
                limits.usi_go_command(false),
                None,
            ),
            SearchRequest::Ponder {
                rules,
                position,
                multipv,
                limits,
            } => (
                rules,
                position,
                Some(multipv),
                SearchKind::Ponder,
                limits.usi_go_command(true),
                None,
            ),
            SearchRequest::Analysis {
                rules,
                position,
                multipv,
            } => (
                rules,
                position,
                Some(multipv),
                SearchKind::Analysis,
                "go infinite".into(),
                None,
            ),
            SearchRequest::Mate {
                rules,
                position,
                goal,
                check,
                cook_extra_plies,
                limit_ms,
            } => {
                let goal = match goal {
                    MateGoal::Any => "any",
                    MateGoal::Shortest => "shortest",
                    MateGoal::Examine => "examine",
                };
                let check = match check {
                    MateCheck::AllRoyals => "all_royals",
                    MateCheck::AnyRoyal => "any_royal",
                };
                (
                    rules,
                    position,
                    None,
                    SearchKind::Mate,
                    format!(
                        "go mate {}",
                        limit_ms.map_or_else(|| "infinite".into(), |ms| ms.to_string())
                    ),
                    Some((goal, check, cook_extra_plies)),
                )
            }
        };
        let position = position.to_usi_command();
        if position.contains(['\r', '\n']) || go.contains(['\r', '\n']) {
            return Err(UsiProtocolError::InvalidState(
                "search command contains newline",
            ));
        }
        self.generation = generation;
        let mut cmds = Vec::new();
        if self.game_finished {
            cmds.push("gameover".into());
            self.game_finished = false;
        }
        if self.rules != rules {
            cmds.push(format!("setoption name RuleSet value {rules}"));
            cmds.push("usinewgame".into());
            self.rules = rules;
        }
        if let Some(n) = multipv
            && n != self.multipv
        {
            cmds.push(format!("setoption name MultiPV value {n}"));
            self.multipv = n;
        }
        if let Some((goal, check, extra)) = mate_options {
            cmds.extend([
                format!("setoption name MateGoal value {goal}"),
                format!("setoption name MateCheck value {check}"),
                format!("setoption name MateCookExtraPlies value {extra}"),
            ]);
            self.mate = empty_mate();
        }
        self.tt_released = kind == SearchKind::Mate;
        cmds.extend([position, go]);
        self.kind = Some(kind);
        self.state = State::Searching;
        self.received_progress = false;
        Ok(cmds)
    }
    pub fn ponder_hit(&mut self) -> Result<Vec<String>, UsiProtocolError> {
        if self.state != State::Searching || self.kind != Some(SearchKind::Ponder) {
            return Err(UsiProtocolError::InvalidState("not pondering"));
        }
        self.kind = Some(SearchKind::Game);
        Ok(vec!["ponderhit".into()])
    }
    pub fn stop_search(&mut self) -> Result<Vec<String>, UsiProtocolError> {
        if let Some((generation, _)) = self.pending.take() {
            self.cancelled_pending = Some(generation);
        }
        match self.state {
            State::Searching => {
                self.state = State::Stopping;
                Ok(vec!["stop".into()])
            }
            State::Stopping | State::Idle | State::Draining => Ok(Vec::new()),
            _ => Err(UsiProtocolError::InvalidState("not ready")),
        }
    }
    pub fn send_gameover(&mut self) -> Result<Vec<String>, UsiProtocolError> {
        let mut commands = vec!["gameover".into()];
        match self.state {
            State::Searching | State::Stopping => {
                self.state = State::Draining;
                self.hashes.clear();
                commands.push("isready".into());
            }
            State::Idle | State::Draining => {}
            _ => return Err(UsiProtocolError::InvalidState("not ready")),
        }
        self.kind = None;
        self.pending = None;
        self.game_finished = false;
        Ok(commands)
    }
    pub fn send_quit(&mut self) -> Vec<String> {
        self.state = State::Closed;
        self.kind = None;
        self.pending = None;
        vec!["quit".into()]
    }
    pub fn on_engine_line(
        &mut self,
        line: &str,
    ) -> Result<(Vec<String>, Vec<UsiEvent>), UsiProtocolError> {
        let line = line.trim();
        let mut cmds = Vec::new();
        let mut events = self
            .cancelled_pending
            .take()
            .map(|generation| UsiEvent::SearchCancelled { generation })
            .into_iter()
            .collect::<Vec<_>>();
        if let Some(message) = line.strip_prefix("info string error: ") {
            match self.state {
                State::WaitingReadyOk => {
                    return Err(UsiProtocolError::ReadyFailed(message.into()));
                }
                State::Draining
                    if !matches!(
                        message,
                        "go is already running" | "ponderhit requires an active ponder search"
                    ) =>
                {
                    return Err(UsiProtocolError::ReadyFailed(message.into()));
                }
                State::Searching
                    if !self.received_progress
                        && !matches!(
                            message,
                            "go is already running" | "ponderhit requires an active ponder search"
                        ) =>
                {
                    events.push(UsiEvent::CommandRejected {
                        message: message.into(),
                    });
                    cmds = self.finish_search()?;
                }
                State::Stopping
                    if !self.received_progress
                        && !matches!(
                            message,
                            "go is already running" | "ponderhit requires an active ponder search"
                        ) =>
                {
                    events.push(UsiEvent::SearchCancelled {
                        generation: self.generation,
                    });
                    events.push(UsiEvent::ProtocolWarning {
                        message: message.into(),
                    });
                    cmds = self.finish_search()?;
                }
                State::Searching | State::Stopping | State::Draining => {
                    events.push(UsiEvent::ProtocolWarning {
                        message: message.into(),
                    })
                }
                State::Idle => events.push(UsiEvent::CommandRejected {
                    message: message.into(),
                }),
                _ => {}
            }
            return Ok((cmds, events));
        }
        match self.state {
            State::WaitingUsiOk => {
                if let Some(name) = line.strip_prefix("id name ") {
                    self.id_name = Some(name.into());
                }
                if line == "usiok" {
                    verify_handshake_id(&self.manifest, self.id_name.as_deref())?;
                    cmds.extend([
                        format!("setoption name RuleSet value {}", self.rules),
                        format!("setoption name EvalFile value {}", self.eval_file_name),
                        format!("setoption name Threads value {}", self.threads),
                        format!("setoption name USI_Hash value {}", self.hash_mib),
                        "isready".into(),
                    ]);
                    self.state = State::WaitingReadyOk;
                }
            }
            State::WaitingReadyOk => {
                if let Some(hash) = line.strip_prefix("info string network_sha256 ") {
                    self.hashes.push(hash.into());
                }
                if line == "readyok" {
                    verify_ready_network_sha256(
                        &self.manifest,
                        &self.hashes.iter().map(String::as_str).collect::<Vec<_>>(),
                    )?;
                    events.push(UsiEvent::HandshakeReady {
                        id_name: self.manifest.expected_id_name.clone(),
                        network_sha256: self.manifest.expected_net_sha256.clone(),
                    });
                    self.state = State::Idle;
                }
            }
            State::Draining => {
                if let Some(hash) = line.strip_prefix("info string network_sha256 ") {
                    self.hashes.push(hash.into());
                }
                if line == "readyok" {
                    verify_ready_network_sha256(
                        &self.manifest,
                        &self.hashes.iter().map(String::as_str).collect::<Vec<_>>(),
                    )?;
                    cmds = self.finish_search()?;
                }
            }
            State::Searching | State::Stopping => {
                if matches!(line, "bestmove" | "checkmate") {
                    return Err(malformed(line));
                }
                let kind = self
                    .kind
                    .ok_or(UsiProtocolError::InvalidState("missing search"))?;
                let generation = self.generation;
                if let Some(info) = line.strip_prefix("info string ") {
                    if kind == SearchKind::Mate {
                        self.mate_info(info, line)?;
                        self.received_progress = true;
                    }
                } else if let Some(info) = line.strip_prefix("info ") {
                    self.received_progress = true;
                    events.push(UsiEvent::SearchInfo {
                        generation,
                        info: parse_info(info)?,
                    });
                } else {
                    let event = match kind {
                        SearchKind::Mate => line
                            .strip_prefix("checkmate ")
                            .map(|body| self.mate_finished(body))
                            .transpose()?,
                        _ => line
                            .strip_prefix("bestmove ")
                            .map(|body| self.bestmove(kind, body))
                            .transpose()?,
                    };
                    if let Some(event) = event {
                        events.push(event);
                        cmds = self.finish_search()?;
                    }
                }
            }
            State::Idle | State::Closed => {}
        }
        Ok((cmds, events))
    }
    fn finish_search(&mut self) -> Result<Vec<String>, UsiProtocolError> {
        self.kind = None;
        self.state = State::Idle;
        match self.pending.take() {
            Some(next) => self.start_search(next),
            None => Ok(Vec::new()),
        }
    }

    fn bestmove(&mut self, kind: SearchKind, body: &str) -> Result<UsiEvent, UsiProtocolError> {
        let words: Vec<_> = body.split_whitespace().collect();
        let (bestmove, ponder) = match words.as_slice() {
            [mv] => (*mv, None),
            [mv, "ponder", p] => (*mv, Some((*p).into())),
            _ => return Err(malformed(body)),
        };
        let generation = self.generation;
        Ok(match kind {
            SearchKind::Analysis => UsiEvent::AnalysisStopped {
                generation,
                last_bestmove: bestmove.into(),
            },
            SearchKind::Ponder => UsiEvent::SearchCancelled { generation },
            SearchKind::Game if self.state == State::Stopping => {
                UsiEvent::SearchCancelled { generation }
            }
            SearchKind::Game if bestmove == "resign" => {
                self.game_finished = true;
                UsiEvent::GameResign { generation }
            }
            SearchKind::Game => UsiEvent::GameBestMove {
                generation,
                bestmove: bestmove.into(),
                ponder,
            },
            SearchKind::Mate => return Err(malformed(body)),
        })
    }
    fn mate_finished(&mut self, body: &str) -> Result<UsiEvent, UsiProtocolError> {
        self.mate.outcome = match body {
            "nomate" => MateCheckmateOutcome::NoMate,
            "timeout" => MateCheckmateOutcome::Timeout,
            "notimplemented" => MateCheckmateOutcome::NotImplemented,
            _ if !body.is_empty() => {
                MateCheckmateOutcome::Solved(body.split_whitespace().map(str::to_owned).collect())
            }
            _ => return Err(malformed(body)),
        };
        Ok(UsiEvent::MateFinished {
            generation: self.generation,
            summary: std::mem::replace(&mut self.mate, empty_mate()),
        })
    }
    fn mate_info(&mut self, info: &str, line: &str) -> Result<(), UsiProtocolError> {
        if info.starts_with("mate-stats ") {
            self.mate.stats_line = Some(line.into());
        }
        if let Some(body) = info.strip_prefix("mate-shortest ") {
            if self.mate.shortest != MateShortest::NotRequested {
                return Err(malformed(body));
            }
            let (fields, _) = note_fields(body)?;
            let plies = field(&fields, "plies", body)?
                .parse::<NonZeroU32>()
                .map_err(|_| malformed(body))?;
            let line = match field(&fields, "line", body)? {
                "restored" => MateLineStatus::Restored,
                "upper_bound" => MateLineStatus::UpperBound,
                _ => return Err(malformed(body)),
            };
            self.mate.shortest_line = Some(line);
            self.mate.shortest_reason = match line {
                MateLineStatus::Restored => None,
                MateLineStatus::UpperBound => Some(field(&fields, "reason", body)?.into()),
            };
            self.mate.shortest = match field(&fields, "status", body)? {
                "exact" => MateShortest::Exact { plies },
                "upper_bound" => MateShortest::UpperBound { plies },
                _ => return Err(malformed(body)),
            };
        }
        if let Some(body) = info.strip_prefix("mate-notes ") {
            self.mate.notes_summary = Some(parse_notes_summary(body)?);
        }
        if let Some(body) = info.strip_prefix("mate-note ") {
            self.mate.notes.push(parse_note(body)?);
        }
        Ok(())
    }
}

fn empty_mate() -> MateSearchSummary {
    MateSearchSummary {
        outcome: MateCheckmateOutcome::Timeout,
        shortest: MateShortest::NotRequested,
        shortest_line: None,
        shortest_reason: None,
        notes_summary: None,
        notes: Vec::new(),
        stats_line: None,
    }
}

fn malformed(line: &str) -> UsiProtocolError {
    UsiProtocolError::MalformedResponse(line.into())
}

fn parse_info(body: &str) -> Result<UsiSearchInfo, UsiProtocolError> {
    let mut result = UsiSearchInfo {
        depth: None,
        seldepth: None,
        multipv: None,
        score: None,
        bound: Bound::Exact,
        nodes: None,
        nps: None,
        time_ms: None,
        pv: Vec::new(),
    };
    let mut words = body.split_whitespace().peekable();
    macro_rules! number {
        () => {
            words
                .next()
                .ok_or_else(|| malformed(body))?
                .parse()
                .map_err(|_| malformed(body))?
        };
    }
    while let Some(key) = words.next() {
        match key {
            "depth" => result.depth = Some(number!()),
            "seldepth" => result.seldepth = Some(number!()),
            "multipv" => {
                result.multipv = Some(MultiPvCount::new(number!()).ok_or_else(|| malformed(body))?)
            }
            "nodes" => result.nodes = Some(number!()),
            "nps" => result.nps = Some(number!()),
            "time" => result.time_ms = Some(number!()),
            "score" => {
                let kind = words.next().ok_or_else(|| malformed(body))?;
                result.score = Some(match kind {
                    "cp" => Score::Cp {
                        value: Centipawns::new(number!()).ok_or_else(|| malformed(body))?,
                    },
                    "mate" => {
                        let value = words.next().ok_or_else(|| malformed(body))?;
                        let (sign, magnitude) = if let Some(v) = value.strip_prefix('-') {
                            (MateSign::Negative, v)
                        } else {
                            (MateSign::Positive, value.strip_prefix('+').unwrap_or(value))
                        };
                        if magnitude.is_empty() || !magnitude.bytes().all(|b| b.is_ascii_digit()) {
                            return Err(malformed(body));
                        }
                        Score::Mate {
                            sign,
                            plies: magnitude.parse().map_err(|_| malformed(body))?,
                        }
                    }
                    _ => return Err(malformed(body)),
                });
                result.bound = match words.peek() {
                    Some(&"lowerbound") => {
                        words.next();
                        Bound::Lowerbound
                    }
                    Some(&"upperbound") => {
                        words.next();
                        Bound::Upperbound
                    }
                    _ => Bound::Exact,
                };
            }
            "pv" => {
                result.pv.extend(words.map(str::to_owned));
                break;
            }
            _ => {}
        }
    }
    Ok(result)
}

type NoteFields<'a> = std::collections::HashMap<&'a str, &'a str>;

fn note_fields(body: &str) -> Result<(NoteFields<'_>, Vec<String>), UsiProtocolError> {
    let mut fields = NoteFields::new();
    let mut words = body.split_whitespace();
    while let Some(word) = words.next() {
        if word == "moves" {
            return Ok((fields, words.map(str::to_owned).collect()));
        }
        let (key, value) = word.split_once('=').ok_or_else(|| malformed(body))?;
        if fields.insert(key, value).is_some() {
            return Err(malformed(body));
        }
    }
    Ok((fields, Vec::new()))
}

fn field<'a>(fields: &NoteFields<'a>, key: &str, line: &str) -> Result<&'a str, UsiProtocolError> {
    fields.get(key).copied().ok_or_else(|| malformed(line))
}

fn parse_notes_summary(body: &str) -> Result<MateNotesSummary, UsiProtocolError> {
    let (fields, _) = note_fields(body)?;
    let get = |key| field(&fields, key, body);
    let number = |key| get(key)?.parse::<u32>().map_err(|_| malformed(body));
    let reason = |key| -> Result<Option<String>, UsiProtocolError> {
        let value = get(key)?;
        Ok((value != "none").then(|| value.to_owned()))
    };
    let status = match get("status")? {
        "complete" => MateNotesStatus::Complete,
        "partial" => MateNotesStatus::Partial,
        "not_started" => MateNotesStatus::NotStarted,
        _ => return Err(malformed(body)),
    };
    if status == MateNotesStatus::NotStarted {
        return Ok(MateNotesSummary {
            status,
            selection: None,
            reason: Some(get("reason")?.into()),
            selection_reason: None,
            examined_from: None,
            examined_reason: None,
            branches_complete: None,
            longer_status: None,
            longer_from: None,
            longer_reason: None,
            counts: None,
        });
    }
    let selection = match get("selection")? {
        "selected" => MateSelectionKind::Selected,
        "provisional" => MateSelectionKind::Provisional,
        _ => return Err(malformed(body)),
    };
    let branches_complete = match get("branches")? {
        "complete" => true,
        "partial" => false,
        _ => return Err(malformed(body)),
    };
    let longer = get("longer")?;
    if !matches!(longer, "off" | "complete" | "partial" | "skipped") {
        return Err(malformed(body));
    }
    Ok(MateNotesSummary {
        status,
        selection: Some(selection),
        reason: None,
        selection_reason: reason("selection_reason")?,
        examined_from: Some(number("examined_from")?),
        examined_reason: reason("examined_reason")?,
        branches_complete: Some(branches_complete),
        longer_status: Some(longer.into()),
        longer_from: Some(number("longer_from")?),
        longer_reason: reason("longer_reason")?,
        counts: Some(MateNoteCounts {
            variation: number("variation")?,
            final_reply_variation: number("final_reply_variation")?,
            cook: number("cook")?,
            non_limiting: number("non_limiting")?,
            same_length_attack: number("same_length_attack")?,
            final_move_cook: number("final_move_cook")?,
            longer_cook: number("longer_cook")?,
            undecided: number("undecided")?,
            not_same_length: number("not_same_length")?,
            shorter_variation: number("shorter_variation")?,
            final_unescaping: number("final_unescaping")?,
        }),
    })
}

fn parse_note(body: &str) -> Result<MateNote, UsiProtocolError> {
    let (fields, continuation) = note_fields(body)?;
    let get = |key| field(&fields, key, body);
    let kind = get("kind")?;
    let mut detail = serde_json::Map::new();
    detail.insert("kind".into(), json!(kind));
    for (key, value) in fields
        .iter()
        .filter(|(k, _)| !matches!(**k, "kind" | "ply" | "move"))
    {
        let value = match *key {
            "merge" if matches!(*value, "none" | "unknown") => json!(value),
            "merge" | "plies" => json!(value.parse::<u32>().map_err(|_| malformed(body))?),
            "explored" | "escaping" => json!(value.parse::<bool>().map_err(|_| malformed(body))?),
            "scope" | "reason" => json!(value),
            _ => return Err(malformed(body)),
        };
        detail.insert((*key).into(), value);
    }
    let note = json!({
        "ply": get("ply")?.parse::<u32>().map_err(|_| malformed(body))?,
        "alternative": get("move")?,
        "continuation": continuation,
        "detail": Value::Object(detail),
    });
    serde_json::from_value(note).map_err(|_| malformed(body))
}
