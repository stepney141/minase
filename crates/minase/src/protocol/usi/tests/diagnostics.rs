//! 診断コマンドの入出力、対局からの独立性、および探索中の受付順序を検査する。

use super::*;

fn count(output: &str, depth: u32) -> u64 {
    output
        .lines()
        .find_map(|line| line.strip_prefix(&format!("info string perft({depth}): ")))
        .unwrap()
        .parse()
        .unwrap()
}

fn assert_ended(output: &str) {
    assert!(!output.contains("error:"), "{output}");
    assert!(
        output.lines().all(|line| line.starts_with("info string ")),
        "{output}"
    );
    assert_eq!(output.lines().last(), Some("info string end"));
}

#[test]
fn perft_matches_moves_and_divide_sums_and_preserves_state() {
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nposition startpos\n"
        ),
        ""
    );
    let before = run(&mut protocol, "state\nd\nmoves\n");
    let moves = moves_sets(&before).remove(0);
    let first = run(&mut protocol, "perft 1\n");
    assert_ended(&first);
    assert_eq!(count(&first, 1), moves.len() as u64);
    let divided = run(&mut protocol, "perft 2 divide\n");
    assert_ended(&divided);
    let branches: Vec<u64> = divided
        .lines()
        .filter(|line| {
            line.starts_with("info string move ") || line.starts_with("info string double ")
        })
        .map(|line| line.rsplit_once(": ").unwrap().1.parse().unwrap())
        .collect();
    assert_eq!(branches.len(), moves.len());
    assert_eq!(branches.iter().sum::<u64>(), count(&divided, 2));
    assert_eq!(
        count(&run(&mut protocol, "perft 2\n"), 2),
        count(&divided, 2)
    );
    assert_eq!(run(&mut protocol, "state\nd\nmoves\n"), before);
}

#[test]
fn perft_zero_counts_the_root_and_emits_no_depth_lines() {
    let output = session(
        &[RuleOption::RepetitionFourfoldDraw],
        "position startpos\nperft 0\n",
    );
    assert_ended(&output);
    assert!(output.contains("info string total nodes: 1\n"));
    assert!(!output.contains("perft("));
}

