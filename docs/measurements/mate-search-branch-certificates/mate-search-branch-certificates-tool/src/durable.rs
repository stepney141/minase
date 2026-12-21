//! The manifest rename is the commit point. The checker only sees temporary
//! certificates until it has independently validated them. A restart uses
//! only the manifest's proofs and completed trials, not the journal tail.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::{CString, OsString};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::mem::MaybeUninit;
use std::num::NonZeroU64;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use minase_core::Move;
use serde_json::{Value, json};

use crate::bounded_query::{self, Settings, Workspace};

use crate::certificate::{
    BranchHeader, BranchId, BranchRecord, Execution, JournalPrefix, Kind, Manifest, Problem,
    ProblemDigest, TrialRecord, TrialResult, UPPER, VERSION, branch_name, create_temp, sha256_file,
    sync_directory, temporary_branch_name,
};
use crate::checker::{CheckRequest, CheckResponse, Inspection, ProbeRequest, Session};
use crate::graph::{Ply, Stop};
use crate::hints::Hints;
use crate::journal::Journal;
use crate::puzzle::{Puzzle, csv_move};
use crate::verify::WitnessRule;
use crate::{Attempt, Campaign, describe_branch, describe_generation_options, generation_resources, solve_with_proof, utf8, write_row};

const GIB: u64 = 1 << 30;
type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

pub(crate) struct CandidateProof<M> {
    pub(crate) kind: Kind,
    pub(crate) limit: Ply,
    pub(crate) vertices: u64,
    pub(crate) references: Vec<u64>,
    pub(crate) replies: Vec<M>,
}

impl CandidateProof<Move> {
    pub(crate) fn write(
        self, output: &mut impl Write, problem: ProblemDigest, branch: BranchId, number: u64,
    ) -> Result<BranchHeader> {
        let header = BranchHeader { number, problem, branch, kind: self.kind, limit: self.limit,
            vertices: self.vertices, replies: self.replies.len() as u64, references: self.references };
        header.write(output, &self.replies)?;
        Ok(header)
    }
}

#[derive(Default)]
pub(crate) struct Flags {
    dir: Option<PathBuf>,
    checker: Option<PathBuf>,
    round: Option<NonZeroU64>,
    reasons: Option<HashSet<String>>,
    only_branches: Option<PathBuf>,
}

impl Flags {
    pub(crate) fn argument(&mut self, flag: &str, value: &OsString) -> Result<bool> {
        let duplicate = match flag {
            "--cert-dir" => self.dir.replace(PathBuf::from(value)).is_some(),
            "--checker" => self.checker.replace(PathBuf::from(value)).is_some(),
            "--round" => self.round.replace(utf8(value)?.parse()?).is_some(),
            "--only-branches" => self.only_branches.replace(PathBuf::from(value)).is_some(),
            "--only-last-reason" => {
                let mut reasons = HashSet::new();
                for reason in utf8(value)?.split(',') {
                    if reason.is_empty() || !reasons.insert(reason.to_owned()) {
                        return Err("--only-last-reason expects distinct nonempty reasons".into());
                    }
                }
                self.reasons.replace(reasons).is_some()
            }
            _ => return Ok(false),
        };
        if duplicate { return Err(format!("repeated option: {flag}").into()); }
        if self.only_branches.is_some() && self.reasons.is_some() {
            return Err("--only-branches and --only-last-reason are mutually exclusive".into());
        }
        Ok(true)
    }

    pub(crate) fn present(&self) -> bool {
        self.dir.is_some() || self.checker.is_some() || self.round.is_some() || self.reasons.is_some()
            || self.only_branches.is_some()
    }

    pub(crate) fn comparison_paths(self) -> Result<(PathBuf, PathBuf)> {
        if self.round.is_some() || self.reasons.is_some() || self.only_branches.is_some() {
            return Err("comparison commands do not take a round or a branch selection filter".into());
        }
        Ok((self.dir.ok_or("missing --cert-dir")?, executable_path(&self.checker.ok_or("missing --checker")?)?))
    }
}

