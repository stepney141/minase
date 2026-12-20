use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use mate_search_branch_certificates_tool::certificate::{Manifest, UpperHeader};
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

fn run(dir: &Path, checker: &Path) -> Output {
    Command::new(GEN).args(["all", "--cert-dir"]).arg(dir).arg("--checker").arg(checker)
        .args(["--round", "1", "--strategy", "pn", "--exit", "timed", "--sharing", "exits",
            "--reply-hints", "line-and-checked", "--finite-window", "12", "100000", "10000"])
        .output().unwrap()
}

fn verify(dir: &Path) -> (Output, Value) {
    let output = Command::new(CHECKER).arg("verify").arg(dir).output().unwrap();
    let checked = serde_json::from_slice(&output.stdout).unwrap();
    (output, checked)
}

// Close the real checker's connection on the second proof request. The first
// proof has already been acknowledged and committed. The second is a real
// temporary certificate written by the generator, with no acknowledgement.
fn interrupted_checker(dir: &Dir) -> PathBuf {
    let wrapper = dir.0.join("interrupt-checker");
    fs::write(&wrapper, format!("#!/usr/bin/env python3\n\
        import subprocess, sys\n\
        with subprocess.Popen([{CHECKER:?}, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as child:\n\
        \x20   print(child.stdout.readline(), end='', flush=True)\n\
        \x20   request = sys.stdin.readline()\n\
        \x20   child.stdin.write(request)\n\
        \x20   child.stdin.flush()\n\
        \x20   print(child.stdout.readline(), end='', flush=True)\n\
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

    let wrapper = interrupted_checker(&work);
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
        assert_eq!(restored.attempts, expected.attempts, "attempts across rename={rename}");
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
