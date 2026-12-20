use super::*;

#[test]
fn history_disproof_unknown_and_departure_disagreement_have_distinct_reasons() {
    for (fresh_departure_win, outcome, reason, expected_result, expected_reason, expected_plies) in [
        (false, Decision::NoMate, None, TrialResult::Unresolved, "fresh_mate_only", None),
        (false, Decision::Unknown, Some("node_budget"), TrialResult::Unresolved, "history_node_budget", None),
        (true, Decision::EndsWithoutAttackerWin, None, TrialResult::Unresolved, "departure_disagreement", None),
        (false, Decision::AttackerWinsByDeparture, None, TrialResult::Unresolved, "departure_disagreement", None),
        (true, Decision::AttackerWinsByDeparture, None, TrialResult::EarlyMateConfirmed, "early_mate_confirmed", Some(0)),
        (false, Decision::Mate, None, TrialResult::EarlyMateConfirmed, "early_mate_confirmed", Some(3)),
    ] {
        let branch = CsvMove(crate::puzzle::decode_move([0, 1, 144, 0]).unwrap());
        let report = Fields { ply: 1, departure: branch, mode: Mode::History, upper: 5, remaining: 3,
            outcome, visit_limit: NonZeroU64::MIN, hash_mib: NonZeroUsize::MIN,
            mate_plies: (outcome == Decision::Mate).then_some(3), reason: reason.map(str::to_owned) };
        let mut attempt = Attempt { proof: None, result: TrialResult::Unresolved, reason: String::new(),
            mate_plies: None, row: Value::Null };
        attempt.confirm_mate(fresh_departure_win, &report).unwrap();
        assert_eq!((attempt.result, attempt.reason.as_str(), attempt.mate_plies),
            (expected_result, expected_reason, expected_plies), "{outcome:?} after fresh_departure_win={fresh_departure_win}");
    }
}

#[test]
fn bounded_parser_rejects_exit_and_sharing_policies_that_the_checker_does_not_use() {
    for (exit, sharing) in [("prefix", "exits"), ("timed", "off"), ("timed", "count")] {
        let flags = ["--exit", exit, "--sharing", sharing, "--query", "query",
            "--visits", "1", "--hash-mib", "1", "--rebuild-visits", "1"].map(OsString::from);
        let reason = match Settings::parse(&flags) {
            Ok(_) => panic!("accepted {exit}/{sharing}"),
            Err(error) => error,
        };
        assert_eq!(reason.to_string(), "certificate generation requires --exit timed and --sharing exits");
    }
}
