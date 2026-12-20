use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use mate_search_branch_certificates_tool::certificate::BranchId;
use mate_search_branch_certificates_tool::dump::{self, Edge, End, Header, Reader, Reply, State, Target, Vertex};
use mate_search_branch_certificates_tool::graph::Stop;
use mate_search_branch_certificates_tool::puzzle::{csv_move, parse_position};
use minase_core::notation::sfen::parse_extended_sfen;
use minase_core::{Game, GameStatus, MoveRules, Position, PromotionRule, Rules};
use serde_json::{Value, json};

const GEN: &str = env!("CARGO_BIN_EXE_branch-certificates");
const CHECKER: &str = env!("CARGO_BIN_EXE_branch-certificate-checker");
const COLLATOR: &str = env!("CARGO_BIN_EXE_branch-certificate-collator");
const INITIAL: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/K11 b";
const DEPARTURE: &str = "15,2,144,0";
const ESCAPE: &str = "0,12,144,0";
const IGNORES_CHECK: &str = "0,1,144,0";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    dir: PathBuf,
    puzzle: PathBuf,
    snapshot: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "collator-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&dir).unwrap();
        let puzzle = dir.join("puzzle.txt");
        let snapshot = dir.join("opened.bin");
        // R3d-3a, K1a-1b, Q2d-2b is the main line. The alternative
        // Q2d-1c checks along the file; K1a-2a escapes, K1a-1b does not.
        let mut squares = ["aki"; 144];
        squares[0] = "_gyoku";
        squares[15] = "hon_ou";
        squares[27] = "hisha";
        squares[143] = "gyoku";
        fs::write(&puzzle, format!("{}\n3\n03040301\n01010102\n02040202\n", squares.join(" "))).unwrap();
        Self { dir, puzzle, snapshot }
    }

    fn collate(&self, wire: &[u8], pipe: bool) -> Value {
        let mut command = Command::new(COLLATOR);
        command.arg("--puzzle").arg(&self.puzzle).arg("--dump").arg(&self.snapshot)
            .args(["--ply", "1", "--move", DEPARTURE, "--public"]);
        let output = if pipe {
            let mut child = command.arg("-").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(wire).unwrap();
            child.wait_with_output().unwrap()
        } else {
            let path = self.dir.join("public.bin");
            fs::write(&path, wire).unwrap();
            command.arg(path).output().unwrap()
        };
        value(output)
    }
}
impl Drop for Fixture { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); } }