pub(crate) fn executable_path(path: &Path) -> Result<PathBuf> {
    path.canonicalize().map_err(|error| format!("cannot resolve executable {}: {error}", path.display()).into())
}

pub(crate) fn require_certificate_policy(timed: bool, exits: bool) -> Result<()> {
    if !timed || !exits {
        return Err("certificate generation requires --exit timed and --sharing exits".into());
    }
    Ok(())
}

pub(crate) fn init(args: &[OsString], diagnostic: bool) -> Result<()> {
    let mut dir = None;
    let mut puzzle = None;
    let mut upper = None;
    let mut checker = None;
    let (pairs, rest) = args.as_chunks::<2>();
    if !rest.is_empty() { return Err("missing init option value".into()); }
    for [flag, value] in pairs {
        let slot = match utf8(flag)? {
            "--cert-dir" => &mut dir,
            "--puzzle" => &mut puzzle,
            "--upper-cert" if !diagnostic => &mut upper,
            "--checker" => &mut checker,
            other => return Err(format!("unknown init option: {other}").into()),
        };
        if slot.replace(Path::new(value)).is_some() { return Err(format!("repeated option: {}", utf8(flag)?).into()); }
    }
    let dir = dir.ok_or("init requires --cert-dir")?;
    let checker = executable_path(checker.ok_or("init requires --checker")?)?;
    let puzzle = puzzle.ok_or("init requires --puzzle")?;
    if !diagnostic && upper.is_none() { return Err("init requires --upper-cert".into()); }
    if dir.try_exists()? { return Err(format!("certificate directory already exists: {}", dir.display()).into()); }
    let parent = dir.parent().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| Path::new("."), |path| path);
    require_space(parent)?;
    let problem = Puzzle::from_usi(&fs::read_to_string(puzzle)?)?.problem()?;
    let inspection = inspect(&checker, &problem, upper)?;
    fs::create_dir(dir)?;
    let _writer = lock(dir)?;
    if let Some((source, record)) = upper.zip(inspection.upper.as_ref()) {
        let temp = dir.join("upper.cert.tmp");
        let mut output = create_temp(&temp)?;
        io::copy(&mut File::open(source)?, &mut output)?;
        output.sync_all()?;
        if sha256_file(&temp)? != record.sha256 { return Err("upper certificate changed during init".into()); }
        fs::rename(temp, dir.join(UPPER))?;
    } else if !diagnostic || inspection.upper.is_some() {
        return Err("checker returned inconsistent upper certificate metadata".into());
    }
    Journal::create(dir)?;
    let manifest = Manifest { version: VERSION, problem, problem_sha256: inspection.problem_sha256,
        branches: inspection.branches, upper: inspection.upper, certificates: Vec::new(),
        attempts: Vec::new(), runs: Vec::new(), journal: JournalPrefix::empty() };
    manifest.replace(dir)?;
    println!("{}", json!({"ok": true, "diagnostic": diagnostic, "upper_bound": manifest.problem.upper_bound, "branch_count": manifest.branches.len()}));
    Ok(())
}

