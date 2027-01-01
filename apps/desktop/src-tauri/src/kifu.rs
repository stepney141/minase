//! Canonical game records and their replay in the desktop session.
//!
//! The JSON format is identified by `"format": "minase-chu-kifu"` and
//! `"schema_version": 1`. Other formats and versions are rejected, along with
//! unknown fields and duplicate object keys at every depth. The `rules` string
//! must exactly match `minase_core::Rules::to_string()`. The `start_sfen` string
//! must match the canonical five-field output of `to_extended_sfen` in
//! `minase_core::notation::sfen`.
//! Interactive SFEN and USI position imports accept four- or five-field extended
//! SFEN, normalize it through `SetupPosition`, and expand any USI move list into
//! game nodes.
//!
//! The saved game starts with royals on both sides. The flat `nodes` array starts
//! with `nodes[0]`, whose `parent` and `usi` are null and which has no elapsed time.
//! Each `nodes[i]` for `i > 0` has a parent index less than `i` and a legal
//! canonical USI move unique among its siblings.
//! The lowest-index child is the main continuation. Validation replays the tree
//! with `minase_core::Game` and an explicit stack, rejecting children of terminal
//! positions. Selecting an existing branch or adding a new child preserves other
//! branches. Loading and saving preserves unedited branches, comments, elapsed
//! times, evaluations, bookmarks, metadata, and `mate_records`. Evaluation scores
//! use `cp` (centipawns) or `mate` (plies with a separate sign, preserving `+0`
//! and `-0`), with a recorded bound and perspective. Bookmarks reference existing
//! node indices.
//!
//! Each `mate_records` entry has its own canonical rules and problem diagram, with
//! one or two defending royals and the side to move as the attacker. The principal
//! line and each examination branch are replayed independently from that diagram.
//! The first recurrence of a full position is a failure for the attacker.
//! Attacking moves must give check or capture all remaining defending royals.
//! With two defending royals, `all_royals` requires that both can be captured in
//! one legal move, and `any_royal` requires an attack on at least one. With one
//! defending royal, both use the ordinary single-royal check predicate.
//! Replay verifies a winning line for `mate`, an empty line for other outcomes,
//! consistency of the shortest-length claim, and the examination notes' branch
//! points and kind-specific constraints. The eight note kinds are `variation`,
//! `final_reply_variation`, `cook`, `non_limiting`, `same_length_attack`,
//! `final_move_cook`, `longer_cook`, and `undecided`.

use std::num::{NonZeroU32, NonZeroU64};
use std::path::{Path, PathBuf};

use minase_core::{Color, Game, GameError, Move, Rules, notation::usi};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::usi::{MateCheckmateOutcome, MateSearchSummary};