/// 不正な入力はエラー1行だけを返し、後続の握手を処理する。
#[test]
fn invalid_diagnostic_arguments_leave_the_session_running() {
    let mut protocol = rules_only_protocol();
    assert_eq!(run(&mut protocol, "position startpos"), "");
    let handshake = run(&mut protocol, "usi");
    assert_eq!(handshake.lines().last(), Some("usiok"), "{handshake}");
    let mut reject = |command: &str| {
        let output = run(&mut protocol, &format!("{command}\nusi"));
        let rejection = output
            .strip_suffix(&handshake)
            .unwrap_or_else(|| panic!("{command}: missing handshake: {output}"));
        let (error, extra) = rejection
            .split_once('\n')
            .unwrap_or_else(|| panic!("{command}: missing error line: {output}"));
        assert_eq!(extra, "", "{command}: {output}");
        error.to_owned()
    };
    let too_deep = format!("bench depth {}", search::MAX_PLY + 1);
    let depth_range = format!("depth must be from 1 to {}", search::MAX_PLY);
    for (command, expected) in [
        ("nn-fixture", "out requires a value"),
        ("nn-fixture out", "out requires a value"),
        ("nn-fixture foo x", "unknown diagnostic argument 'foo'"),
        ("nn-eval", "out requires a value"),
        ("nn-eval out", "out requires a value"),
        ("nn-eval foo x", "unknown diagnostic argument 'foo'"),
        ("random-play foo", "unknown diagnostic argument 'foo'"),
        ("random-play games 1 games 2", "duplicate argument games"),
        ("random-play seed 1 seed 2", "duplicate argument seed"),
        ("random-play game 1 game 2", "duplicate argument game"),
        (
            "random-play max-ply 1 max-ply 2",
            "duplicate argument max-ply",
        ),
        (
            "random-play verify-all verify-all",
            "duplicate argument verify-all",
        ),
        ("random-play verbose verbose", "duplicate argument verbose"),
        ("random-play games", "games requires a value"),
        ("random-play seed", "seed requires a value"),
        ("random-play game", "game requires a value"),
        ("random-play max-ply", "max-ply requires a value"),
        (
            "random-play game 2 games 5",
            "games and game cannot be specified together",
        ),
        (
            "random-play games 2 game 1",
            "games and game cannot be specified together",
        ),
        ("perft", "perft depth requires a value"),
        ("perft 0 divide", "divide requires depth to be at least 1"),
        ("perft 1 foo", "unknown diagnostic argument 'foo'"),
        ("perft 1 divide divide", "duplicate argument divide"),
        ("perft 1 2", "unknown diagnostic argument '2'"),
        ("bench depth", "depth requires a value"),
        ("bench foo 1", "unknown diagnostic argument 'foo'"),
        ("bench depth 1 depth 2", "duplicate argument depth"),
        ("bench threads 1 threads 2", "duplicate argument threads"),
        (
            "bench repetitions 1 repetitions 2",
            "duplicate argument repetitions",
        ),
        ("bench threads 257", "threads must be from 1 to 256"),
        ("bench 深さ 1", "unknown diagnostic argument '深さ'"),
        (&too_deep, &depth_range),
    ] {
        assert_eq!(
            reject(command),
            format!("info string error: {expected}"),
            "{command}"
        );
    }
    for (command, name, value) in [
        ("random-play games 0", "games", "0"),
        ("random-play max-ply 0", "max-ply", "0"),
        ("random-play seed x", "seed", "x"),
        ("random-play games -1", "games", "-1"),
        (
            "random-play seed 18446744073709551616",
            "seed",
            "18446744073709551616",
        ),
        (
            "random-play games 18446744073709551616",
            "games",
            "18446744073709551616",
        ),
        (
            "random-play game 18446744073709551616",
            "game",
            "18446744073709551616",
        ),
        ("random-play max-ply 4294967296", "max-ply", "4294967296"),
        ("random-play game 0", "game", "0"),
        ("perft x", "perft depth", "x"),
        ("perft -1", "perft depth", "-1"),
        ("perft 4294967296", "perft depth", "4294967296"),
        ("perft 深さ", "perft depth", "深さ"),
        ("bench depth 0", "depth", "0"),
        ("bench threads 0", "threads", "0"),
        ("bench repetitions 0", "repetitions", "0"),
        ("bench depth -1", "depth", "-1"),
        ("bench depth 4294967296", "depth", "4294967296"),
        (
            "bench threads 18446744073709551616",
            "threads",
            "18446744073709551616",
        ),
        (
            "bench repetitions 18446744073709551616",
            "repetitions",
            "18446744073709551616",
        ),
        ("bench threads not-a-number", "threads", "not-a-number"),
        (
            "bench repetitions not-a-number",
            "repetitions",
            "not-a-number",
        ),
    ] {
        let actual = reject(command);
        assert!(
            actual.starts_with(&format!("info string error: invalid {name} '{value}': ")),
            "{command}: {actual}"
        );
    }
}

#[test]
fn perft_requires_an_active_or_finished_game() {
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nperft 1\n"
        ),
        "info string error: perft requires an active or finished game\n"
    );
    assert_eq!(run(&mut protocol, "position startpos\n"), "");
    assert_ended(&run(&mut protocol, "perft 1\n"));
}

/// chu-shogi.md第30条promotion:standard/promotion:zone-with-entry-delayで、敵陣内の歩兵の成りの機会が変わる。
#[test]
fn article_30_perft_uses_active_move_rules_until_the_next_game() {
    let sfen = "k11/12/4P7/12/9g2/5+o3n2/12/9R2/12/12/12/11K b 7f 41";
    for (rules, next, initial_can_promote) in [
        (
            "lion-counter:unconditional-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:none",
            "lion-counter:unconditional-non-lion+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:none",
            false,
        ),
        (
            "lion-counter:unconditional-non-lion+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:none",
            "lion-counter:unconditional-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:none",
            true,
        ),
    ] {
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name RuleSet value {rules}\nposition sfen {sfen}\nsetoption name RuleSet value {next}\n"
                )
            ),
            ""
        );
        let check = |protocol: &mut UsiProtocol, can_promote| {
            let moves = moves_sets(&run(protocol, "moves\n")).remove(0);
            assert!(moves.contains("8c8b"));
            assert_eq!(moves.contains("8c8b+"), can_promote);
            let output = run(protocol, "perft 1\n");
            assert_ended(&output);
            let nodes = count(&output, 1);
            assert_eq!(nodes, moves.len() as u64);
            nodes
        };
        let active_nodes = check(&mut protocol, initial_can_promote);
        assert_eq!(
            run(
                &mut protocol,
                &format!("usinewgame\nposition sfen {sfen}\n")
            ),
            ""
        );
        let new_nodes = check(&mut protocol, !initial_can_promote);
        assert_ne!(active_nodes, new_nodes);
    }
}

