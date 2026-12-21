use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use mate_search_branch_certificates_tool::certificate::{Kind, Manifest, UpperHeader, sha256_file};
use mate_search_branch_certificates_tool::puzzle::{encode_move, parse_position};
use minase_core::notation::usi;
use minase_core::{Color, Game, GameResult, GameStatus, Move, MoveGenerator, Position, Rules};
use serde_json::Value;

const GEN: &str = env!("CARGO_BIN_EXE_branch-certificates");
const CHECKER: &str = env!("CARGO_BIN_EXE_branch-certificate-checker");
// Adapt the product's TIED_FIVE_PLY fixture to JCSA. K12l supplies the
// attacking royal; g12g prevents a king capture of an attacking piece from
// turning into an immediate loss by piece exhaustion (Article 22).
const FIVE: &str = "11k/12/12/8R1Q1/12/12/g11/12/12/12/12/K11 b - 1";
// Q3c can take K1a immediately. R2c-2a is also a winning check, but
// K1a-1b can make White last until Q3c-2b (Articles 8, 21 and 22).
const SLOW: &str = "11k/12/9QR1/12/12/12/12/12/12/12/12/K11 b - 1";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("msbc-it-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Dir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

struct Tree { height: u64, edges: Vec<(Move, Tree)> }

// Independent, depth-limited exhaustive minimax under Article 8 and the
// Game adjudication rules. It neither uses the product search nor any of the
// tool's graph generation, proof check, line or branch traversal.
fn exhaustive(game: &mut Game, attacker: Color, left: u64, fixed: Option<Move>) -> Option<Tree> {
    if let GameStatus::Finished(result) = game.status() {
        return matches!(result, GameResult::Win { winner, .. } if winner == attacker)
            .then_some(Tree { height: 0, edges: vec![] });
    }
    if left == 0 { return None; }
    let attacking = game.position().side_to_move() == attacker;
    let mut moves = game.legal_moves();
    moves.sort_unstable_by_key(|&mv| encode_move(mv));
    let generator = MoveGenerator::new(Rules::JCSA.moves);
    let mut edges = Vec::new();
    for mv in moves.into_iter().filter(|mv| fixed.is_none_or(|wanted| *mv == wanted)) {
        let (_, undo) = game.play_with_undo(mv).unwrap();
        let child = if !attacking || game.position().royal_pieces(attacker.opposite()).is_empty()
            || game.position().is_in_check(&generator)
        { exhaustive(game, attacker, left - 1, None) } else { None };
        game.unplay(undo);
        if attacking {
            if let Some(child) = child && edges.first().is_none_or(|(_, previous): &(_, Tree)| child.height < previous.height) {
                edges.clear();
                edges.push((mv, child));
            }
        } else {
            edges.push((mv, child?));
        }
    }
    let height = edges.iter().map(|(_, child)| child.height).max()? + 1;
    Some(Tree { height, edges })
}

fn serialize_strategy(
    game: &mut Game,
    attacker: Color,
    tree: &Tree,
    checked: &mut Vec<Position>,
    active: &mut Vec<Position>,
    moves: &mut Vec<Move>,
) -> bool {
    if tree.height == 0 { return true; }
    let key = (!game.piece_exhaustion_grace_pending()).then(|| game.position().clone());
    if let Some(position) = &key {
        if active.contains(position) { return false; }
        if checked.contains(position) { return true; }
        active.push(position.clone());
    }
    if game.position().side_to_move() == attacker { moves.push(tree.edges[0].0); }
    for (mv, child) in &tree.edges {
        let (_, undo) = game.play_with_undo(*mv).unwrap();
        let closed = serialize_strategy(game, attacker, child, checked, active, moves);
        game.unplay(undo);
        if !closed { return false; }
    }
    if let Some(position) = key { active.pop(); checked.push(position); }
    true
}

fn longest(tree: &Tree) -> Vec<Move> {
    let mut moves = Vec::new();
    let mut current = tree;
    while let Some((mv, child)) = current.edges.iter().max_by_key(|(_, child)| child.height) {
        moves.push(*mv);
        current = child;
    }
    moves
}

fn scenario(dir: &Dir, slower: bool) -> (PathBuf, PathBuf) {
    let sfen = if slower { SLOW } else { FIVE };
    let initial = parse_position(sfen).unwrap();
    let mut game = Game::from_position(Rules::JCSA, initial);
    let attack = game.position().side_to_move();
    let tree = if slower {
        let quick = usi::parse(game.position(), "3c1a").unwrap();
        assert_eq!(exhaustive(&mut game, attack, 1, Some(quick)).unwrap().height, 1);
        let slow = usi::parse(game.position(), "2c2a").unwrap();
        exhaustive(&mut game, attack, 3, Some(slow)).expect("three-ply alternative strategy")
    } else {
        let early = exhaustive(&mut game, attack, 4, None);
        assert_eq!(early.as_ref().map(|tree| (tree.height, longest(tree))), None);
        exhaustive(&mut game, attack, 5, None).expect("five-ply strategy")
    };
    assert_eq!(tree.height, if slower { 3 } else { 5 });
    let mut attacks = Vec::new();
    assert!(serialize_strategy(&mut game, attack, &tree, &mut vec![], &mut vec![], &mut attacks));
    let upper = dir.0.join("strategy.cert");
    let puzzle = dir.0.join("puzzle.usi");
    let mut input = fs::File::create(&puzzle).unwrap();
    writeln!(input, "{sfen}").unwrap();
    for mv in longest(&tree) {
        writeln!(input, "{}", usi::text_generated(game.position(), mv)).unwrap();
        game.play(mv).unwrap();
    }
    UpperHeader::write(&mut fs::File::create(&upper).unwrap(), tree.height, &attacks).unwrap();
    (puzzle, upper)
}

fn succeeded(output: &Output) {
    assert!(output.status.success(), "status={} stdout={} stderr={}", output.status,
        String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

fn init(dir: &Path, puzzle: &Path, upper: &Path) -> Output {
    Command::new(GEN).args(["init", "--cert-dir"]).arg(dir).arg("--puzzle").arg(puzzle)
        .arg("--upper-cert").arg(upper).args(["--checker", CHECKER]).output().unwrap()
}

fn all_command(mode: &str, dir: &Path, checker: &Path) -> Command {
    let mut command = Command::new(GEN);
    command.args([mode, "--cert-dir"]).arg(dir).arg("--checker").arg(checker)
        .args(["--round", "1", "--strategy", "pn", "--exit", "timed", "--sharing", "exits"]);
    command
}

fn run(dir: &Path, checker: &Path) -> Output {
    all_command("all", dir, checker)
        .args(["--reply-hints", "line-and-checked", "--finite-window", "12", "100000", "10000"])
        .output().unwrap()
}

fn diagnostic_run(dir: &Path, checker: &Path) -> Output {
    all_command("diagnostic-all", dir, checker).args(["3000", "3000"]).output().unwrap()
}

fn bounded_command(dir: &Path, checker: &Path, query: &Path) -> Command {
    let mut command = Command::new(GEN);
    command.args(["bounded", "--cert-dir"]).arg(dir).arg("--checker").arg(checker)
        .args(["--round", "2", "--exit", "timed", "--sharing", "exits", "--query"])
        .arg(query).args(["--visits", "10", "--hash-mib", "1", "--rebuild-visits", "10000"]);
    command
}

fn bounded_run(dir: &Path, query: &Path) -> Output {
    bounded_command(dir, Path::new(CHECKER), query).output().unwrap()
}

fn verify_as(dir: &Path, mode: &str) -> (Output, Value) {
    let output = Command::new(CHECKER).arg(mode).arg(dir).output().unwrap();
    let checked = serde_json::from_slice(&output.stdout).unwrap();
    (output, checked)
}

fn verify(dir: &Path) -> (Output, Value) {
    verify_as(dir, "verify")
}

fn assert_same_trials(a: &Manifest, b: &Manifest) {
    // Interruption changes which execution owns later trials, not their
    // branch, round, conclusion, reason or mate length.
    let results = |manifest: &Manifest| {
        manifest.attempts.iter().cloned().map(|mut trial| {
            trial.run = std::num::NonZeroU64::MIN;
            trial
        }).collect::<Vec<_>>()
    };
    assert_eq!(results(a), results(b));
}

// Acknowledge `completed` proofs using the real checker, then drop the reply
// to the next request, after the generator writes that certificate to disk.
fn interrupted_checker(dir: &Dir, completed: u64) -> PathBuf {
    let wrapper = dir.0.join("interrupt-checker");
    fs::write(&wrapper, format!("#!/usr/bin/env python3\n\
        import subprocess, sys\n\
        with subprocess.Popen([{CHECKER:?}, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as child:\n\
        \x20   print(child.stdout.readline(), end='', flush=True)\n\
        \x20   for _ in range({completed}):\n\
        \x20       request = sys.stdin.readline()\n\
        \x20       child.stdin.write(request)\n\
        \x20       child.stdin.flush()\n\
        \x20       print(child.stdout.readline(), end='', flush=True)\n\
        \x20   sys.stdin.readline()\n\
        \x20   child.stdin.close()\n\
        \x20   sys.exit(child.wait())\n")).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    wrapper
}

#[test]
fn shortest_mate_reaches_complete_coverage_after_an_interrupted_round() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let uninterrupted = work.0.join("uninterrupted");
    succeeded(&init(&uninterrupted, &puzzle, &upper));
    succeeded(&run(&uninterrupted, Path::new(CHECKER)));
    let expected = Manifest::read(&uninterrupted).unwrap();
    let (result, proof) = verify(&uninterrupted);
    succeeded(&result);
    assert_eq!(proof["upper_bound"], 5);
    assert_eq!(proof["complete"], true);
    assert_eq!(proof["uncovered"], serde_json::json!([]));
    assert!(expected.certificates.len() >= 2, "test needs two separate successful commits");

    let wrapper = interrupted_checker(&work, 1);
    for rename in [false, true] {
        let recovered = work.0.join(if rename { "after-rename" } else { "before-rename" });
        succeeded(&init(&recovered, &puzzle, &upper));
        let stopped = run(&recovered, &wrapper);
        assert!(!stopped.status.success());
        assert!(String::from_utf8_lossy(&stopped.stderr).contains("closed its output"));
        let pending = recovered.join("branch-2.cert.tmp");
        assert!(pending.is_file(), "the second proof must already be on disk");
        if rename { fs::rename(pending, recovered.join("branch-2.cert")).unwrap(); }
        fs::write(recovered.join("manifest.json.tmp"), b"{\"unfinished\":").unwrap();
        fs::OpenOptions::new().append(true).open(recovered.join("attempts.jsonl")).unwrap().write_all(b"{\"orphan\":").unwrap();
        let (result, proof) = verify(&recovered);
        assert_eq!(result.status.code(), Some(2));
        assert_eq!(proof["certificate_count"], 1);
        assert_eq!(proof["complete"], false);
        succeeded(&run(&recovered, Path::new(CHECKER)));
        let restored = Manifest::read(&recovered).unwrap();
        assert_same_trials(&restored, &expected);
        assert_eq!(restored.certificates, expected.certificates, "proofs across rename={rename}");
        for proof in &expected.certificates {
            assert_eq!(fs::read(recovered.join(&proof.file)).unwrap(), fs::read(uninterrupted.join(&proof.file)).unwrap(), "{}", proof.file);
        }
        succeeded(&verify(&recovered).0);
    }
}

#[test]
fn a_slower_valid_upper_strategy_leaves_an_early_mate_uncovered_and_is_not_retried() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, true);
    let dir = work.0.join("slow-upper");
    succeeded(&init(&dir, &puzzle, &upper));
    succeeded(&run(&dir, Path::new(CHECKER)));
    let manifest = Manifest::read(&dir).unwrap();
    let (status, proof) = verify(&dir);
    assert_eq!(status.status.code(), Some(2), "{proof}");
    assert_eq!(proof["complete"], false);
    let fastest = manifest.attempts.iter().find(|trial| trial.branch.ply == 1
        && encode_move(trial.branch.departure.0) == [26, 0, 144, 0]).expect("the root royal capture is a departure");
    assert_eq!(fastest.reason, "attacker_wins_in_bounded_graph");
    assert!(!manifest.certificates.iter().any(|proof| proof.branch == fastest.branch));
    assert!(proof["uncovered"].as_array().unwrap().contains(&serde_json::to_value(fastest.branch).unwrap()));
    let again = run(&dir, Path::new(CHECKER));
    succeeded(&again);
    assert!(again.stdout.is_empty(), "a completed unresolved trial must not be retried in round 1");
    assert_eq!(Manifest::read(&dir).unwrap().attempts, manifest.attempts);
}

