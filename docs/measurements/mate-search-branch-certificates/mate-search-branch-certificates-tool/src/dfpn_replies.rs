use std::collections::HashMap;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use minase_core::notation::{sfen, usi};
use minase_core::{GameStatus, Move};
use serde_json::{Value, json};

use crate::chu::{Chu, Key, RULES};
use crate::graph::{Board, Branch, Ply, Visits};
use crate::hints::{HintMode, Hints};
use crate::pn;
use crate::puzzle::{Puzzle, csv_move};
use crate::generation_check::{self, Candidate, HintUse};
use crate::generation_resources as resources;
use crate::retro::{Frontier, Options, PnStall, ReplyOrder, SearchEnd, Strategy};
use crate::verify::{CheckResources, Claim, Rejection, Verifier};
use crate::{measure, utf8};

type InputResult<T> = Result<T, Box<dyn Error>>;
type Replies = HashMap<Key, Move>;

struct DumpStats {
    missing: u64,
    visits: u64,
    stop: &'static str,
}

fn read_replies(mut input: impl BufRead) -> InputResult<(Replies, DumpStats)> {
    let mut replies = HashMap::new();
    let mut text = String::new();
    let mut row = 0;
    loop {
        text.clear();
        if input.read_line(&mut text)? == 0 {
            return Err("missing reply dump footer".into());
        }
        row += 1;
        let line = text.trim_end_matches(['\n', '\r']);
        if let Some(footer) = line.strip_prefix("# ") {
            let fields: Vec<_> = footer.split_ascii_whitespace().collect();
            let [count, missing, visits, stop] = fields.as_slice() else {
                return Err("invalid reply dump footer".into());
            };
            let number = |field: &str, name: &str| -> InputResult<u64> {
                Ok(field
                    .strip_prefix(name)
                    .ok_or("invalid reply dump footer")?
                    .parse()?)
            };
            if number(count, "replies=")? != replies.len() as u64 {
                return Err("reply dump footer count does not match its rows".into());
            }
            let stats = DumpStats {
                missing: number(missing, "missing=")?,
                visits: number(visits, "visits=")?,
                stop: match *stop {
                    "stop=None" => "complete",
                    "stop=Some(NodeBudget)" => "visit_limit",
                    "stop=Some(Stopped)" => "stopped",
                    _ => return Err("unknown reply dump stop reason".into()),
                },
            };
            text.clear();
            if input.read_line(&mut text)? != 0 {
                return Err("extra rows after reply dump footer".into());
            }
            return Ok((replies, stats));
        }
        let (sfen, reply) = line
            .split_once('\t')
            .ok_or_else(|| format!("expected SFEN and USI reply at row {row}"))?;
        let position = sfen::parse_extended_sfen(sfen, RULES.moves)?.restore_position()?;
        let mv = usi::parse(&position, reply)?;
        if replies.insert(Key::from_position(&position), mv).is_some() {
            return Err(format!("duplicate reply for one position at row {row}").into());
        }
    }
}

pub(crate) fn run(args: &[OsString]) -> InputResult<()> {
    let (complete, args) = match args {
        [flag, rest @ ..] if flag == "--complete" => (true, rest),
        _ => (false, args),
    };
    let [puzzle, limit, vertices, ply, departure, reply, dump] = args else {
        return Err(crate::USAGE.into());
    };
    let puzzle = Puzzle::read(Path::new(puzzle))?;
    let limit = utf8(limit)?.parse()?;
    let vertices = utf8(vertices)?.parse()?;
    if vertices == 0 {
        return Err("vertex limit must be positive".into());
    }
    let ply = utf8(ply)?.parse()?;
    let departure = csv_move(utf8(departure)?)?;
    let board = &puzzle.board;
    let branch = puzzle.branch(board, ply, departure, false)?;
    resources::reset_branch_high_water_marks()?;
    let mut entry = board.resume(&branch.before.key, branch.before.grace.as_deref());
    if entry.play(branch.departure)? != GameStatus::Ongoing {
        return Err("reply dump requires a continuing branch entrance".into());
    }
    let mut visits = Visits::new(limit);
    let (parsed, read_seconds) = measure(|| read_replies(BufReader::new(File::open(dump)?)));
    let (mut replies, dump) = parsed?;
    let extracted_size = replies.len();
    let reply = usi::parse(entry.position(), utf8(reply)?)?;
    // The actual reply that led to the df-pn root takes precedence if the walk
    // later reached the entrance through another path.
    replies.insert(board.key(&entry), reply);

    let (mut independent, rejection, independent_resources) = check(
        board,
        &branch,
        |key| replies.get(key).copied(),
        vertices,
        &mut visits,
        None,
        crate::resources::hash_bytes::<Key, Move>(replies.capacity()),
    );
    independent["resources"] = independent_resources.report();
    let map_size = replies.len();
    let (completion, mut resources, completion_peak) =
        if complete && matches!(rejection, Some(Rejection::MissingReply { .. })) {
            let (completion, resources, peak) =
                complete_replies(&puzzle, &branch, replies, vertices, &mut visits)?;
            (Some(completion), resources, peak)
        } else {
            let mut resources = resources::GraphResources::default().report();
            resources["hints_entries"] = json!(0);
            resources["hints_bytes"] = json!(0);
            (None, resources, 0)
        };
    resources["counted_peak_bytes"] = json!(completion_peak.max(independent_resources.peak_bytes));
    resources["verifier_entries"] = json!(0);
    resources["verifier_bytes"] = json!(0);
    resources::sample_process(&mut resources)?;
    println!(
        "{}",
        json!({
            "extracted_replies": extracted_size,
            "map_size": map_size,
            "missing": dump.missing,
            "extraction_visits": dump.visits,
            "extraction_end": dump.stop,
            "read_seconds": read_seconds,
            "independent": independent,
            "completion": completion,
            "prototype_visits": spent(&visits),
            "resources": resources,
        })
    );
    Ok(())
}