pub(crate) fn all(mut campaign: Campaign, visits: u64, vertices: usize, diagnostic: bool) -> Result<()> {
    let Flags { dir, checker, round, reasons, only_branches } = std::mem::take(&mut campaign.certificate);
    let dir = dir.ok_or("certificate generation requires --cert-dir")?;
    let checker = executable_path(&checker.ok_or("certificate generation requires --checker")?)?;
    let round = round.ok_or("certificate generation requires --round")?;
    require_space(&dir)?;
    let _writer = lock(&dir)?;
    let manifest = Manifest::read(&dir)?;
    let covered = manifest.certificates.iter().map(|record| record.branch).collect();
    let selected = only_branches.as_deref().map(read_branch_list).transpose()?;
    let pending = pending(&manifest, &covered, round, reasons.as_ref(), selected.as_ref())?;
    let mut local = Session::start(&dir, &manifest, diagnostic)?;
    let options = campaign.options;
    let mut hints = Hints::new();
    local.replay(&dir, &manifest, |previous, reply, _| {
        if options.reply_hints.checked() { hints.add(previous, reply)?; }
        Ok(())
    })?;
    let problem_id = local.problem_id();
    let (puzzle, mut verifier) = local.into_generation();
    if options.reply_hints.line() {
        for (check, reply) in puzzle.line_replies() { hints.add(check, reply).map_err(Stop::code)?; }
    }
    let deadline = puzzle.deadline();
    campaign.validate_checkpoint_branches(deadline, pending.iter().map(|id| id.ply))?;
    let mut output = io::stdout().lock();
    let mut run = RunLog::start(&dir, manifest, problem_id, &checker, diagnostic, None)?;
    for branch_id in pending {
        if reached_disk_limit(directory_bytes(&dir)?) {
            let mut row = json!({"result": "stopped", "reason": "disk_limit", "round": round,
                "diagnostic": diagnostic, "witness_rule": WitnessRule::OFFICIAL});
            describe_generation_options(&mut row, None);
            write_row(&mut output, row)?;
            break;
        }
        let branch = puzzle.branch(&puzzle.board, branch_id.ply, branch_id.departure.0, true)?;
        let attempt = Attempt {
            deadline: campaign.finite_window.is_some_and(|window| deadline - branch_id.ply <= window).then_some(deadline),
            visits, vertices, options, early_arrivals: campaign.early_arrivals, memory_budget: campaign.memory_budget,
            checkpoint_vertices: campaign.checkpoint_vertices,
            ..Attempt::default()
        };
        generation_resources::reset_branch_high_water_marks()?;
        let solved = solve_with_proof(&puzzle.board, &branch, &mut verifier, &mut hints, attempt, true, |_, _, _| {})?;
        let mut row = solved.row;
        let reason = row["reason"].as_str().ok_or("generation result is missing its reason")?.to_owned();
        if matches!(reason.as_str(), "allocation_failed" | "inconsistent_referee_state" | "illegal_move") {
            return Err(format!("generation failed for {branch_id:?}: {reason}").into());
        }
        let result = if solved.certificate.is_some() { TrialResult::Verified } else { TrialResult::Unresolved };
        describe_branch(&mut row, branch_id.departure.0, deadline, campaign.sharing, &verifier);
        row["vertex_limit"] = json!(vertices);
        row["memory_budget_bytes"] = json!(campaign.memory_budget);
        run.commit(&mut output, TrialRecord {
            branch: branch_id, round, run: run.number, result, reason, mate_plies: None,
        }, solved.certificate, row)?;
    }
    run.external.finish()
}

pub(crate) fn bounded(args: &[OsString], diagnostic: bool) -> Result<()> {
    let (Flags { dir, checker, round, reasons, only_branches }, settings) = Settings::parse(args)?;
    if only_branches.is_some() { return Err("--only-branches requires all mode".into()); }
    let dir = dir.ok_or("bounded requires --cert-dir")?;
    let checker = executable_path(&checker.ok_or("bounded requires --checker")?)?;
    let round = round.ok_or("bounded requires --round")?;
    require_space(&dir)?;
    let _writer = lock(&dir)?;
    let manifest = Manifest::read(&dir)?;
    let local = Session::start(&dir, &manifest, diagnostic)?;
    local.check_problem_headers(&dir, &manifest)?;
    let problem_id = local.problem_id();
    let (puzzle, _) = local.into_generation();
    let covered = manifest.certificates.iter().map(|record| record.branch).collect();
    let pending = pending(&manifest, &covered, round, reasons.as_ref(), None)?;
    let mut run = RunLog::start(&dir, manifest, problem_id, &checker, diagnostic, Some(settings.query_path()))?;
    if pending.is_empty() {
        return run.external.finish();
    }
    let workspace = Workspace::new(&dir, &run.manifest.problem)?;
    let mut output = io::stdout().lock();
    for branch_id in pending {
        if reached_disk_limit(directory_bytes(&dir)?) {
            let mut row = json!({"result": "stopped", "reason": "disk_limit", "round": round,
                "diagnostic": diagnostic, "witness_rule": WitnessRule::OFFICIAL});
            describe_generation_options(&mut row, None);
            write_row(&mut output, row)?;
            break;
        }
        let branch = puzzle.branch(&puzzle.board, branch_id.ply, branch_id.departure.0, true)?;
        generation_resources::reset_branch_high_water_marks()?;
        let attempt = bounded_query::attempt(&settings, &workspace, &puzzle.board, &branch, puzzle.deadline())?;
        run.commit(&mut output, TrialRecord {
            branch: branch_id, round, run: run.number, result: attempt.result, reason: attempt.reason,
            mate_plies: attempt.mate_plies,
        }, attempt.proof, attempt.row)?;
    }
    run.external.finish()
}

