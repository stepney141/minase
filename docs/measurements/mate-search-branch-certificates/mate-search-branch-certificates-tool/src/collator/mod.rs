//! Compare separately recorded generation with a public CP9 strategy. Only
//! this executable compiles the CP9 reader; none of its moves reach search.

mod closure;
mod public;

use std::collections::HashSet;
use std::fmt::Display;
use std::io::{self, Read};

use mate_search_branch_certificates_tool::certificate::BranchId;
use mate_search_branch_certificates_tool::dump::{BoardOnly, End, Reader, Reply, Target};
use mate_search_branch_certificates_tool::graph::{Ply, Stop};
use mate_search_branch_certificates_tool::puzzle::{Puzzle, format_move};
use minase_core::{PositionBuilder, Square, to_sfen};
use serde::Serialize;
use serde_json::{Value, json};

use closure::{Arc, Graph, NEVER, To, Vertex};

#[derive(Serialize)]
struct Failure { code: &'static str, ply: Option<Ply>, detail: String }
impl Failure {
    fn new(code: &'static str, ply: Option<Ply>, detail: impl Into<String>) -> Self {
        Self { code, ply, detail: detail.into() }
    }
    fn public_input(error: impl Display) -> Self { Self::new("public_format", None, error.to_string()) }
    fn illegal_reply(ply: Ply, mv: minase_core::Move) -> Self {
        Self::new("illegal_public_reply", Some(ply), format!("illegal public reply {}", format_move(mv)))
    }
    fn uncovered(ply: Ply, detail: &'static str) -> Self { Self::new("missing_public_continuation", Some(ply), detail) }
    fn referee(ply: Ply, stop: Stop) -> Self { Self::new("public_referee_disagrees", Some(ply), stop.code()) }
}

const MATCHING_RULE: &str = "Match only the 144 square occupants, including promotion, and the turn. Count an intersecting public reply position once if any corresponding vertex recorded that reply and its destination. First misses use public BFS order among intersecting reply positions. For arrivals take the minimum across full generated positions and incoming edges to unallocated exits. Count distinct projected positions that can be used as exits; count vertices outside the public set or reachable only through a losing reply by vertex id. Neither referee replay nor opened-graph closure merges different full states.";

pub(crate) fn run(
    puzzle: &Puzzle,
    branch_id: BranchId,
    input: impl Read,
    mut dump: Reader<impl Read>,
    checksum: Option<&str>,
) -> io::Result<Value> {
    let stream = public::read(input, branch_id)?;
    let mut report = json!({
        "branch": branch_id, "diagnostic": true, "comparison_established": false,
        "matching_rule": MATCHING_RULE,
        "public": { "format": "cp9", "sha256": stream.sha256, "checksum_matched": checksum.map(|s| s == stream.sha256),
            "vertices": null, "replies": null, "horizon_after_departure": null,
            "required_horizon_after_departure": null, "required_range_covered": null,
            "wire_reconstructed": null, "referee_replayed": null, "legal_replies": null, "all_attacks_covered": null },
        "opened_replies": null, "vertices": null, "exits": null, "earliest_arrival": null, "closed_set": null,
    });
    let result = (|| {
        let expected = checksum.ok_or_else(|| Failure::new("missing_public_checksum", None,
            "provide the independently confirmed digest of the uncompressed stream with --public-sha256"))?;
        if expected != stream.sha256 {
            return Err(Failure::new("public_checksum_mismatch", None, "the supplied checksum does not identify the input stream"));
        }
        let record = stream.record?;
        report["public"]["vertices"] = json!(record.vertices);
        report["public"]["replies"] = json!(record.reply_count());
        let horizon = record.horizon;
        report["public"]["horizon_after_departure"] = json!(horizon);
        let branch = puzzle.branch(&puzzle.board, branch_id.ply, branch_id.departure.0, false)
            .map_err(|error| Failure::new("unknown_puzzle_departure", Some(branch_id.ply), error.to_string()))?;
        let header = dump.header();
        if header.branch != branch_id || header.before != mate_search_branch_certificates_tool::dump::PositionRecord::new(
            &branch.before.key.position(), branch.before.grace.is_some(),
        ) {
            return Err(Failure::new("dump_branch_mismatch", Some(branch_id.ply), "departure or its full starting position differs from the supplied upper-bound line"));
        }
        let required = puzzle.deadline() + 1 - branch.ply;
        report["public"]["required_horizon_after_departure"] = json!(required);
        let insufficient = horizon.filter(|&h| Ply::from(h) < required).map(|h| {
            Failure::new("insufficient_public_horizon", Some(branch.ply),
                format!("public proof covers {h} plies after the departure; {required} are required"))
        });
        if insufficient.is_some() { report["public"]["required_range_covered"] = json!(false); }
        let trace = record.trace(&branch, &puzzle.audit_prefix());
        report["public"]["wire_reconstructed"] = json!(trace.is_ok());
        let trace = trace?;
        let replay = public::replay(&puzzle.board, &branch, &trace, horizon);
        report["public"]["referee_replayed"] = json!(replay.is_ok());
        replay?;
        Ok((trace, insufficient))
    })();
    let (mut trace, insufficient) = match result {
        Ok(result) => result,
        Err(failure) => {
            if failure.code == "illegal_public_reply" { report["public"]["legal_replies"] = json!(false); }
            if matches!(failure.code, "illegal_public_reply" | "missing_public_continuation" | "public_line_loses") {
                report["public"]["all_attacks_covered"] = json!(false);
                report["public"]["required_range_covered"] = json!(false);
            }
            report["reason"] = json!(failure);
            return Ok(report);
        }
    };
    report["public"]["legal_replies"] = json!(true);
    report["public"]["all_attacks_covered"] = json!(true);
    report["public"]["required_range_covered"] = json!(insufficient.is_none());
    let mut graph = Graph::default();
    let mut generated_exits = HashSet::new();
    let (end, root, attacker) = (dump.header().end, dump.header().root, dump.header().before.board().1);
    if let Some(root) = root { target(root, branch_id.ply, &mut trace, &mut generated_exits); }
    let mut outside = 0;
    while let Some(vertex) = dump.vertex()? {
        let key = vertex.position.board();
        let comparable = trace.get(key);
        let publicly_chosen = comparable.and_then(|node| node.reply);
        let attack = key.1 == attacker;
        if vertex.earliest_exit.is_some() { generated_exits.insert(*key); }
        // A public prefix exit is not a member of the expanded public set.
        if comparable.is_none_or(|node| node.exit) { outside += 1; }
        let mut opened = false;
        for _ in 0..vertex.edges {
            let edge = dump.edge()?;
            let public_reply = publicly_chosen == Some(edge.mv);
            opened |= public_reply;
            target(edge.target, vertex.arrival.saturating_add(1), &mut trace, &mut generated_exits);
            graph.edges.push(Arc { to: edge.target.into(), public_reply, losing_reply: !attack && edge.reply == Reply::Losing });
        }
        if let Some(node) = trace.get_mut(key) {
            arrived(node, vertex.arrival);
            node.generated.is_vertex = true;
            node.generated.opened |= opened;
        }
        graph.vertices.push(Vertex { attack, all_attacks_open: vertex.all_attacks_open, state: vertex.state,
            earliest_exit: vertex.earliest_exit.unwrap_or(NEVER), end: graph.end()? });
    }
    dump.finish()?;
    let root = root.map(To::from);
    let [public_policy, any_policy] = graph.contains(root, branch_id.ply);
    let mut comparable = 0_u32;
    let mut opened = 0_u32;
    let mut first = None;
    let mut both = 0;
    let mut public_only = 0;
    let mut earlier = 0;
    let mut same = 0;
    let mut later = 0;
    let mut earliest_by = 0;
    let mut latest_by = 0;
    for (key, node) in &trace {
        if node.exit {
            if generated_exits.contains(key) { both += 1; } else { public_only += 1; }
        }
        if let Some(reply) = node.reply && node.generated.is_vertex {
            comparable += 1;
            if node.generated.opened { opened += 1; }
            else if first.is_none_or(|(_, previous, _): (&BoardOnly, &public::Node, _)| node.order < previous.order) {
                first = Some((key, node, reply));
            }
        }
        if let Some(arrival) = node.generated.arrival {
            match arrival.cmp(&node.arrival) {
                std::cmp::Ordering::Less => { earlier += 1; earliest_by = earliest_by.max(node.arrival - arrival); }
                std::cmp::Ordering::Equal => same += 1,
                std::cmp::Ordering::Greater => { later += 1; latest_by = latest_by.max(arrival - node.arrival); }
            }
        }
    }
    let first = first.map(|(position, node, mv)| -> io::Result<_> {
        Ok(json!({ "sfen": sfen(position)?, "public_ply": node.arrival,
            "generated_ply": node.generated.arrival, "reply": format_move(mv) }))
    }).transpose()?;
    let generated_only = generated_exits.len() - both;
    let mut observations = Vec::new();
    if opened < comparable { observations.push("public_reply_not_opened"); }
    if public_only != 0 || generated_only != 0 || earlier != 0 || later != 0 {
        observations.push("exits_or_arrivals_differ");
    }
    if let End::Stopped(stop) = end {
        if matches!(stop, Stop::VisitLimit | Stop::TimeLimit | Stop::VertexLimit | Stop::EdgeLimit | Stop::MemoryBudget | Stop::Allocation) {
            observations.push("resource_limit");
        }
        observations.push(if any_policy { "closed_set_in_stopped_graph" } else { "no_closed_set_in_stopped_graph" });
    }
    // A shorter but verified public record still describes its own horizon.
    // Its metrics are diagnostic observations, not an established comparison.
    report["comparison_established"] = json!(insufficient.is_none());
    report["reason"] = json!(insufficient);
    report["opened_replies"] = json!({ "comparable": comparable, "opened": opened,
        "fraction": (comparable != 0).then(|| f64::from(opened) / f64::from(comparable)), "first_unopened": first });
    report["vertices"] = json!({ "generated": graph.vertices.len(), "outside_public_set": outside,
        "behind_losing_replies": graph.behind_losing_replies(root), "generation_end": end.code() });
    report["exits"] = json!({ "both": both, "public_only": public_only, "generated_only": generated_only });
    report["earliest_arrival"] = json!({ "earlier": earlier, "same": same, "later": later,
        "largest_advance": earliest_by, "largest_delay": latest_by });
    report["closed_set"] = json!({ "public_policy": public_policy, "any_policy": any_policy });
    report["observations"] = json!(observations);
    if matches!(end, End::Stopped(_)) && !any_policy {
        report["unobserved"] = json!(["whether the unopened continuations can complete a closed set"]);
    }
    Ok(report)
}

fn arrived(node: &mut public::Node, ply: Ply) {
    node.generated.arrival = Some(node.generated.arrival.map_or(ply, |known| known.min(ply)));
}

fn target(target: Target, arrival: Ply, trace: &mut public::Trace, generated_exits: &mut HashSet<BoardOnly>) {
    if let Target::Exit { position, .. } = target {
        let key = position.board();
        generated_exits.insert(*key);
        if let Some(node) = trace.get_mut(key) { arrived(node, arrival); }
    }
}

fn sfen((pieces, side): &BoardOnly) -> io::Result<String> {
    let mut builder = PositionBuilder::new(*side);
    for (square, &piece) in Square::all().zip(pieces) {
        if !piece.is_empty() { builder.put(square, piece).map_err(io::Error::other)?; }
    }
    Ok(to_sfen(&builder.finish().map_err(io::Error::other)?))
}
