//! 上界を審判で検査し、その問題の分岐の証明書だけを順に受け入れる。
//! 再生するのは目録に載る証明書だけで、試行の詳細は証明に使わない。

use std::collections::HashSet;
use std::fmt;
use std::path::Path;

use minase_core::{Move, notation::sfen};
use serde::{Deserialize, Serialize};

use crate::bounded_check::{self, EntryError};
use crate::certificate::{
    BranchHeader, BranchId, BranchRecord, FormatError, Kind, Manifest, Problem, ProblemDigest,
    UPPER, UpperHeader, UpperRecord, branch_name, digest_text, problem_digest, temporary_branch_name,
};
use crate::chu::Key;
use crate::graph::{Ply, Stage, Stop, Visits};
use crate::puzzle::{Puzzle, parse_position};
use crate::resources::Memory;
use crate::upper;
use crate::verify::{Claim, Rejection, Sharing, Verifier, WalkOptions, WitnessRule};

mod comparison;
pub use comparison::{ExitCounts, ProbeRequest, count_exits, start_probe};

#[derive(Debug)]
pub enum Error {
    Format(FormatError),
    Upper(upper::Error),
    Puzzle(Box<dyn std::error::Error>),
    Branch(Rejection),
    Rules,
    MissingUpper,
    DiagnosticUpper,
    BranchList,
    UnknownBranch(BranchId),
    Duplicate(BranchId),
    ProbeCutoff { upto: u64, available: usize },
    OwnProof(BranchId),
    Reference(u64),
    ExhaustionGrace,
    Number { expected: u64, got: u64 },
    Count { field: &'static str, expected: u64, got: u64 },
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Format(FormatError::Digest(_)) => "sha256_mismatch",
            Self::Format(FormatError::ProblemMismatch) => "problem_mismatch",
            Self::Format(FormatError::Reference(_)) | Self::Reference(_) => "invalid_reference",
            Self::Format(_) => "certificate_format",
            Self::Upper(_) => "upper_strategy",
            Self::Puzzle(_) => "puzzle",
            Self::Branch(Rejection::AttackerWin { .. }) => "attacker_win",
            Self::Branch(Rejection::MissingReply { .. }) => "missing_reply",
            Self::Branch(Rejection::IllegalReply { .. }) => "illegal_reply",
            Self::Branch(Rejection::Stopped(stop)) => stop.code(),
            Self::Rules => "rules",
            Self::MissingUpper | Self::DiagnosticUpper => "missing_or_unexpected_upper",
            Self::BranchList => "branch_list",
            Self::UnknownBranch(_) => "unknown_branch",
            Self::Duplicate(_) => "duplicate_branch",
            Self::ProbeCutoff { .. } => "probe_cutoff",
            Self::OwnProof(_) => "own_proof",
            Self::ExhaustionGrace => "excluded_exhaustion_grace",
            Self::Number { .. } => "certificate_number",
            Self::Count { .. } => "certificate_count",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(f),
            Self::Upper(error) => error.fmt(f),
            Self::Puzzle(error) => error.fmt(f),
            Self::Branch(error) => error.fmt(f),
            Self::Rules => f.write_str("certificates require JCSA (R1), without prior game history"),
            Self::MissingUpper => f.write_str("normal verification requires an upper certificate"),
            Self::DiagnosticUpper => f.write_str("branch-only diagnostics require a diagnostic manifest"),
            Self::BranchList => f.write_str("manifest departures do not match the enumerated checks"),
            Self::UnknownBranch(branch) => write!(f, "unknown departure {branch:?}"),
            Self::Duplicate(branch) => write!(f, "duplicate proof for departure {branch:?}"),
            Self::ProbeCutoff { upto, available } => write!(f, "--upto {upto} exceeds the {available} saved certificates"),
            Self::OwnProof(branch) => write!(f, "{branch:?} already has a certificate; use --exclude-dependents"),
            Self::Reference(number) => write!(f, "reference {number} does not name an earlier checked kind-0 certificate"),
            Self::ExhaustionGrace => f.write_str("a bounded certificate cannot start during piece-exhaustion grace"),
            Self::Number { expected, got } => write!(f, "expected certificate {expected}, got {got}"),
            Self::Count { field, expected, got } => write!(f, "checked {field} is {got}, certificate says {expected}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::Upper(error) => Some(error),
            Self::Puzzle(error) => Some(error.as_ref()),
            Self::Branch(error) => Some(error),
            _ => None,
        }
    }
}