struct RunLog<'a> {
    dir: &'a Path,
    external: External,
    manifest: Manifest,
    journal: Journal,
    number: NonZeroU64,
    problem: ProblemDigest,
}

impl<'a> RunLog<'a> {
    fn start(
        dir: &'a Path,
        mut manifest: Manifest,
        problem: ProblemDigest,
        checker: &Path,
        diagnostic: bool,
        query: Option<&Path>,
    ) -> Result<Self> {
        let external = External::serve(checker, dir, diagnostic)?;
        let execution = Execution {
            generator_sha256: sha256_file(&std::env::current_exe()?)?,
            checker_sha256: sha256_file(checker)?,
            witness_rule: WitnessRule::OFFICIAL,
            query_sha256: query.map(sha256_file).transpose()?,
        };
        let journal = Journal::resume(dir, &manifest.journal)?;
        manifest.runs.push(execution);
        let number = NonZeroU64::new(manifest.runs.len() as u64).ok_or("missing execution record")?;
        manifest.replace(dir)?;
        Ok(Self { dir, external, manifest, journal, number, problem })
    }

    fn commit(
        &mut self,
        output: &mut impl Write,
        trial: TrialRecord,
        proof: Option<CandidateProof<Move>>,
        mut row: Value,
    ) -> Result<()> {
        let prior = self.manifest.certificates.len() as u64;
        if let Some(proof) = proof {
            let record = save_branch(self.dir, &mut self.external, self.problem, trial.branch, prior + 1, proof)?;
            self.manifest.certificates.push(record);
        }
        row["result"] = json!(trial.result);
        row["reason"] = json!(trial.reason);
        row["round"] = json!(trial.round);
        row["run"] = json!(trial.run);
        row["diagnostic"] = json!(self.external.diagnostic);
        row["witness_rule"] = json!(WitnessRule::OFFICIAL);
        row["prior_certificate"] = json!(prior);
        row["checker_vm_hwm_kib"] = json!(self.external.hwm);
        generation_resources::sample_process(&mut row["resources"])?;
        // The checkpoint is observational and is not part of the journal.
        let checkpoint = row.as_object_mut().and_then(|fields| fields.remove("checkpoint"));
        self.manifest.journal = self.journal.append(&row)?;
        self.manifest.attempts.push(trial);
        self.manifest.replace(self.dir)?;
        if let Some(checkpoint) = checkpoint {
            row["checkpoint"] = checkpoint;
        }
        serde_json::to_writer(&mut *output, &row)?;
        writeln!(output)?;
        output.flush()?;
        Ok(())
    }
}

fn read_branch_list(path: &Path) -> Result<HashSet<BranchId>> {
    let mut rows = BufReader::new(File::open(path)?).lines();
    if rows.next().transpose()?.as_deref() != Some("ply,move") {
        return Err("--only-branches expects the header ply,move".into());
    }
    let mut branches = HashSet::new();
    for (index, row) in rows.enumerate() {
        let row = row?;
        let branch = (|| -> Result<BranchId> {
            let (ply, mv) = row.split_once(',').ok_or("expected ply and move")?;
            let ply = ply.parse::<NonZeroU64>()?.get();
            let mv = mv.strip_prefix('"').and_then(|mv| mv.strip_suffix('"'))
                .ok_or("the move must be double-quoted")?;
            Ok(BranchId::new(ply, csv_move(mv)?))
        })().map_err(|error| format!("invalid --only-branches line {}: {error}", index + 2))?;
        if !branches.insert(branch) {
            return Err(format!("duplicate branch in --only-branches at line {}", index + 2).into());
        }
    }
    Ok(branches)
}

