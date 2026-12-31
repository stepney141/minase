//! Versioned, flat .mchu document. Only a successfully checked document can be serialized
//! through the public Kifu API.
use std::collections::HashSet;
use std::num::NonZeroU32;

use minase_core::notation::{
    sfen::{parse_extended_sfen, to_extended_sfen},
    usi,
};
use minase_core::{
    Color, Game, GameError, GameResult, GameStatus, GameUndo, Move, MoveGenerator, Position,
    RepetitionRule, Rules,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KifuError {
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
    #[error("missing root")]
    EmptyNodes,
    #[error("invalid root")]
    Root,
    #[error("invalid parent or missing move at node {0}")]
    Node(usize),
    #[error("duplicate sibling move at node {0}")]
    DuplicateBranch(usize),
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

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    schema_version: u32,
    rules: String,
    start_sfen: String,
    nodes: Vec<Node>,
    metadata: Option<Metadata>,
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
    #[serde(default)]
    mate_records: Vec<MateRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    parent: Option<usize>,
    usi: Option<String>,
    elapsed_ms: Option<u64>,
    comment: Option<String>,
    #[serde(default)]
    evaluations: Vec<Evaluation>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    played_at_ms: Option<u64>,
    black: Option<String>,
    white: Option<String>,
    result: Option<RecordedOutcome>,
    title: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum RecordedOutcome {
    BlackWin,
    Draw,
    WhiteWin,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct CanonicalRules(Rules);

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

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bookmark {
    node: usize,
    label: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Score {
    Cp { value: i32 },
    Mate { sign: MateSign, plies: u32 },
}

#[derive(Debug, Serialize, Deserialize)]
enum MateSign {
    #[serde(rename = "+")]
    Positive,
    #[serde(rename = "-")]
    Negative,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Bound {
    Exact,
    Lowerbound,
    Upperbound,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Perspective {
    Black,
    White,
    SideToMove,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct NetSha256(String);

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

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Evaluation {
    score: Score,
    bound: Bound,
    perspective: Perspective,
    depth: u32,
    nodes: u64,
    multipv: NonZeroU32,
    pv: Vec<String>,
    engine: String,
    net_sha256: Option<NetSha256>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateGoal {
    Any,
    Shortest,
    Examine,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateCheck {
    AllRoyals,
    AnyRoyal,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateResultKind {
    Mate,
    NoMate,
    Unknown,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum MateShortest {
    NotRequested,
    Exact { plies: NonZeroU32 },
    UpperBound { plies: NonZeroU32 },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum MateMerge {
    Ply(u32),
    Status(MateMergeStatus),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateMergeStatus {
    None,
    Unknown,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateQueryScope {
    SameLength,
    Longer,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MateUndecidedReason {
    MaxPly,
    NoWitness,
    ApproxImmediateWin,
    ApproxImmediateDraw,
    ApproxRepetition,
    ApproxMaxPly,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum MateNoteKind {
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

#[derive(Debug, Serialize, Deserialize)]
struct MateNote {
    ply: u32,
    alternative: String,
    #[serde(default)]
    continuation: Vec<String>,
    #[serde(flatten)]
    kind: MateNoteKind,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MateRecord {
    rules: String,
    start_sfen: String,
    mate_goal: MateGoal,
    mate_check: MateCheck,
    mate_cook_extra_plies: u8,
    result: MateResultKind,
    shortest: MateShortest,
    principal_line: Vec<String>,
    #[serde(default)]
    mate_notes: Vec<MateNote>,
}

/// A document with canonical rule strings, positions, and a checked game tree.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct Kifu(Document);

impl Kifu {
    pub fn from_json(input: &str) -> Result<Self, KifuError> {
        #[derive(Deserialize)]
        struct Header {
            format: String,
            schema_version: u32,
        }
        let header: Header = serde_json::from_str(input)?;
        if header.format != "minase-chu-kifu" {
            return Err(KifuError::Format);
        }
        if header.schema_version != 1 {
            return Err(KifuError::SchemaVersion(header.schema_version));
        }
        let document: Document = serde_json::from_str(input)?;
        document.check()?;
        Ok(Self(document))
    }

    pub fn to_json(&self) -> Result<String, KifuError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

fn start(rules: &str, sfen: &str) -> Result<(Rules, Position), KifuError> {
    let parsed = CanonicalRules::try_from(rules.to_owned())?.0;
    let setup = parse_extended_sfen(sfen, parsed.moves).map_err(KifuError::InvalidSfen)?;
    if to_extended_sfen(&setup) != sfen {
        return Err(KifuError::NonCanonicalSfen);
    }
    Ok((
        parsed,
        setup
            .restore_position()
            .map_err(KifuError::RestorePosition)?,
    ))
}

fn canonical_move(game: &Game, text: &str, generator: &MoveGenerator) -> Result<Move, KifuError> {
    if game.status() != GameStatus::Ongoing {
        return Err(KifuError::Terminal);
    }
    let mv = usi::parse(game.position(), text).map_err(KifuError::InvalidMove)?;
    let canonical =
        usi::text(game.position(), mv, generator).map_err(|_| KifuError::IllegalMove(mv))?;
    if canonical != text {
        return Err(KifuError::NonCanonicalMove(text.to_owned()));
    }
    Ok(mv)
}

impl Document {
    fn check(&self) -> Result<(), KifuError> {
        let (rules, position) = start(&self.rules, &self.start_sfen)?;
        let root = self.nodes.first().ok_or(KifuError::EmptyNodes)?;
        if root.parent.is_some() || root.usi.is_some() || root.elapsed_ms.is_some() {
            return Err(KifuError::Root);
        }
        for node in &self.nodes {
            for evaluation in &node.evaluations {
                for text in &evaluation.pv {
                    // The USI parser checks the square grammar independently of move legality.
                    if text.ends_with(['=', '?']) || usi::parse(&position, text).is_err() {
                        return Err(KifuError::EvaluationPv(text.clone()));
                    }
                }
            }
        }
        let mut children = vec![Vec::new(); self.nodes.len()];
        let mut branches = HashSet::new();
        for (index, node) in self.nodes.iter().enumerate().skip(1) {
            let parent = node
                .parent
                .filter(|&p| p < index)
                .ok_or(KifuError::Node(index))?;
            let text = node.usi.as_deref().ok_or(KifuError::Node(index))?;
            if !branches.insert((parent, text)) {
                return Err(KifuError::DuplicateBranch(index));
            }
            children[parent].push((index, text));
        }
        for bookmark in &self.bookmarks {
            if bookmark.node >= self.nodes.len() {
                return Err(KifuError::Bookmark(bookmark.node));
            }
        }

        // Each frame owns the undo for its incoming edge. Siblings share one Game
        // and see exactly the history of their common parent.
        struct Frame {
            node: usize,
            next_child: usize,
            undo: Option<GameUndo>,
        }
        let mut game = Game::from_position(rules, position);
        let generator = MoveGenerator::new(rules.moves);
        let mut stack = vec![Frame {
            node: 0,
            next_child: 0,
            undo: None,
        }];
        while let Some(frame) = stack.last_mut() {
            if let Some(&(index, text)) = children[frame.node].get(frame.next_child) {
                frame.next_child += 1;
                let mv = canonical_move(&game, text, &generator)?;
                let (_, undo) = game.play_with_undo(mv).map_err(KifuError::Game)?;
                stack.push(Frame {
                    node: index,
                    next_child: 0,
                    undo: Some(undo),
                });
            } else if let Some(frame) = stack.pop()
                && let Some(undo) = frame.undo
            {
                game.unplay(undo);
            }
        }
        for record in &self.mate_records {
            record.check()?;
        }
        Ok(())
    }
}

impl MateRecord {
    fn check(&self) -> Result<(), KifuError> {
        let (mut rules, position) = start(&self.rules, &self.start_sfen)?;
        let attacker = position.side_to_move();
        if !matches!(position.royal_pieces(attacker.opposite()).popcount(), 1 | 2) {
            return Err(KifuError::MateRoyals);
        }
        if matches!(
            (&self.mate_goal, &self.result, &self.shortest),
            (
                MateGoal::Any,
                _,
                MateShortest::Exact { .. } | MateShortest::UpperBound { .. }
            ) | (
                MateGoal::Shortest | MateGoal::Examine,
                MateResultKind::Mate,
                MateShortest::NotRequested
            )
        ) {
            return Err(KifuError::MateResult);
        }
        for note in &self.mate_notes {
            if note.ply as usize >= self.principal_line.len() {
                return Err(KifuError::MateNote);
            }
        }
        // A mate line starts at the diagram. Reject the first recurrence ourselves,
        // before the inner fourfold game referee can adjudicate one.
        rules.repetition = RepetitionRule::FourfoldDraw;
        let mut seen = HashSet::from([position.clone()]);
        let mut game = Game::from_position(rules, position);
        let generator = MoveGenerator::new(rules.moves);
        for (index, text) in self.principal_line.iter().enumerate() {
            for note in self
                .mate_notes
                .iter()
                .filter(|note| note.ply as usize == index)
            {
                let mut branch = game.clone();
                let mut branch_seen = seen.clone();
                for (offset, text) in std::iter::once(&note.alternative)
                    .chain(&note.continuation)
                    .enumerate()
                {
                    self.play_checked(&mut branch, text, &generator, attacker)?;
                    if !branch_seen.insert(branch.position().clone()) {
                        return Err(KifuError::MateRecurrence(index + offset + 1));
                    }
                }
            }
            self.play_checked(&mut game, text, &generator, attacker)?;
            if !seen.insert(game.position().clone()) {
                return Err(KifuError::MateRecurrence(index + 1));
            }
        }
        if matches!(self.result, MateResultKind::Mate)
            && !matches!(game.status(), GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker)
        {
            return Err(KifuError::MateResult);
        }
        match (&self.result, &self.shortest) {
            (
                MateResultKind::Mate,
                MateShortest::Exact { plies } | MateShortest::UpperBound { plies },
            ) if plies.get() as usize != self.principal_line.len() => {
                return Err(KifuError::MateResult);
            }
            (MateResultKind::Mate, _) if self.principal_line.is_empty() => {
                return Err(KifuError::MateResult);
            }
            (MateResultKind::NoMate | MateResultKind::Unknown, MateShortest::NotRequested)
                if self.principal_line.is_empty() => {}
            (MateResultKind::NoMate | MateResultKind::Unknown, _) => {
                return Err(KifuError::MateResult);
            }
            _ => {}
        }
        Ok(())
    }

    fn play_checked(
        &self,
        game: &mut Game,
        text: &str,
        generator: &MoveGenerator,
        attacker: Color,
    ) -> Result<(), KifuError> {
        let mv = canonical_move(game, text, generator)?;
        let before = game.position();
        let attacking = before.side_to_move() == attacker;
        let any_royal = matches!(self.mate_check, MateCheck::AnyRoyal)
            && before.royal_pieces(attacker.opposite()).popcount() == 2;
        let gives_check = attacking && !any_royal && before.gives_check(generator, mv);
        game.play(mv).map_err(KifuError::Game)?;
        if attacking {
            let after = game.position();
            let royals = after.royal_pieces(attacker.opposite());
            if !(royals.is_empty()
                || gives_check
                || (any_royal
                    && royals.iter().any(|royal| {
                        !after
                            .attackers_to_by(attacker, royal, after.occupied())
                            .is_empty()
                    })))
            {
                return Err(KifuError::MateCheck);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
