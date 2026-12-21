use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn fixture() -> (Manifest, BranchId) {
    // R3d-3a, K1a-1b, Q2d-2b is a three-ply winning line. The shorter
    // deadline is ply 2. Deliberately include no upper strategy here: the
    // test targets the branch checker, not upper-certificate generation.
    let puzzle = Puzzle::from_usi("11k/12/12/9RQ1/12/12/12/12/12/12/12/K11 b - 1\n3d3a 1a1b 2d2b").unwrap();
    let problem = puzzle.problem().unwrap();
    let branches: Vec<_> = puzzle.departures(&puzzle.board).into_iter().map(|(ply, mv)| BranchId::new(ply, mv)).collect();
    // Q2d-1c checks along the first file, but K-2a is an escape; the
    // departure itself therefore cannot finish the game (Articles 8/21).
    let first = BranchId::new(1, crate::puzzle::decode_move([15, 2, 144, 0]).unwrap());
    assert!(branches.contains(&first));
    let problem_sha256 = digest_text(problem_digest(&problem, &problem.sfen, None));
    (Manifest { version: crate::certificate::VERSION, problem, problem_sha256, branches, upper: None,
        certificates: vec![], attempts: vec![], runs: vec![], journal: crate::certificate::JournalPrefix::empty() }, first)
}

#[test]
fn omission_of_an_alternative_check_is_not_incomplete_coverage_but_an_invalid_list() {
    let (mut manifest, _) = fixture();
    manifest.branches.remove(0);
    assert!(matches!(Session::start(Path::new("."), &manifest, true), Err(Error::BranchList)));
}

#[test]
fn a_different_sfen_move_counter_does_not_change_the_problem_binding() {
    let (mut manifest, _) = fixture();
    // The position starts without history. The notation's move counter
    // may differ without changing any of the root position's fields.
    manifest.problem.sfen = manifest.problem.sfen.replace(" - 1 -", "  -  18  -");
    assert!(manifest.problem.sfen.contains("18"));
    let session = Session::start(Path::new("."), &manifest, true).unwrap();
    assert_eq!(digest_text(session.problem_id()), manifest.problem_sha256);
}

#[test]
fn a_manifest_without_the_upper_certificate_cannot_certify_the_result() {
    let (manifest, _) = fixture();
    assert!(matches!(Session::start(Path::new("."), &manifest, false), Err(Error::MissingUpper)));
}