fn pending(
    manifest: &Manifest, covered: &HashSet<BranchId>, round: NonZeroU64,
    reasons: Option<&HashSet<String>>, selected: Option<&HashSet<BranchId>>,
) -> Result<Vec<BranchId>> {
    let mut done = HashSet::new();
    let mut verified = HashMap::new();
    let mut last = HashMap::new();
    for trial in &manifest.attempts {
        if trial.run.get() > manifest.runs.len() as u64
            || manifest.branches.binary_search_by_key(&trial.branch.order_key(), |id| id.order_key()).is_err()
            || !done.insert((trial.branch, trial.round)) || verified.contains_key(&trial.branch)
        {
            return Err(format!("invalid completed attempt for {:?} in round {}", trial.branch, trial.round).into());
        }
        if trial.result == TrialResult::Verified { verified.insert(trial.branch, trial.round); }
        last.insert(trial.branch, &trial.reason);
    }
    if verified.len() != covered.len() || !verified.keys().all(|branch| covered.contains(branch)) {
        return Err("completed attempts and approved certificates disagree".into());
    }
    if let Some(selected) = selected {
        for branch in selected {
            if manifest.branches.binary_search_by_key(&branch.order_key(), |id| id.order_key()).is_err() {
                return Err(format!("unknown branch in --only-branches: {branch:?}").into());
            }
            // A proof produced by this round is completed work on restart.
            if verified.get(branch).is_some_and(|&verified_round| verified_round != round) {
                return Err(format!("branch in --only-branches already has a certificate: {branch:?}").into());
            }
        }
    }
    Ok(manifest.branches.iter().copied().filter(|branch| {
        !covered.contains(branch) && !done.contains(&(*branch, round))
            && selected.is_none_or(|wanted| wanted.contains(branch))
            && reasons.is_none_or(|wanted| last.get(branch).is_some_and(|reason| wanted.contains(*reason)))
    }).collect())
}

fn save_branch(dir: &Path, external: &mut External, problem: ProblemDigest, branch: BranchId, number: u64, proof: CandidateProof<Move>) -> Result<BranchRecord> {
    let temp = dir.join(temporary_branch_name(number));
    let mut file = BufWriter::new(create_temp(&temp)?);
    let header = proof.write(&mut file, problem, branch, number)?;
    file.flush()?;
    file.get_ref().sync_all()?;
    let sha256 = sha256_file(&temp)?;
    external.verify(number)?;
    let file = branch_name(number);
    fs::rename(temp, dir.join(&file))?;
    sync_directory(dir)?;
    Ok(BranchRecord { number, file, sha256, branch, kind: header.kind, references: header.references,
        vertices: header.vertices, replies: header.replies })
}

fn enough_space(available: u64) -> bool { available >= 32 * GIB }
fn reached_disk_limit(total: u64) -> bool { total >= 24 * GIB }

fn require_space(dir: &Path) -> Result<()> {
    let path = CString::new(dir.as_os_str().as_encoded_bytes())?;
    let mut stats = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL-terminated and statvfs initializes the supplied buffer on success.
    if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 { return Err(io::Error::last_os_error().into()); }
    // SAFETY: this is the successful statvfs path.
    let stats = unsafe { stats.assume_init() };
    let available = stats.f_bavail.saturating_mul(stats.f_frsize);
    if !enough_space(available) { return Err(format!("certificate filesystem needs 32 GiB free; only {available} bytes available").into()); }
    Ok(())
}

fn directory_bytes(dir: &Path) -> io::Result<u64> {
    let mut total: u64 = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        let size = if metadata.is_dir() { directory_bytes(&entry.path())? } else { metadata.len() };
        total = total.saturating_add(size);
    }
    Ok(total)
}

