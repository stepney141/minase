//! One comparison trial against the committed prefix before a chosen phase-2
//! attempt. The independent checker rebuilds the prefix. The ephemeral
//! candidate and optional graph dump are written outside the certificate directory.

pub(crate) mod snapshot;

use std::error::Error;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::certificate::{BranchId, Manifest, digest_text};
use crate::checker::{self, ProbeRequest};
use crate::chu::Key;
use crate::dump::PositionRecord;
use crate::durable::{self, Flags};
use crate::graph::Stop;
use crate::hints::Hints;
use crate::retro::Strategy;
use crate::verify::WitnessRule;
use crate::{Attempt, USAGE, describe_branch, generation_resources, parse_options, solve_observed,
    utf8, validate_search_options, write_row};

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

pub(crate) fn probe(args: &[OsString]) -> Result<()> {
    let (mut upto, mut ply, mut departure, mut witness_rule) = (None, None, None, None);
    let mut dump_path = None;
    let (mut exclude, mut has_exit, mut has_sharing) = (false, false, false);
    let mut exploration = Vec::new();
    let mut args = args;
    while let [flag, rest @ ..] = args {
        if !flag.as_encoded_bytes().starts_with(b"--") { break; }
        let flag = utf8(flag)?;
        if flag == "--exclude-dependents" {
            if std::mem::replace(&mut exclude, true) { return Err("repeated --exclude-dependents".into()); }
            args = rest;
            continue;
        }
        let [value, tail @ ..] = rest else { return Err(format!("missing value for {flag}").into()); };
        let repeated = match flag {
            "--upto" => upto.replace(utf8(value)?.parse()?).is_some(),
            "--ply" => ply.replace(utf8(value)?.parse()?).is_some(),
            "--move" => departure.replace(crate::puzzle::csv_move(utf8(value)?)?).is_some(),
            "--dump" => dump_path.replace(Path::new(value)).is_some(),
            "--witness-rule" => witness_rule.replace(utf8(value)?.parse()?).is_some(),
            _ => {
                has_exit |= flag == "--exit";
                has_sharing |= flag == "--sharing";
                exploration.extend([OsString::from(flag), value.clone()]);
                false
            }
        };
        if repeated { return Err(format!("repeated option: {flag}").into()); }
        args = tail;
    }
    // The comparison always writes the same certificate kind as an all
    // trial. Defaults are explicit here; incompatible values are rejected
    // by the common certificate option validation.
    if !has_exit { exploration.extend(["--exit".into(), "timed".into()]); }
    if !has_sharing { exploration.extend(["--sharing".into(), "exits".into()]); }
    exploration.extend_from_slice(args);
    let (mut campaign, args) = parse_options(&exploration)?;
    let [visits, vertices] = args else { return Err(USAGE.into()); };
    let visits = utf8(visits)?.parse::<std::num::NonZeroU64>()?.get();
    let vertices = utf8(vertices)?.parse::<std::num::NonZeroUsize>()?.get();
    if campaign.retry_visits.is_some() || campaign.finite_after_win || campaign.usi_input {
        return Err("probe takes its input from the manifest and does not retry a trial".into());
    }
    validate_search_options("probe", &campaign)?;
    if dump_path.is_some() && campaign.options.strategy != Strategy::ProofNumbers {
        return Err("--dump requires --strategy pn".into());
    }
    let (dir, checker) = std::mem::take(&mut campaign.certificate).comparison_paths()?;
    let request = ProbeRequest {
        upto: upto.ok_or("probe requires --upto")?,
        branch: BranchId::new(ply.ok_or("probe requires --ply")?, departure.ok_or("probe requires --move")?),
        exclude_dependents: exclude,
        witness_rule: witness_rule.unwrap_or_default(),
    };
    let (mut row, checked) = run_trial(&dir, &checker, &campaign, visits, vertices, request, dump_path)?;
    row["checker"] = json!(checked);
    write_row(&mut io::stdout().lock(), row)
}