impl From<FormatError> for Error {
    fn from(error: FormatError) -> Self { Self::Format(error) }
}
impl From<Rejection> for Error {
    fn from(error: Rejection) -> Self { Self::Branch(error) }
}
impl From<upper::Error> for Error {
    fn from(error: upper::Error) -> Self { Self::Upper(error) }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inspection {
    pub branches: Vec<BranchId>,
    pub problem_sha256: String,
    pub upper: Option<UpperRecord>,
}

pub fn inspect(problem: &Problem, upper_file: Option<&Path>) -> Result<Inspection, Error> {
    let digest = upper_file.map(crate::certificate::sha256_file).transpose().map_err(FormatError::Io)?;
    let (_, branches, verified, problem_id) = prepare(problem, upper_file.zip(digest.as_deref()))?;
    let upper = verified.zip(digest).map(|(verified, sha256)| UpperRecord {
        file: UPPER.to_owned(), sha256, height: verified.height, vertices: verified.vertices,
    });
    Ok(Inspection { branches, upper, problem_sha256: digest_text(problem_id) })
}

fn prepare(
    problem: &Problem,
    upper_file: Option<(&Path, &str)>,
) -> Result<(Puzzle, Vec<BranchId>, Option<upper::Verified>, ProblemDigest), Error> {
    if problem.rules != "JCSA" { return Err(Error::Rules); }
    let initial = parse_position(&problem.sfen).map_err(Error::Puzzle)?;
    let lion = initial.lion_capture_square();
    let setup = sfen::SetupPosition::new(initial, lion, 1).map_err(|error| Error::Puzzle(error.into()))?;
    let problem_id = problem_digest(problem, &sfen::to_extended_sfen(&setup), upper_file.map(|(_, sha)| sha));
    let (initial, _, _) = setup.into_parts();
    let verified = upper_file.map(|(path, sha)| -> Result<_, Error> {
        let (header, attacks) = UpperHeader::open(path, Some(sha))?;
        Ok(upper::check(&initial, &problem.line, problem.upper_bound, header, attacks)?)
    }).transpose()?;
    let puzzle = Puzzle::from_csv(initial, &problem.line).map_err(Error::Puzzle)?;
    // In diagnostics this only checks that the supplied line replays. It does
    // not imply that all defences can actually be mated in the claimed bound.
    count("line plies", problem.upper_bound, puzzle.deadline() + 1)?;
    let branches = puzzle.departures(&puzzle.board).into_iter().map(|(ply, mv)| BranchId::new(ply, mv)).collect();
    Ok((puzzle, branches, verified, problem_id))
}

fn count(field: &'static str, expected: u64, got: u64) -> Result<(), Error> {
    if expected != got { Err(Error::Count { field, expected, got }) } else { Ok(()) }
}

pub struct Session {
    puzzle: Puzzle,
    problem_id: ProblemDigest,
    verifier: Verifier<Key>,
    branches: Vec<BranchId>,
    accepted: Vec<Option<Kind>>,
    covered: HashSet<BranchId>,
    deadline: Ply,
    checked_vertices: u64,
    upper_vertices: u64,
    diagnostic: bool,
}

#[derive(Serialize)]
pub struct Summary {
    pub ok: bool,
    pub complete: bool,
    pub coverage_complete: bool,
    pub diagnostic: bool,
    pub upper_bound: Ply,
    pub branch_count: usize,
    pub certificate_count: usize,
    pub by_kind: [usize; 3],
    pub uncovered: Vec<BranchId>,
    pub checked_vertices: u64,
    pub upper_vertices: u64,
    pub elapsed_seconds: f64,
}

impl Session {
    pub fn start(dir: &Path, manifest: &Manifest, diagnostic: bool) -> Result<Self, Error> {
        let upper = match (&manifest.upper, diagnostic) {
            (None, true) => None,
            (Some(record), false) => Some(record),
            (None, false) => return Err(Error::MissingUpper),
            (Some(_), true) => return Err(Error::DiagnosticUpper),
        };
        let path = dir.join(UPPER);
        let (puzzle, branches, verified, problem_id) = prepare(&manifest.problem, upper.map(|record| (path.as_path(), record.sha256.as_str())))?;
        if branches != manifest.branches { return Err(Error::BranchList); }
        if digest_text(problem_id) != manifest.problem_sha256 { return Err(FormatError::ProblemMismatch.into()); }
        if let Some((verified, record)) = verified.zip(upper) {
            count("upper height", record.height, verified.height)?;
            count("upper vertices", record.vertices, verified.vertices)?;
        }
        let deadline = verified.map_or_else(|| puzzle.deadline(), |result| result.height - 1);
        Ok(Self { puzzle, problem_id, verifier: Verifier::new(Sharing::Exits), branches, accepted: Vec::new(),
            covered: HashSet::new(), deadline, checked_vertices: 0,
            upper_vertices: verified.map_or(0, |result| result.vertices), diagnostic })
    }