fn check(
    board: &Chu,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    reply: impl Fn(&Key) -> Option<Move>,
    vertices: usize,
    visits: &mut Visits,
    hints: Option<&mut Hints<Move>>,
    reply_bytes: usize,
) -> (Value, Option<Rejection>, CheckResources) {
    let before = visits.check;
    let (checked, seconds) = measure(|| {
        generation_check::check(
            &mut Verifier::default(), board, branch, reply, Claim::Closed, vertices, visits,
            Candidate { hints: hints.map_or(HintUse::Off, |table| HintUse::Read(table)),
                reply_bytes, ..Candidate::default() },
        )
    });
    let rejection = checked.result.err();
    let (reason, ply) = match rejection {
        None => ("closed", None),
        Some(Rejection::Stopped(stop)) => (stop.code(), None),
        Some(Rejection::AttackerWin { ply }) => ("attacker_win_within_claim", Some(ply)),
        Some(Rejection::MissingReply { ply }) => ("missing_reply", Some(ply)),
        Some(Rejection::IllegalReply { ply }) => ("illegal_reply", Some(ply)),
    };
    (
        json!({
            "verified": rejection.is_none(),
            "reason": reason,
            "rejected_at_ply": ply,
            "visits": visits.check - before,
            "vertices": checked.stats.vertices,
            "edges": checked.stats.edges,
            "prefix_exits": checked.stats.exits,
            "seconds": seconds,
        }),
        rejection,
        checked.stats.resources,
    )
}

fn complete_replies(
    puzzle: &Puzzle,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    replies: Replies,
    vertices: usize,
    visits: &mut Visits,
) -> InputResult<(Value, Value, usize)> {
    let mut hints = Hints::new();
    for (check, reply) in puzzle.line_replies() {
        hints.add(check, reply).map_err(|stop| stop.code())?;
    }
    visits.set_shared_bytes(hints.resource_bytes());
    let before = spent(visits);
    let board = &puzzle.board;
    let (generated, seconds) = measure(|| {
        pn::generate(
            board,
            &Branch {
                before: branch.before,
                departure: branch.departure,
                ply: branch.ply,
                exit: |key: &Key| {
                    (branch.exit)(key).map(|earliest| pn::Exit {
                        earliest,
                        early_loses: false,
                    })
                },
            },
            |_, _, _| {},
            pn::Guide {
                only_reply: |_: &Key| Ok(None),
                hints: Some(&hints),
                reply_candidates: Some(&replies),
            },
            Options {
                strategy: Strategy::ProofNumbers,
                frontier: Frontier::Dfs,
                reply_order: ReplyOrder::Closing,
                pn_stall: PnStall::Sweep,
                reply_hints: HintMode::Line,
                ..Options::default()
            },
            vertices,
            visits,
        )
    });
    drop(replies);
    let reason = match generated.end {
        SearchEnd::Closed => "closed",
        SearchEnd::AttackerWin => "attacker_wins_in_graph",
        SearchEnd::Stopped(stop) => stop.code(),
        SearchEnd::AttackerWinWithEarlyArrival => unreachable!("uses only prefix exits"),
    };
    let generation_visits = spent(visits) - before;
    let checked = (generated.end == SearchEnd::Closed).then(|| {
        check(
            board,
            branch,
            |key| generated.replies.get(key).copied(),
            vertices,
            visits,
            Some(&mut hints),
            generated.reply_resource_bytes(),
        )
    });
    let mut resources = generated.stats.resources.report();
    let mut peak = generated.stats.resources.peak_bytes;
    let checked = checked.map(|(mut row, _, checked_resources)| {
        peak = peak.max(checked_resources.peak_bytes);
        row["resources"] = checked_resources.report();
        row
    });
    resources["hints_entries"] = json!(hints.len());
    resources["hints_bytes"] = json!(hints.resource_bytes());
    Ok((
        json!({
            "verified": checked.as_ref().is_some_and(|result| result["verified"] == true),
            "generation_end": reason,
            "generation_visits": generation_visits,
            "generation_vertices": generated.stats.vertices,
            "generation_seconds": seconds,
            "check": checked,
        }),
        resources,
        peak,
    ))
}

fn spent(visits: &Visits) -> u64 {
    visits.search + visits.probe + visits.propagation + visits.check
}

#[cfg(test)]
mod tests;