#[test]
fn article_31_fourfold_perft_counts_a_finished_game_without_adjudication() {
    let mut protocol = test_protocol();
    use minase_core::PieceKind::King;
    use minase_core::notation::sfen::{SetupPosition, to_extended_sfen};
    use minase_core::test_util::{position, sq};

    let pos = position(
        Color::Black,
        &[
            (sq(11, 0), Color::Black, King),
            (sq(0, 11), Color::White, King),
        ],
    );
    let setup = SetupPosition::new(pos, None, 1).unwrap();
    let cycle = " 1l1k 12a12b 1k1l 12b12a";
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none\nposition sfen {} moves{}\n",
                to_extended_sfen(&setup),
                cycle.repeat(3)
            )
        ),
        ""
    );
    let before = run(&mut protocol, "state\n");
    assert!(before.ends_with(" status draw repetition\n"), "{before}");
    let mut legal = Vec::new();
    let rules = Rules {
        exhaustion: minase_core::ExhaustionRule::None,
        ..Rules::JCSA
    };
    MoveGenerator::new(rules.moves).generate_moves(setup.position(), &mut legal);
    assert!(!legal.is_empty());
    let output = run(&mut protocol, "perft 1\n");
    assert_ended(&output);
    assert_eq!(count(&output, 1), legal.len() as u64);
    assert_eq!(run(&mut protocol, "state\n"), before);
}

/// positionの4欄以上の形式で拡張状態を受け取り、拒否した状態では計数を始めない。
#[test]
fn article_30_one_move_recovery_parse_position_accepts_deferred_state_only_with_an_admitting_rule()
{
    let mut protocol = test_protocol();
    run(&mut protocol, "setoption name RuleSet value JCSA\n");
    let initial = format!("{INITIAL_BOARD} - 1");
    const DEFERRED: &str = "k11/12/4P7/12/12/12/12/12/12/12/12/11K b - 1 8c";
    for (sfen, expected) in [
        (
            format!("{INITIAL_BOARD} -"),
            "extended SFEN has 3 fields; expected 4 or 5",
        ),
        (
            format!("{INITIAL_BOARD} 6i 1"),
            "extended SFEN lion-capture square",
        ),
        (
            DEFERRED.to_owned(),
            "extended SFEN promotion-deferred squares require promotion:one-move-recovery, promotion:zone-with-entry-delay, or deferred-pawn-last-rank-only",
        ),
    ] {
        let output = run(&mut protocol, &format!("position sfen {sfen}\nperft 1\n"));
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(lines.len(), 2, "{sfen}: {output}");
        assert!(
            lines[0].starts_with(&format!("info string error: {expected}")),
            "{sfen}: {output}"
        );
        assert_eq!(
            lines[1],
            "info string error: perft requires an active or finished game"
        );
    }
    assert_eq!(
        run(&mut protocol, &format!("position sfen {initial}\n")),
        ""
    );
    assert_ended(&run(&mut protocol, "perft 1\n"));
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "setoption name RuleSet value lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard\nusinewgame\nposition sfen {DEFERRED}\n"
            )
        ),
        ""
    );
    assert_ended(&run(&mut protocol, "perft 1\n"));
}

fn bench_measured_runs() -> String {
    let mut protocol = prepared_test_protocol();
    let output = run(&mut protocol, "bench repetitions 2 depth 1\n");
    assert_ended(&output);
    assert!(protocol.engine().is_err());
    output
}

#[test]
fn bench_command_reports_only_requested_measured_runs() {
    let output = bench_measured_runs();
    let reports: Vec<_> = output
        .lines()
        .filter(|line| {
            line.starts_with("info string run=") || line.starts_with("info string median:")
        })
        .collect();
    let [first, second, median] = reports.as_slice() else {
        panic!("expected exactly two runs and one median: {output}");
    };
    assert!(first.starts_with("info string run=1 depth=1 "), "{output}");
    assert!(second.starts_with("info string run=2 depth=1 "), "{output}");
    assert!(
        median.starts_with("info string median: depth=1 "),
        "{output}"
    );
    assert!(!output.contains("info string position="), "{output}");
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("info string accumulators:"))
            .count(),
        3
    );
}