fn run_trial(
    dir: &Path, checker_path: &Path, campaign: &super::Campaign, visits: u64, vertices: usize,
    request: ProbeRequest, dump_path: Option<&Path>,
) -> Result<(Value, Option<checker::CheckResponse>)> {
    let manifest = Manifest::read(dir)?;
    let diagnostic = manifest.upper.is_none();
    let options = campaign.options;
    let mut hints = Hints::new();
    let (session, excluded) = checker::start_probe(dir, &manifest, request, |previous, reply, _| {
        if options.reply_hints.checked() { hints.add(previous, reply)?; }
        Ok(())
    })?;
    let problem = session.problem_id();
    let (puzzle, mut verifier) = session.into_generation();
    if options.reply_hints.line() {
        for (check, reply) in puzzle.line_replies() { hints.add(check, reply).map_err(Stop::code)?; }
    }
    let branch_id = request.branch;
    let branch = puzzle.branch(&puzzle.board, branch_id.ply, branch_id.departure.0, true)?;
    let deadline = puzzle.deadline();
    campaign.validate_checkpoint_branches(deadline, [branch_id.ply])?;
    let attempt = Attempt {
        deadline: campaign.finite_window.is_some_and(|window| deadline - branch_id.ply <= window).then_some(deadline),
        visits, vertices, options, early_arrivals: campaign.early_arrivals, memory_budget: campaign.memory_budget,
        checkpoint_vertices: campaign.checkpoint_vertices,
        ..Attempt::default()
    };
    let mut snapshot = if let Some(path) = dump_path {
        if attempt.deadline.is_some() {
            return Err("--dump requires an unbounded --strategy pn probe".into());
        }
        Some(SnapshotFile::new(path, dir)?)
    } else { None };
    let mut sink = snapshot.as_mut().map(|file| snapshot::Sink {
        output: &mut file.writer,
        encode: |key: &Key, grace| PositionRecord::new(&key.position(), grace),
        result: Ok(()),
    });
    generation_resources::reset_branch_high_water_marks()?;
    let solved = solve_observed(&puzzle.board, &branch, &mut verifier, &mut hints, attempt, true, |_, _, _| {}, sink.as_mut())?;
    if let Some(sink) = sink { sink.result?; }
    if let Some(snapshot) = snapshot { snapshot.publish()?; }
    let mut row = solved.row;
    describe_branch(&mut row, branch_id.departure.0, deadline, campaign.sharing, &verifier);
    row["prior_certificate"] = json!(request.upto);
    row["upto"] = json!(request.upto);
    row["problem_sha256"] = json!(digest_text(problem));
    row["manifest_certificate_count"] = json!(manifest.certificates.len());
    row["vertex_limit"] = json!(vertices);
    row["memory_budget_bytes"] = json!(campaign.memory_budget);
    row["diagnostic"] = json!(diagnostic);
    row["excluded_certificates"] = json!(excluded);
    let checked = if let Some(proof) = solved.certificate {
        let (temp, file) = Temporary::create(dir)?;
        let mut file = BufWriter::new(file);
        proof.write(&mut file, problem, branch_id, request.upto + 1)?;
        file.flush()?;
        drop(file);
        Some(durable::check_trial(checker_path, dir, &temp.0, request, diagnostic)?)
    } else { None };
    Ok((row, checked))
}

pub(crate) fn count_exits(args: &[OsString]) -> Result<()> {
    let (pairs, rest) = args.as_chunks::<2>();
    if !rest.is_empty() { return Err("missing count-exits option value".into()); }
    let mut flags = Flags::default();
    let mut rule = None;
    for [flag, value] in pairs {
        let flag = utf8(flag)?;
        if flag == "--witness-rule" {
            if rule.replace(utf8(value)?.parse::<WitnessRule>()?).is_some() {
                return Err("repeated --witness-rule".into());
            }
        } else if !flags.argument(flag, value)? {
            return Err(format!("unknown count-exits option: {flag}").into());
        }
    }
    let (dir, checker) = flags.comparison_paths()?;
    let mut command = Command::new(checker);
    command.arg("count-exits").arg(dir);
    if let Some(rule) = rule { command.args(["--witness-rule", rule.code()]); }
    let status = command.status()?;
    if status.success() { Ok(()) } else { Err(format!("exit-count checker exited with {status}").into()) }
}

struct SnapshotFile {
    name: PathBuf,
    temp: Temporary,
    writer: BufWriter<File>,
}

impl SnapshotFile {
    fn new(name: &Path, certificates: &Path) -> Result<Self> {
        let parent = name.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?;
        if parent.starts_with(certificates.canonicalize()?) {
            return Err("--dump must be outside the certificate directory".into());
        }
        let name = parent.join(name.file_name().ok_or("--dump requires a file name")?);
        if name.try_exists()? { return Err(format!("dump already exists: {}", name.display()).into()); }
        let (temp, file) = Temporary::in_directory(&parent)?;
        Ok(Self { name, temp, writer: BufWriter::new(file) })
    }

    fn publish(mut self) -> io::Result<()> {
        self.writer.flush()?;
        self.writer.get_ref().sync_all()?;
        fs::hard_link(&self.temp.0, &self.name)?;
        crate::certificate::sync_directory(self.name.parent().expect("canonical parent"))
    }
}

struct Temporary(PathBuf);

impl Temporary {
    fn create(source: &Path) -> Result<(Self, File)> {
        let root = std::env::temp_dir().canonicalize()?;
        if root.starts_with(source.canonicalize()?) {
            return Err("probe requires a temporary directory outside the certificate directory".into());
        }
        Self::in_directory(&root)
    }

    fn in_directory(root: &Path) -> Result<(Self, File)> {
        let mut template = CString::new(root.join("branch-comparison-XXXXXX").as_os_str().as_encoded_bytes())?.into_bytes_with_nul();
        // SAFETY: mkstemp replaces the trailing Xs and returns an owned file descriptor.
        let fd = unsafe { libc::mkstemp(template.as_mut_ptr().cast()) };
        if fd < 0 { return Err(io::Error::last_os_error().into()); }
        // SAFETY: fd is open and owned by this call.
        let file = unsafe { File::from_raw_fd(fd) };
        let name = OsStr::from_bytes(CStr::from_bytes_with_nul(&template)?.to_bytes());
        Ok((Self(PathBuf::from(name)), file))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}
