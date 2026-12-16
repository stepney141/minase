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
fn mate_goal_accepts_advertised_choices_and_rejects_invalid_updates() {
    use crate::search::mate::{MateCookScope, MateGoal};

    let mut protocol = test_protocol();
    let handshake = run(&mut protocol, "usi");
    for declaration in [
        "option name MateGoal type combo default any var any var shortest var shortest_and_cooks",
        "option name MateCookExtraPlies type spin default 0 min 0 max 255",
        "option name MateCookFinalMove type check default false",
    ] {
        assert_eq!(
            handshake
                .lines()
                .filter(|line| *line == declaration)
                .count(),
            1
        );
    }
    assert_eq!(protocol.mate_search_goal(), MateGoal::Any);
    assert_eq!(
        run(&mut protocol, "setoption name mAtEgOaL value ShOrTeSt"),
        ""
    );
    assert_eq!(protocol.mate_search_goal(), MateGoal::Shortest);
    assert_eq!(
        run(
            &mut protocol,
            "setoption name MateGoal\nsetoption name MateGoal value other"
        ),
        "info string error: MateGoal requires a value\ninfo string error: invalid MateGoal value 'other'\n"
    );
    assert_eq!(protocol.mate_search_goal(), MateGoal::Shortest);
    assert_eq!(
        run(
            &mut protocol,
            "setoption name MateGoal value SHORTEST_AND_COOKS"
        ),
        ""
    );
    assert_eq!(
        protocol.mate_search_goal(),
        MateGoal::ShortestAndCooks(MateCookScope::default())
    );
    assert_eq!(run(&mut protocol, "setoption name MateGoal value any"), "");
    assert_eq!(protocol.mate_search_goal(), MateGoal::Any);
}

#[test]
fn mate_cook_options_accept_their_ranges_and_keep_settings_on_invalid_updates() {
    use crate::search::mate::{MateCookScope, MateGoal};

    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name MateGoal value shortest_and_cooks"
        ),
        ""
    );
    for (input, scope) in [
        (
            "255\nsetoption name MateCookFinalMove value TRUE",
            MateCookScope {
                extra_plies: 255,
                count_final_move: true,
            },
        ),
        (
            "0\nsetoption name MateCookFinalMove value false",
            MateCookScope::default(),
        ),
    ] {
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name MateCookExtraPlies value {input}")
            ),
            ""
        );
        assert_eq!(
            protocol.mate_search_goal(),
            MateGoal::ShortestAndCooks(scope)
        );
        for (option, suffix, error) in [
            ("MateCookExtraPlies", "", "requires a value"),
            ("MateCookExtraPlies", " value   ", "requires a value"),
            (
                "MateCookExtraPlies",
                " value ０",
                "must be an integer from 0 to 255",
            ),
            (
                "MateCookExtraPlies",
                " value -1",
                "must be an integer from 0 to 255",
            ),
            (
                "MateCookExtraPlies",
                " value 256",
                "must be an integer from 0 to 255",
            ),
            (
                "MateCookExtraPlies",
                " value 18446744073709551616",
                "must be an integer from 0 to 255",
            ),
            (
                "MateCookExtraPlies",
                " value x",
                "must be an integer from 0 to 255",
            ),
            ("MateCookFinalMove", "", "requires a value"),
            ("MateCookFinalMove", " value   ", "requires a value"),
            ("MateCookFinalMove", " value ０", "must be true or false"),
            ("MateCookFinalMove", " value 1", "must be true or false"),
        ] {
            assert_eq!(
                run(&mut protocol, &format!("setoption name {option}{suffix}")),
                format!("info string error: {option} {error}\n")
            );
            assert_eq!(
                protocol.mate_search_goal(),
                MateGoal::ShortestAndCooks(scope)
            );
        }
    }
}

