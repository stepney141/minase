#![recursion_limit = "256"]

#[cfg(feature = "alloc-diagnostics")]
mod alloc_diagnostics;
mod bounded_query;
mod bounded_rebuild;
mod comparison;
mod dfpn_replies;
mod durable;
mod generation_check;
mod generation_resources;
mod hints;
mod journal;
mod pn;
mod probe;
mod retro;

use std::collections::HashSet;
use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::mem::size_of;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::time::{Duration, Instant};

use mate_search_branch_certificates_tool::{
    bounded_check, certificate::{self, Kind}, checker, chu, dump, elapsed, graph, now, profile, puzzle, resources, verify,
};
use minase_core::Move;
use serde_json::{Value, json};

use durable::CandidateProof;
use generation_check::{Candidate, HintUse};

use graph::{Board, Branch, Ply, Visits, key_bytes};
use hints::{HintMode, Hints};
use puzzle::{Puzzle, csv_move, encode_move, format_move};
use retro::{
    ExitMode, Frontier, Options, PnNumbers, PnReplyOrder, PnStall, ReplyOrder, SearchEnd, Strategy,
};
use verify::{CheckStats, Claim, Rejection, Sharing, Verifier};

const USAGE: &str = "\
Usage:
  branch-certificates single [OPTIONS] PUZZLE VISITS VERTICES PLY MOVE
  branch-certificates batch|finite [OPTIONS] PUZZLE VISITS VERTICES PLY MOVE [PLY MOVE ...]
  branch-certificates all [OPTIONS] PUZZLE VISITS VERTICES
  branch-certificates list|line [--input audit|usi] PUZZLE
  branch-certificates sizes
  branch-certificates dfpn-check [--complete] PUZZLE VISITS VERTICES PLY MOVE REPLY DUMP
  branch-certificates init --cert-dir DIR --puzzle USI_PUZZLE --upper-cert UPPER --checker CHECKER
  branch-certificates all --cert-dir DIR --checker CHECKER --round N --exit timed --sharing exits [--only-last-reason R[,R...] | --only-branches FILE] [OPTIONS] VISITS VERTICES
  branch-certificates bounded --cert-dir DIR --checker CHECKER --round N --exit timed --sharing exits --query QUERY --visits V --hash-mib M --rebuild-visits V [--memory-budget-mib M] [--only-last-reason R[,R...]]
  branch-certificates probe --cert-dir DIR --checker CHECKER --upto N --ply I --move MOVE [--exclude-dependents] [--witness-rule ply|line-reach] [--dump FILE] [OPTIONS] VISITS VERTICES
  branch-certificates count-exits --cert-dir DIR --checker CHECKER [--witness-rule ply|line-reach]
For branch-only diagnostics (not proofs of minimality), use diagnostic-init without --upper-cert,
and diagnostic-all or diagnostic-bounded with their respective certificate options.
OPTIONS: --strategy retro|pn --exit prefix|timed --frontier bfs|dfs --reply-order evasions|closing
         --short-depth 0..7 --sharing off|count|exits --finite-window PLIES --retry-visits VISITS
         --retry-seconds SECONDS --retry-plies P[,P...] --memory-budget-mib N --checkpoint-vertices K
         --trials KIND:VISITS[,KIND:VISITS...] (all with --retry-visits; KIND is graph or finite)
         --early-arrivals expand|line|line-and-shared --pn-reply-order generation|closing
         --short-mates rank|close-one --pn-stall graph|sweep --pn-numbers sum|weak
         --reply-hints off|line|checked|line-and-checked --input audit|usi --finite-after-win off|on
         --arrays contiguous|segmented --keys boxed|packed --untried-replies stored|regenerate
MOVE uses lower.csv encoding: from,to,mid,promote.
USI input is a file with SFEN on its first line and a verified upper-bound line of USI moves
on subsequent lines. The moves must trace a longest branch of the verified strategy.
The finite mode bounds generation and checking. A finite window does the same when PLIES
or fewer remain to the deadline. With --finite-after-win on, a graph win triggers bounded
generation with the remaining visits. The retry time limit applies across the second pass.
Early-arrival exclusions apply only to unbounded proof-number generation with timed exits.
If they give the attacker a win, ordinary generation resumes with the remaining visits.
The --dump option records an unbounded --strategy pn probe to a new file outside --cert-dir.
An opened reply counts only if its destination was recorded.";

const EARLY_LOSS: &str = "attacker_wins_with_early_arrival";

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum EarlyArrivals {
    #[default]
    Expand,
    Line,
    LineAndShared,
}