#[cfg(feature = "search-stats")]
#[test]
fn bench_search_stats_report_each_measured_run_and_aggregate_in_order() {
    let output = bench_measured_runs();
    let mut sections = Vec::new();
    let mut section = "";
    for line in output.lines() {
        if let Some(payload) = line.strip_prefix("info string ") {
            if payload.starts_with("run=1 ") {
                section = "run=1";
            } else if payload.starts_with("run=2 ") {
                section = "run=2";
            } else if payload.starts_with("median: ") {
                section = "median";
            } else if payload.starts_with("stats:") {
                sections.push((section, payload.ends_with(" scope=all_measured_runs")));
            }
        }
    }
    assert_eq!(
        sections,
        [("run=1", false), ("run=2", false), ("median", true)],
        "{output}"
    );
}

#[test]
fn diagnostics_preserve_game_settings_and_search_state() {
    use crate::search::history_test_support::{TT_SENTINEL, seed_tt, tt_sample};

    for diagnostic in ["perft 1", "random-play max-ply 2 seed 7"] {
        let mut protocol = test_protocol();
        let setup = run(
            &mut protocol,
            concat!(
                "setoption name USI_Hash value 1\nsetoption name Threads value 2\n",
                "setoption name ResignValue value 10000\nsetoption name DrawValueBlack value 12\n",
                "setoption name RuleSet value lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:none\nposition startpos moves 6i6h 6d6e\n",
                "setoption name RuleSet value JCSA\n"
            ),
        );
        assert_eq!(setup, "", "{diagnostic}");
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name EvalFile value {TEST_NETWORK}\nisready")
            ),
            ready_response()
        );
        let searcher = protocol.searcher.as_ref().unwrap();
        seed_tt(searcher);
        assert_eq!(tt_sample(searcher), Some(TT_SENTINEL));
        let before = run(&mut protocol, "state\nd\ntt\n");
        assert!(!before.contains("error:"), "{before}");
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 2);
        assert_ended(&run(&mut protocol, &format!("{diagnostic}\n")));
        assert_eq!(run(&mut protocol, "state\nd\ntt\n"), before);
        for (score, resigns) in [(-9_999, false), (-10_000, true)] {
            let request = go_request(&mut protocol, "go depth 1");
            assert_eq!(request.searcher.threads().get(), 2, "{diagnostic}");
            assert_eq!(request.snapshot.draw_value(), 12, "{diagnostic}");
            assert_eq!(
                tt_sample(&request.searcher),
                Some(TT_SENTINEL),
                "{diagnostic}"
            );
            let mv = request.snapshot.root_moves()[0];
            let legal_bestmove = format!(
                "bestmove {}",
                usi::text_generated(request.snapshot.position(), mv)
            );
            let expected = if resigns {
                "bestmove resign"
            } else {
                &legal_bestmove
            };
            let mut output = Vec::new();
            deliver_finished(
                &mut protocol,
                request,
                &mut output,
                mv,
                fixed_pv(mv, 1, score),
                score,
                None,
            );
            let output = std::str::from_utf8(&output).unwrap();
            assert_eq!(
                output.lines().last(),
                Some(expected),
                "{diagnostic} at {score} cp: {output}"
            );
        }
        let next = run(&mut protocol, "usinewgame\nposition startpos\nstate\n");
        assert!(next.starts_with("state rules lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard "), "{next}");
    }
}

#[test]
fn perft_queued_during_search_follows_bestmove() {
    ponder_dialogue(|commands, lines| {
        for command in [
            "setoption name USI_Hash value 1",
            "position startpos",
            "go infinite",
            "perft 1",
            "go depth 1",
        ] {
            commands.send(Ok(command.into())).unwrap();
        }
        // 重複goへのエラーが、perftを受信済みであることの目印になる。
        loop {
            let line = receive_line(lines);
            assert!(
                !line.contains("perft(") && !line.starts_with("bestmove "),
                "{line}"
            );
            if line == "info string error: go is already running\n" {
                break;
            }
        }
        commands.send(Ok("stop".into())).unwrap();
        loop {
            let line = receive_line(lines);
            assert!(!line.contains("perft("), "{line}");
            if line.starts_with("bestmove ") {
                break;
            }
        }
        assert!(receive_line(lines).starts_with("info string perft(1): "));
        loop {
            let line = receive_line(lines);
            assert!(!line.contains("error:"), "{line}");
            if line == "info string end\n" {
                break;
            }
        }
    });
}

fn mcts_bench_protocol() -> UsiProtocol {
    use crate::search::mcts::Engine;
    UsiProtocol::with_searcher(Searcher::Mcts(Engine::new()))
}