#[test]
fn mate_cook_output_preserves_the_status_and_formats_the_divergence_from_the_branch_position() {
    use crate::search::mate::{
        MateCook, MateCookFound, MateCookLine, MateCookScope, MateGoal, MateMainLine, MateReason,
        MateResult, MateShortest,
    };
    use minase_core::{
        Game, Rules,
        notation::{sfen::parse_extended_sfen, usi},
    };

    let codes = minase_core::rules::parse_rule_set("L0,P0,R1,E2").unwrap();
    let rules = Rules::from_codes(&codes).unwrap();
    let game = Game::from_position(
        rules,
        parse_extended_sfen("11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1", rules.moves)
            .unwrap()
            .restore_position()
            .unwrap(),
    );
    let line = |texts: &[&str]| {
        let mut game = game.clone();
        texts
            .iter()
            .map(|text| {
                let mv = usi::parse(game.position(), text).unwrap();
                game.play(mv).unwrap();
                mv
            })
            .collect::<Vec<_>>()
    };
    let main = line(&["2d1c", "1a2a", "3d3a"]);
    let cook_moves = line(&["2d1c", "1a2a", "1c2c", "2a1a", "3d1d"]);
    let expected_shortest = "info string mate-shortest status=exact plies=3 line=restored";
    let expected_reply = "checkmate 2d1c 1a2a 3d3a";
    for (cook, expected) in [
        (
            MateCook::Found(MateCookFound::for_usi_test(
                5,
                false,
                2,
                MateCookLine::Restored,
                cook_moves.clone(),
            )),
            "info string mate-cook status=found limit=5 final_move=skipped ply=2 move=1c2c plies=5 plies_status=exact line=restored moves 2d1c 1a2a 1c2c 2a1a 3d1d",
        ),
        (
            MateCook::Found(MateCookFound::for_usi_test(
                5,
                false,
                2,
                MateCookLine::ExactLengthUpperBoundLine(MateReason::Stopped),
                cook_moves.clone(),
            )),
            "info string mate-cook status=found limit=5 final_move=skipped ply=2 move=1c2c plies=5 plies_status=exact line=upper_bound reason=timeout moves 2d1c 1a2a 1c2c 2a1a 3d1d",
        ),
        (
            MateCook::Found(MateCookFound::for_usi_test(
                5,
                false,
                2,
                MateCookLine::UpperBound(MateReason::NodeBudget),
                cook_moves,
            )),
            "info string mate-cook status=found limit=5 final_move=skipped ply=2 move=1c2c plies=5 plies_status=upper_bound line=upper_bound reason=node_budget moves 2d1c 1a2a 1c2c 2a1a 3d1d",
        ),
        (
            MateCook::None {
                limit: 4,
                final_move_counted: false,
            },
            "info string mate-cook status=none limit=4 final_move=skipped",
        ),
        (
            MateCook::Unknown {
                limit: 8194,
                final_move_counted: false,
                reason: MateReason::MaxPly,
            },
            "info string mate-cook status=unknown limit=8194 final_move=skipped reason=max_ply",
        ),
        (
            MateCook::Unstarted(MateReason::NodeBudget),
            "info string mate-cook status=unknown reason=node_budget",
        ),
    ] {
        let unstarted = matches!(cook, MateCook::Unstarted(_));
        let (shortest, main_line) = if unstarted {
            (
                MateShortest::UpperBound(MateReason::NodeBudget),
                MateMainLine::NotRequested,
            )
        } else {
            (MateShortest::Exact(3), MateMainLine::Restored)
        };
        let result = MateResult::for_usi_mate_test(main.clone(), shortest, main_line, cook);
        let mut output = Vec::new();
        super::super::mate::write_result(
            &mut output,
            &game,
            &result,
            MateGoal::ShortestAndCooks(MateCookScope::default()),
            true,
            SearchEnd::Natural,
        )
        .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        let lines = output.lines().collect::<Vec<_>>();
        let [stats, shortest, cook, reply] = lines.as_slice() else {
            panic!("{output}");
        };
        assert!(stats.starts_with(
            "info string mate-stats verified=mate core=mate verification=passed reason=none "
        ));
        assert_eq!(
            *shortest,
            if unstarted {
                "info string mate-shortest status=upper_bound plies=3 line=upper_bound reason=node_budget"
            } else {
                expected_shortest
            }
        );
        assert_eq!(*cook, expected);
        assert_eq!(*reply, expected_reply);
    }

    let stopped = MateResult::for_usi_mate_test(
        main,
        MateShortest::Exact(3),
        MateMainLine::Restored,
        MateCook::Unknown {
            limit: 3,
            final_move_counted: false,
            reason: MateReason::Stopped,
        },
    );
    let mut output = Vec::new();
    super::super::mate::write_result(
        &mut output,
        &game,
        &stopped,
        MateGoal::ShortestAndCooks(MateCookScope::default()),
        true,
        SearchEnd::Report,
    )
    .unwrap();
    assert_eq!(
        std::str::from_utf8(&output)
            .unwrap()
            .split_once('\n')
            .unwrap()
            .1,
        "info string mate-shortest status=exact plies=3 line=restored\ninfo string mate-cook status=unknown limit=3 final_move=skipped reason=stopped\ncheckmate 2d1c 1a2a 3d3a\n"
    );
}