impl EarlyArrivals {
    fn code(self) -> &'static str {
        match self {
            Self::Expand => "expand",
            Self::Line => "line",
            Self::LineAndShared => "line-and-shared",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum TrialKind {
    Graph,
    Finite,
}

impl TrialKind {
    fn code(self) -> &'static str {
        match self {
            Self::Graph => "graph",
            Self::Finite => "finite",
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Trial {
    kind: TrialKind,
    visits: NonZeroU64,
}

#[derive(Default)]
struct Campaign {
    options: Options,
    sharing: Sharing,
    finite_window: Option<Ply>,
    finite_after_win: bool,
    usi_input: bool,
    retry_visits: Option<u64>,
    retry_seconds: Option<u64>,
    retry_plies: Option<Vec<Ply>>,
    trials: Vec<Trial>,
    memory_budget: Option<usize>,
    checkpoint_vertices: Option<NonZeroUsize>,
    early_arrivals: EarlyArrivals,
    certificate: durable::Flags,
}

impl Campaign {
    fn validate_checkpoint_branches(
        &self,
        deadline: Ply,
        plies: impl IntoIterator<Item = Ply>,
    ) -> Result<(), Box<dyn Error>> {
        if self.checkpoint_vertices.is_some()
            && let Some(window) = self.finite_window
            && plies.into_iter().any(|ply| deadline.checked_sub(ply).is_some_and(|left| left <= window))
        {
            return Err("--checkpoint-vertices cannot observe a branch in the finite window".into());
        }
        Ok(())
    }

    fn retries_ply(&self, ply: Ply) -> bool {
        self.retry_plies
            .as_ref()
            .is_none_or(|plies| plies.binary_search(&ply).is_ok())
    }
}

#[derive(Clone, Copy, Default)]
struct Attempt {
    deadline: Option<Ply>,
    finite_after_win: Option<Ply>,
    retry_until: Option<Instant>,
    trial: bool,
    visits: u64,
    vertices: usize,
    options: Options,
    early_arrivals: EarlyArrivals,
    memory_budget: Option<usize>,
    checkpoint_vertices: Option<NonZeroUsize>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [mode, args @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let mode = utf8(mode)?;
    if matches!(mode, "init" | "diagnostic-init") {
        return durable::init(args, mode == "diagnostic-init");
    }
    if matches!(mode, "bounded" | "diagnostic-bounded") {
        return durable::bounded(args, mode == "diagnostic-bounded");
    }
    if mode == "probe" {
        return comparison::probe(args);
    }
    if mode == "count-exits" {
        return comparison::count_exits(args);
    }
    let diagnostic = mode == "diagnostic-all";
    let mode = if diagnostic { "all" } else { mode };
    if mode == "dfpn-check" {
        return dfpn_replies::run(args);
    }
    if mode == "sizes" {
        if !args.is_empty() {
            return Err(USAGE.into());
        }
        let mut output = io::stdout().lock();
        serde_json::to_writer(&mut output, &sizes())?;
        writeln!(output)?;
        return Ok(());
    }
    let (campaign, args) = parse_options(args)?;
    let certificate = campaign.certificate.present() || diagnostic;
    if certificate && (mode != "all" || campaign.retry_visits.is_some() || campaign.retry_seconds.is_some()
        || campaign.finite_after_win || campaign.usi_input)
    {
        return Err("certificate options require all and replace input, retry, and finite-after-win options".into());
    }
    let options = campaign.options;
    if !campaign.trials.is_empty() && mode != "all" {
        return Err("--trials requires all mode".into());
    }
    if campaign.retry_plies.is_some() && !matches!(mode, "all" | "batch") {
        return Err("--retry-plies requires all or batch mode".into());
    }
    if matches!(mode, "list" | "line") {
        if campaign.checkpoint_vertices.is_some() {
            return Err("--checkpoint-vertices requires unbounded --strategy pn generation".into());
        }
        let [path] = args else {
            return Err(USAGE.into());
        };
        let puzzle = read_puzzle(path, campaign.usi_input)?;
        let mut output = io::stdout().lock();
        if mode == "line" {
            for entry in puzzle.line() {
                let (ply, mv, position) = entry?;
                serde_json::to_writer(&mut output, &json!({
                    "ply": ply,
                    "move": format_move(mv),
                    "position": position,
                }))?;
                writeln!(output)?;
            }
            return Ok(());
        }
        for (ply, departure) in puzzle.departures(&puzzle.board) {
            serde_json::to_writer(
                &mut output,
                &json!({
                    "ply": ply,
                    "move": format_move(departure),
                    "deadline_ply": puzzle.deadline(),
                }),
            )?;
            writeln!(output)?;
        }
        return Ok(());
    }
    let (puzzle, visits, vertices, branches) = match (certificate, args) {
        (true, [visits, vertices]) => (None, visits, vertices, &[][..]),
        (false, [puzzle, visits, vertices, branches @ ..]) => (Some(puzzle), visits, vertices, branches),
        _ => return Err(USAGE.into()),
    };
    let (branches, extra) = branches.as_chunks::<2>();
    let finite = match mode {
        "single" if branches.len() == 1 && extra.is_empty() => false,
        "batch" if !branches.is_empty() && extra.is_empty() => false,
        "finite" if !branches.is_empty() && extra.is_empty() => true,
        "all" if branches.is_empty() && extra.is_empty() => false,
        _ => return Err(USAGE.into()),
    };
    validate_search_options(mode, &campaign)?;
    let visits = utf8(visits)?.parse()?;
    let vertices = utf8(vertices)?.parse()?;
    if visits == 0 || vertices == 0 {
        return Err("visit and vertex limits must be positive".into());
    }
    if campaign
        .retry_seconds
        .is_some_and(|seconds| seconds == 0 || campaign.retry_visits.is_none())
    {
        return Err("retry-seconds must be positive and requires retry-visits".into());
    }
    if campaign
        .retry_visits
        .is_some_and(|retry| retry <= visits || !matches!(mode, "all" | "batch"))
    {
        return Err(
            "retry-visits must exceed the initial limit and requires all or batch mode".into(),
        );
    }
    if certificate {
        return durable::all(campaign, visits, vertices, diagnostic);
    }
    let puzzle = read_puzzle(puzzle.ok_or(USAGE)?, campaign.usi_input)?;
    let board = &puzzle.board;
    let deadline = puzzle.deadline();
    let branches = if mode == "all" {
        puzzle.departures(board)
    } else {
        branches
            .iter()
            .map(|[ply, encoded]| Ok((utf8(ply)?.parse()?, csv_move(utf8(encoded)?)?)))
            .collect::<Result<Vec<(Ply, Move)>, Box<dyn Error>>>()?
    };
    campaign.validate_checkpoint_branches(deadline, branches.iter().map(|&(ply, _)| ply))?;
    if campaign.sharing == Sharing::Exits && !branches.is_sorted_by_key(|&(ply, _)| ply) {
        return Err("shared branches must be given in nondecreasing ply order".into());
    }
    let mut output = std::io::stdout().lock();
    let mut verifier = Verifier::new(campaign.sharing);
    let mut hints = Hints::new();
    if options.reply_hints.line() {
        for (check, reply) in puzzle.line_replies() {
            hints.add(check, reply).map_err(|stop| stop.code())?;
        }
    }
    let bounded = |ply| {
        campaign
            .finite_window
            .is_some_and(|window| deadline - ply <= window)
    };
    let mut unresolved = Vec::new();
    let mut pending = branches;
    for limit in [Some(visits), campaign.retry_visits].into_iter().flatten() {
        let retry_until = if limit == visits {
            None
        } else {
            campaign
                .retry_seconds
                .map(|seconds| {
                    now()
                        .checked_add(Duration::from_secs(seconds))
                        .ok_or("retry time limit is too large")
                })
                .transpose()?
        };
        let mut retry = Vec::new();
        let mut remaining = pending.into_iter();
        for (ply, departure) in remaining.by_ref() {
            if retry_until.is_some_and(|end| now() >= end) {
                eprintln!("retry time limit reached before ply {ply}");
                if !campaign.trials.is_empty() {
                    unresolved.push((ply, departure));
                }
                break;
            }
            let branch = puzzle.branch(board, ply, departure, options.exit == ExitMode::Timed)?;
            let attempt = Attempt {
                deadline: (bounded(ply) || finite).then_some(deadline),
                finite_after_win: campaign.finite_after_win.then_some(deadline),
                retry_until,
                trial: false,
                visits: limit,
                vertices,
                options,
                early_arrivals: campaign.early_arrivals,
                memory_budget: campaign.memory_budget,
                checkpoint_vertices: campaign.checkpoint_vertices,
            };
            generation_resources::reset_branch_high_water_marks()?;
            let mut row = solve(board, &branch, &mut verifier, &mut hints, attempt, |_, _, _| {})?;
            if row["result"] != "verified" {
                if limit == visits
                    && campaign.retry_visits.is_some()
                    && campaign.retries_ply(ply)
                {
                    retry.push((ply, departure));
                } else if !campaign.trials.is_empty() {
                    unresolved.push((ply, departure));
                }
            }
            describe_branch(&mut row, departure, deadline, campaign.sharing, &verifier);
            row["pass"] = json!(if limit == visits { 1 } else { 2 });
            row["trial"] = Value::Null;
            write_row(&mut output, row)?;
        }
        if !campaign.trials.is_empty() {
            unresolved.extend(remaining);
        }
        if campaign.retry_plies.is_some() {
            retry.sort_by_key(|&(ply, _)| ply);
        }
        pending = retry;
    }

    unresolved.sort_unstable_by_key(|&(ply, mv)| (ply, encode_move(mv)));
    for (ply, departure) in unresolved {
        let branch = puzzle.branch(board, ply, departure, options.exit == ExitMode::Timed)?;
        let within_window = bounded(ply);
        for &Trial { kind, visits } in &campaign.trials {
            if kind == TrialKind::Finite && within_window {
                continue;
            }
            let attempt = Attempt {
                deadline: (within_window || kind == TrialKind::Finite).then_some(deadline),
                trial: true,
                visits: visits.get(),
                vertices,
                options,
                early_arrivals: campaign.early_arrivals,
                memory_budget: campaign.memory_budget,
                checkpoint_vertices: campaign.checkpoint_vertices,
                ..Attempt::default()
            };
            generation_resources::reset_branch_high_water_marks()?;
            let mut row = solve(
                board,
                &branch,
                &mut verifier,
                &mut hints,
                attempt,
                |_, _, _| {},
            )?;
            describe_branch(&mut row, departure, deadline, campaign.sharing, &verifier);
            row["pass"] = json!(3);
            row["trial"] = json!(kind.code());
            row["trial_visit_limit"] = json!(visits.get());
            write_row(&mut output, row)?;
        }
    }
    Ok(())
}

fn describe_branch(
    row: &mut Value,
    departure: Move,
    deadline: Ply,
    sharing: Sharing,
    verifier: &Verifier<chu::Key>,
) {
    row["move"] = json!(format_move(departure));
    row["deadline_ply"] = json!(deadline);
    row["distinct_verified_vertices"] = if sharing == Sharing::Off {
        Value::Null
    } else {
        json!(verifier.distinct())
    };
}

fn write_row(output: &mut impl Write, mut row: Value) -> Result<(), Box<dyn Error>> {
    generation_resources::sample_process(&mut row["resources"])?;
    serde_json::to_writer(&mut *output, &row)?;
    writeln!(output)?;
    output.flush()?;
    Ok(())
}

fn read_puzzle(path: &OsString, usi_input: bool) -> Result<Puzzle, Box<dyn Error>> {
    let path = Path::new(path);
    if usi_input {
        Puzzle::from_usi(&std::fs::read_to_string(path)?)
    } else {
        Puzzle::read(path)
    }
}

fn validate_search_options(mode: &str, campaign: &Campaign) -> Result<(), Box<dyn Error>> {
    let options = campaign.options;
    if campaign.checkpoint_vertices.is_some()
        && (!matches!(mode, "probe" | "single" | "batch" | "all")
            || options.strategy != Strategy::ProofNumbers
            || campaign.finite_after_win
            || campaign.trials.iter().any(|trial| trial.kind == TrialKind::Finite))
    {
        return Err("--checkpoint-vertices requires unbounded --strategy pn generation".into());
    }
    if campaign.early_arrivals != EarlyArrivals::Expand
        && (options.strategy != Strategy::ProofNumbers
            || options.exit != ExitMode::Timed
            || mode == "finite")
    {
        return Err("early arrivals require timed, unbounded proof-number generation".into());
    }
    if campaign.early_arrivals == EarlyArrivals::LineAndShared && campaign.sharing != Sharing::Exits
    {
        return Err("early arrivals to shared proofs require --sharing exits".into());
    }
    if options.short_depth != 0
        && options.strategy == Strategy::Retro
        && options.reply_order != ReplyOrder::Closing
    {
        return Err("short-depth on the retro generator requires closing reply order".into());
    }
    if (options.pn_numbers != PnNumbers::Sum
        || options.pn_stall != PnStall::Graph
        || options.reply_hints != HintMode::Off)
        && (options.strategy != Strategy::ProofNumbers || mode == "finite")
    {
        return Err("proof-number settings require --strategy pn".into());
    }
    if options.close_mate_in_one
        && (options.strategy != Strategy::ProofNumbers
            || options.short_depth != 1
            || mode == "finite")
    {
        return Err("--short-mates close-one requires --strategy pn --short-depth 1".into());
    }
    Ok(())
}

fn parse_options(mut args: &[OsString]) -> Result<(Campaign, &[OsString]), Box<dyn Error>> {
    let mut campaign = Campaign::default();
    let options = &mut campaign.options;
    let mut seen = [false; 24];
    while let [flag, rest @ ..] = args {
        if !flag.as_encoded_bytes().starts_with(b"--") {
            break;
        }
        let flag = utf8(flag)?;
        let [value, tail @ ..] = rest else {
            return Err(format!("missing value for {flag}").into());
        };
        if campaign.certificate.argument(flag, value)? {
            args = tail;
            continue;
        }
        let slot = match (flag, utf8(value)?) {
            ("--exit", "prefix") => {
                options.exit = ExitMode::Prefix;
                0
            }
            ("--exit", "timed") => {
                options.exit = ExitMode::Timed;
                0
            }
            ("--frontier", "bfs") => {
                options.frontier = Frontier::Bfs;
                1
            }
            ("--frontier", "dfs") => {
                options.frontier = Frontier::Dfs;
                1
            }
            ("--reply-order", "evasions") => {
                options.reply_order = ReplyOrder::Evasions;
                2
            }
            ("--reply-order", "closing") => {
                options.reply_order = ReplyOrder::Closing;
                2
            }
            ("--short-depth", value) => {
                options.short_depth = value.parse()?;
                if options.short_depth > probe::MAX_DEPTH {
                    return Err(
                        format!("short probe depth must be at most {}", probe::MAX_DEPTH).into(),
                    );
                }
                3
            }
            ("--strategy", "retro") => {
                options.strategy = Strategy::Retro;
                4
            }
            ("--strategy", "pn") => {
                options.strategy = Strategy::ProofNumbers;
                4
            }
            ("--sharing", value) => {
                campaign.sharing = match value {
                    "off" => Sharing::Off,
                    "count" => Sharing::Count,
                    "exits" => Sharing::Exits,
                    _ => return Err(format!("unknown sharing mode: {value}").into()),
                };
                5
            }
            ("--finite-window", value) => {
                campaign.finite_window = Some(value.parse()?);
                6
            }
            ("--retry-visits", value) => {
                campaign.retry_visits = Some(value.parse()?);
                7
            }
            ("--retry-seconds", value) => {
                campaign.retry_seconds = Some(value.parse()?);
                8
            }
            ("--early-arrivals", value) => {
                campaign.early_arrivals = match value {
                    "expand" => EarlyArrivals::Expand,
                    "line" => EarlyArrivals::Line,
                    "line-and-shared" => EarlyArrivals::LineAndShared,
                    _ => return Err(format!("unknown early-arrival treatment: {value}").into()),
                };
                9
            }
            ("--short-mates", "rank") => {
                options.close_mate_in_one = false;
                10
            }
            ("--short-mates", "close-one") => {
                options.close_mate_in_one = true;
                10
            }
            ("--pn-stall", value) => {
                options.pn_stall = match value {
                    "graph" => PnStall::Graph,
                    "sweep" => PnStall::Sweep,
                    _ => return Err(format!("unknown proof-number stall policy: {value}").into()),
                };
                11
            }
            ("--pn-numbers", value) => {
                options.pn_numbers = match value {
                    "sum" => PnNumbers::Sum,
                    "weak" => PnNumbers::Weak,
                    _ => return Err(format!("unknown proof-number aggregation: {value}").into()),
                };
                12
            }
            ("--reply-hints", value) => {
                options.reply_hints = match value {
                    "off" => HintMode::Off,
                    "line" => HintMode::Line,
                    "checked" => HintMode::Checked,
                    "line-and-checked" => HintMode::LineAndChecked,
                    _ => return Err(format!("unknown reply hints: {value}").into()),
                };
                13
            }
            ("--input", "audit" | "usi") => {
                campaign.usi_input = value == "usi";
                14
            }
            ("--finite-after-win", "off" | "on") => {
                campaign.finite_after_win = value == "on";
                15
            }
            ("--memory-budget-mib", value) => {
                campaign.memory_budget = Some(
                    value
                        .parse::<usize>()?
                        .checked_mul(1 << 20)
                        .ok_or("memory budget is too large")?,
                );
                16
            }
            ("--retry-plies", value) => {
                campaign.retry_plies = Some(parse_retry_plies(value)?);
                17
            }
            ("--pn-reply-order", "generation" | "closing") => {
                options.pn_reply_order = if value == "closing" {
                    PnReplyOrder::Closing
                } else {
                    PnReplyOrder::Generation
                };
                18
            }
            ("--trials", value) => {
                campaign.trials = parse_trials(value)?;
                19
            }
            ("--arrays", "contiguous" | "segmented") => {
                options.segmented = value == "segmented";
                20
            }
            ("--keys", "boxed" | "packed") => {
                options.packed_keys = value == "packed";
                21
            }
            ("--untried-replies", "stored" | "regenerate") => {
                options.regenerate_replies = value == "regenerate";
                22
            }
            ("--checkpoint-vertices", value) => {
                campaign.checkpoint_vertices = Some(value.parse()?);
                23
            }
            (flag, value) => return Err(format!("unknown option or value: {flag} {value}").into()),
        };
        if std::mem::replace(&mut seen[slot], true) {
            return Err(format!("repeated option: {flag}").into());
        }
        args = tail;
    }
    if campaign.certificate.present() {
        if seen[14] {
            return Err("certificate generation takes its input format from the manifest".into());
        }
        durable::require_certificate_policy(seen[0] && options.exit == ExitMode::Timed,
            seen[5] && campaign.sharing == Sharing::Exits)?;
    }
    if options.pn_reply_order == PnReplyOrder::Closing && options.strategy != Strategy::ProofNumbers {
        return Err("--pn-reply-order closing requires --strategy pn".into());
    }
    if campaign.retry_plies.is_some() && campaign.retry_visits.is_none() {
        return Err("--retry-plies requires --retry-visits".into());
    }
    if !campaign.trials.is_empty() && campaign.retry_visits.is_none() {
        return Err("--trials requires --retry-visits".into());
    }
    Ok((campaign, args))
}

fn parse_trials(value: &str) -> Result<Vec<Trial>, Box<dyn Error>> {
    let mut seen = HashSet::new();
    value
        .split(',')
        .map(|entry| {
            let (kind, visits) = entry.split_once(':').ok_or("--trials expects KIND:VISITS")?;
            let kind = match kind {
                "graph" => TrialKind::Graph,
                "finite" => TrialKind::Finite,
                _ => return Err(format!("unknown trial kind: {kind}").into()),
            };
            let visits = visits
                .parse()
                .map_err(|_| format!("trial visits must be a positive integer: {visits}"))?;
            let trial = Trial { kind, visits };
            if !seen.insert(trial) {
                return Err(format!("repeated trial: {}:{visits}", kind.code()).into());
            }
            Ok(trial)
        })
        .collect()
}

fn parse_retry_plies(value: &str) -> Result<Vec<Ply>, Box<dyn Error>> {
    let mut plies = value
        .split(',')
        .map(str::parse::<Ply>)
        .collect::<Result<Vec<_>, _>>()?;
    plies.sort_unstable();
    if plies.first() == Some(&0) || plies.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("--retry-plies requires distinct positive ply numbers".into());
    }
    Ok(plies)
}

fn sizes() -> Value {
    json!({
        "key": size_of::<chu::Key>(),
        "key_allocation": key_bytes::<chu::Key>(),
        "move": size_of::<Move>(),
        "pn": pn::sizes::<chu::Chu>(),
        "retro": retro::sizes::<chu::Chu>(),
        "verifier": verify::sizes::<chu::Chu>(),
    })
}

fn utf8(arg: &OsString) -> Result<&str, Box<dyn Error>> {
    arg.to_str()
        .ok_or_else(|| "non-UTF-8 command argument".into())
}

fn measure<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let start = now();
    let value = work();
    (value, elapsed(start))
}

fn solve<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    verifier: &mut Verifier<B::Key>,
    hints: &mut Hints<B::Move>,
    attempt: Attempt,
    observe_reply: impl FnMut(&B::Key, Ply, B::Move),
) -> io::Result<Value> {
    Ok(solve_with_proof(board, branch, verifier, hints, attempt, false, observe_reply)?.row)
}

struct Solved<M> {
    row: Value,
    certificate: Option<CandidateProof<M>>,
}

fn solve_with_proof<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    verifier: &mut Verifier<B::Key>,
    hints: &mut Hints<B::Move>,
    attempt: Attempt,
    record_proof: bool,
    observe_reply: impl FnMut(&B::Key, Ply, B::Move),
) -> io::Result<Solved<B::Move>> {
    solve_observed(board, branch, verifier, hints, attempt, record_proof, observe_reply, None)
}

fn solve_observed<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    verifier: &mut Verifier<B::Key>,
    hints: &mut Hints<B::Move>,
    attempt: Attempt,
    record_proof: bool,
    mut observe_reply: impl FnMut(&B::Key, Ply, B::Move),
    mut snapshot: Option<&mut comparison::snapshot::Sink<'_, B::Key>>,
) -> io::Result<Solved<B::Move>> {
    let Attempt {
        mut deadline,
        finite_after_win,
        retry_until,
        trial,
        visits: limit,
        vertices,
        options,
        early_arrivals,
        memory_budget,
        checkpoint_vertices,
    } = attempt;
    let mut checkpoint = checkpoint_vertices.map(generation_resources::Checkpoint::new);
    let mut visits = Visits::new(limit)
        .with_retry_deadline(retry_until)
        .with_memory_budget(
            memory_budget,
            verifier.resource_bytes() + hints.resource_bytes(),
        );
    let strategy_for = |deadline: Option<Ply>| {
        if deadline.is_some() {
            Strategy::Retro
        } else {
            options.strategy
        }
    };
    let shared_before = verifier.bytes() + hints.bytes();
    // The checker receives only the actual branch and computes the
    // shared threshold independently during its breadth-first traversal.
    let exits = |key: &B::Key, mode: EarlyArrivals| {
        let line = (branch.exit)(key);
        if let Some(q) = line.filter(|&q| q <= branch.ply) {
            return Some(pn::Exit {
                earliest: q,
                early_loses: false,
            });
        }
        let shared = verifier.earliest_exit(key, branch.ply);
        let earliest = line.into_iter().chain(shared).min()?;
        Some(pn::Exit {
            earliest,
            early_loses: (mode != EarlyArrivals::Expand && line.is_some())
                || (mode == EarlyArrivals::LineAndShared && shared.is_some()),
        })
    };
    let mut generate = |deadline, mode, visits: &mut Visits, checkpoint: Option<&mut generation_resources::Checkpoint>| match strategy_for(deadline) {
        Strategy::Retro => retro::generate(
            board,
            &Branch {
                before: branch.before,
                departure: branch.departure,
                ply: branch.ply,
                exit: |key: &B::Key| exits(key, mode).map(|exit| exit.earliest),
            },
            &mut observe_reply,
            options,
            deadline,
            vertices,
            visits,
        ),
        Strategy::ProofNumbers => pn::generate_observed(
            board,
            &Branch {
                before: branch.before,
                departure: branch.departure,
                ply: branch.ply,
                exit: |key: &B::Key| exits(key, mode),
            },
            &mut observe_reply,
            pn::Guide {
                hints: (options.reply_hints != HintMode::Off).then_some(&*hints),
                reply_candidates: None,
            },
            options,
            vertices,
            visits,
            snapshot.as_deref_mut(),
            checkpoint,
        ),
    };
    profile::take();
    let (mut generated, mut generation_seconds) =
        measure(|| generate(deadline, early_arrivals, &mut visits, checkpoint.as_mut()));
    let mut prior_vertices = 0;
    let mut prior_peak = 0;
    let mut prior_resource_peak = 0;
    let mut prior_early_terminals = 0;
    let mut prior_reply_order_visits = 0;
    let retry_after_early_arrival = if generated.end == SearchEnd::AttackerWinWithEarlyArrival {
        let spent = visits.search + visits.probe + visits.propagation;
        let first_seconds = generation_seconds;
        prior_vertices = generated.stats.vertices;
        prior_peak = generated.stats.peak_bytes;
        prior_resource_peak = generated.stats.resources.peak_bytes;
        prior_early_terminals = generated.stats.pn_early_terminals;
        prior_reply_order_visits = generated.stats.reply_order_visits;
        let resources = generated.stats.resources.report();
        if let Some(checkpoint) = &mut checkpoint {
            checkpoint.discarded_graph(&generated.stats);
        }
        // Do not keep the generated reply map or add to the branch budget.
        drop(generated);
        let (ordinary, seconds) =
            measure(|| generate(deadline, EarlyArrivals::Expand, &mut visits, checkpoint.as_mut()));
        generated = ordinary;
        generation_seconds += seconds;
        Some(json!({
            "reason": EARLY_LOSS,
            "visits": spent,
            "vertices": prior_vertices,
            "early_terminals": prior_early_terminals,
            "generation_seconds": first_seconds,
            "resources": resources,
        }))
    } else {
        None
    };
    let retry_after_graph_win = if let Some(bound) = finite_after_win
        && deadline.is_none()
        && generated.end == SearchEnd::AttackerWin
    {
        let unbounded = json!({
            "deadline_ply": bound,
            "visits": visits.search + visits.probe + visits.propagation,
            "vertices": prior_vertices + generated.stats.vertices,
            "generation_seconds": generation_seconds,
            "resources": generated.stats.resources.report(),
        });
        prior_vertices += generated.stats.vertices;
        prior_peak = prior_peak.max(generated.stats.peak_bytes);
        prior_resource_peak = prior_resource_peak.max(generated.stats.resources.peak_bytes);
        prior_early_terminals += generated.stats.pn_early_terminals;
        prior_reply_order_visits += generated.stats.reply_order_visits;
        drop(generated);
        deadline = Some(bound);
        let (bounded, seconds) = measure(|| generate(deadline, EarlyArrivals::Expand, &mut visits, None));
        generated = bounded;
        generation_seconds += seconds;
        Some(unbounded)
    } else {
        None
    };
    let checkpoint = checkpoint.map(generation_resources::Checkpoint::finish).transpose()?;
    let strategy = strategy_for(deadline);
    let generation_profile = profile::take();
    let (generation, claim) = match generated.end {
        SearchEnd::Closed => match deadline {
            Some(ply) => ("finite_candidate", Some(Claim::Through(ply))),
            None => ("closed", Some(Claim::Closed)),
        },
        // An eventual mate is not necessarily a shorter mate. It is a distinct
        // unresolved outcome of the unbounded graph, not a visit-limit stop.
        SearchEnd::AttackerWin if deadline.is_some() => ("attacker_wins_in_bounded_graph", None),
        SearchEnd::AttackerWin => ("attacker_wins_in_graph", None),
        SearchEnd::AttackerWinWithEarlyArrival => {
            unreachable!("the ordinary retry never prunes early arrivals")
        }
        SearchEnd::Stopped(stop) => (stop.code(), None),
    };
    let mut verification_seconds = 0.0;
    let mut checked_stats = CheckStats::default();
    let mut rejected_at = None;
    let mut consumed = Vec::new();
    let (result, reason) = if let Some(claim) = claim {
        let (checked, seconds) = measure(|| {
            let replies = |key: &B::Key| generated.replies.get(key).copied();
            let hints = if !trial && options.reply_hints.checked() { HintUse::Collect(hints) }
                else { HintUse::Read(hints) };
            generation_check::check(
                verifier, board, branch, replies, claim, vertices, &mut visits,
                Candidate { hints, trial, reply_bytes: generated.reply_resource_bytes(),
                    record: record_proof.then_some(&mut consumed) },
            )
        });
        verification_seconds = seconds;
        checked_stats = checked.stats;
        match checked.result {
            Ok(()) => match claim {
                Claim::Closed if checked_stats.timed_shared_exits != 0 => {
                    ("verified", "closed_with_timed_shared_exits")
                }
                Claim::Closed if checked_stats.shared_exits != 0 => {
                    ("verified", "closed_with_shared_exits")
                }
                Claim::Closed if checked_stats.exits == 0 => ("verified", "closed"),
                Claim::Closed
                    if checked_stats
                        .exit_targets
                        .range(branch.ply..)
                        .next()
                        .is_some() =>
                {
                    ("verified", "closed_with_timed_exits")
                }
                Claim::Closed => ("verified", "closed_with_prefix_exits"),
                Claim::Through(_) => ("verified", "finite"),
            },
            Err(rejection) => {
                let reason = match rejection {
                    Rejection::Stopped(stop) => stop.code(),
                    Rejection::AttackerWin { ply } => {
                        rejected_at = Some(ply);
                        "attacker_win_within_claim"
                    }
                    Rejection::MissingReply { ply } => {
                        rejected_at = Some(ply);
                        "missing_reply"
                    }
                    Rejection::IllegalReply { ply } => {
                        rejected_at = Some(ply);
                        "illegal_reply"
                    }
                };
                ("unresolved", reason)
            }
        }
    } else {
        ("unresolved", generation)
    };
    let verification_peak = checked_stats.peak_bytes + generated.reply_bytes();
    let stats = generated.stats;
    let mut resources = stats.resources.report();
    resources["counted_peak_bytes"] = json!(
        stats
            .resources
            .peak_bytes
            .max(prior_resource_peak)
            .max(checked_stats.resources.peak_bytes)
    );
    resources["verification"] = if claim.is_some() {
        checked_stats.resources.report()
    } else {
        Value::Null
    };
    resources["verifier_entries"] = json!(verifier.distinct());
    resources["verifier_bytes"] = json!(verifier.resource_bytes());
    resources["hints_entries"] = json!(hints.len());
    resources["hints_bytes"] = json!(hints.resource_bytes());
    let verification_profile = profile::take();
    let visit_counts = generation_resources::visit_counts(
        &visits, &stats, prior_reply_order_visits, 0, options.pn_reply_order,
    );
    #[cfg(feature = "arrival-diagnostics")]
    let arrival_diagnostics = stats.arrival_diagnostics;
    #[cfg(not(feature = "arrival-diagnostics"))]
    let arrival_diagnostics = Value::Null;
    let certificate = claim.filter(|_| result == "verified" && record_proof).map(|claim| {
        let (kind, limit) = match claim {
            Claim::Closed => (Kind::Closed, 0),
            Claim::Through(ply) => (Kind::Timed, ply),
        };
        CandidateProof { kind, limit, vertices: checked_stats.vertices as u64,
            references: std::mem::take(&mut checked_stats.references), replies: consumed }
    });
    let mut row = json!({
        "ply": branch.ply,
        "witness_rule": verifier.witness_rule(),
        "generation_deadline_ply": deadline,
        "strategy": if strategy == Strategy::ProofNumbers { "pn" } else { "retro" },
        "exit": if options.exit == ExitMode::Timed { "timed" } else { "prefix" },
        "frontier": if options.frontier == Frontier::Dfs { "dfs" } else { "bfs" },
        "reply_order": if options.reply_order == ReplyOrder::Closing { "closing" } else { "evasions" },
        "early_arrivals": early_arrivals.code(),
        "pn_stall": if options.pn_stall == PnStall::Sweep { "sweep" } else { "graph" },
        "reply_hints": options.reply_hints.code(),
        "pn_numbers": if options.pn_numbers == PnNumbers::Weak { "weak" } else { "sum" },
        "retry_after_early_arrival": retry_after_early_arrival,
        "retry_after_graph_win": retry_after_graph_win,
        "result": result,
        "reason": reason,
        "stopped_in": if result == "verified" { None } else if claim.is_some() { Some("verification") } else { Some("generation") },
        "rejected_at_ply": rejected_at,
        "generation_end": generation,
        "visit_limit": limit,
        "visits": visit_counts,
        "vertices": stats.vertices + prior_vertices,
        "expanded_vertices": stats.expanded,
        "generation_deepest_ply": stats.deepest_ply,
        "arrival_diagnostics": arrival_diagnostics,
        "edges": stats.edges,
        "reply_changes": stats.reply_changes,
        "short_mate_hits": stats.short_mate_hits,
        "short_depth": options.short_depth,
        "short_mates": if strategy == Strategy::ProofNumbers && options.close_mate_in_one { "close-one" } else { "rank" },
        "pn_closure_passes": stats.pn_closure_passes,
        "pn_stalls": stats.pn_stalls,
        "pn_held_exits": stats.pn_held_exits,
        "pn_early_terminals": stats.pn_early_terminals + prior_early_terminals,
        "attacker_winning_vertices": stats.wins,
        "pending_vertices": stats.pending,
        "pending_wins": stats.pending_wins,
        "reopened_timed_exits": stats.reopened_exits,
        "verification_vertices": checked_stats.vertices,
        "verification_edges": checked_stats.edges,
        "verification_exits": checked_stats.exits,
        "verification_shared_exits": checked_stats.shared_exits,
        "verification_timed_shared_exits": checked_stats.timed_shared_exits,
        "verification_exit_targets": checked_stats.exit_targets,
        "verification_deadline_leaves": checked_stats.deadline_leaves,
        "verification_deepest_ply": checked_stats.deepest_ply,
        "shared_table_bytes": verifier.bytes(),
        "reply_hint_table_bytes": hints.bytes(),
        "reusable_verified_vertices": verifier.reusable(),
        "peak_estimated_bytes": (stats.peak_bytes.max(prior_peak) + shared_before)
            .max(verification_peak + verifier.bytes() + hints.bytes() + checked_stats.temporary_hint_bytes),
        "resources": resources,
        "generation_seconds": generation_seconds,
        "verification_seconds": verification_seconds,
        "generation_profile": generation_profile,
        "verification_profile": verification_profile,
    });
    describe_generation_options(&mut row, Some((strategy, options)));
    if let Some(checkpoint) = checkpoint {
        row["checkpoint"] = checkpoint;
    }
    Ok(Solved { row, certificate })
}

fn describe_generation_options(row: &mut Value, actual: Option<(Strategy, Options)>) {
    let arrays = actual.map(|(_, options)| if options.segmented { "segmented" } else { "contiguous" });
    let keys = actual.map(|(_, options)| if options.packed_keys { "packed" } else { "boxed" });
    let untried = actual.map(|(strategy, options)| {
        if strategy == Strategy::ProofNumbers && options.regenerate_replies { "regenerate" } else { "stored" }
    });
    let pn_order = actual.filter(|(strategy, _)| *strategy == Strategy::ProofNumbers)
        .map(|(_, options)| if options.pn_reply_order == PnReplyOrder::Closing { "closing" } else { "generation" });
    row["arrays"] = json!(arrays);
    row["keys"] = json!(keys);
    row["untried_replies"] = json!(untried);
    row["pn_reply_order"] = json!(pn_order);
}

#[cfg(test)]
mod tests;