struct Dir(std::path::PathBuf);
impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("msbc-unit-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Dir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

#[test]
fn timed_certificate_cannot_shorten_the_deadline_using_its_header() {
    let dir = Dir::new();
    let (manifest, branch) = fixture();
    let mut manifest = manifest;
    let upper = dir.0.join(UPPER);
    let attacks = [[27, 24, 144, 0], [15, 13, 144, 0], [24, 12, 144, 0], [15, 13, 144, 0]]
        .map(|bytes| crate::puzzle::decode_move(bytes).unwrap());
    UpperHeader::write(&mut fs::File::create(&upper).unwrap(), 3, &attacks).unwrap();
    let sha256 = crate::certificate::sha256_file(&upper).unwrap();
    let problem = problem_digest(&manifest.problem, &manifest.problem.sfen, Some(&sha256));
    manifest.problem_sha256 = digest_text(problem);
    manifest.upper = Some(UpperRecord { file: UPPER.to_owned(), sha256, height: 3, vertices: 5 });
    let path = dir.0.join(temporary_branch_name(1));
    // With an honest bound of two, a continuing position at ply one still
    // needs a defending reply. The false bound of one would consume none.
    let header = BranchHeader { number: 1, problem, branch, kind: Kind::Timed, limit: 1, vertices: 0, replies: 0, references: vec![] };
    header.write(&mut fs::File::create(&path).unwrap(), &[]).unwrap();
    let mut session = Session::start(&dir.0, &manifest, false).unwrap();
    let error = session.verify_temporary(&dir.0, 1).unwrap_err();
    assert!(matches!(error, Error::Branch(Rejection::MissingReply { ply: 1 })), "{error}");
}

#[test]
fn a_bounded_reply_is_checked_at_the_remaining_horizon_derived_from_the_line() {
    let dir = Dir::new();
    let (manifest, branch) = fixture();
    let reply = crate::puzzle::decode_move([0, 12, 144, 0]).unwrap();
    let problem = problem_digest(&manifest.problem, &manifest.problem.sfen, None);
    let mut header = BranchHeader { number: 1, problem, branch, kind: Kind::Bounded, limit: 0, vertices: 1, replies: 1, references: vec![] };
    let path = dir.0.join(temporary_branch_name(1));
    header.write(&mut fs::File::create(&path).unwrap(), &[reply]).unwrap();
    let mut session = Session::start(&dir.0, &manifest, true).unwrap();
    assert!(matches!(session.verify_temporary(&dir.0, 1), Err(Error::Format(FormatError::Inconsistent("remaining plies")))));

    // K1a-2a evades Q1c. The departure is ply 1 and the deadline is ply 2,
    // so this single reply is enough. The rejected header did not advance N.
    header.limit = 1;
    header.write(&mut fs::File::create(&path).unwrap(), &[reply]).unwrap();
    session.verify_temporary(&dir.0, 1).unwrap();
    assert_eq!(session.summary(0.0).by_kind, [0, 0, 1]);
}

#[test]
fn the_reference_allowlist_cannot_use_a_valid_finite_certificate_as_a_shared_exit() {
    let dir = Dir::new();
    let (manifest, first) = fixture();
    let mut session = Session::start(&dir.0, &manifest, true).unwrap();
    let reply = crate::puzzle::decode_move([0, 12, 144, 0]).unwrap();
    let problem = session.problem_id();
    let header = BranchHeader { number: 1, problem, branch: first, kind: Kind::Timed, limit: 2, vertices: 1, replies: 1, references: vec![] };
    header.write(&mut fs::File::create(dir.0.join(temporary_branch_name(1))).unwrap(), &[reply]).unwrap();
    session.verify_temporary(&dir.0, 1).unwrap();
    let other = *manifest.branches.iter().find(|&&branch| branch != first).unwrap();
    let header = BranchHeader { number: 2, problem, branch: other, kind: Kind::Closed, limit: 0, vertices: 0, replies: 0, references: vec![1] };
    header.write(&mut fs::File::create(dir.0.join(temporary_branch_name(2))).unwrap(), &[]).unwrap();
    assert!(matches!(session.verify_temporary(&dir.0, 2), Err(Error::Reference(1))));
}

fn repeated_departure_fixture() -> (Manifest, BranchId, BranchId, Move) {
    let puzzle = Puzzle::from_usi(concat!(
        "10R1/9K1k/9B2/12/12/12/12/12/12/p11/12/12 b\n",
        "2a2b 1b1a 2b2a 1a1b 2a2b 1b1a 2b2a 1a1b 2a1a",
    )).unwrap();
    let problem = puzzle.problem().unwrap();
    let problem_sha256 = digest_text(problem_digest(&problem, &problem.sfen, None));
    let branches = puzzle.departures(&puzzle.board).into_iter().map(|(ply, mv)| BranchId::new(ply, mv)).collect();
    let manifest = Manifest { version: crate::certificate::VERSION, problem, problem_sha256, branches, upper: None,
        certificates: vec![], attempts: vec![], runs: vec![], journal: crate::certificate::JournalPrefix::empty() };
    // At both attacking turns K3b-2b lets White immediately capture
    // the last Black royal, by Article 21. The second turn is four plies later.
    let decode = |mv| crate::puzzle::decode_move(mv).unwrap();
    let departure = decode([25, 13, 144, 0]);
    (manifest, BranchId::new(1, departure), BranchId::new(5, departure), decode([1, 13, 144, 0]))
}

#[test]
fn a_session_accepts_a_later_unconditional_witness_without_a_line_dependency() {
    let dir = Dir::new();
    let (manifest, before, after, reply) = repeated_departure_fixture();
    let mut session = Session::start(&dir.0, &manifest, true).unwrap();
    let problem = session.problem_id();
    let later = BranchHeader { number: 1, problem, branch: after, kind: Kind::Closed,
        limit: 0, vertices: 1, replies: 1, references: vec![] };
    later.write(&mut fs::File::create(dir.0.join(temporary_branch_name(1))).unwrap(), &[reply]).unwrap();
    session.verify_temporary(&dir.0, 1).unwrap();

    let earlier = BranchHeader { number: 2, problem, branch: before, kind: Kind::Closed,
        limit: 0, vertices: 0, replies: 0, references: vec![1] };
    earlier.write(&mut fs::File::create(dir.0.join(temporary_branch_name(2))).unwrap(), &[]).unwrap();
    session.verify_temporary(&dir.0, 2).unwrap();
    assert_eq!(session.summary(0.0).by_kind, [2, 0, 0]);
}

#[test]
fn a_bounded_certificate_cannot_reference_a_closed_certificate() {
    let dir = Dir::new();
    let (manifest, before, after, reply) = repeated_departure_fixture();
    let mut session = Session::start(&dir.0, &manifest, true).unwrap();
    let problem = session.problem_id();
    let closed = BranchHeader { number: 1, problem, branch: before, kind: Kind::Closed,
        limit: 0, vertices: 1, replies: 1, references: vec![] };
    closed.write(&mut fs::File::create(dir.0.join(temporary_branch_name(1))).unwrap(), &[reply]).unwrap();
    session.verify_temporary(&dir.0, 1).unwrap();
    let bounded = BranchHeader { number: 2, problem, branch: after, kind: Kind::Bounded,
        limit: 3, vertices: 1, replies: 1, references: vec![1] };
    bounded.write(&mut fs::File::create(dir.0.join(temporary_branch_name(2))).unwrap(), &[reply]).unwrap();
    assert!(matches!(session.verify_temporary(&dir.0, 2), Err(Error::Reference(1))));
}

#[test]
fn a_closed_certificate_cannot_reference_a_bounded_certificate() {
    let dir = Dir::new();
    let (manifest, before, after, reply) = repeated_departure_fixture();
    let mut session = Session::start(&dir.0, &manifest, true).unwrap();
    let problem = session.problem_id();
    let bounded = BranchHeader { number: 1, problem, branch: before, kind: Kind::Bounded,
        limit: 7, vertices: 1, replies: 1, references: vec![] };
    bounded.write(&mut fs::File::create(dir.0.join(temporary_branch_name(1))).unwrap(), &[reply]).unwrap();
    session.verify_temporary(&dir.0, 1).unwrap();
    let closed = BranchHeader { number: 2, problem, branch: after, kind: Kind::Closed,
        limit: 0, vertices: 1, replies: 1, references: vec![1] };
    closed.write(&mut fs::File::create(dir.0.join(temporary_branch_name(2))).unwrap(), &[reply]).unwrap();
    assert!(matches!(session.verify_temporary(&dir.0, 2), Err(Error::Reference(1))));
}
