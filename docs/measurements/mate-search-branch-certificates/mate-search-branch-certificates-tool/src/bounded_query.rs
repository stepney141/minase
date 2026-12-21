use std::collections::HashMap;
use std::error::Error;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::mem::size_of;
use std::num::{NonZeroU64, NonZeroUsize};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use minase_core::Move;
use minase_core::notation::usi;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::bounded_check::{self, EntryError};
use crate::bounded_rebuild::rebuild;
use crate::certificate::{BranchId, CsvMove, Kind, Problem, TrialResult};
use crate::chu::{Chu, Key};
use crate::durable::{CandidateProof, Flags, executable_path, require_certificate_policy};
use crate::graph::{Branch, Outcome, Ply, Stage, Stop, Visits};
use crate::puzzle::{csv_move, format_move, parse_position};
use crate::resources::Memory;
use crate::verify::Rejection;
use crate::utf8;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

#[cfg(test)]
mod tests;

pub(crate) struct Settings {
    query: PathBuf,
    visits: NonZeroU64,
    hash_mib: NonZeroUsize,
    rebuild_visits: NonZeroU64,
    memory_budget: Option<usize>,
}

impl Settings {
    pub(crate) fn parse(args: &[OsString]) -> Result<(Flags, Self)> {
        let (args, rest) = args.as_chunks::<2>();
        if !rest.is_empty() { return Err("missing bounded option value".into()); }
        let mut flags = Flags::default();
        let (mut timed, mut exits) = (None, None);
        let (mut query, mut visits, mut hash_mib, mut rebuild_visits, mut memory_budget) = (None, None, None, None, None);
        for [flag, value] in args {
            let flag = utf8(flag)?;
            if flags.argument(flag, value)? { continue; }
            let repeated = match flag {
                "--query" => query.replace(PathBuf::from(value)).is_some(),
                "--exit" => timed.replace(utf8(value)? == "timed").is_some(),
                "--sharing" => exits.replace(utf8(value)? == "exits").is_some(),
                "--visits" => visits.replace(utf8(value)?.parse()?).is_some(),
                "--hash-mib" => hash_mib.replace(utf8(value)?.parse()?).is_some(),
                "--rebuild-visits" => rebuild_visits.replace(utf8(value)?.parse()?).is_some(),
                "--memory-budget-mib" => memory_budget.replace(utf8(value)?.parse::<usize>()?
                    .checked_mul(1 << 20).ok_or("memory budget is too large")?).is_some(),
                other => return Err(format!("unknown bounded option: {other}").into()),
            };
            if repeated { return Err(format!("repeated option: {flag}").into()); }
        }
        require_certificate_policy(timed == Some(true), exits == Some(true))?;
        let query = executable_path(&query.ok_or("bounded requires --query")?)?;
        Ok((flags, Self { query,
            visits: visits.ok_or("bounded requires --visits")?, hash_mib: hash_mib.ok_or("bounded requires --hash-mib")?,
            rebuild_visits: rebuild_visits.ok_or("bounded requires --rebuild-visits")?, memory_budget }))
    }

    pub(crate) fn query_path(&self) -> &Path { &self.query }
}

pub(crate) struct Workspace {
    dir: PathBuf,
    puzzle: PathBuf,
}

impl Workspace {
    pub(crate) fn new(dir: &Path, problem: &Problem) -> Result<Self> {
        let template = dir.join(".bounded-query.tmp-XXXXXX");
        let mut template = CString::new(template.as_os_str().as_bytes())?.into_bytes_with_nul();
        // SAFETY: mkdtemp replaces the trailing Xs in the writable NUL-terminated template.
        if unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) }.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let dir = PathBuf::from(OsStr::from_bytes(CStr::from_bytes_with_nul(&template)?.to_bytes()));
        let workspace = Self { puzzle: dir.join("puzzle.usi.tmp"), dir };
        let mut out = BufWriter::new(File::create_new(&workspace.puzzle)?);
        let mut game = Chu::initial_game(parse_position(&problem.sfen)?);
        let generator = minase_core::MoveGenerator::new(game.rules().moves);
        writeln!(out, "{}", problem.sfen)?;
        for &CsvMove(mv) in &problem.line {
            writeln!(out, "{}", usi::text(game.position(), mv, &generator)?)?;
            game.play(mv)?;
        }
        out.flush()?;
        Ok(workspace)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode { Fresh, History }