fn without_timing(output: &str, fields: &[&str]) -> String {
    output
        .lines()
        .map(|line| {
            let mut words = line.split_whitespace();
            let mut retained = Vec::new();
            while let Some(word) = words.next() {
                retained.push(word);
                if fields.contains(&word) {
                    words.next().expect("a timing field has a value");
                }
            }
            retained.join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn field<'a>(line: &'a str, name: &str) -> &'a str {
    let mut words = line.split_whitespace();
    while let Some(word) = words.next() {
        if word == name {
            return words.next().unwrap();
        }
    }
    panic!("missing {name}: {line}");
}

#[test]
fn mcts_bench_reports_default_configuration_and_all_legal_moves_in_fixture_order() {
    use crate::diagnostics::bench::BENCH_POSITIONS;
    use crate::search::mcts::SearchConfig;
    let mut protocol = mcts_bench_protocol();
    let output = run(&mut protocol, "bench nodes 4 batch 2\n");
    assert_ended(&output);
    let mut lines = output.lines();
    let config = SearchConfig::default();
    let p = config.puct;
    assert_eq!(
        lines.next().unwrap(),
        format!(
            "info string bench mcts nodes 4 batch 2 capacity-bytes {} policy-temperature {} c-init {} c-base {} c-fpu {} c-init-root {} c-base-root {} c-fpu-root {} lcb-min-visit-ratio {}",
            config.capacity_bytes,
            config.policy_temperature,
            p.c_init,
            p.c_base,
            p.c_fpu,
            p.c_init_root,
            p.c_base_root,
            p.c_fpu_root,
            config.lcb_min_visit_ratio
        )
    );
    let mut total = 0_u64;
    for entry in BENCH_POSITIONS {
        let game = Game::from_position(Rules::JCSA, minase_core::parse_sfen(entry.sfen).unwrap());
        let legal: std::collections::HashSet<_> = game
            .legal_moves()
            .into_iter()
            .map(|mv| usi::text_generated(game.position(), mv))
            .collect();
        let position_line = lines.next().unwrap();
        assert_eq!(field(position_line, "position"), entry.name);
        let best = field(position_line, "best");
        assert!(legal.contains(best));
        assert_eq!(field(position_line, "pv"), best);
        assert!(["nodes", "depth"].contains(&field(position_line, "stop")));
        let summary = lines.next().unwrap();
        assert!(summary.starts_with("info string movestats root "));
        let simulations: u64 = field(summary, "simulations").parse().unwrap();
        total += simulations;
        if field(position_line, "stop") == "nodes" {
            assert_eq!(simulations, 4);
        }
        assert_eq!(field(summary, "reused"), "0");
        assert_eq!(
            field(summary, "visits").parse::<u64>().unwrap(),
            simulations - 1
        );
        let mut reported = std::collections::HashSet::new();
        for index in 0..legal.len() {
            let row = lines.next().unwrap();
            assert!(row.starts_with("info string movestats move "));
            let mv = field(row, "move");
            if index == 0 {
                assert_eq!(mv, best);
            }
            assert!(reported.insert(mv.to_owned()));
        }
        assert_eq!(reported, legal);
    }
    let summary = lines.next().unwrap();
    assert!(summary.starts_with("info string summary "));
    assert_eq!(field(summary, "simulations").parse::<u64>().unwrap(), total);
    assert_eq!(lines.next(), Some("info string end"));
    assert_eq!(lines.next(), None);
    assert!(protocol.engine().is_err());
}

#[test]
fn mcts_bench_repeats_exactly_except_timing_and_root_only_has_no_visits() {
    for options in ["nodes 1", "nodes 16 batch 1", "nodes 16 batch 8"] {
        let mut protocol = mcts_bench_protocol();
        let first = run(&mut protocol, &format!("bench {options}\n"));
        let second = run(&mut protocol, &format!("bench {options}\n"));
        assert_ended(&first);
        assert_ended(&second);
        assert_eq!(
            without_timing(&first, &["elapsed-ms", "sps"]),
            without_timing(&second, &["elapsed-ms", "sps"])
        );
        if options == "nodes 1" {
            for line in first.lines() {
                if line.starts_with("info string movestats root ") {
                    assert!(line.contains("simulations 1 reused 0 visits 0"));
                } else if line.starts_with("info string movestats move ") {
                    assert_eq!(field(line, "visits"), "0");
                    assert_eq!(field(line, "q"), "-");
                }
            }
        }
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn mcts_bench_preserves_session_and_ignores_policy_temperature() {
    let mut protocol = mcts_bench_protocol();
    run(
        &mut protocol,
        "setoption name RuleSet value lion-counter:unconditional-non-lion+promotion:standard+repetition:forbid-any+exhaustion:none\nusinewgame\nposition startpos moves 6i6h\n",
    );
    let before = run(&mut protocol, "state\n");
    assert!(!before.contains("error:"));
    assert_eq!(
        run(
            &mut protocol,
            "setoption name PolicyTemperature value 100\n"
        ),
        ""
    );
    let first = run(&mut protocol, "bench nodes 4 batch 2\n");
    assert_eq!(run(&mut protocol, "state\n"), before);
    assert_eq!(
        run(
            &mut protocol,
            "setoption name PolicyTemperature value 200\n"
        ),
        ""
    );
    let second = run(&mut protocol, "bench nodes 4 batch 2\n");
    assert_eq!(run(&mut protocol, "state\n"), before);
    assert_ended(&first);
    assert_ended(&second);
    assert_eq!(
        without_timing(&first, &["elapsed-ms", "sps"]),
        without_timing(&second, &["elapsed-ms", "sps"])
    );
}

#[test]
fn mcts_bench_preserves_next_search_and_tree_reuse() {
    use crate::nn::test_util::NonUniformEvaluator;
    use crate::search::mcts::Engine;
    let search = |with_bench| {
        let engine = Engine::with_evaluator(
            Some(Box::new(NonUniformEvaluator)),
            crate::search::mcts::Config::new(600.0),
        );
        let mut protocol = UsiProtocol::with_searcher(Searcher::Mcts(engine));
        let setup = run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nsetoption name VerboseMoveStats value true\nusinewgame\nposition startpos\n",
        );
        assert!(!setup.contains("error:"), "{setup}");
        let first = run(&mut protocol, "go nodes 5\n");
        if with_bench {
            assert_ended(&run(&mut protocol, "bench nodes 4 batch 2\n"));
        }
        let second = run(&mut protocol, "position startpos\ngo nodes 5\n");
        for output in [&first, &second] {
            assert!(output.contains("bestmove "), "{output}");
            assert!(!output.contains("error:"), "{output}");
        }
        let reused = |output: &str| -> u64 {
            let root = output
                .lines()
                .find(|line| line.starts_with("info string movestats root "))
                .unwrap();
            field(root, "reused").parse().unwrap()
        };
        assert_eq!(reused(&first), 0);
        (
            reused(&second),
            without_timing(
                &format!("{first}{second}"),
                &[
                    "time",
                    "nps",
                    "elapsed-ms",
                    "prepare-us",
                    "select-us",
                    "replay-us",
                    "evaluate-us",
                    "encode-us",
                    "infer-us",
                    "wait-us",
                    "backup-us",
                    "finish-us",
                ],
            ),
        )
    };
    let control = search(false);
    assert!(control.0 > 0, "the control must reuse the root");
    assert_eq!(search(true), control);
}

#[test]
fn mcts_bench_rejections_are_single_errors_without_end() {
    let mut protocol = mcts_bench_protocol();
    for (args, message) in [
        ("depth 3", "depth requires --search alphabeta"),
        ("depth", "depth requires --search alphabeta"),
        ("threads 1", "threads requires --search alphabeta"),
        ("repetitions 1", "repetitions requires --search alphabeta"),
        ("nodes", "nodes requires a value"),
        ("batch", "batch requires a value"),
        ("nodes 1 nodes 2", "duplicate argument nodes"),
        ("batch 1 batch 2", "duplicate argument batch"),
        ("unknown", "unknown diagnostic argument 'unknown'"),
        ("batch 1025", "batch must be from 1 to 1024"),
    ] {
        assert_eq!(
            run(&mut protocol, &format!("bench {args}\n")),
            format!("info string error: {message}\n")
        );
    }
    for (name, value) in [
        ("nodes", "0"),
        ("nodes", "4294967296"),
        ("nodes", "nope"),
        ("batch", "0"),
        ("batch", "nope"),
    ] {
        let output = run(&mut protocol, &format!("bench {name} {value}\n"));
        assert_eq!(output.lines().count(), 1, "{output}");
        assert!(
            output.starts_with(&format!("info string error: invalid {name} '{value}': ")),
            "{output}"
        );
    }
    let mut alphabeta = test_protocol();
    for arg in ["nodes", "batch"] {
        assert_eq!(
            run(&mut alphabeta, &format!("bench {arg} 1\n")),
            format!("info string error: unknown diagnostic argument '{arg}'\n")
        );
    }
}