#[test]
fn cook_settings_do_not_change_a_shortest_or_any_goal() {
    use crate::search::mate::{MateCook, MateGoal, MateMainLine, MateResult, MateShortest};
    use minase_core::{
        Game, Rules,
        notation::{sfen::parse_extended_sfen, usi},
    };

    let mut protocol = test_protocol();
    let rules = Rules::JCSA;
    let game = Game::from_position(
        rules,
        parse_extended_sfen(ROYAL_SFEN, rules.moves)
            .unwrap()
            .restore_position()
            .unwrap(),
    );
    let mv = usi::parse(game.position(), "7g7d").unwrap();
    for (option, goal, shortest, main_line, tail) in [
        (
            "any",
            MateGoal::Any,
            MateShortest::NotRequested,
            MateMainLine::NotRequested,
            "checkmate 7g7d\n",
        ),
        (
            "shortest",
            MateGoal::Shortest,
            MateShortest::Exact(1),
            MateMainLine::Restored,
            "info string mate-shortest status=exact plies=1 line=restored\ncheckmate 7g7d\n",
        ),
    ] {
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name MateGoal value {option}")
            ),
            ""
        );
        let result =
            MateResult::for_usi_mate_test(vec![mv], shortest, main_line, MateCook::NotRequested);
        for (extra, count) in [(0, false), (255, true)] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!(
                        "setoption name MateCookExtraPlies value {extra}\nsetoption name MateCookFinalMove value {count}"
                    )
                ),
                ""
            );
            let configured_goal = protocol.mate_search_goal();
            assert_eq!(configured_goal, goal);
            let mut output = Vec::new();
            super::super::mate::write_result(
                &mut output,
                &game,
                &result,
                configured_goal,
                false,
                SearchEnd::Natural,
            )
            .unwrap();
            assert_eq!(
                std::str::from_utf8(&output)
                    .unwrap()
                    .split_once('\n')
                    .unwrap()
                    .1,
                tail
            );
        }
    }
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
fn accepting_go_mate_releases_the_normal_tt_and_keeps_histories() {
    use crate::search::history_test_support::{history_samples, seed_histories};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let searcher = protocol.searcher.as_mut().unwrap();
    assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 1);
    let before = seed_histories(searcher.histories_mut_for_test());

    assert!(matches!(
        protocol
            .handle_idle_line("go mate infinite nodes 100", &mut Vec::new())
            .unwrap(),
        IdleAction::StartMate(_)
    ));

    let searcher = protocol.searcher.as_ref().unwrap();
    assert!(searcher.transposition_table().is_none());
    assert!(!searcher.is_prepared());
    assert_eq!(history_samples(searcher.histories_for_test()), before);
}

#[test]
fn rejected_go_mate_leaves_the_normal_tt_allocated() {
    for (prepared, invalid_position, command, error) in [
        (
            true,
            false,
            "go mate",
            "info string error: go mate requires a positive integer or infinite\n",
        ),
        (
            false,
            false,
            "go mate infinite nodes 100",
            "info string error: go requires isready\n",
        ),
        (
            true,
            true,
            "go mate infinite nodes 100",
            "info string error: go requires a synchronized position\n",
        ),
    ] {
        let mut protocol = if prepared { ready() } else { configured() };
        assert_eq!(
            run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
            ""
        );
        if invalid_position {
            assert_eq!(
                error_lines(&run(&mut protocol, "position nonsense")).len(),
                1
            );
        }
        assert_eq!(run(&mut protocol, command), error);
        assert_eq!(
            protocol
                .searcher
                .as_ref()
                .unwrap()
                .transposition_table()
                .unwrap_or_else(|| panic!("{command} released the table despite: {error}"))
                .capacity_mib(),
            1
        );
    }
}

