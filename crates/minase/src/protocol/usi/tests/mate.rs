use std::sync::mpsc;

use super::*;

const RULES: &str = "setoption name RuleSet value L0,P0,R1,E2";
const DISTANT_KINGS: &str = "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1";
const DISCLOSURE: &str =
    "info string mate search considers checks and captures of the last royal only";
const MATE_STATS: &str = "info string mate-stats ";
const DEEP_POSITION: &str = "12/12/9k2/12/12/12/6R5/12/12/12/12/K11 b - 1";

fn channel(protocol: &mut UsiProtocol, input: &str) -> String {
    let (send, receive) = mpsc::channel();
    for line in input.lines() {
        send.send(Ok(line.to_owned())).unwrap();
    }
    drop(send);
    let mut output = Vec::new();
    protocol.run_channel(&receive, &mut output).unwrap();
    String::from_utf8(output).unwrap()
}

fn configured() -> UsiProtocol {
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "{RULES}\nsetoption name USI_Hash value 1\nsetoption name EvalFile value {TEST_NETWORK}\n"
            )
        ),
        ""
    );
    protocol
}

fn ready() -> UsiProtocol {
    let mut protocol = configured();
    assert_eq!(run(&mut protocol, "isready\n"), ready_response());
    protocol
}

fn assert_mate_reply<'a>(output: &'a str, expected: &str) -> &'a str {
    assert!(!output.contains("bestmove "), "{output}");
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("checkmate "))
            .count(),
        1,
        "{output}"
    );
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with(MATE_STATS))
            .count(),
        1,
        "{output}"
    );
    let mut lines = output.lines().rev();
    assert_eq!(lines.next(), Some(expected), "{output}");
    lines.next().unwrap().strip_prefix(MATE_STATS).unwrap()
}

#[test]
fn go_mate_rejects_in_rule_lifecycle_synchronization_syntax_and_preparation_order() {
    let mut protocol = test_protocol();
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: required option RuleSet is not set\n"
    );
    assert_eq!(run(&mut protocol, RULES), "");
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: go requires an active game\n"
    );
    assert_eq!(run(&mut protocol, "position startpos"), "");
    assert_eq!(
        error_lines(&run(&mut protocol, "position nonsense")).len(),
        1
    );
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: go requires a synchronized position\n"
    );
    assert_eq!(
        run(&mut protocol, "position startpos\ngo mate"),
        "info string error: go mate requires a positive integer or infinite\n"
    );
    assert_eq!(
        run(&mut protocol, "go mate 10"),
        "info string error: go requires isready\n"
    );
}

#[test]
fn go_mate_requires_adjacent_positive_limits_without_other_go_arguments() {
    let mut protocol = configured();
    assert_eq!(run(&mut protocol, "position startpos"), "");
    for arguments in [
        "mate",
        "mate nodes 10",
        "movetime mate",
        "nodes mate",
        "mate mate",
        "mate nodes 10 infinite",
        "infinite mate 10",
        "mate 10 infinite",
        "mate 0",
        "mate -1",
        "mate 18446744073709551616",
        "mate １２",
        "mate infinity",
        "mate infinite mate 10",
        "mate infinite nodes",
        "mate infinite nodes 0",
        "mate infinite nodes -1",
        "mate infinite nodes 18446744073709551616",
        "mate infinite nodes infinite",
        "mate infinite nodes 1 nodes 2",
        "depth 1 mate 10",
        "mate 10 movetime 1",
        "btime 1 mate infinite",
        "mate infinite wtime 1",
        "mate infinite binc 1",
        "mate infinite winc 1",
        "mate infinite byoyomi 1",
        "mate infinite ponder",
        "unknown mate infinite",
    ] {
        let output = run(&mut protocol, &format!("go {arguments}"));
        assert_eq!(output.lines().count(), 1, "{arguments}: {output}");
        assert!(
            output.starts_with("info string error: "),
            "{arguments}: {output}"
        );
        assert!(
            !output.contains("requires isready"),
            "{arguments}: {output}"
        );
    }
}

