use crate::certificate::CsvMove;
use crate::puzzle::decode_move;

use super::*;

#[test]
fn disk_space_and_directory_boundary_decisions_need_no_allocation() {
    assert!(!enough_space(32 * GIB - 1));
    assert!(enough_space(32 * GIB));
    assert!(enough_space(32 * GIB + 1));
    assert!(!reached_disk_limit(24 * GIB - 1));
    assert!(reached_disk_limit(24 * GIB));
    assert!(reached_disk_limit(24 * GIB + 1));
}

#[test]
fn reason_filter_uses_the_most_recent_trial_and_never_repeats_a_completed_round() {
    let mv = CsvMove(decode_move([0, 1, 144, 0]).unwrap());
    let a = BranchId { ply: 1, departure: mv };
    let b = BranchId { ply: 3, departure: mv };
    let c = BranchId { ply: 5, departure: mv };
    let round = |number| NonZeroU64::new(number).unwrap();
    let record = |branch, n, reason: &str| TrialRecord { branch, round: round(n), run: round(1), result: TrialResult::Unresolved, reason: reason.to_owned(), mate_plies: None };
    let manifest = Manifest { version: VERSION, problem: Problem { rules: "JCSA".to_owned(), sfen: String::new(), upper_bound: 7, line: vec![] },
        problem_sha256: String::new(), branches: vec![a, b, c], upper: None, certificates: vec![],
        runs: vec![Execution { generator_sha256: String::new(), checker_sha256: String::new(),
            witness_rule: WitnessRule::OFFICIAL, query_sha256: None }],
        journal: JournalPrefix::empty(),
        attempts: vec![record(a, 1, "vertex_limit"), record(b, 1, "memory_budget"), record(a, 2, "visit_limit"), record(c, 2, "vertex_limit")] };
    let wanted = HashSet::from(["vertex_limit".to_owned(), "memory_budget".to_owned()]);
    assert_eq!(pending(&manifest, &HashSet::new(), round(2), Some(&wanted), None).unwrap(), vec![b]);
    assert_eq!(pending(&manifest, &HashSet::new(), round(3), Some(&wanted), None).unwrap(), vec![b, c]);
}