    pub fn replay(
        &mut self,
        dir: &Path,
        manifest: &Manifest,
        observe: impl FnMut(Move, Move, &mut Memory) -> Result<(), Stop>,
    ) -> Result<(), Error> {
        self.replay_records(dir, &manifest.certificates, &[], observe)
    }

    fn replay_records(
        &mut self,
        dir: &Path,
        records: &[BranchRecord],
        excluded: &[u64],
        mut observe: impl FnMut(Move, Move, &mut Memory) -> Result<(), Stop>,
    ) -> Result<(), Error> {
        for record in records {
            if record.file != branch_name(record.number) { return Err(FormatError::Inconsistent("branch filename").into()); }
            if excluded.binary_search(&record.number).is_ok() {
                self.expect_number(record.number)?;
                self.verifier.advance_without_witness().map_err(Rejection::from)?;
                self.accepted.push(None);
            } else {
                self.verify_file(&dir.join(&record.file), record.number, Some(record), None, &mut observe)?;
            }
        }
        Ok(())
    }

    fn expect_number(&self, got: u64) -> Result<(), Error> {
        let expected = self.accepted.len() as u64 + 1;
        if got == expected { Ok(()) } else { Err(Error::Number { expected, got }) }
    }

    pub fn verify_temporary(&mut self, dir: &Path, number: u64) -> Result<(), Error> {
        self.verify_file(&dir.join(temporary_branch_name(number)), number, None, None, |_, _, _| Ok(()))
    }