#[test]
fn changing_to_another_longest_line_invalidates_the_old_branch_certificate() {
    use mate_search_branch_certificates_tool::puzzle::decode_move;

    // R3d-3a leaves K1a-1b and K1a-2a among its three legal king moves.
    // Q2d-2b mates after the former; R3a-2a captures the royal after the
    // latter. A final attack is never enumerated as a departure.
    let work = Dir::new();
    let initial = "11k/12/12/9RQ1/12/12/12/12/12/12/12/K11 b - 1";
    let first = work.0.join("first.usi");
    let second = work.0.join("second.usi");
    fs::write(&first, format!("{initial}\n3d3a 1a1b 2d2b\n")).unwrap();
    fs::write(&second, format!("{initial}\n3d3a 1a2a 3a2a\n")).unwrap();
    let upper = work.0.join("upper.cert");
    let attacks = [[27, 24, 144, 0], [15, 13, 144, 0], [24, 12, 144, 0], [15, 13, 144, 0]]
        .map(|mv| decode_move(mv).unwrap());
    UpperHeader::write(&mut fs::File::create(&upper).unwrap(), 3, &attacks).unwrap();

    let original = work.0.join("original");
    let changed = work.0.join("changed");
    succeeded(&init(&original, &first, &upper));
    succeeded(&init(&changed, &second, &upper));
    succeeded(&run(&original, Path::new(CHECKER)));
    assert!(!Manifest::read(&original).unwrap().certificates.is_empty());

    let path = original.join("manifest.json");
    let mut old: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let new: Value = serde_json::from_slice(&fs::read(changed.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(new["branches"], old["branches"]);
    assert_eq!(new["upper"], old["upper"]);
    assert_ne!(new["problem"]["line"], old["problem"]["line"]);
    // Make the replacement manifest itself internally consistent. Its
    // existing certificates must still bind it to the earlier line.
    old.as_object_mut().unwrap().extend(new.as_object().unwrap().iter()
        .filter(|(key, _)| matches!(key.as_str(), "problem" | "problem_sha256"))
        .map(|(key, value)| (key.clone(), value.clone())));
    fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    let (checked, result) = verify(&original);
    assert_eq!(checked.status.code(), Some(1), "{result}");
    assert_eq!(result["error_code"], "problem_mismatch");
    assert!(!run(&original, Path::new(CHECKER)).status.success());
}

#[test]
fn committed_attempt_details_cannot_be_missing_short_or_changed() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("journal");
    succeeded(&init(&dir, &puzzle, &upper));
    succeeded(&run(&dir, Path::new(CHECKER)));
    let journal = dir.join("attempts.jsonl");
    let bytes = fs::read(&journal).unwrap();
    let manifest = fs::read(dir.join("manifest.json")).unwrap();
    let (first, rest) = bytes.split_first().expect("the run commits some trial details");
    assert_eq!(*first, b'{');
    let changed = [&b"["[..], rest].concat();
    for (label, replacement) in [
        ("missing", None),
        ("short", Some(&bytes[..bytes.len() - 1])),
        ("changed", Some(changed.as_slice())),
    ] {
        if let Some(replacement) = replacement { fs::write(&journal, replacement).unwrap(); }
        else { fs::remove_file(&journal).unwrap(); }
        let resumed = run(&dir, Path::new(CHECKER));
        assert!(!resumed.status.success(), "{label}: {resumed:?}");
        assert_eq!(fs::read(dir.join("manifest.json")).unwrap(), manifest, "{label}");
    }
}

#[test]
fn a_shared_exit_survives_interruption_and_requires_its_original_certificate() {
    let work = Dir::new();
    let puzzle = work.0.join("return.usi");
    // The four-ply cycle restores the root at ply 4, before R1 applies.
    // At both occurrences K3b-2b allows White to take the Black royal,
    // so the second occurrence can use the first one's closed proof.
    // A principal line with a cycle is intentionally diagnostic-only.
    fs::write(&puzzle, concat!(
        "10R1/9K1k/9B2/12/12/12/12/12/12/p11/12/12 b\n",
        "2a2b 1b1a 2b2a 1a1b 2a2b 1b1a 2b2a 1a1b 2a1a\n",
    )).unwrap();
    let init = |dir: &Path| {
        let output = Command::new(GEN).args(["diagnostic-init", "--cert-dir"]).arg(dir)
            .arg("--puzzle").arg(&puzzle).args(["--checker", CHECKER]).output().unwrap();
        succeeded(&output);
    };
    let complete = work.0.join("uninterrupted");
    init(&complete);
    succeeded(&diagnostic_run(&complete, Path::new(CHECKER)));
    let expected = Manifest::read(&complete).unwrap();
    let royal_step = [25, 13, 144, 0];
    let witness = expected.certificates.iter().find(|record| record.branch.ply == 1 && encode_move(record.branch.departure.0) == royal_step).unwrap();
    let dependent = expected.certificates.iter().find(|record| record.branch.ply == 5 && encode_move(record.branch.departure.0) == royal_step).unwrap();
    assert_eq!((witness.kind, dependent.kind), (Kind::Closed, Kind::Closed));
    assert_eq!(dependent.references, [witness.number]);

    // Both processes reconstruct the original numbering after removing
    // these certificates, even though later unrelated proofs remain.
    let trial = Command::new(GEN).args(["probe", "--cert-dir"]).arg(&complete)
        .args(["--checker", CHECKER, "--upto", &expected.certificates.len().to_string(),
            "--ply", "1", "--move", "25,13,144,0", "--exclude-dependents",
            "--witness-rule", "line-reach", "--strategy", "pn", "3000", "3000"])
        .env("TMPDIR", &work.0).output().unwrap();
    succeeded(&trial);
    let probe: Value = serde_json::from_slice(&trial.stdout).unwrap();
    assert_eq!(probe["checker"]["ok"], true);
    let omitted = probe["excluded_certificates"].as_array().unwrap();
    assert!(omitted.contains(&serde_json::json!(witness.number)));
    assert!(omitted.contains(&serde_json::json!(dependent.number)));

    let wrapper = interrupted_checker(&work, dependent.number - 1);
    let recovered = work.0.join("recovered");
    init(&recovered);
    let interrupted = diagnostic_run(&recovered, &wrapper);
    assert!(!interrupted.status.success(), "{interrupted:?}");
    let temporary = recovered.join(format!("{}.tmp", dependent.file));
    fs::rename(temporary, recovered.join(&dependent.file)).unwrap();
    let prefix = Manifest::read(&recovered).unwrap();
    assert_eq!(prefix.certificates.len() as u64, dependent.number - 1);
    fs::OpenOptions::new().append(true).open(recovered.join("attempts.jsonl")).unwrap()
        .write_all(b"{\"orphan\":true}\n{\"unfinished\":").unwrap();
    succeeded(&diagnostic_run(&recovered, Path::new(CHECKER)));
    let resumed = Manifest::read(&recovered).unwrap();
    assert_same_trials(&resumed, &expected);
    assert_eq!(resumed.certificates, expected.certificates);
    for proof in &expected.certificates {
        assert_eq!(fs::read(recovered.join(&proof.file)).unwrap(), fs::read(complete.join(&proof.file)).unwrap(), "{}", proof.file);
    }
    assert_eq!(resumed.runs.len(), 2);
    assert_eq!(resumed.runs[0], prefix.runs[0]);
    assert_eq!(resumed.runs[0].checker_sha256, sha256_file(&wrapper).unwrap());
    assert_eq!(resumed.runs[1].checker_sha256, sha256_file(Path::new(CHECKER)).unwrap());
    let rows: Vec<Value> = fs::read_to_string(recovered.join("attempts.jsonl")).unwrap().lines()
        .map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(rows.len(), resumed.attempts.len());
    assert_eq!(rows.iter().map(|row| row["run"].as_u64().unwrap()).collect::<Vec<_>>(),
        resumed.attempts.iter().map(|trial| trial.run.get()).collect::<Vec<_>>());

    let present = recovered.join(&witness.file);
    let hidden = recovered.join("witness.tmp");
    fs::rename(&present, &hidden).unwrap();
    assert_eq!(verify_as(&recovered, "verify-branches-only").0.status.code(), Some(1));
    assert!(!diagnostic_run(&recovered, Path::new(CHECKER)).status.success());
    fs::rename(hidden, present).unwrap();

    let removed = &mut Manifest::read(&recovered).unwrap();
    removed.certificates.retain(|record| record.number != witness.number);
    removed.replace(&recovered).unwrap();
    assert_eq!(verify_as(&recovered, "verify-branches-only").0.status.code(), Some(1));
    assert!(!diagnostic_run(&recovered, Path::new(CHECKER)).status.success());
}

#[test]
fn ordinary_bounded_does_not_treat_a_missing_upper_record_as_diagnostics() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("missing-upper");
    succeeded(&init(&dir, &puzzle, &upper));
    let mut manifest = Manifest::read(&dir).unwrap();
    manifest.upper = None;
    // Do not let the checksum of the removed upper record reject the run
    // on behalf of the mode check: this must only work in diagnostic-bounded.
    use mate_search_branch_certificates_tool::certificate::{digest_text, problem_digest};
    manifest.problem_sha256 = digest_text(problem_digest(&manifest.problem, &manifest.problem.sfen, None));
    manifest.replace(&dir).unwrap();
    let failed = bounded_run(&dir, Path::new(CHECKER));
    assert!(!failed.status.success(), "{failed:?}");
    assert!(String::from_utf8_lossy(&failed.stderr).contains("MissingUpper"), "{failed:?}");
    assert!(Manifest::read(&dir).unwrap().runs.is_empty());
}