impl Mode {
    fn arg(self) -> &'static str { match self { Self::Fresh => "fresh", Self::History => "history" } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Decision { Mate, NoMate, EndsWithoutAttackerWin, AttackerWinsByDeparture, ExcludedExhaustionGrace, Unknown }

#[derive(Deserialize)]
struct Fields {
    ply: Ply,
    #[serde(rename = "move")]
    departure: CsvMove,
    mode: Mode,
    upper: Ply,
    remaining: Ply,
    outcome: Decision,
    visit_limit: NonZeroU64,
    hash_mib: NonZeroUsize,
    mate_plies: Option<Ply>,
    reason: Option<String>,
}

struct Report { json: Value, fields: Fields }

fn query(
    settings: &Settings,
    puzzle: &Path,
    branch: BranchId,
    deadline: Ply,
    mode: Mode,
    replies: Option<&Path>,
) -> Result<Report> {
    let mut command = Command::new(&settings.query);
    command.arg("--puzzle").arg(puzzle)
        .args(["--ply", &branch.ply.to_string(), "--move", &format_move(branch.departure.0),
            "--mode", mode.arg(), "--visits", &settings.visits.to_string(), "--hash-mib", &settings.hash_mib.to_string()]);
    if let Some(path) = replies { command.arg("--replies-out").arg(path); }
    let output = command.output()?;
    if !output.status.success() {
        return Err(format!("bounded query {mode:?} failed for {branch:?} ({}): {}", output.status, String::from_utf8_lossy(&output.stderr)).into());
    }
    let json: Value = serde_json::from_slice(&output.stdout)?;
    let fields = Fields::deserialize(&json)?;
    if (fields.ply, fields.departure, fields.mode, fields.upper, fields.remaining, fields.visit_limit, fields.hash_mib)
        != (branch.ply, branch.departure, mode, deadline + 1, deadline - branch.ply, settings.visits, settings.hash_mib)
    {
        return Err(format!("bounded query returned mismatched parameters for {branch:?}: {json}").into());
    }
    if (fields.outcome == Decision::Mate) != fields.mate_plies.is_some()
        || (mode == Mode::History && fields.outcome == Decision::ExcludedExhaustionGrace)
        || fields.mate_plies.is_some_and(|plies| plies == 0 || plies > fields.remaining)
        || (fields.outcome == Decision::Unknown && fields.reason.as_deref().is_none_or(str::is_empty))
    {
        return Err(format!("bounded query returned an invalid result for {branch:?}: {json}").into());
    }
    Ok(Report { json, fields })
}

#[derive(Default)]
struct Hints { by_position: HashMap<Key, Move>, ignored_rows: usize }

fn read_hints(path: &Path, memory: &mut Memory) -> Result<Option<Hints>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(Hints::default())),
        Err(error) => return Err(error.into()),
    };
    let mut file = BufReader::new(file);
    let mut hints = Hints::default();
    let mut line = Vec::new();
    while file.read_until(b'\n', &mut line)? != 0 {
        let parsed = std::str::from_utf8(&line).ok()
            .and_then(|line| line.trim_end_matches(['\r', '\n']).split_once('\t'))
            .and_then(|(sfen, reply)| Some((parse_position(sfen).ok()?, csv_move(reply).ok()?)));
        line.clear();
        if let Some((position, reply)) = parsed {
            let key = Key::from_position(&position);
            if let Some(last) = hints.by_position.get_mut(&key) { *last = reply; }
            else {
                match memory.reserve_map(&mut hints.by_position, 1) {
                    Ok(()) => { hints.by_position.insert(key, reply); }
                    Err(Stop::MemoryBudget) => return Ok(None),
                    Err(stop) => return Err(stop.code().into()),
                }
            }
        } else {
            hints.ignored_rows += 1;
        }
    }
    Ok(Some(hints))
}

pub(crate) struct Attempt {
    pub(crate) proof: Option<CandidateProof<Move>>,
    pub(crate) result: TrialResult,
    pub(crate) reason: String,
    pub(crate) mate_plies: Option<Ply>,
    pub(crate) row: Value,
}

impl Attempt {
    fn reason(&mut self, reason: &str) { self.reason = reason.to_owned(); }

    fn prove(&mut self, remaining: Ply, vertices: u64, replies: Vec<Move>, reason: &str) {
        self.result = TrialResult::Verified;
        self.reason(reason);
        self.proof = Some(CandidateProof { kind: Kind::Bounded, limit: remaining, vertices, references: vec![], replies });
    }

    fn confirm_mate(&mut self, fresh_departure_win: bool, report: &Fields) -> Result<()> {
        let history_plies = match (fresh_departure_win, report.outcome) {
            (true, Decision::AttackerWinsByDeparture) => 0,
            (false, Decision::Mate) => report.mate_plies.ok_or("missing mate length in history query")?,
            (_, Decision::Unknown) => {
                let reason = report.reason.as_deref().ok_or("missing stop reason in history query")?;
                self.reason = format!("history_{reason}");
                return Ok(());
            }
            (false, Decision::NoMate) => {
                self.reason("fresh_mate_only");
                return Ok(());
            }
            (_, Decision::ExcludedExhaustionGrace) => return Err("history query excluded exhaustion grace".into()),
            _ => {
                self.reason("departure_disagreement");
                return Ok(());
            }
        };
        self.result = TrialResult::EarlyMateConfirmed;
        self.reason("early_mate_confirmed");
        self.mate_plies = Some(history_plies);
        Ok(())
    }
}