#[derive(Debug, Error)]
pub enum KifuError {
    #[error("file I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("missing parent directory for {0}")]
    MissingParent(PathBuf),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown document format")]
    Format,
    #[error("unknown schema version {0}")]
    SchemaVersion(u32),
    #[error("invalid rules: {0:?}")]
    InvalidRules(minase_core::RuleSetParseError),
    #[error("rules are not canonical")]
    NonCanonicalRules,
    #[error("invalid SFEN: {0:?}")]
    InvalidSfen(minase_core::SfenError),
    #[error("SFEN is not canonical")]
    NonCanonicalSfen,
    #[error("cannot restore position: {0:?}")]
    RestorePosition(minase_core::PositionError),
    #[error("missing royal piece for {0:?} in standard game position")]
    MissingSideRoyal(Color),
    #[error("missing root")]
    EmptyNodes,
    #[error("invalid root")]
    Root,
    #[error("invalid parent or missing move at node {0}")]
    Node(usize),
    #[error("node {0} is out of range")]
    NodeOutOfRange(usize),
    #[error("duplicate sibling move at node {0}")]
    DuplicateBranch(usize),
    #[error("invalid USI position command: {0}")]
    InvalidUsiPosition(String),
    #[error("invalid USI move: {0:?}")]
    InvalidMove(usi::UsiError),
    #[error("illegal move {0:?}")]
    IllegalMove(Move),
    #[error("noncanonical move: {0}")]
    NonCanonicalMove(String),
    #[error("game rejected move: {0:?}")]
    Game(GameError),
    #[error("move after game finished")]
    Terminal,
    #[error("bookmark node {0} out of range")]
    Bookmark(usize),
    #[error("repeated mate position at ply {0}")]
    MateRecurrence(usize),
    #[error("invalid mate result or shortest length")]
    MateResult,
    #[error("mate diagram must have one or two defending royal pieces")]
    MateRoyals,
    #[error("attacking move does not give check or capture all royal pieces")]
    MateCheck,
    #[error("invalid mate note ply")]
    MateNote,
    #[error("invalid PV move: {0}")]
    EvaluationPv(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Validation context for a diagram: both sides need royals in a standard game;
/// the defending side needs one or two royals in a mate problem.
pub enum DiagramKind {
    StandardGame,
    MateProblem,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
/// Recorded game result, independent of the current node.
pub enum RecordedOutcome {
    BlackWin,
    Draw,
    WhiteWin,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Recorded reason for ending a game.
pub enum RecordedTermination {
    Checkmate,
    RoyalCapture,
    Exhaustion,
    BareKing,
    RepetitionDraw,
    PerpetualAttackLoss,
    Resign,
    TimeForfeit,
    MaxPlies,
    Aborted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[serde(from = "RecordedTimeControlWire")]
/// Time or search limit used for the recorded game. All time quantities are milliseconds.
pub enum RecordedTimeControl {
    None,
    FixedMovetime {
        movetime_ms: NonZeroU64,
    },
    Byoyomi {
        main_time_ms: u64,
        byoyomi_ms: NonZeroU64,
    },
    SuddenDeath {
        main_time_ms: NonZeroU64,
    },
    Fischer {
        main_time_ms: u64,
        increment_ms: NonZeroU64,
    },
    FixedDepth {
        depth: NonZeroU32,
    },
    FixedNodes {
        nodes: NonZeroU64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RecordedTimeControlWire {
    None {},
    FixedMovetime {
        movetime_ms: NonZeroU64,
    },
    Byoyomi {
        main_time_ms: u64,
        byoyomi_ms: NonZeroU64,
    },
    SuddenDeath {
        main_time_ms: NonZeroU64,
    },
    Fischer {
        main_time_ms: u64,
        increment_ms: NonZeroU64,
    },
    FixedDepth {
        depth: NonZeroU32,
    },
    FixedNodes {
        nodes: NonZeroU64,
    },
}

impl From<RecordedTimeControlWire> for RecordedTimeControl {
    fn from(value: RecordedTimeControlWire) -> Self {
        match value {
            RecordedTimeControlWire::None {} => Self::None,
            RecordedTimeControlWire::FixedMovetime { movetime_ms } => {
                Self::FixedMovetime { movetime_ms }
            }
            RecordedTimeControlWire::Byoyomi {
                main_time_ms,
                byoyomi_ms,
            } => Self::Byoyomi {
                main_time_ms,
                byoyomi_ms,
            },
            RecordedTimeControlWire::SuddenDeath { main_time_ms } => {
                Self::SuddenDeath { main_time_ms }
            }
            RecordedTimeControlWire::Fischer {
                main_time_ms,
                increment_ms,
            } => Self::Fischer {
                main_time_ms,
                increment_ms,
            },
            RecordedTimeControlWire::FixedDepth { depth } => Self::FixedDepth { depth },
            RecordedTimeControlWire::FixedNodes { nodes } => Self::FixedNodes { nodes },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
/// Optional game metadata. Omitted fields mean that the information was not recorded.
pub struct Metadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Unix timestamp in milliseconds.
    pub played_at_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Black player name.
    pub black: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// White player name.
    pub white: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Recorded game outcome.
    pub result: Option<RecordedOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Reason the game ended.
    pub termination: Option<RecordedTermination>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Time or search limit used.
    pub time_control: Option<RecordedTimeControl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Game or study title.
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Free-form notes.
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
/// Rules serialized as the exact canonical string produced by Rules::to_string.
pub struct CanonicalRules(Rules);

impl CanonicalRules {
    pub fn get(self) -> Rules {
        self.0
    }
}

impl From<Rules> for CanonicalRules {
    fn from(rules: Rules) -> Self {
        Self(rules)
    }
}

impl TryFrom<String> for CanonicalRules {
    type Error = KifuError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let parsed: Rules = value.parse().map_err(KifuError::InvalidRules)?;
        if parsed.to_string() != value {
            return Err(KifuError::NonCanonicalRules);
        }
        Ok(Self(parsed))
    }
}

impl From<CanonicalRules> for String {
    fn from(value: CanonicalRules) -> Self {
        value.0.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
/// A labeled reference to an existing node by its zero-based array index.
pub struct Bookmark {
    /// Zero-based index of the referenced node.
    pub node: usize,
    /// User-visible bookmark label.
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "i32", into = "i32")]
pub struct Centipawns(i32);

impl Centipawns {
    pub const fn new(value: i32) -> Option<Self> {
        if value == i32::MIN {
            None
        } else {
            Some(Self(value))
        }
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl std::ops::Neg for Centipawns {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl TryFrom<i32> for Centipawns {
    type Error = &'static str;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        Self::new(value).ok_or("centipawn score cannot be negated")
    }
}

impl From<Centipawns> for i32 {
    fn from(value: Centipawns) -> Self {
        value.get()
    }
}

impl std::fmt::Display for Centipawns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
/// Evaluation in centipawns or signed mate plies, preserving positive and negative zero.
pub enum Score {
    Cp { value: Centipawns },
    Mate { sign: MateSign, plies: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
/// Sign of a mate score, including zero plies.
pub enum MateSign {
    #[serde(rename = "+")]
    Positive,
    #[serde(rename = "-")]
    Negative,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
/// Whether the evaluation is exact or a lower or upper bound.
pub enum Bound {
    Exact,
    Lowerbound,
    Upperbound,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Side from whose viewpoint the score and bound are given.
pub enum Perspective {
    Black,
    White,
    SideToMove,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
/// Lowercase, 64-digit hexadecimal SHA-256 of the evaluation network.
pub struct NetSha256(String);

impl NetSha256 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for NetSha256 {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Self(value))
        } else {
            Err("invalid lowercase SHA-256")
        }
    }
}

impl From<NetSha256> for String {
    fn from(value: NetSha256) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
/// Engine evaluation at a node. PV moves must have canonical USI syntax;
/// legality is checked when inserting the PV into the game tree.
pub struct Evaluation {
    /// Score in the specified perspective.
    pub score: Score,
    /// Bound on the score.
    pub bound: Bound,
    /// Viewpoint of the score and bound.
    pub perspective: Perspective,
    /// Search depth in plies.
    pub depth: u32,
    /// Searched node count.
    pub nodes: u64,
    /// One-based MultiPV rank in the engine option range.
    pub multipv: crate::persistence::MultiPvCount,
    /// Principal variation in canonical USI syntax; may be empty.
    pub pv: Vec<String>,
    /// Engine identification string.
    pub engine: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Evaluation network hash, omitted if unrecorded.
    pub net_sha256: Option<NetSha256>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Requested mate-search goal.
pub enum MateGoal {
    Any,
    Shortest,
    Examine,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Whether attacking moves must check all or at least one defending royal.
pub enum MateCheck {
    AllRoyals,
    AnyRoyal,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Verified mate-search outcome.
pub enum MateResultKind {
    Mate,
    NoMate,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[serde(from = "MateShortestWire")]
/// Shortest-mate guarantee; exact and upper-bound lengths count plies.
pub enum MateShortest {
    NotRequested,
    Exact { plies: NonZeroU32 },
    UpperBound { plies: NonZeroU32 },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum MateShortestWire {
    NotRequested {},
    Exact { plies: NonZeroU32 },
    UpperBound { plies: NonZeroU32 },
}

impl From<MateShortestWire> for MateShortest {
    fn from(value: MateShortestWire) -> Self {
        match value {
            MateShortestWire::NotRequested {} => Self::NotRequested,
            MateShortestWire::Exact { plies } => Self::Exact { plies },
            MateShortestWire::UpperBound { plies } => Self::UpperBound { plies },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
/// First known merge ply on the principal line or an explicit merge status.
pub enum MateMerge {
    Ply(u32),
    Status(MateMergeStatus),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Whether the absence of a merge is established or still unknown.
pub enum MateMergeStatus {
    None,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Search query whose result could not be determined.
pub enum MateQueryScope {
    SameLength,
    Longer,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// Reason a mate query did not reach a conclusion.
pub enum MateUndecidedReason {
    Timeout,
    Stopped,
    NodeBudget,
    MaxPly,
    NoWitness,
    Contradiction,
    ApproxImmediateWin,
    ApproxImmediateDraw,
    ApproxRepetition,
    ApproxMaxPly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[serde(from = "MateNoteDetailWire")]
/// Examination classification as defined by the USI mate-note extension.
/// The turn, remaining length, merge, exploration status and continuation must agree.
pub enum MateNoteDetail {
    Variation {
        merge: MateMerge,
        explored: bool,
    },
    FinalReplyVariation {
        merge: MateMerge,
        explored: bool,
        escaping: bool,
    },
    Cook {
        merge: MateMerge,
        explored: bool,
    },
    NonLimiting {
        merge: u32,
        explored: bool,
    },
    SameLengthAttack {
        merge: MateMerge,
        explored: bool,
    },
    FinalMoveCook,
    LongerCook {
        plies: u32,
    },
    Undecided {
        scope: MateQueryScope,
        reason: MateUndecidedReason,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum MateNoteDetailWire {
    Variation {
        merge: MateMerge,
        explored: bool,
    },
    FinalReplyVariation {
        merge: MateMerge,
        explored: bool,
        escaping: bool,
    },
    Cook {
        merge: MateMerge,
        explored: bool,
    },
    NonLimiting {
        merge: u32,
        explored: bool,
    },
    SameLengthAttack {
        merge: MateMerge,
        explored: bool,
    },
    FinalMoveCook {},
    LongerCook {
        plies: u32,
    },
    Undecided {
        scope: MateQueryScope,
        reason: MateUndecidedReason,
    },
}

impl From<MateNoteDetailWire> for MateNoteDetail {
    fn from(value: MateNoteDetailWire) -> Self {
        match value {
            MateNoteDetailWire::Variation { merge, explored } => {
                Self::Variation { merge, explored }
            }
            MateNoteDetailWire::FinalReplyVariation {
                merge,
                explored,
                escaping,
            } => Self::FinalReplyVariation {
                merge,
                explored,
                escaping,
            },
            MateNoteDetailWire::Cook { merge, explored } => Self::Cook { merge, explored },
            MateNoteDetailWire::NonLimiting { merge, explored } => {
                Self::NonLimiting { merge, explored }
            }
            MateNoteDetailWire::SameLengthAttack { merge, explored } => {
                Self::SameLengthAttack { merge, explored }
            }
            MateNoteDetailWire::FinalMoveCook {} => Self::FinalMoveCook,
            MateNoteDetailWire::LongerCook { plies } => Self::LongerCook { plies },
            MateNoteDetailWire::Undecided { scope, reason } => Self::Undecided { scope, reason },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
/// Alternative to a principal-line move in an independently validated mate record.
pub struct MateNote {
    /// Number of principal-line plies before the alternative, starting at zero.
    pub ply: u32,
    /// Canonical USI move at the branch point.
    pub alternative: String,
    #[serde(default)]
    /// Canonical USI moves after the alternative; omission means an empty sequence.
    pub continuation: Vec<String>,
    /// Classification and its kind-specific data.
    pub detail: MateNoteDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
/// Independent mate-search record. Replay validates canonical moves, attacking checks,
/// first recurrence since the diagram, winning result, shortest length, and note branches.
pub struct MateRecord {
    /// Exact canonical rules string.
    pub rules: String,
    /// Canonical five-field extended SFEN of the problem diagram.
    pub start_sfen: String,
    /// Search goal used.
    pub mate_goal: MateGoal,
    /// Required check condition.
    pub mate_check: MateCheck,
    /// Extra plies allowed for longer-cook queries.
    pub mate_cook_extra_plies: u8,
    /// Verified conclusion.
    pub result: MateResultKind,
    /// Shortest length guarantee, consistent with the goal and result.
    pub shortest: MateShortest,
    /// Verified canonical USI line to an attacking win, empty for other outcomes.
    pub principal_line: Vec<String>,
    #[serde(default)]
    /// Examination notes, omitted or empty when none are recorded.
    pub mate_notes: Vec<MateNote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A node in the flat game tree. Only the root lacks a parent and move.
pub struct NodeView {
    /// Zero-based index in the node array.
    pub index: usize,
    /// Earlier parent index; absent at the root.
    pub parent: Option<usize>,
    /// Canonical USI move from the parent; absent at the root.
    pub usi: Option<String>,
    /// Elapsed time in milliseconds, absent if unrecorded.
    pub elapsed_ms: Option<u64>,
    /// Optional annotation.
    pub comment: Option<String>,
    /// Recorded evaluations; empty when none are recorded.
    pub evaluations: Vec<Evaluation>,
}

// Version 1 stores a flat tree. Each non-root node has an earlier parent
// and a canonical move; the first child by index is the main continuation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    parent: Option<usize>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    usi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    elapsed_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    evaluations: Vec<Evaluation>,
}

impl Node {
    fn new(parent: Option<usize>, usi: Option<String>, elapsed_ms: Option<u64>) -> Self {
        Self {
            parent,
            usi,
            elapsed_ms,
            comment: None,
            evaluations: Vec::new(),
        }
    }
}

// The header is checked before deserializing this version's fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KifuDocument<R> {
    format: String,
    schema_version: u32,
    rules: R,
    start_sfen: String,
    nodes: Vec<Node>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<Metadata>,
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
    #[serde(default)]
    mate_records: Vec<MateRecord>,
}

use crate::persistence::{PersistenceError, atomic_write, unique_json};
use minase_core::notation::sfen::{SetupPosition, parse_extended_sfen, to_extended_sfen};
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
/// Canonical minase-chu-kifu schema version 1. The start SFEN has five fields,
/// each non-root node has an earlier parent and unique legal canonical USI move,
/// and the lowest-index child is the main continuation. Mate records are independent.
pub struct Kifu(KifuDocument<CanonicalRules>);

use minase_core::{GameResult, GameStatus, GameUndo, MoveGenerator, Position, RepetitionRule};

fn canonical_position(sfen: &str, rules: Rules) -> Result<Position, KifuError> {
    let setup = parse_extended_sfen(sfen, rules.moves).map_err(KifuError::InvalidSfen)?;
    if to_extended_sfen(&setup) != sfen {
        return Err(KifuError::NonCanonicalSfen);
    }
    setup.restore_position().map_err(KifuError::RestorePosition)
}

fn canonical_rules(rules: &str) -> Result<Rules, KifuError> {
    CanonicalRules::try_from(rules.to_owned()).map(CanonicalRules::get)
}

fn validate_diagram(position: &Position, kind: DiagramKind) -> Result<(), KifuError> {
    match kind {
        DiagramKind::StandardGame => {
            for side in Color::ALL {
                if position.royal_pieces(side).is_empty() {
                    return Err(KifuError::MissingSideRoyal(side));
                }
            }
        }
        DiagramKind::MateProblem => {
            if !(1..=2).contains(
                &position
                    .royal_pieces(position.side_to_move().opposite())
                    .popcount(),
            ) {
                return Err(KifuError::MateRoyals);
            }
        }
    }
    Ok(())
}

fn check_move_number(start: u32, ply: u32) -> Result<(), KifuError> {
    if start.saturating_add(ply) >= 9999 {
        return Err(KifuError::InvalidSfen(
            minase_core::notation::sfen::SfenError::InvalidMoveNumber,
        ));
    }
    Ok(())
}

fn prepare_move(
    game: &Game,
    input: &str,
    require_canonical: bool,
) -> Result<(Move, String), KifuError> {
    if game.status() != GameStatus::Ongoing {
        return Err(KifuError::Terminal);
    }
    let mv = usi::parse(game.position(), input).map_err(KifuError::InvalidMove)?;
    // Movement legality must precede formatting, which assumes a legal jitto.
    let text = usi::text(game.position(), mv, &MoveGenerator::new(game.rules().moves))
        .map_err(|_| KifuError::IllegalMove(mv))?;
    if require_canonical && text != input {
        return Err(KifuError::NonCanonicalMove(input.to_owned()));
    }
    Ok((mv, text))
}

fn validate_evaluation(evaluation: &Evaluation) -> Result<(), KifuError> {
    let position = Position::initial();
    for mv in &evaluation.pv {
        if mv.ends_with(['=', '?']) {
            return Err(KifuError::EvaluationPv(mv.clone()));
        }
        usi::parse(&position, mv).map_err(|_| KifuError::EvaluationPv(mv.clone()))?;
    }
    Ok(())
}

impl Kifu {
    fn new(rules: Rules, start_sfen: String) -> Self {
        Self(KifuDocument {
            format: "minase-chu-kifu".into(),
            schema_version: 1,
            rules: rules.into(),
            start_sfen,
            nodes: vec![Node::new(None, None, None)],
            metadata: None,
            bookmarks: Vec::new(),
            mate_records: Vec::new(),
        })
    }

    pub fn from_json(input: &str) -> Result<Self, KifuError> {
        let value = unique_json(input)?;
        if value.get("format").and_then(serde_json::Value::as_str) != Some("minase-chu-kifu") {
            return Err(KifuError::Format);
        }
        let version: u32 = serde_json::from_value(
            value
                .get("schema_version")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        )?;
        if version != 1 {
            return Err(KifuError::SchemaVersion(version));
        }
        let KifuDocument {
            format,
            schema_version,
            rules,
            start_sfen,
            nodes,
            metadata,
            bookmarks,
            mate_records,
        } = serde_json::from_value::<KifuDocument<String>>(value)?;
        let kifu = Self(KifuDocument {
            format,
            schema_version,
            rules: CanonicalRules::try_from(rules)?,
            start_sfen,
            nodes,
            metadata,
            bookmarks,
            mate_records,
        });
        kifu.validate()?;
        Ok(kifu)
    }

    fn validate(&self) -> Result<(), KifuError> {
        let rules = self.rules();
        let start_number = parse_extended_sfen(self.start_sfen(), rules.moves)
            .map_err(KifuError::InvalidSfen)?
            .next_move_number();
        let start = canonical_position(&self.0.start_sfen, rules)?;
        validate_diagram(&start, DiagramKind::StandardGame)?;
        let mut game = Game::from_position(rules, start);
        let root = self.0.nodes.first().ok_or(KifuError::EmptyNodes)?;
        if root.parent.is_some() || root.usi.is_some() || root.elapsed_ms.is_some() {
            return Err(KifuError::Root);
        }
        let mut children = vec![Vec::new(); self.0.nodes.len()];
        let mut siblings = std::collections::HashSet::new();
        for (index, node) in self.0.nodes.iter().enumerate() {
            for evaluation in &node.evaluations {
                validate_evaluation(evaluation)?;
            }
            if index == 0 {
                continue;
            }
            let parent = node
                .parent
                .filter(|&p| p < index)
                .ok_or(KifuError::Node(index))?;
            let mv = node.usi.as_deref().ok_or(KifuError::Node(index))?;
            if !siblings.insert((parent, mv)) {
                return Err(KifuError::DuplicateBranch(index));
            }
            children[parent].push(index);
        }

        enum Visit {
            Enter(usize),
            Leave(GameUndo),
        }
        let mut stack = Vec::new();
        stack.extend(children[0].iter().rev().copied().map(Visit::Enter));
        while let Some(visit) = stack.pop() {
            match visit {
                Visit::Enter(index) => {
                    check_move_number(start_number, game.ply_count())?;
                    let input = self.0.nodes[index]
                        .usi
                        .as_deref()
                        .expect("validated move field");
                    let (mv, _) = prepare_move(&game, input, true)?;
                    let (_, undo) = game.play_with_undo(mv).map_err(KifuError::Game)?;
                    stack.push(Visit::Leave(undo));
                    stack.extend(children[index].iter().rev().copied().map(Visit::Enter));
                }
                Visit::Leave(undo) => game.unplay(undo),
            }
        }

        for bookmark in &self.0.bookmarks {
            if bookmark.node >= self.0.nodes.len() {
                return Err(KifuError::Bookmark(bookmark.node));
            }
        }
        for mate in &self.0.mate_records {
            validate_mate(mate)?;
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, KifuError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
    pub fn load_file(path: &Path) -> Result<Self, KifuError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
    pub fn save_file(&self, path: &Path) -> Result<(), KifuError> {
        self.validate()?;
        atomic_write(path, self.to_json()?.as_bytes()).map_err(|error| match error {
            PersistenceError::MissingParent(p) => KifuError::MissingParent(p),
            PersistenceError::Io(e) => KifuError::Io(e),
            PersistenceError::Json(e) => KifuError::Json(e),
            other => KifuError::Io(std::io::Error::other(other)),
        })
    }
    pub fn rules(&self) -> Rules {
        self.0.rules.get()
    }
    pub fn start_sfen(&self) -> &str {
        &self.0.start_sfen
    }
    pub fn node_count(&self) -> usize {
        self.0.nodes.len()
    }
    pub fn node(&self, index: usize) -> Option<NodeView> {
        self.0.nodes.get(index).map(|n| NodeView {
            index,
            parent: n.parent,
            usi: n.usi.clone(),
            elapsed_ms: n.elapsed_ms,
            comment: n.comment.clone(),
            evaluations: n.evaluations.clone(),
        })
    }
    pub fn metadata(&self) -> Option<&Metadata> {
        self.0.metadata.as_ref()
    }
    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.0.bookmarks
    }
    pub fn mate_records(&self) -> &[MateRecord] {
        &self.0.mate_records
    }
}

// Mate repetition starts at the diagram and uses full position identity.
// The game referee provides all other adjudications and legality checks.
fn replay_mate<'a>(
    start: &Position,
    rules: Rules,
    check: MateCheck,
    moves: impl IntoIterator<Item = &'a str>,
) -> Result<(Game, Vec<Position>), KifuError> {
    let attacker = start.side_to_move();
    let defender = attacker.opposite();
    let rules = Rules {
        repetition: RepetitionRule::FourfoldDraw,
        ..rules
    };
    let generator = MoveGenerator::new(rules.moves);
    let mut game = Game::from_position(rules, start.clone());
    let mut boards = vec![start.clone()];
    let mut seen = std::collections::HashMap::from([(
        minase_core::repetition_key(rules.repetition, start),
        vec![0],
    )]);
    for (index, input) in moves.into_iter().enumerate() {
        let (mv, _) = prepare_move(&game, input, true)?;
        game.play(mv).map_err(KifuError::Game)?;
        let position = game.position();
        let royals = position.royal_pieces(defender);
        if position.side_to_move() == defender {
            let valid = match royals.popcount() {
                0 => {
                    matches!(game.status(), GameStatus::Finished(GameResult::Win { winner, reason: minase_core::WinReason::RoyalCapture }) if winner == attacker)
                }
                2.. if check == MateCheck::AnyRoyal => royals.into_iter().any(|square| {
                    !position
                        .attackers_to_by(attacker, square, position.occupied())
                        .is_empty()
                }),
                _ => position.is_in_check(&generator),
            };
            if !valid {
                return Err(KifuError::MateCheck);
            }
        }
        let key = minase_core::repetition_key(rules.repetition, position);
        let positions = seen.entry(key).or_default();
        if positions.iter().any(|&i| &boards[i] == position) {
            return Err(KifuError::MateRecurrence(index + 1));
        }
        positions.push(boards.len());
        boards.push(position.clone());
    }
    Ok((game, boards))
}

fn validate_mate(record: &MateRecord) -> Result<(), KifuError> {
    let rules = canonical_rules(&record.rules)?;
    let start = canonical_position(&record.start_sfen, rules)?;
    validate_diagram(&start, DiagramKind::MateProblem)?;
    let (game, _) = replay_mate(
        &start,
        rules,
        record.mate_check,
        record.principal_line.iter().map(String::as_str),
    )?;
    validate_mate_result(
        record.mate_goal,
        record.result,
        record.shortest,
        record.principal_line.len(),
        attacker_wins(&game, &start),
        !record.mate_notes.is_empty(),
    )?;
    for note in &record.mate_notes {
        replay_mate_note(
            &start,
            rules,
            record.mate_check,
            &record.principal_line,
            record.mate_cook_extra_plies,
            note,
        )?;
    }
    Ok(())
}

fn attacker_wins(game: &Game, start: &Position) -> bool {
    matches!(game.status(), GameStatus::Finished(GameResult::Win { winner, .. }) if winner == start.side_to_move())
}

fn validate_mate_result(
    goal: MateGoal,
    result: MateResultKind,
    shortest: MateShortest,
    len: usize,
    solved: bool,
    has_notes: bool,
) -> Result<(), KifuError> {
    let shortest_valid = match (goal, result, shortest) {
        (MateGoal::Any, _, MateShortest::NotRequested) => true,
        (
            MateGoal::Shortest | MateGoal::Examine,
            MateResultKind::Mate,
            MateShortest::Exact { plies } | MateShortest::UpperBound { plies },
        ) => plies.get() as usize == len,
        (
            MateGoal::Shortest | MateGoal::Examine,
            MateResultKind::NoMate | MateResultKind::Unknown,
            MateShortest::NotRequested,
        ) => true,
        _ => false,
    };
    if !shortest_valid
        || (result == MateResultKind::Mate && (len == 0 || !solved))
        || (result != MateResultKind::Mate && len != 0)
        || (has_notes && (goal != MateGoal::Examine || result != MateResultKind::Mate))
    {
        return Err(KifuError::MateResult);
    }
    Ok(())
}

fn replay_mate_note(
    start: &Position,
    rules: Rules,
    check: MateCheck,
    principal_line: &[String],
    extra_plies: u8,
    note: &MateNote,
) -> Result<Vec<Position>, KifuError> {
    let len = principal_line.len();
    let ply = note.ply as usize;
    if ply >= len || note.alternative == principal_line[ply] {
        return Err(KifuError::MateNote);
    }
    let (branch, boards) = replay_mate(
        start,
        rules,
        check,
        principal_line[..ply]
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(note.alternative.as_str()))
            .chain(note.continuation.iter().map(String::as_str)),
    )?;
    let branch_wins = attacker_wins(&branch, start);
    let continuation_len = note.continuation.len();
    // Every replayed move changes the side to move, starting with the attacker.
    let attacking = ply % 2 == 0;
    let remaining = len - ply;
    let extra = usize::from(extra_plies);
    let limit = len + extra;
    let final_reply = len % 2 == 1 && remaining == 2;
    let full_line = continuation_len == remaining - 1 && branch_wins;
    let none = MateMerge::Status(MateMergeStatus::None);
    let unknown = MateMerge::Status(MateMergeStatus::Unknown);
    let merge_ply_valid = |j: u32| ply < j as usize && j as usize <= len;
    let merge_valid = |merge, explored| match merge {
        MateMerge::Ply(j) => merge_ply_valid(j),
        MateMerge::Status(MateMergeStatus::None) => explored,
        MateMerge::Status(MateMergeStatus::Unknown) => !explored,
    };
    let reply_line = |explored| {
        if explored {
            full_line
        } else {
            continuation_len == 0
        }
    };
    let valid = match note.detail {
        MateNoteDetail::Variation { merge, explored } => {
            !attacking && !final_reply && merge_valid(merge, explored) && reply_line(explored)
        }
        MateNoteDetail::FinalReplyVariation {
            merge, explored, ..
        } => !attacking && final_reply && merge_valid(merge, explored) && reply_line(explored),
        MateNoteDetail::Cook { merge, explored } => {
            attacking && remaining >= 2 && merge == none && explored && full_line
        }
        MateNoteDetail::NonLimiting { merge, .. } => {
            attacking && remaining >= 2 && merge_ply_valid(merge) && full_line
        }
        MateNoteDetail::SameLengthAttack { merge, explored } => {
            attacking && remaining >= 2 && merge == unknown && !explored && full_line
        }
        MateNoteDetail::FinalMoveCook => {
            attacking && remaining == 1 && continuation_len == 0 && branch_wins
        }
        MateNoteDetail::LongerCook { plies } => {
            attacking
                && extra > 0
                && limit <= 8192
                && remaining <= plies as usize
                && (plies as usize) < limit - ply
                && continuation_len > 0
                && continuation_len <= plies as usize
                && branch_wins
        }
        MateNoteDetail::Undecided { scope, .. } => {
            continuation_len == 0
                && match scope {
                    MateQueryScope::SameLength => true,
                    MateQueryScope::Longer => attacking && extra > 0 && limit <= 8192,
                }
        }
    };
    if !valid {
        return Err(KifuError::MateNote);
    }
    Ok(boards)
}

fn mate_board_sfens(positions: &[Position], start_ply: usize) -> Result<Vec<String>, KifuError> {
    positions
        .iter()
        .enumerate()
        .map(|(step, pos)| {
            let move_no = u32::try_from(1 + start_ply + step).map_err(|_| KifuError::MateResult)?;
            let setup = SetupPosition::new(pos.clone(), pos.lion_capture_square(), move_no)
                .map_err(KifuError::InvalidSfen)?;
            Ok(to_extended_sfen(&setup))
        })
        .collect()
}

/// Validate a completed engine search with the same referee and note rules as saved mate records.
/// Returns the principal boards and each note's boards starting at its branch point.
pub fn validate_mate_summary(
    problem_sfen: &str,
    rules: Rules,
    goal: MateGoal,
    check: MateCheck,
    extra_plies: u8,
    summary: &MateSearchSummary,
) -> Result<(Vec<String>, Vec<Vec<String>>), KifuError> {
    let start = canonical_position(problem_sfen, rules)?;
    validate_diagram(&start, DiagramKind::MateProblem)?;
    let (result, principal_line): (_, &[String]) = match &summary.outcome {
        MateCheckmateOutcome::Solved(moves) => (MateResultKind::Mate, moves),
        MateCheckmateOutcome::NoMate => (MateResultKind::NoMate, &[]),
        MateCheckmateOutcome::Timeout | MateCheckmateOutcome::NotImplemented => {
            (MateResultKind::Unknown, &[])
        }
    };
    let (game, boards) = replay_mate(
        &start,
        rules,
        check,
        principal_line.iter().map(String::as_str),
    )?;
    validate_mate_result(
        goal,
        result,
        summary.shortest,
        principal_line.len(),
        attacker_wins(&game, &start),
        !summary.notes.is_empty(),
    )?;
    let principal_boards = mate_board_sfens(&boards, 0)?;
    let note_boards = summary
        .notes
        .iter()
        .map(|note| {
            let boards = replay_mate_note(&start, rules, check, principal_line, extra_plies, note)?;
            let ply = note.ply as usize;
            mate_board_sfens(&boards[ply..], ply)
        })
        .collect::<Result<_, _>>()?;
    Ok((principal_boards, note_boards))
}

pub fn parse_editor_sfen(
    input: &str,
    rules: Rules,
    kind: DiagramKind,
) -> Result<String, KifuError> {
    let setup = parse_extended_sfen(input.trim(), rules.moves).map_err(KifuError::InvalidSfen)?;
    let position = setup
        .restore_position()
        .map_err(KifuError::RestorePosition)?;
    validate_diagram(&position, kind)?;
    Ok(to_extended_sfen(&setup))
}

pub fn normalize_score_to_black(score: Score, bound: Bound, side_to_move: Color) -> (Score, Bound) {
    if side_to_move == Color::Black {
        return (score, bound);
    }
    let score = match score {
        Score::Cp { value } => Score::Cp { value: -value },
        Score::Mate { sign, plies } => Score::Mate {
            sign: match sign {
                MateSign::Positive => MateSign::Negative,
                MateSign::Negative => MateSign::Positive,
            },
            plies,
        },
    };
    let bound = match bound {
        Bound::Exact => Bound::Exact,
        Bound::Lowerbound => Bound::Upperbound,
        Bound::Upperbound => Bound::Lowerbound,
    };
    (score, bound)
}

/// A game tree with a selected node, replayed game state and save state.
pub struct KifuSession {
    kifu: Kifu,
    game: Game,
    current_node: usize,
    path: Option<PathBuf>,
    dirty: bool,
}

impl KifuSession {
    pub fn new_initial(rules: Rules) -> Self {
        let setup = SetupPosition::new(Position::initial(), None, 1).expect("initial position");
        Self {
            kifu: Kifu::new(rules, to_extended_sfen(&setup)),
            game: Game::new(rules),
            current_node: 0,
            path: None,
            dirty: false,
        }
    }
    pub fn from_kifu(kifu: Kifu, path: Option<PathBuf>) -> Result<Self, KifuError> {
        let rules = kifu.rules();
        let game = Game::from_position(rules, canonical_position(kifu.start_sfen(), rules)?);
        Ok(Self {
            kifu,
            game,
            current_node: 0,
            path,
            dirty: false,
        })
    }
    pub fn from_usi_or_sfen(
        input: &str,
        rules: Rules,
        kind: DiagramKind,
    ) -> Result<Self, KifuError> {
        let words: Vec<_> = input.split_whitespace().collect();
        let (sfen, moves) = match words.as_slice() {
            ["position", "startpos", rest @ ..] => {
                let moves = match rest {
                    [] => &[][..],
                    ["moves", moves @ ..] => moves,
                    _ => return Err(KifuError::InvalidUsiPosition(input.into())),
                };
                (Self::new_initial(rules).kifu.0.start_sfen, moves)
            }
            ["position", "sfen", rest @ ..] => {
                match rest.iter().position(|word| *word == "moves") {
                    Some(index) => (rest[..index].join(" "), &rest[index + 1..]),
                    None => (rest.join(" "), &[][..]),
                }
            }
            ["position", ..] => return Err(KifuError::InvalidUsiPosition(input.into())),
            _ => (input.trim().to_owned(), &[][..]),
        };
        let setup = parse_extended_sfen(&sfen, rules.moves).map_err(KifuError::InvalidSfen)?;
        let position = setup
            .restore_position()
            .map_err(KifuError::RestorePosition)?;
        if kind == DiagramKind::StandardGame {
            validate_diagram(&position, kind)?;
        }
        let mut session = Self {
            kifu: Kifu::new(rules, to_extended_sfen(&setup)),
            game: Game::from_position(rules, position),
            current_node: 0,
            path: None,
            dirty: false,
        };
        for mv in moves {
            session.play_move(mv, None, false)?;
        }
        if kind == DiagramKind::MateProblem {
            // A royal-capture game has no defending royal left, even if the
            // final move changed the side to move.
            if matches!(
                session.game.result(),
                Some(GameResult::Win {
                    reason: minase_core::WinReason::RoyalCapture,
                    ..
                })
            ) {
                return Err(KifuError::MateRoyals);
            }
            validate_diagram(session.game.position(), kind)?;
        }
        session.dirty = false;
        Ok(session)
    }
    pub fn kifu(&self) -> &Kifu {
        &self.kifu
    }
    pub fn rules(&self) -> Rules {
        self.game.rules()
    }
    pub fn game(&self) -> &Game {
        &self.game
    }
    pub fn current_node(&self) -> usize {
        self.current_node
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn set_metadata(&mut self, metadata: Option<Metadata>) {
        if self.kifu.0.metadata != metadata {
            self.kifu.0.metadata = metadata;
            self.dirty = true;
        }
    }
    pub fn validate_for_mode(&self, kind: DiagramKind) -> Result<(), KifuError> {
        validate_diagram(self.game.position(), kind)
    }
    pub fn children_of(&self, node: usize) -> Result<Vec<(usize, String)>, KifuError> {
        if node >= self.kifu.0.nodes.len() {
            return Err(KifuError::NodeOutOfRange(node));
        }
        Ok(self
            .kifu
            .0
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent == Some(node))
            .map(|(i, n)| (i, n.usi.clone().expect("child move")))
            .collect())
    }
    pub fn main_line_nodes(&self) -> Vec<usize> {
        let mut nodes = vec![0];
        let mut current = 0;
        for (index, node) in self.kifu.0.nodes.iter().enumerate().skip(1) {
            if node.parent == Some(current) {
                nodes.push(index);
                current = index;
            }
        }
        nodes
    }
    fn path_to(&self, mut node: usize) -> Vec<usize> {
        let mut path = vec![node];
        while let Some(parent) = self.kifu.0.nodes[node].parent {
            path.push(parent);
            node = parent;
        }
        path.reverse();
        path
    }
    pub fn active_path_nodes(&self) -> Vec<usize> {
        self.path_to(self.current_node)
    }
    pub fn active_line_nodes(&self) -> Vec<usize> {
        let mut path = self.active_path_nodes();
        let mut current = self.current_node;
        for (index, node) in self.kifu.0.nodes.iter().enumerate().skip(current + 1) {
            if node.parent == Some(current) {
                path.push(index);
                current = index;
            }
        }
        path
    }
    pub fn play_usi_move(
        &mut self,
        usi_move: &str,
        elapsed_ms: Option<u64>,
    ) -> Result<usize, KifuError> {
        self.play_move(usi_move, elapsed_ms, true)
    }
    fn play_move(
        &mut self,
        input: &str,
        elapsed_ms: Option<u64>,
        canonical: bool,
    ) -> Result<usize, KifuError> {
        let start = parse_extended_sfen(self.kifu.start_sfen(), self.rules().moves)
            .map_err(KifuError::InvalidSfen)?
            .next_move_number();
        check_move_number(start, self.game.ply_count())?;
        let (mv, text) = prepare_move(&self.game, input, canonical)?;
        self.game.play(mv).map_err(KifuError::Game)?;
        let existing =
            self.kifu.0.nodes.iter().position(|n| {
                n.parent == Some(self.current_node) && n.usi.as_deref() == Some(&text)
            });
        self.current_node = match existing {
            Some(index) => index,
            None => {
                let index = self.kifu.0.nodes.len();
                self.kifu
                    .0
                    .nodes
                    .push(Node::new(Some(self.current_node), Some(text), elapsed_ms));
                self.dirty = true;
                index
            }
        };
        Ok(self.current_node)
    }
    pub fn record_evaluation(
        &mut self,
        node: usize,
        evaluation: Evaluation,
    ) -> Result<(), KifuError> {
        validate_evaluation(&evaluation)?;
        self.kifu
            .0
            .nodes
            .get_mut(node)
            .ok_or(KifuError::NodeOutOfRange(node))?
            .evaluations
            .push(evaluation);
        self.dirty = true;
        Ok(())
    }
    pub fn select_node(&mut self, node: usize) -> Result<(), KifuError> {
        if node >= self.kifu.0.nodes.len() {
            return Err(KifuError::NodeOutOfRange(node));
        }
        let rules = self.rules();
        let mut game =
            Game::from_position(rules, canonical_position(self.kifu.start_sfen(), rules)?);
        for index in self.path_to(node).into_iter().skip(1) {
            let input = self.kifu.0.nodes[index].usi.as_deref().expect("child move");
            let (mv, _) = prepare_move(&game, input, true)?;
            game.play(mv).map_err(KifuError::Game)?;
        }
        self.game = game;
        self.current_node = node;
        Ok(())
    }
    pub fn step_back(&mut self) -> bool {
        self.kifu.0.nodes[self.current_node]
            .parent
            .is_some_and(|parent| {
                self.select_node(parent).expect("validated path");
                true
            })
    }
    pub fn step_forward_main(&mut self) -> bool {
        let child = self
            .kifu
            .0
            .nodes
            .iter()
            .position(|n| n.parent == Some(self.current_node));
        child.is_some_and(|index| {
            self.select_node(index).expect("validated path");
            true
        })
    }
    pub fn go_to_root(&mut self) {
        self.select_node(0).expect("validated root");
    }
    pub fn to_usi_position_command(&self) -> String {
        crate::usi::UsiPositionSpec::sfen(
            self.kifu.start_sfen(),
            self.active_path_nodes()
                .into_iter()
                .skip(1)
                .map(|index| self.kifu.0.nodes[index].usi.clone().expect("child move"))
                .collect(),
        )
        .to_usi_command()
    }
    pub fn save_to(&mut self, path: &Path) -> Result<(), KifuError> {
        self.kifu.save_file(path)?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }
}