#[test]
fn durable_runs_reject_missing_or_wrong_checker_witness_rule_without_advancing_the_manifest() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("checker-rules");
    succeeded(&init(&dir, &puzzle, &upper));
    let path = dir.join("manifest.json");
    let before = fs::read(&path).unwrap();
    let checker = work.0.join("incompatible-checker");
    for (rule, error) in [
        (None, "missing field `witness_rule`"),
        (Some("ply"), "checker witness rule mismatch: expected line-reach, got ply"),
    ] {
        let mut reply = serde_json::json!({"ok":true,"diagnostic":false,"vm_hwm_kib":1,"error":null});
        if let Some(rule) = rule { reply["witness_rule"] = serde_json::json!(rule); }
        fs::write(&checker, format!("#!/bin/sh\ntest \"$1\" = serve || exit 2\nprintf '%s\\n' '{reply}'\n")).unwrap();
        fs::set_permissions(&checker, fs::Permissions::from_mode(0o700)).unwrap();
        // For bounded, the query path can exist without being a working query:
        // neither generator should begin a trial with this checker.
        for mode in ["all", "bounded"] {
            let result = if mode == "all" { run(&dir, &checker) }
                else { bounded_command(&dir, &checker, &checker).output().unwrap() };
            assert_eq!(fs::read(&path).unwrap(), before, "{mode}, {rule:?}: {result:?}");
            assert!(!result.status.success(), "{mode}, {rule:?}: {result:?}");
            assert!(String::from_utf8_lossy(&result.stderr).contains(error), "{mode}, {rule:?}: {result:?}");
        }
    }
}