fn lock(dir: &Path) -> io::Result<File> {
    let file = File::open(dir)?;
    // SAFETY: the open file owns this fd and releases the advisory lock on drop.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

pub(crate) fn check_trial(
    checker: &Path, dir: &Path, file: &Path, request: ProbeRequest, diagnostic: bool,
) -> Result<CheckResponse> {
    let mut command = Command::new(checker);
    command.arg("probe").arg(dir).arg(file);
    let mut external = External::spawn(command, diagnostic)?;
    serde_json::to_writer(external.input.as_mut().ok_or("checker input is closed")?, &request)?;
    drop(external.input.take());
    let line = external.line()?;
    let status = external.child.wait()?;
    let response: CheckResponse = serde_json::from_str(&line)
        .map_err(|error| format!("invalid comparison checker response ({error}): {line}"))?;
    if status.success() != response.ok || response.diagnostic != diagnostic || response.witness_rule != request.witness_rule {
        return Err(format!("inconsistent comparison checker response ({status}): {line}").into());
    }
    if !response.ok {
        return Err(format!("independent checker rejected internally checked comparison certificate: {line}").into());
    }
    Ok(response)
}

fn inspect(checker: &Path, problem: &Problem, upper: Option<&Path>) -> Result<Inspection> {
    let mut command = Command::new(checker);
    if let Some(path) = upper { command.arg("inspect-upper").arg(path); }
    else { command.arg("inspect-branches-only"); }
    let mut child = External::spawn(command, upper.is_none())?;
    serde_json::to_writer(child.input.as_mut().ok_or("checker input is closed")?, problem)?;
    drop(child.input.take());
    let response = child.line()?;
    if !child.child.wait()?.success() { return Err(format!("checker rejected initialization: {response}").into()); }
    Ok(serde_json::from_str(&response)?)
}

struct External {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    diagnostic: bool,
    hwm: u64,
}

impl External {
    fn spawn(mut command: Command, diagnostic: bool) -> Result<Self> {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let input = child.stdin.take();
        let output = child.stdout.take();
        match (input, output) {
            (Some(input), Some(output)) => Ok(Self { child, input: Some(input), output: BufReader::new(output), diagnostic, hwm: 0 }),
            _ => { let _ = child.kill(); let _ = child.wait(); Err("cannot open checker pipes".into()) }
        }
    }

    fn serve(path: &Path, dir: &Path, diagnostic: bool) -> Result<Self> {
        let mut command = Command::new(path);
        command.arg(if diagnostic { "serve-branches-only" } else { "serve" }).arg(dir);
        let mut external = Self::spawn(command, diagnostic)?;
        external.answer()?;
        Ok(external)
    }

    fn line(&mut self) -> Result<String> {
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 { return Err("checker closed its output without a response".into()); }
        Ok(line)
    }

    fn answer(&mut self) -> Result<()> {
        let line = self.line()?;
        let answer: CheckResponse = serde_json::from_str(&line).map_err(|error| format!("invalid checker response ({error}): {line}"))?;
        if !answer.ok || self.diagnostic != answer.diagnostic {
            return Err(format!("checker rejected proof or returned the wrong mode: {line}").into());
        }
        if answer.witness_rule != WitnessRule::OFFICIAL {
            return Err(format!("checker witness rule mismatch: expected {}, got {}",
                WitnessRule::OFFICIAL.code(), answer.witness_rule.code()).into());
        }
        self.hwm = answer.vm_hwm_kib;
        Ok(())
    }

    fn verify(&mut self, number: u64) -> Result<()> {
        let input = self.input.as_mut().ok_or("checker input is closed")?;
        serde_json::to_writer(&mut *input, &CheckRequest { number })?;
        writeln!(input)?;
        input.flush()?;
        self.answer().map_err(|error| format!("independent checker rejected internally checked certificate {number}: {error}").into())
    }

    fn finish(mut self) -> Result<()> {
        drop(self.input.take());
        let status = self.child.wait()?;
        if !status.success() { return Err(format!("checker exited with {status}").into()); }
        Ok(())
    }
}

impl Drop for External {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests;