    fn verify_file(
        &mut self,
        path: &Path,
        number: u64,
        record: Option<&BranchRecord>,
        trial: Option<BranchId>,
        mut observe: impl FnMut(Move, Move, &mut Memory) -> Result<(), Stop>,
    ) -> Result<(), Error> {
        self.expect_number(number)?;
        let (header, mut replies) = BranchHeader::open(path, record.map(|record| record.sha256.as_str()), number)?;
        if header.problem != self.problem_id { return Err(FormatError::ProblemMismatch.into()); }
        if record.is_some_and(|record| !header.matches(record)) {
            return Err(FormatError::Inconsistent("manifest entry").into());
        }
        if trial.is_some_and(|branch| branch != header.branch || header.kind == Kind::Bounded) {
            return Err(FormatError::Inconsistent("probe branch or graph claim").into());
        }
        if header.kind == Kind::Bounded && let Some(&reference) = header.references.first() {
            return Err(Error::Reference(reference));
        }
        if self.branches.binary_search_by_key(&header.branch.order_key(), |item| item.order_key()).is_err() {
            return Err(Error::UnknownBranch(header.branch));
        }
        if self.covered.contains(&header.branch) { return Err(Error::Duplicate(header.branch)); }
        for &reference in &header.references {
            if self.accepted.get((reference - 1) as usize).copied().flatten() != Some(Kind::Closed) {
                return Err(Error::Reference(reference));
            }
        }
        let board = &self.puzzle.board;
        let branch = self.puzzle.branch(board, header.branch.ply, header.branch.departure.0, true).map_err(Error::Puzzle)?;
        let mut visits = Visits::new(u64::MAX);
        let (vertices, consumed, proof) = match header.kind {
            Kind::Bounded => {
                let remaining = self.deadline - branch.ply;
                if header.limit != remaining {
                    return Err(FormatError::Inconsistent("remaining plies").into());
                }
                let start = bounded_check::departure(board, branch.before, branch.departure, &mut visits, Stage::Check)
                    .map_err(|error| match error {
                        EntryError::ExhaustionGrace => Error::ExhaustionGrace,
                        EntryError::Stopped(stop) => Rejection::from(stop).into(),
                    })?;
                let checked = bounded_check::verify::<_, Error>(
                    board, start, branch.departure, branch.ply, remaining, &mut visits, 0,
                    |previous, memory| {
                        let reply = replies.take()?;
                        if let Some(reply) = reply { observe(previous, reply, memory).map_err(Rejection::from)?; }
                        Ok(reply)
                    },
                )?;
                (checked.vertices, checked.replies, None)
            }
            kind => {
                let claim = if kind == Kind::Closed { Claim::Closed } else { Claim::Through(self.deadline) };
                let checked = self.verifier.walk::<_, Error>(
                    board, &branch,
                    WalkOptions { references: Some(&header.references), ..WalkOptions::new(claim, usize::MAX) },
                    &mut visits, |_| Ok(replies.take()?), observe,
                );
                (checked.stats.vertices as u64, checked.stats.replies, Some(checked.result?))
            }
        };
        replies.finish()?;
        count("branch vertices", header.vertices, vertices)?;
        count("branch replies", header.replies, consumed)?;
        if header.kind == Kind::Timed && header.limit != self.deadline {
            return Err(FormatError::Inconsistent("deadline").into());
        }
        if let Some(proof) = proof {
            self.verifier.publish(proof, 0, |_| Ok(())).1.map_err(Rejection::from)?;
        } else {
            self.verifier.advance_without_witness().map_err(Rejection::from)?;
        }
        self.checked_vertices += vertices;
        self.accepted.push(Some(header.kind));
        self.covered.insert(header.branch);
        Ok(())
    }

    pub fn problem_id(&self) -> ProblemDigest { self.problem_id }

    pub fn witness_rule(&self) -> WitnessRule { self.verifier.witness_rule() }

    // The bounded generator does not need the graph witnesses. It still
    // checks the binding independently from the checker that replays them.
    pub fn check_problem_headers(&self, dir: &Path, manifest: &Manifest) -> Result<(), Error> {
        for record in &manifest.certificates {
            BranchHeader::check_problem(&dir.join(branch_name(record.number)), self.problem_id)?;
        }
        Ok(())
    }

    pub fn into_generation(self) -> (Puzzle, Verifier<Key>) { (self.puzzle, self.verifier) }

    pub fn summary(&self, elapsed_seconds: f64) -> Summary {
        let uncovered: Vec<_> = self.branches.iter().filter(|branch| !self.covered.contains(branch)).copied().collect();
        let mut by_kind = [0; 3];
        for &kind in self.accepted.iter().flatten() { by_kind[usize::from(u8::from(kind))] += 1; }
        let coverage_complete = uncovered.is_empty();
        let complete = !self.diagnostic && coverage_complete;
        Summary { ok: complete || self.diagnostic, complete, coverage_complete, diagnostic: self.diagnostic,
            upper_bound: self.deadline + 1, branch_count: self.branches.len(), certificate_count: self.covered.len(),
            by_kind, uncovered, checked_vertices: self.checked_vertices + self.upper_vertices,
            upper_vertices: self.upper_vertices, elapsed_seconds }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckRequest { pub number: u64 }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckResponse {
    pub ok: bool,
    pub diagnostic: bool,
    pub witness_rule: WitnessRule,
    pub vm_hwm_kib: u64,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests;