#[test]
fn tt_reports_unallocated_after_go_mate() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    assert_eq!(
        run(&mut protocol, "tt"),
        "info string error: tt requires an allocated transposition table\n"
    );
}

#[test]
fn after_go_mate_searches_resume_without_another_isready() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mate = "go mate infinite nodes 100";
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");
    assert_eq!(run(&mut protocol, "setoption name Threads value 2"), "");
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");

    let output = run(&mut protocol, "go depth 1");
    assert_eq!(output.lines().last(), Some("bestmove 7g7d"), "{output}");
    assert!(error_lines(&output).is_empty(), "{output}");
    let searcher = protocol.searcher.as_ref().unwrap();
    assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 1);
    assert!(searcher.is_prepared());
}

#[test]
fn evalfile_reselection_requires_another_isready_even_with_the_same_path() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    let input = format!("setoption name EvalFile value {TEST_NETWORK}\ngo mate 10\n");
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
fn articles_21_3_and_32_e1_rule_switch_changes_the_verified_sequence() {
    let sfen = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
    let mut protocol = configured();
    for (rules, expected) in [
        ("L0,P0,R1,E0,E1", "checkmate 2c1c 1a1b 1c1b"),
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
fn shortest_completion_keeps_accepted_mate_and_nomate_after_the_deadline() {
    use crate::search::mate::{MateSolver, ZeroClock};
    use std::sync::atomic::AtomicBool;

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, "setoption name MateGoal value shortest"),
        ""
    );
    let mut solver = MateSolver::new(1).unwrap();
    for (sfen, expected) in [
        (ROYAL_SFEN, "checkmate 7g7d"),
        (DISTANT_KINGS, "checkmate nomate"),
    ] {
        assert_eq!(run(&mut protocol, &format!("position sfen {sfen}")), "");
        let mut output = Vec::new();
        let IdleAction::StartMate(request) = protocol
            .handle_idle_line("go mate 10 nodes 100", &mut output)
            .unwrap()
        else {
            panic!("prepared game should accept the request");
        };
        let result = solver
            .solve(
                &request.game,
                request.goal,
                100,
                request.max_ply,
                &AtomicBool::new(false),
                &ZeroClock,
            )
            .unwrap();
        protocol
            .handle_mate_finished(request.search_id, Ok(result), true, &mut output)
            .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        let lines: Vec<_> = output.lines().collect();
        match lines.as_slice() {
            [disclosure, stats, reply] if *disclosure == DISCLOSURE => {
                assert!(stats.starts_with("info string mate-stats verified=nomate core=nomate verification=passed reason=none "));
                assert_eq!(*reply, expected);
            }
            [stats, shortest, reply] => {
                assert!(stats.starts_with("info string mate-stats verified=mate core=mate verification=passed reason=none "));
                assert_eq!(
                    *shortest,
                    "info string mate-shortest status=exact plies=1 line=restored"
                );
                assert_eq!(*reply, expected);
            }
            _ => panic!("{output}"),
        }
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
fn channel_shortest_reports_all_accepted_stages_with_an_exact_visit_budget() {
    let output = channel(
        &mut ready(),
        &format!(
            "setoption name MateGoal value shortest\nposition sfen {ROYAL_SFEN}\ngo mate infinite nodes 2\n"
        ),
    );
    let lines: Vec<_> = output.lines().collect();
    let [exists, shortest, main_line, stats, conclusion, checkmate] = lines.as_slice() else {
        panic!("{output}");
    };
    for (line, name) in [
        (exists, "exists"),
        (shortest, "shortest"),
        (main_line, "main_line"),
    ] {
        let time = line
            .strip_prefix(&format!(
                "info string mate-stage name={name} plies=1 visits=2 time_us="
            ))
            .unwrap();
        assert!(time.parse::<u128>().is_ok(), "{line}");
    }
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none visits=2 "
    ));
    assert_eq!(
        *conclusion,
        "info string mate-shortest status=exact plies=1 line=restored"
    );
    assert_eq!(*checkmate, "checkmate 7g7d");
}