#[test]
fn bounded_completes_an_incomplete_graph_round_and_keeps_its_query_provenance() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("bounded");
    succeeded(&init(&dir, &puzzle, &upper));
    succeeded(&all_command("all", &dir, Path::new(CHECKER))
        .args(["--finite-window", "12", "20", "1000"]).output().unwrap());
    let (before, summary) = verify(&dir);
    assert_eq!(before.status.code(), Some(2), "{summary}");
    assert_ne!(summary["certificate_count"], 0);
    assert_eq!(summary["complete"], false);

    let query = work.0.join("query");
    // The only fake is the external df-pn answer. The generator must find
    // legal replies itself and the real checker verifies every certificate.
    fs::write(&query, r#"#!/usr/bin/env python3
import json
import pathlib
import sys
args = dict(zip(sys.argv[1::2], sys.argv[2::2]))
assert args["--mode"] == "fresh"
plies = len(pathlib.Path(args["--puzzle"]).read_text().split("\n", 1)[1].split())
ply = int(args["--ply"])
pathlib.Path(args["--replies-out"]).touch(exist_ok=False)
print(json.dumps({"ply": ply, "move": args["--move"], "mode": "fresh", "upper": plies,
    "remaining": plies - 1 - ply, "outcome": "no_mate", "visit_limit": int(args["--visits"]),
    "hash_mib": int(args["--hash-mib"]), "mate_plies": None, "reason": None}))
"#).unwrap();
    fs::set_permissions(&query, fs::Permissions::from_mode(0o700)).unwrap();
    // A bare name could run a different executable through PATH than the
    // file in the working directory opened to compute its checksum.
    let checker = work.0.join("checker");
    std::os::unix::fs::symlink(CHECKER, &checker).unwrap();
    let shadow = work.0.join("shadow");
    fs::create_dir(&shadow).unwrap();
    for name in ["checker", "query"] {
        let path = shadow.join(name);
        fs::write(&path, "#!/bin/sh\nexit 99\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let inherited = std::env::var_os("PATH").expect("test executables use PATH");
    let path = std::env::join_paths(std::iter::once(shadow).chain(std::env::split_paths(&inherited))).unwrap();
    let bounded = bounded_command(&dir, Path::new("checker"), Path::new("query"))
        .current_dir(&work.0).env("PATH", path).output().unwrap();
    succeeded(&bounded);
    let row: Value = serde_json::from_str(std::str::from_utf8(&bounded.stdout).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!(row["witness_rule"], "line-reach");
    for key in ["arrays", "keys", "untried_replies", "pn_reply_order"] {
        assert_eq!(row.get(key), Some(&Value::Null), "bounded does not use graph options: {key}");
    }
    let (completed, summary) = verify(&dir);
    succeeded(&completed);
    assert_eq!(summary["complete"], true);
    assert!(summary["by_kind"][2].as_u64().unwrap() > 0);

    let manifest = Manifest::read(&dir).unwrap();
    assert_eq!(manifest.runs.len(), 2);
    assert_eq!(manifest.runs[0].query_sha256, None);
    assert_eq!(manifest.runs[1].checker_sha256, sha256_file(&checker).unwrap());
    assert_eq!(manifest.runs[1].query_sha256, Some(sha256_file(&query).unwrap()));
    assert_eq!(manifest.runs[1].witness_rule, mate_search_branch_certificates_tool::verify::WitnessRule::LineReach);
    assert!(manifest.attempts.iter().any(|trial| trial.round.get() == 2 && trial.run.get() == 2));
    succeeded(&bounded_run(&dir, &query));
    let resumed = Manifest::read(&dir).unwrap();
    assert_eq!(manifest.attempts, resumed.attempts);
    assert_eq!(manifest.certificates, resumed.certificates);
    assert_eq!(resumed.runs.len(), 3);
    assert_eq!(&resumed.runs[..2], manifest.runs.as_slice());
}

#[test]
fn probe_reconstructs_the_recorded_prefix_without_changing_any_file() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("probe-source");
    succeeded(&init(&dir, &puzzle, &upper));
    let original = run(&dir, Path::new(CHECKER));
    succeeded(&original);
    let rows: Vec<Value> = fs::read_to_string(dir.join("attempts.jsonl")).unwrap()
        .lines().map(|row| serde_json::from_str(row).unwrap()).collect();
    let row = rows.iter().find(|row| row["result"] == "verified" && row["prior_certificate"].as_u64().unwrap() > 0)
        .expect("pick a successful trial with earlier proofs and learnt replies");
    let upto = row["prior_certificate"].as_u64().unwrap();
    let ply = row["ply"].as_u64().unwrap();
    let mv = row["move"].as_str().unwrap();
    let contents = || fs::read_dir(&dir).unwrap().map(|entry| {
        let path = entry.unwrap().path();
        (path.file_name().unwrap().to_owned(), fs::read(&path).unwrap())
    }).collect::<std::collections::BTreeMap<_, _>>();
    let before = contents();
    let manifest = Manifest::read(&dir).unwrap();
    let own = manifest.certificates.iter().find(|cert| {
        cert.branch.ply == ply && cert.branch.departure.0 == mate_search_branch_certificates_tool::puzzle::csv_move(mv).unwrap()
    }).unwrap().number;
    let attempt = |cutoff: u64, rule: Option<&str>| {
        let mut command = Command::new(GEN);
        command.args(["probe", "--cert-dir"]).arg(&dir).args(["--checker", CHECKER,
            "--upto", &cutoff.to_string(), "--ply", &ply.to_string(), "--move", mv]);
        if let Some(rule) = rule { command.args(["--witness-rule", rule]); }
        command.env("TMPDIR", &work.0).args(["--strategy", "pn", "--exit", "timed", "--sharing", "exits",
            "--reply-hints", "line-and-checked", "--finite-window", "12", "100000", "10000"]).output().unwrap()
    };
    // Its own proof is present, but it was not part of the original prefix.
    assert!(own > upto);
    let own_in_prefix = attempt(own, None);
    assert!(!own_in_prefix.status.success(), "{own_in_prefix:?}");
    assert!(String::from_utf8_lossy(&own_in_prefix.stderr).contains("OwnProof"), "{own_in_prefix:?}");
    let output = attempt(upto, None);
    succeeded(&output);
    let replay: Value = serde_json::from_slice(&output.stdout).unwrap();
    for key in ["ply", "move", "result", "reason", "vertices", "visits"] {
        assert_eq!(replay[key], row[key], "{key}");
    }
    assert_eq!(replay["checker"]["ok"], true);
    assert_eq!(replay["witness_rule"], "ply");
    assert_eq!(replay["excluded_certificates"], serde_json::json!([]));
    assert_eq!(replay["upto"], upto);
    assert_eq!(replay["manifest_certificate_count"], manifest.certificates.len());
    assert_eq!(replay["problem_sha256"], manifest.problem_sha256);
    assert_eq!(replay.get("pn_reply_order"), Some(&Value::Null), "this probe runs retro");

    // The finite prefix and trial give the same result and checked keys.
    // Ply does not use line-reach summaries after replay, so it must not
    // retain their allocation in the trial budget.
    let with_reach = attempt(upto, Some("line-reach"));
    succeeded(&with_reach);
    let with_reach: Value = serde_json::from_slice(&with_reach.stdout).unwrap();
    for key in ["result", "vertices", "visits"] {
        assert_eq!(replay[key], with_reach[key], "{key}");
    }
    let bytes = |row: &Value| row["resources"]["verifier_bytes"].as_u64().unwrap();
    assert!(bytes(&replay) < bytes(&with_reach), "ply={} line-reach={}", bytes(&replay), bytes(&with_reach));
    assert_eq!(contents(), before);
}

#[test]
fn probe_fails_if_its_independent_checker_rejects_the_candidate() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("probe-rejection");
    succeeded(&init(&dir, &puzzle, &upper));
    succeeded(&run(&dir, Path::new(CHECKER)));
    let manifest = Manifest::read(&dir).unwrap();
    let departure = manifest.certificates[0].branch;
    let reject = work.0.join("reject");
    // This peer returns the real wire shape and rejects the submitted proof.
    fs::write(&reject, r#"#!/bin/sh
test "$1" = probe && test -s "$3" || exit 2
cat >/dev/null
printf '%s\n' '{"ok":false,"diagnostic":false,"witness_rule":"ply","vm_hwm_kib":1,"error":"rejected test certificate"}'
exit 1
"#).unwrap();
    fs::set_permissions(&reject, fs::Permissions::from_mode(0o700)).unwrap();
    let output = Command::new(GEN).args(["probe", "--cert-dir"]).arg(&dir)
        .arg("--checker").arg(reject)
        .args(["--upto", "0", "--ply", &departure.ply.to_string(),
            "--move", &mate_search_branch_certificates_tool::puzzle::format_move(departure.departure.0),
            "--exclude-dependents", "--strategy", "pn", "--finite-window", "12", "100000", "10000"])
        .env("TMPDIR", &work.0).output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("independent checker rejected internally checked comparison certificate"), "{output:?}");
    assert!(error.contains("rejected test certificate"), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn probe_replays_checked_hints_that_change_the_first_pn_reply() {
    use mate_search_branch_certificates_tool::certificate::{BranchHeader, BranchId, BranchRecord, problem_digest};
    use mate_search_branch_certificates_tool::dump::Reader;
    use mate_search_branch_certificates_tool::puzzle::csv_move;

    let work = Dir::new();
    let puzzle = work.0.join("hints.usi");
    fs::write(&puzzle, concat!(
        "10R1/8K2k/12/12/12/12/12/12/12/p11/12/12 b\n",
        "2a2b 1b1a 2b2a 1a1b 2a2b 1b1a 2b2a 1a1b 2a1a 1b2a 1a2a\n",
    )).unwrap();
    let dir = work.0.join("pn-hints");
    succeeded(&Command::new(GEN).args(["diagnostic-init", "--cert-dir"]).arg(&dir)
        .arg("--puzzle").arg(&puzzle).args(["--checker", CHECKER]).output().unwrap());

    // K1b-1a takes the checking rook. The other king is too far away
    // to check, so the first branch has a two-vertex, one-reply proof.
    // Make this a timed proof: the reply can be learnt, not the exit reused.
    let check = "12,0,144,0";
    let reply = csv_move("1,0,144,0").unwrap();
    let mut manifest = Manifest::read(&dir).unwrap();
    let problem = problem_digest(&manifest.problem, &manifest.problem.sfen, None);
    let branch = BranchId::new(1, csv_move(check).unwrap());
    let path = dir.join("branch-1.cert");
    BranchHeader {
        number: 1, problem, branch, kind: Kind::Timed, limit: 10, vertices: 2, replies: 1, references: vec![],
    }.write(&mut fs::File::create(&path).unwrap(), &[reply]).unwrap();
    manifest.certificates.push(BranchRecord {
        number: 1, file: "branch-1.cert".into(), sha256: sha256_file(&path).unwrap(),
        branch, kind: Kind::Timed, vertices: 2, replies: 1, references: vec![],
    });
    manifest.replace(&dir).unwrap();

    // The first four plies restore the position. Without a hint, the
    // generation order puts K1b-2c ahead of K1b-1a; both evade the file check.
    // At five visits PN can open only its first choice, before either policy
    // examines another reply.
    for (mode, expected) in [("off", "1,14,144,0"), ("checked", "1,0,144,0")] {
        let dump = work.0.join(mode);
        let output = Command::new(GEN).args(["probe", "--cert-dir"]).arg(&dir)
            .args(["--checker", CHECKER, "--upto", "1", "--ply", "5", "--move", check,
                "--strategy", "pn", "--reply-hints", mode, "--arrays", "segmented",
                "--keys", "packed", "--untried-replies", "regenerate", "--dump"])
            .arg(&dump).env("TMPDIR", &work.0).args(["5", "300"]).output().unwrap();
        succeeded(&output);
        let row: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(row["strategy"], "pn");
        assert_eq!(row["reason"], "visit_limit");
        assert_eq!(row["arrays"], "segmented");
        assert_eq!(row["keys"], "packed");
        assert_eq!(row["untried_replies"], "regenerate");
        assert_eq!(row["pn_reply_order"], "generation");
        let mut reader = Reader::new(fs::File::open(dump).unwrap()).unwrap();
        assert_eq!(reader.vertex().unwrap().unwrap().edges, 1);
        assert_eq!(reader.edge().unwrap().mv, csv_move(expected).unwrap(), "{mode}");
    }
}

#[test]
fn official_rounds_reuse_a_later_witness_and_resume_the_selected_branches() {
    use mate_search_branch_certificates_tool::certificate::BranchId;
    use mate_search_branch_certificates_tool::puzzle::decode_move;
    use mate_search_branch_certificates_tool::verify::WitnessRule;

    let work = Dir::new();
    let puzzle = work.0.join("confluence.usi");
    let upper = work.0.join("confluence.cert");
    // On the longest line Q2c-1c, K1a-2a changes both starting squares.
    // Before that turn (ply 1), or on it (ply 3), Q-1b lets White take
    // the queen on 1b. The resulting position is the same, and neither
    // K4c nor B5c has a check on K1b. This is not a return to the line.
    fs::write(&puzzle, concat!(
        "11k/12/7BK1Q1/12/12/12/12/12/12/p11/12/12 b\n",
        "2c1c 1a2a 1c3a 2a1b 3a3b 12j12k 3b1b\n",
    )).unwrap();
    let mv = |from, to| decode_move([from, to, 144, 0]).unwrap();
    let attacks = [(14, 2), (2, 1), (2, 24), (24, 0), (24, 25), (50, 39), (50, 28),
        (25, 12), (25, 13), (25, 14), (25, 1), (24, 13), (50, 24), (24, 25),
        (24, 12), (2, 13), (2, 0)].map(|(from, to)| mv(from, to));
    UpperHeader::write(&mut fs::File::create(&upper).unwrap(), 7, &attacks).unwrap();
    let later = BranchId::new(3, mv(2, 1));
    let earlier = BranchId::new(1, mv(14, 1));
    let other = BranchId::new(1, mv(14, 12));
    let late_list = work.0.join("late.csv");
    let early_list = work.0.join("early.csv");
    fs::write(&late_list, "ply,move\n3,\"2,1,144,0\"\n").unwrap();
    // The list selects branches but does not change the manifest's order.
    fs::write(&early_list, "ply,move\n1,\"14,12,144,0\"\n1,\"14,1,144,0\"\n").unwrap();
    let options = ["--strategy", "pn", "--pn-reply-order", "closing", "--exit", "timed", "--sharing", "exits"];
    let round = |dir: &Path, checker: &Path, number: &str, list: &Path| {
        Command::new(GEN).args(["all", "--cert-dir"]).arg(dir).arg("--checker").arg(checker)
            .args(["--round", number, "--only-branches"]).arg(list).args(options)
            .args(["3000", "1000"]).output().unwrap()
    };
    let rows = |output: &Output| {
        succeeded(output);
        std::str::from_utf8(&output.stdout).unwrap().lines().map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    let prepare = |dir: &Path| {
        succeeded(&init(dir, &puzzle, &upper));
        let first = rows(&round(dir, Path::new(CHECKER), "1", &late_list));
        assert_eq!(first.len(), 1);
        assert_eq!(first[0]["witness_rule"], "line-reach");
        let path = dir.join("manifest.json");
        let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        // This independent first proof could also have been made under Ply.
        // Leave its execution record in the old format for the next round.
        assert_eq!(manifest["runs"][0].as_object_mut().unwrap().remove("witness_rule"),
            Some(serde_json::json!("line-reach")));
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let legacy = Manifest::read(dir).unwrap();
        assert_eq!(legacy.runs[0].witness_rule, WitnessRule::Ply);
        assert_eq!(legacy.attempts.iter().map(|trial| trial.branch).collect::<Vec<_>>(), [later]);
        let witness = &legacy.certificates[0];
        assert_eq!((witness.branch, witness.kind, witness.vertices, witness.replies), (later, Kind::Closed, 2, 1));
        assert!(witness.references.is_empty());
    };

    let complete = work.0.join("complete");
    prepare(&complete);
    let probe = Command::new(GEN).args(["probe", "--cert-dir"]).arg(&complete)
        .args(["--checker", CHECKER, "--upto", "1", "--ply", "1", "--move", "14,1,144,0", "--witness-rule", "line-reach"])
        .args(options).args(["3000", "1000"]).env("TMPDIR", &work.0).output().unwrap();
    let probe = rows(&probe);
    assert_eq!(probe.len(), 1);
    assert_eq!(probe[0]["checker"]["ok"], true);
    let official = rows(&round(&complete, Path::new(CHECKER), "2", &early_list));
    assert_eq!(official.len(), 2);
    for key in ["ply", "move", "witness_rule", "result", "reason", "vertices", "visits"] {
        assert_eq!(official[0][key], probe[0][key], "{key}");
    }
    assert_eq!(official[0]["reason"], "closed_with_shared_exits");
    let expected = Manifest::read(&complete).unwrap();
    assert_eq!(expected.attempts.iter().map(|trial| trial.branch).collect::<Vec<_>>(), [later, earlier, other]);
    assert_eq!(expected.certificates.iter().map(|proof| proof.branch).collect::<Vec<_>>(), [later, earlier, other]);
    assert_eq!(expected.certificates[1].references, [1]);
    assert!(expected.certificates[2].references.is_empty());
    assert_eq!(expected.runs[1].witness_rule, WitnessRule::LineReach);

    let (status, summary) = verify(&complete);
    assert_eq!(status.status.code(), Some(2), "{summary}"); // The list intentionally left other branches uncovered.
    assert_eq!(summary["certificate_count"], 3);
    assert_eq!(summary["by_kind"], serde_json::json!([3, 0, 0]));
    let count = |rule: &str| {
        Command::new(GEN).args(["count-exits", "--cert-dir"]).arg(&complete)
            .args(["--checker", CHECKER, "--witness-rule", rule]).output().unwrap()
    };
    let counted = count("line-reach");
    succeeded(&counted);
    let totals: Value = serde_json::from_str(std::str::from_utf8(&counted.stdout).unwrap().lines().last().unwrap()).unwrap();
    assert_eq!(totals["added_exits"], 2);
    let ply_only = count("ply");
    assert!(!ply_only.status.success(), "{ply_only:?}");

    let recovered = work.0.join("recovered");
    prepare(&recovered);
    let stopped = round(&recovered, &interrupted_checker(&work, 1), "2", &early_list);
    assert!(!stopped.status.success(), "{stopped:?}");
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("closed its output"), "{stopped:?}");
    let prefix = Manifest::read(&recovered).unwrap();
    assert_eq!(prefix.certificates.as_slice(), &expected.certificates[..2]);
    let resumed_rows = rows(&round(&recovered, Path::new(CHECKER), "2", &early_list));
    assert_eq!(resumed_rows.len(), 1);
    assert_eq!(resumed_rows[0]["move"], "14,12,144,0");
    let resumed = Manifest::read(&recovered).unwrap();
    assert_same_trials(&resumed, &expected);
    assert_eq!(resumed.certificates, expected.certificates);
    for proof in &expected.certificates {
        assert_eq!(fs::read(recovered.join(&proof.file)).unwrap(), fs::read(complete.join(&proof.file)).unwrap(), "{}", proof.file);
    }
}

#[test]
fn only_branches_rejects_bad_lists_covered_branches_and_conflicting_filters() {
    use mate_search_branch_certificates_tool::puzzle::format_move;

    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("only-branches");
    succeeded(&init(&dir, &puzzle, &upper));
    succeeded(&run(&dir, Path::new(CHECKER)));
    let manifest = fs::read(dir.join("manifest.json")).unwrap();
    let proof = Manifest::read(&dir).unwrap().certificates[0].branch;
    let entry = format!("{},\"{}\"\n", proof.ply, format_move(proof.departure.0));
    let list = work.0.join("branches.csv");

    for (contents, expected) in [
        ("ply,other\n".to_owned(), "header ply,move"),
        ("ply,move\n1,0,1,144,0\n".to_owned(), "line 2"),
        ("ply,move\n999,\"0,1,144,0\"\n".to_owned(), "unknown branch"),
        (format!("ply,move\n{entry}{entry}"), "duplicate branch"),
        (format!("ply,move\n{entry}"), "already has a certificate"),
    ] {
        fs::write(&list, contents).unwrap();
        let output = Command::new(GEN).args(["all", "--cert-dir"]).arg(&dir)
            .args(["--checker", CHECKER, "--round", "2", "--exit", "timed", "--sharing", "exits", "--only-branches"])
            .arg(&list).args(["100", "100"]).output().unwrap();
        assert!(!output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected), "{output:?}");
    }
    let conflict = Command::new(GEN).args(["all", "--cert-dir"]).arg(&dir)
        .args(["--checker", CHECKER, "--round", "2", "--exit", "timed", "--sharing", "exits",
            "--only-last-reason", "visit_limit", "--only-branches"])
        .arg(&list).args(["100", "100"]).output().unwrap();
    assert!(!conflict.status.success(), "{conflict:?}");
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("mutually exclusive"), "{conflict:?}");
    assert_eq!(fs::read(dir.join("manifest.json")).unwrap(), manifest);
}

#[test]
fn saved_certificate_with_changed_or_missing_content_is_not_counted_on_restart() {
    let work = Dir::new();
    let (puzzle, upper) = scenario(&work, false);
    let dir = work.0.join("tamper");
    succeeded(&init(&dir, &puzzle, &upper));
    assert!(!init(&dir, &puzzle, &upper).status.success());
    succeeded(&run(&dir, Path::new(CHECKER)));
    let manifest = Manifest::read(&dir).unwrap();
    let path = dir.join(&manifest.certificates[0].file);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, [bytes.as_slice(), b"altered"].concat()).unwrap();
    let (status, proof) = verify(&dir);
    assert_eq!(status.status.code(), Some(1));
    assert_eq!(proof["error_code"], "sha256_mismatch");
    assert!(!run(&dir, Path::new(CHECKER)).status.success());
    fs::remove_file(path).unwrap();
    assert_eq!(verify(&dir).0.status.code(), Some(1));
    assert!(!run(&dir, Path::new(CHECKER)).status.success());
}