#[test]
fn evalfile_reselection_requires_another_isready_even_with_the_same_path() {
    let mut protocol = ready();
    let input = format!(
        "position sfen {ROYAL_SFEN}\nsetoption name EvalFile value {TEST_NETWORK}\ngo mate 10\n"
    );
    assert_eq!(
        run(&mut protocol, &input),
        "info string error: go requires isready\n"
    );
    assert_eq!(run(&mut protocol, "isready"), ready_response());
    let output = run(
        &mut protocol,
        "go nodes 18446744073709551615 mate 18446744073709551615",
    );
    assert!(
        assert_mate_reply(&output, "checkmate 7g7d")
            .starts_with("verified=mate core=mate verification=passed reason=none ")
    );
    assert_eq!(
        run(
            &mut protocol,
            &format!("position sfen {ROYAL_SFEN} moves 7g7d\ngo mate 10")
        ),
        "info string error: go requires an active game\n"
    );
}

#[cfg(feature = "native")]
#[test]
fn mcts_mate_checks_both_handshake_and_current_evaluator_settings() {
    let mut protocol =
        UsiProtocol::with_searcher(Searcher::Mcts(search::mcts::Engine::ready_for_test()));
    let input = format!(
        "{RULES}\nsetoption name USI_Hash value 1\nposition sfen {ROYAL_SFEN}\ngo mate 10\n"
    );
    let not_ready = "info string error: MCTS requires isready before go\n";
    assert_eq!(channel(&mut protocol, &input), not_ready);
    assert!(channel(&mut protocol, "isready\n").ends_with("readyok\n"));
    let scale = search::mcts::test_support::SCALE;
    let output = channel(
        &mut protocol,
        &format!("setoption name NnCpPerLogit value {scale}\ngo mate infinite nodes 100"),
    );
    assert_mate_reply(&output, "checkmate 7g7d");
    let output = channel(
        &mut protocol,
        &format!(
            "setoption name NnCpPerLogit value {}\ngo mate infinite nodes 100",
            scale * 2.0
        ),
    );
    assert_eq!(output, not_ready);
    assert!(channel(&mut protocol, "isready\n").ends_with("readyok\n"));
    assert_mate_reply(
        &channel(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    assert_eq!(
        channel(
            &mut protocol,
            "setoption name NnModel value another.onnx\ngo mate infinite"
        ),
        not_ready
    );
}

#[test]
fn article_8_1_verified_nomate_discloses_the_check_only_scope() {
    let output = channel(
        &mut ready(),
        &format!("position sfen {DISTANT_KINGS}\ngo mate infinite nodes 100"),
    );
    assert!(output.starts_with(&format!("{DISCLOSURE}\n")), "{output}");
    assert!(
        assert_mate_reply(&output, "checkmate nomate")
            .starts_with("verified=nomate core=nomate verification=passed reason=none ")
    );
}

#[test]
fn articles_21_3_and_22_1_rule_switch_changes_the_verified_sequence() {
    let sfen = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
    let mut protocol = configured();
    for (rules, expected) in [
        ("L0,P0,R1,E0,E1", "checkmate 2c1c 1a2b"),
        ("L0,P0,R1,E2", "checkmate 2c1c"),
    ] {
        let output = channel(
            &mut protocol,
            &format!(
                "setoption name RuleSet value {rules}\nisready\nusinewgame\nposition sfen {sfen}\ngo mate infinite nodes 1000"
            ),
        );
        assert!(output.starts_with(&ready_response()), "{output}");
        assert!(
            assert_mate_reply(&output, expected)
                .starts_with("verified=mate core=mate verification=passed reason=none "),
            "{output}"
        );
    }
}

#[test]
fn article_12_4_mate_reports_the_lions_intermediate_capture_square() {
    let output = channel(
        &mut ready(),
        "position sfen 11k/11p/11N/12/12/12/12/12/12/12/12/K11 b - 1\ngo mate infinite nodes 200",
    );
    assert_mate_reply(&output, "checkmate 1c1b1a");
}

#[test]
fn article_22_1_omitted_immediate_win_rejects_a_disproof() {
    let output = channel(
        &mut ready(),
        "setoption name RuleSet value L0,P0,R1,E0\nusinewgame\nposition sfen K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1\ngo mate infinite nodes 1000",
    );
    assert!(
        assert_mate_reply(&output, "checkmate timeout").starts_with(
            "verified=unknown core=nomate verification=rejected reason=approx_immediate_win "
        ),
        "{output}"
    );
}

#[test]
fn a_missing_witness_reports_incomplete_and_timeout() {
    use std::num::NonZeroU32;
    use std::sync::atomic::AtomicBool;

    use crate::search::mate::{MateGoal, MateSolver, ZeroClock};

    let mut protocol = ready();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value L0,P0,R1,E1,E2\nusinewgame\nposition sfen 11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1 moves 1a2a 1c2c 2a1a",
        ),
        ""
    );
    let mut output = Vec::new();
    let IdleAction::StartMate(request) = protocol
        .handle_idle_line("go mate infinite nodes 64", &mut output)
        .unwrap()
    else {
        panic!("the prepared position must start a mate search");
    };
    let result = MateSolver::new(1)
        .unwrap()
        .solve(
            &request.game,
            MateGoal::Any,
            64,
            NonZeroU32::new(3).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap();
    protocol
        .handle_mate_finished(request.search_id, Ok(result), false, &mut output)
        .unwrap();
    let output = std::str::from_utf8(&output).unwrap();
    assert!(
        assert_mate_reply(output, "checkmate timeout")
            .starts_with("verified=unknown core=nomate verification=incomplete reason=no_witness "),
        "{output}"
    );
}

#[test]
fn unsupported_root_reports_only_the_error_key() {
    let mut protocol = ready();
    for (sfen, error) in [
        (
            "12/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
            "error=invalid_defender_royals",
        ),
        (
            "KP10/PP10/12/12/12/12/12/12/12/12/12/11k b - 1",
            "error=no_legal_moves",
        ),
    ] {
        let output = channel(
            &mut protocol,
            &format!("position sfen {sfen}\ngo mate infinite nodes 100"),
        );
        assert_eq!(
            assert_mate_reply(&output, "checkmate timeout"),
            error,
            "{output}"
        );
    }
}

#[test]
fn finite_eof_reports_stable_stats_for_a_budget_that_cannot_verify_mate() {
    let mut protocol = ready();
    let mut stable = None;
    for command in ["go mate infinite nodes 1", "go nodes 1 mate infinite"] {
        let output = channel(
            &mut protocol,
            &format!("position sfen {ROYAL_SFEN}\n{command}"),
        );
        let stats = assert_mate_reply(&output, "checkmate timeout");
        let (deterministic, timings) = stats.split_once(" core_us=").unwrap();
        let keys: Vec<_> = deterministic
            .split_whitespace()
            .map(|field| field.split_once('=').unwrap().0)
            .collect();
        assert_eq!(
            keys,
            [
                "verified",
                "core",
                "verification",
                "reason",
                "visits",
                "nodes",
                "research_nodes",
                "verifier_positions",
                "store_failures",
                "researches",
                "contradictions",
                "reuses",
            ]
        );
        let mut timings = timings.split_whitespace();
        assert!(timings.next().unwrap().parse::<u128>().is_ok());
        for key in ["verify_us=", "research_us=", "total_us="] {
            assert!(
                timings
                    .next()
                    .unwrap()
                    .strip_prefix(key)
                    .unwrap()
                    .parse::<u128>()
                    .is_ok()
            );
        }
        assert_eq!(timings.next(), None);
        assert!(deterministic.ends_with(" reuses=0"), "{output}");
        assert!(
            deterministic.starts_with(
                "verified=unknown core=mate verification=incomplete reason=node_budget visits=1 "
            ),
            "{output}"
        );
        if let Some(prior) = stable.replace(deterministic.to_owned()) {
            assert_eq!(prior, deterministic);
        }
    }
}

#[test]
fn stop_and_completion_race_still_reports_exactly_one_checkmate() {
    for drive in [run, channel] {
        let output = drive(
            &mut ready(),
            &format!("position sfen {ROYAL_SFEN}\ngo mate infinite\nstop\nstop\n"),
        );
        if output.ends_with("checkmate timeout\n") {
            assert!(
                assert_mate_reply(&output, "checkmate timeout").contains(" reason=stopped "),
                "{output}"
            );
        } else {
            assert_mate_reply(&output, "checkmate 7g7d");
        }
    }
}

#[test]
fn mate_completion_after_stop_reports_the_actual_outcome() {
    use std::sync::atomic::AtomicBool;

    use crate::search::mate::{MateGoal, MateSolver, ZeroClock};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mut solver = MateSolver::new(1).unwrap();
    for (budget, flag, timed_out, expected, checkmate) in [
        (
            100,
            false,
            false,
            "verified=mate core=mate verification=passed reason=none ",
            "checkmate 7g7d",
        ),
        (
            100,
            false,
            true,
            "verified=unknown core=mate verification=incomplete reason=timeout ",
            "checkmate timeout",
        ),
        (
            1,
            false,
            false,
            "verified=unknown core=mate verification=incomplete reason=node_budget ",
            "checkmate timeout",
        ),
        (
            1,
            false,
            true,
            "verified=unknown core=mate verification=incomplete reason=node_budget ",
            "checkmate timeout",
        ),
        (
            100,
            true,
            true,
            "verified=unknown core=unknown verification=not_started reason=stopped ",
            "checkmate timeout",
        ),
    ] {
        let mut output = Vec::new();
        let IdleAction::StartMate(request) = protocol
            .handle_idle_line(&format!("go mate 10 nodes {budget}"), &mut output)
            .unwrap()
        else {
            panic!("prepared game should accept the request");
        };
        let result = solver
            .solve(
                &request.game,
                MateGoal::Any,
                budget,
                request.max_ply,
                &AtomicBool::new(flag),
                &ZeroClock,
            )
            .unwrap();
        assert_eq!(
            protocol
                .handle_searching_line("stop".to_owned(), &mut output)
                .unwrap(),
            SearchAction::Stop
        );
        protocol
            .handle_mate_finished(request.search_id, Ok(result), timed_out, &mut output)
            .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        assert!(
            assert_mate_reply(output, checkmate).starts_with(expected),
            "{output}"
        );
    }
}

#[test]
fn script_drains_deferred_isready_after_reclaiming_unbounded_mate_at_eof() {
    let output = run(
        &mut ready(),
        &format!("position sfen {DEEP_POSITION}\ngo mate infinite\nisready\n"),
    );
    assert!(output.ends_with(&ready_response()), "{output}");
}

#[test]
fn channel_reports_natural_infinite_mate_without_stop_or_disconnect() {
    let mut protocol = ready();
    let (input, commands) = mpsc::channel();
    let (sender, lines) = mpsc::channel();
    let driver = std::thread::spawn(move || {
        protocol.run_channel(
            &commands,
            &mut LineWriter {
                sender,
                bytes: Vec::new(),
            },
        )
    });
    input
        .send(Ok(format!("position sfen {ROYAL_SFEN}")))
        .unwrap();
    input.send(Ok("go mate infinite".to_owned())).unwrap();
    let stats = receive(&lines, Duration::from_secs(5)).unwrap();
    let reply = receive(&lines, Duration::from_secs(5)).unwrap();
    assert_mate_reply(&(stats + &reply), "checkmate 7g7d");
    input.send(Ok("quit".to_owned())).unwrap();
    driver.join().unwrap().unwrap();
    assert!(lines.try_recv().is_err());
}

#[test]
fn channel_cancellation_discards_mate_and_processes_deferred_commands() {
    for (suffix, expected) in [
        (
            "gameover\ngo mate infinite",
            "info string error: go requires an active game\n",
        ),
        ("quit\nusi", ""),
    ] {
        let output = channel(
            &mut ready(),
            &format!(
                "position sfen {ROYAL_SFEN}\ngo mate infinite\nponderhit\ngo mate infinite\n{suffix}"
            ),
        );
        assert_eq!(
            output,
            format!(
                "info string error: ponderhit requires an active ponder search\ninfo string error: go is already running\n{expected}"
            )
        );
    }
}

#[test]
fn channel_discards_an_unfinished_mate_with_no_limit_on_input_disconnect() {
    let mut protocol = ready();
    let output = channel(
        &mut protocol,
        &format!("position sfen {DEEP_POSITION}\ngo mate infinite"),
    );
    assert!(
        !output.contains("checkmate ") && !output.contains(MATE_STATS),
        "{output}"
    );
    assert_mate_reply(
        &channel(&mut protocol, "go mate infinite nodes 1"),
        "checkmate timeout",
    );
}

#[test]
fn mate_table_creation_failure_has_only_the_allocation_error_key() {
    use crate::search::mate::{MateSolver, MateSolverError};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mut output = Vec::new();
    let IdleAction::StartMate(request) = protocol
        .handle_idle_line("go mate infinite", &mut output)
        .unwrap()
    else {
        panic!("prepared game should accept the request");
    };
    let error = MateSolver::new(usize::MAX).err().unwrap();
    assert_eq!(error, MateSolverError::SizeOverflow);
    protocol
        .handle_mate_finished(
            request.search_id,
            Err(MateSearchError::Table(error)),
            false,
            &mut output,
        )
        .unwrap();
    assert_eq!(
        assert_mate_reply(std::str::from_utf8(&output).unwrap(), "checkmate timeout"),
        "error=tt_alloc_failed",
    );
}