fn value(output: Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn branch() -> BranchId { BranchId::new(1, csv_move(DEPARTURE).unwrap()) }

// CP9 is eight little-endian words followed by four bytes per response.
fn public(horizon: u32, vertices: u32, replies: &[[u8; 4]]) -> Vec<u8> {
    [0x50394d43, 1, horizon, vertices, 0, 1, u32::from_le_bytes([15, 2, 144, 0]), replies.len() as u32]
        .into_iter().flat_map(u32::to_le_bytes).chain(replies.iter().flatten().copied()).collect()
}

fn record(position: &Position) -> dump::PositionRecord {
    dump::PositionRecord::new(position, false)
}

fn after(position: &Position, mv: &str) -> Position {
    let mut game = Game::from_position(Rules::JCSA, position.clone());
    assert_eq!(game.play(csv_move(mv).unwrap()), Ok(GameStatus::Ongoing));
    game.position().clone()
}

fn synthetic_snapshot(path: &Path) {
    let before = parse_position(INITIAL).unwrap();
    let entrance = after(&before, DEPARTURE);
    let mut out = File::create(path).unwrap();
    dump::write_header(&mut out, &Header {
        branch: branch(), before: record(&before), vertices: 3, root: Some(Target::Vertex(0)), end: End::Stopped(Stop::VisitLimit),
    }).unwrap();
    dump::write_vertex(&mut out, &Vertex {
        position: record(&entrance), arrival: 1, state: State::Unresolved, all_attacks_open: false, edges: 2,
    }).unwrap();
    for (mv, reply, child) in [(ESCAPE, Reply::Selected, 1), (IGNORES_CHECK, Reply::Losing, 2)] {
        dump::write_edge(&mut out, &Edge { mv: csv_move(mv).unwrap(), reply, target: Target::Vertex(child) }).unwrap();
    }
    dump::write_vertex(&mut out, &Vertex {
        position: record(&after(&entrance, ESCAPE)), arrival: 2, state: State::Exit(2), all_attacks_open: false, edges: 0,
    }).unwrap();
    dump::write_vertex(&mut out, &Vertex {
        position: record(&after(&entrance, IGNORES_CHECK)), arrival: 2, state: State::AttackerWin, all_attacks_open: true, edges: 1,
    }).unwrap();
    dump::write_edge(&mut out, &Edge { mv: csv_move("2,1,144,0").unwrap(), reply: Reply::Other, target: Target::AttackerWin }).unwrap();
}

#[test]
fn matches_public_replies_and_counts_losing_work_and_exits_from_a_snapshot() {
    let fixture = Fixture::new();
    synthetic_snapshot(&fixture.snapshot);
    // After the single reply the public horizon ends, so K2a is a
    // public vertex rather than an exit; the snapshot exits there at ply 2.
    let report = fixture.collate(&public(1, 2, &[[0, 12, 144, 0]]), true);
    assert_eq!(report["comparison_established"], true, "{report}");
    let public = &report["public"];
    assert_eq!([&public["vertices"], &public["replies"], &public["legal_replies"], &public["all_attacks_covered"]],
        [&json!(2), &json!(1), &json!(true), &json!(true)]);
    let replies = &report["opened_replies"];
    assert_eq!([&replies["comparable"], &replies["opened"], &replies["first_unopened"]],
        [&json!(1), &json!(1), &Value::Null]);
    assert_eq!(replies["fraction"], 1.0);
    assert_eq!(report["vertices"]["outside_public_set"], 1);
    assert_eq!(report["vertices"]["behind_losing_replies"], 1);
    assert_eq!(report["vertices"]["generation_end"], "visit_limit");
    assert_eq!(report["exits"], json!({"both": 0, "public_only": 0, "generated_only": 1}));
    let arrivals = &report["earliest_arrival"];
    assert_eq!([&arrivals["earlier"], &arrivals["same"], &arrivals["later"]], [&json!(0), &json!(2), &json!(0)]);
    assert_eq!(report["closed_set"]["public_policy"], true);
    assert_eq!(report["closed_set"]["any_policy"], true);
}

#[test]
fn rejects_illegal_public_reply_with_a_comparison_reason() {
    let fixture = Fixture::new();
    synthetic_snapshot(&fixture.snapshot);
    let report = fixture.collate(&public(0, 1, &[[0, 24, 144, 0]]), false);
    assert_eq!(report["comparison_established"], false);
    assert_eq!(report["reason"]["code"], "illegal_public_reply", "{report}");
    assert_eq!(report["public"]["wire_reconstructed"], false);
    assert_eq!(report["public"]["legal_replies"], false);
}

#[test]
fn a_public_record_missing_king_checks_does_not_cover_the_branch() {
    let fixture = Fixture::new();
    synthetic_snapshot(&fixture.snapshot);
    // With one more ply, at least Q1c-2c checks K2a. The record only has
    // the root and the reply's child and cannot contain this continuation.
    let report = fixture.collate(&public(2, 2, &[[0, 12, 144, 0]]), false);
    assert_eq!(report["comparison_established"], false);
    assert_eq!(report["reason"]["code"], "missing_public_continuation", "{report}");
    assert_eq!(report["public"]["wire_reconstructed"], false);
    assert_eq!(report["public"]["all_attacks_covered"], false);
}

#[test]
fn a_public_reply_must_evade_check_even_at_the_last_recorded_attack_position() {
    let fixture = Fixture::new();
    synthetic_snapshot(&fixture.snapshot);
    // K1a-1b is a legal move under Article 8, and the two positions
    // reconstruct, but the public format needs a defence. Q1c could still
    // take K1b if the checker stopped without testing the boundary reply.
    let report = fixture.collate(&public(1, 2, &[[0, 1, 144, 0]]), false);
    assert_eq!(report["public"]["wire_reconstructed"], true, "{report}");
    assert_eq!(report["public"]["referee_replayed"], false);
    assert_eq!(report["public"]["all_attacks_covered"], false);
    assert_eq!(report["reason"]["code"], "public_line_loses");
}

#[test]
fn missing_public_departure_is_a_report_not_a_process_error() {
    let fixture = Fixture::new();
    synthetic_snapshot(&fixture.snapshot);
    let mut unrelated = public(0, 0, &[]);
    unrelated[4..8].copy_from_slice(&3_u32.to_le_bytes());
    let report = fixture.collate(&unrelated, false);
    assert_eq!(report["comparison_established"], false);
    assert_eq!(report["reason"]["code"], "missing_public_branch", "{report}");
}

#[test]
fn probe_records_the_cutoff_without_changing_search_or_overwriting_evidence() {
    let fixture = Fixture::new();
    let usi = fixture.dir.join("puzzle.usi");
    fs::write(&usi, format!("{INITIAL}\n3d3a 1a1b 2d2b\n")).unwrap();
    let certs = fixture.dir.join("certs");
    let init = Command::new(GEN).arg("diagnostic-init").arg("--cert-dir").arg(&certs)
        .args(["--checker", CHECKER, "--puzzle"]).arg(usi).output().unwrap();
    assert!(init.status.success(), "{init:?}");
    let trial = |path: Option<&Path>| {
        let mut command = Command::new(GEN);
        command.arg("probe").arg("--cert-dir").arg(&certs).args([
            "--checker", CHECKER, "--upto", "0", "--ply", "1", "--move", DEPARTURE, "--strategy", "pn",
        ]);
        if let Some(path) = path { command.arg("--dump").arg(path); }
        command.env("TMPDIR", &fixture.dir).args(["1", "100"]).output().unwrap()
    };
    let ordinary = value(trial(None));
    let dumped = value(trial(Some(&fixture.snapshot)));
    for key in ["reason", "result", "vertices", "visits"] {
        assert_eq!(dumped[key], ordinary[key], "{key}");
    }
    assert_eq!(dumped["reason"], "visit_limit");
    let bytes = fs::read(&fixture.snapshot).unwrap();
    let mut reader = Reader::new(bytes.as_slice()).unwrap();
    assert_eq!(reader.header().branch, branch());
    let entrance = reader.vertex().unwrap().unwrap();
    assert_eq!(entrance.arrival, 1);
    assert_eq!(entrance.edges, 0);
    assert_eq!(entrance.position.restore().unwrap(), after(&parse_position(INITIAL).unwrap(), DEPARTURE));
    assert!(reader.vertex().unwrap().is_none());
    reader.finish().unwrap();
    let compared = fixture.collate(&public(0, 1, &[[0, 12, 144, 0]]), false);
    assert_eq!(compared["opened_replies"], json!({
        "comparable": 1, "opened": 0, "fraction": 0.0,
        "first_unopened": { "sfen": "11k/12/11Q/9R2/12/12/12/12/12/12/12/K11 w",
            "public_ply": 1, "generated_ply": 1, "reply": ESCAPE },
    }), "{compared}");
    assert_eq!(compared["closed_set"], json!({ "public_policy": false, "any_policy": false }));
    assert!(!trial(Some(&fixture.snapshot)).status.success());
    assert_eq!(fs::read(&fixture.snapshot).unwrap(), bytes);
}

#[test]
fn binary_snapshot_keeps_lion_and_promotion_state_and_rejects_a_partial_record() {
    let p1 = MoveRules { promotion: PromotionRule::P1, ..MoveRules::standard() };
    let before = parse_extended_sfen("11k/12/10PR/12/12/12/12/12/12/12/12/K11 w 1c 1 2c", p1)
        .unwrap().restore_position().unwrap();
    let position = dump::PositionRecord::new(&before, true);
    let mut bytes = Vec::new();
    dump::write_header(&mut bytes, &Header {
        branch: BranchId::new(9, csv_move("2,3,144,0").unwrap()), before: position,
        vertices: 0, root: Some(Target::SafeTerminal), end: End::Closed,
    }).unwrap();
    let reader = Reader::new(bytes.as_slice()).unwrap();
    assert!(reader.header().before.grace());
    assert_eq!(reader.header().before.restore().unwrap(), before);
    reader.finish().unwrap();
    bytes.pop();
    assert_eq!(Reader::new(bytes.as_slice()).err().unwrap().kind(), io::ErrorKind::UnexpectedEof);
}