#[test]
fn shortest_reports_multi_ply_mate_and_preserves_the_line_at_the_visit_limit() {
    const DETOUR: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1";
    let mut protocol = ready();
    assert_eq!(
        run(
            &mut protocol,
            &format!("setoption name MateGoal value shortest\nposition sfen {DETOUR}\n"),
        ),
        ""
    );
    let output = channel(&mut protocol, "go mate infinite nodes 8192");
    let mut lines = output.lines();
    let exists = lines.next().unwrap();
    let exists = exists
        .strip_prefix("info string mate-stage name=exists plies=")
        .unwrap();
    let (bound, stats) = exists.split_once(" visits=").unwrap();
    let bound = bound.parse::<usize>().unwrap();
    let (visits, _) = stats.split_once(" time_us=").unwrap();
    let budget = visits.parse::<u64>().unwrap();
    assert!(bound >= 3);
    assert!(output.contains("info string mate-stage name=shortest plies=3 "));
    assert!(output.contains("info string mate-stage name=main_line plies=3 "));
    assert!(output.contains("info string mate-shortest status=exact plies=3 line=restored\n"));
    let checkmate = output.lines().last().unwrap();
    assert_eq!(
        checkmate
            .strip_prefix("checkmate ")
            .unwrap()
            .split_whitespace()
            .count(),
        3
    );

    let output = channel(&mut protocol, &format!("go mate infinite nodes {budget}"));
    let mut lines = output.lines();
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("info string mate-stage name=exists ")
    );
    assert!(lines.next().unwrap().starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none "
    ));
    let shortest = lines.next().unwrap();
    assert_eq!(
        shortest,
        format!(
            "info string mate-shortest status=upper_bound plies={bound} line=upper_bound reason=node_budget"
        )
    );
    let checkmate = lines.next().unwrap();
    assert_eq!(
        checkmate
            .strip_prefix("checkmate ")
            .unwrap()
            .split_whitespace()
            .count(),
        bound
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn channel_shortest_stop_preserves_the_mate_already_accepted() {
    struct StopAfterExists {
        input: Option<mpsc::Sender<io::Result<String>>>,
        bytes: Vec<u8>,
    }

    impl Write for StopAfterExists {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.input.is_some() {
                for line in self.bytes.split(|&byte| byte == b'\n') {
                    if line.starts_with(b"info string mate-stage name=exists ") {
                        self.input
                            .take()
                            .unwrap()
                            .send(Ok("stop".to_owned()))
                            .unwrap();
                        break;
                    }
                    if line.starts_with(b"checkmate ") {
                        // If the stage notification was lost, leave the session
                        // so that the assertions can report the missing line.
                        self.input.take();
                        break;
                    }
                }
            }
            Ok(())
        }
    }

    // The proof is found quickly, but tightening it must rule out other checks
    // by the free king and bishop. Send stop only once existence is reported.
    const POSITION: &str = "9B2/8l2l/12/10k1/6Q5/12/12/12/12/12/12/K11 b - 1";
    let (send, receive) = mpsc::channel();
    for command in [
        "setoption name RuleSet value L0,P0,R1,E1,E2",
        "usinewgame",
        "setoption name MateGoal value shortest",
        &format!("position sfen {POSITION}"),
        "go mate infinite",
    ] {
        send.send(Ok(command.to_owned())).unwrap();
    }
    let mut writer = StopAfterExists {
        input: Some(send),
        bytes: Vec::new(),
    };
    ready().run_channel(&receive, &mut writer).unwrap();
    let output = String::from_utf8(writer.bytes).unwrap();
    let mut lines = output
        .lines()
        .filter(|line| !line.starts_with("info time "));
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("info string mate-stage name=exists plies=11 "),
        "{output}"
    );
    assert!(
        lines.next().unwrap().starts_with(
            "info string mate-stats verified=mate core=mate verification=passed reason=none "
        ),
        "{output}"
    );
    assert_eq!(
        lines.next(),
        Some(
            "info string mate-shortest status=upper_bound plies=11 line=upper_bound reason=stopped"
        ),
        "{output}"
    );
    let checkmate = lines.next().unwrap();
    assert_eq!(
        checkmate
            .strip_prefix("checkmate ")
            .unwrap()
            .split_whitespace()
            .count(),
        11
    );
    assert_eq!(lines.next(), None);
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
    assert_eq!(request.max_ply.get(), crate::search::mate::MAX_PLY);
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