pub(crate) fn attempt(
    settings: &Settings,
    workspace: &Workspace,
    board: &Chu,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    deadline: Ply,
) -> Result<Attempt> {
    let branch_id = BranchId::new(branch.ply, branch.departure);
    let remaining = deadline - branch.ply;
    let mut row = json!({"strategy": "bounded", "ply": branch.ply, "move": format_move(branch.departure),
        "deadline_ply": deadline, "remaining": remaining, "visit_limit": settings.visits, "hash_mib": settings.hash_mib,
        "rebuild_visit_limit": settings.rebuild_visits, "memory_budget_bytes": settings.memory_budget,
        "fresh_query": null, "history_query": null});
    crate::describe_generation_options(&mut row, None);
    let mut result = Attempt { proof: None, result: TrialResult::Unresolved, reason: String::new(), mate_plies: None, row: Value::Null };
    let start = bounded_check::departure(board, branch.before, branch.departure, &mut Visits::new(u64::MAX), Stage::Check);
    match start {
        Err(EntryError::ExhaustionGrace) => { result.result = TrialResult::Excluded; result.reason("excluded_exhaustion_grace"); }
        Err(EntryError::Stopped(stop)) => return Err(stop.code().into()),
        Ok(Outcome::SafeTerminal) => result.prove(remaining, 0, vec![], "ends_without_attacker_win"),
        Ok(Outcome::AttackerWin) => {
            let history = query(settings, &workspace.puzzle, branch_id, deadline, Mode::History, None)?;
            result.confirm_mate(true, &history.fields)?;
            row["history_query"] = history.json;
        }
        Ok(landing @ Outcome::Ongoing(_)) => {
            let hint_path = workspace.dir.join("replies.tmp");
            let fresh = query(settings, &workspace.puzzle, branch_id, deadline, Mode::Fresh, Some(&hint_path))?;
            match fresh.fields.outcome {
                Decision::NoMate => rebuild_proof(settings, board, branch, landing, remaining, &hint_path, &mut row, &mut result)?,
                Decision::Mate => {
                    let history = query(settings, &workspace.puzzle, branch_id, deadline, Mode::History, None)?;
                    result.confirm_mate(false, &history.fields)?;
                    row["history_query"] = history.json;
                }
                Decision::Unknown => result.reason(fresh.fields.reason.as_deref().ok_or("missing stop reason in bounded query")?),
                decision => return Err(format!("bounded query gave unexpected {decision:?} for an ongoing departure {branch_id:?}").into()),
            }
            row["fresh_query"] = fresh.json;
            match fs::remove_file(hint_path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    row["mate_plies"] = json!(result.mate_plies);
    result.row = row;
    Ok(result)
}

fn rebuild_proof(
    settings: &Settings,
    board: &Chu,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    landing: crate::graph::Landing<Chu>,
    remaining: Ply,
    hint_path: &Path,
    row: &mut Value,
    result: &mut Attempt,
) -> Result<()> {
    let start = crate::now();
    let mut memory = Memory::new(settings.memory_budget, 0);
    let mut visits = Visits::new(settings.rebuild_visits.get());
    let rebuilt = match read_hints(hint_path, &mut memory)? {
        Some(hints) => {
            row["hint_rows_ignored"] = json!(hints.ignored_rows);
            rebuild(board, landing, remaining, |key| hints.by_position.get(key).copied(), &mut visits, &mut memory)
        }
        None => Err(Stop::MemoryBudget),
    };
    row["rebuild_visits"] = json!(visits.search);
    row["rebuild_peak_bytes"] = json!(memory.peak);
    row["rebuild_seconds"] = json!(crate::elapsed(start));
    let replies = match rebuilt {
        Ok(Some(replies)) => replies,
        Ok(None) => { result.reason("rebuild_no_proof"); return Ok(()); }
        Err(Stop::VisitLimit) => { result.reason("rebuild_visit_limit"); return Ok(()); }
        Err(Stop::MemoryBudget) => { result.reason("memory_budget"); return Ok(()); }
        Err(stop) => return Err(format!("bounded rebuild failed: {}", stop.code()).into()),
    };
    let mut visits = Visits::new(u64::MAX).with_memory_budget(settings.memory_budget, 0);
    let landing = bounded_check::departure(board, branch.before, branch.departure, &mut visits, Stage::Check)
        .map_err(|error| format!("rebuild departure changed between runs: {error:?}"))?;
    let mut next = replies.iter().copied();
    let checked = bounded_check::verify::<_, Rejection>(board, landing, branch.departure, branch.ply, remaining,
        &mut visits, replies.capacity() * size_of::<Move>(), |_, _| Ok(next.next()));
    row["verification_visits"] = json!(visits.check);
    let checked = match checked {
        Ok(checked) => checked,
        Err(Rejection::Stopped(Stop::MemoryBudget)) => { result.reason("memory_budget"); return Ok(()); }
        Err(error) => return Err(format!("bounded rebuilt replies failed checking: {error}").into()),
    };
    if next.next().is_some() { return Err("bounded rebuild left unused replies".into()); }
    row["verification_peak_bytes"] = json!(checked.peak_bytes);
    row["verification_vertices"] = json!(checked.vertices);
    result.prove(remaining, checked.vertices, replies, "bounded_no_mate");
    Ok(())
}
