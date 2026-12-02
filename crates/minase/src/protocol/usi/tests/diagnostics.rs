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
    let output = session(&[RuleCode::R1], "position startpos\nperft 0\n");
    assert_ended(&output);
    assert!(output.contains("info string total nodes: 1\n"));
    assert!(!output.contains("perft("));
}

/// 不正な入力はエラー1行だけを返し、後続の握手を処理する。
#[test]
fn invalid_diagnostic_arguments_leave_the_session_running() {
    for command in [
        "nn-fixture",
        "nn-fixture out",
        "nn-fixture foo x",
        "nn-eval",
        "nn-eval out",
        "nn-eval foo x",
        "random-play games 0",
        "random-play max-ply 0",
        "random-play seed x",
        "random-play foo",
        "random-play games 1 games 2",
        "random-play seed 1 seed 2",
        "random-play game 1 game 2",
        "random-play max-ply 1 max-ply 2",
        "random-play verify-all verify-all",
        "random-play verbose verbose",
        "random-play games",
        "random-play seed",
        "random-play game",
        "random-play max-ply",
        "random-play games -1",
        "random-play seed 18446744073709551616",
        "random-play games 18446744073709551616",
        "random-play game 18446744073709551616",
        "random-play max-ply 4294967296",
        "perft x",
        "perft -1",
        "perft 4294967296",
        "perft 深さ",
        "perft 0 divide",
        "perft 1 foo",
        "perft 1 divide divide",
        "perft 1 2",
        "bench depth 0",
        "bench depth",
        "bench threads 0",
        "bench repetitions 0",
        "bench foo 1",
        "bench depth 1 depth 2",
        "bench threads 1 threads 2",
        "bench repetitions 1 repetitions 2",
        "bench depth -1",
        "bench threads 257",
        "bench depth 4294967296",
        "bench threads 18446744073709551616",
        "bench repetitions 18446744073709551616",
        "bench 深さ 1",
    ] {
        let output = session(
            &[RuleCode::R1],
            &format!("position startpos\n{command}\nusi\n"),
        );
        assert!(
            output
                .lines()
                .next()
                .unwrap()
                .starts_with("info string error: "),
            "{command}: {output}"
        );
        assert_eq!(error_lines(&output).len(), 1, "{command}: {output}");
        assert!(!output.contains("info string end"), "{command}: {output}");
        assert_eq!(output.lines().last(), Some("usiok"));
    }
    let output = session(
        &[RuleCode::R1],
        &format!("bench depth {}\nusi\n", search::MAX_PLY + 1),
    );
    assert_eq!(error_lines(&output).len(), 1);
    assert_eq!(output.lines().last(), Some("usiok"));
    for (command, expected) in [
        ("perft", "perft depth requires a value"),
        ("random-play game 0", "invalid game '0':"),
        (
            "random-play game 2 games 5",
            "games and game cannot be specified together",
        ),
        (
            "random-play games 2 game 1",
            "games and game cannot be specified together",
        ),
        (
            "bench threads not-a-number",
            "invalid threads 'not-a-number':",
        ),
        (
            "bench repetitions not-a-number",
            "invalid repetitions 'not-a-number':",
        ),
    ] {
        let output = session(&[RuleCode::R1], &format!("position startpos\n{command}\n"));
        assert_eq!(output.lines().count(), 1, "{command}: {output}");
        assert!(
            output.starts_with(&format!("info string error: {expected}")),
            "{command}: {output}"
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

/// chu-shogi.md第30条P0/P2で、敵陣内の歩兵の成りの機会が変わる。
#[test]
fn perft_uses_active_move_rules_until_the_next_game() {
    let sfen = "k11/12/4P7/12/9g2/5+o3n2/12/9R2/12/12/12/11K b 7f 41";
    for (rules, next, initial_can_promote) in [
        ("L1,P0,R1,E2", "L1,P2,R1,E2", false),
        ("L1,P2,R1,E2", "L1,P0,R1,E2", true),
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
fn perft_counts_a_finished_game_without_adjudication() {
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
                "setoption name RuleSet value L0,P0,R1,E2\nposition sfen {} moves{}\n",
                to_extended_sfen(&setup),
                cycle.repeat(3)
            )
        ),
        ""
    );
    let before = run(&mut protocol, "state\n");
    assert!(before.ends_with(" status draw repetition\n"), "{before}");
    let mut legal = Vec::new();
    let rules =
        Rules::from_codes(&[RuleCode::L0, RuleCode::P0, RuleCode::R1, RuleCode::E2]).unwrap();
    MoveGenerator::new(rules.moves).generate_moves(setup.position(), &mut legal);
    assert!(!legal.is_empty());
    let output = run(&mut protocol, "perft 1\n");
    assert_ended(&output);
    assert_eq!(count(&output, 1), legal.len() as u64);
    assert_eq!(run(&mut protocol, "state\n"), before);
}

/// positionの4欄以上の形式で拡張状態を受け取り、拒否した状態では計数を始めない。
#[test]
fn parse_position_accepts_basic_and_extended_and_rejects_invalid_state() {
    let mut protocol = test_protocol();
    run(&mut protocol, "setoption name RuleSet value JCSA\n");
    let initial = format!("{INITIAL_BOARD} - 1");
    for sfen in [
        format!("{INITIAL_BOARD} -"),
        format!("{INITIAL_BOARD} 6i 1"),
        "k11/12/4P7/12/12/12/12/12/12/12/12/11K b - 1 8c".into(),
    ] {
        let output = run(&mut protocol, &format!("position sfen {sfen}\nperft 1\n"));
        assert_eq!(error_lines(&output).len(), 2, "{output}");
        assert!(!output.contains("perft(1)"));
        assert!(!output.contains("info string end"));
    }
    assert_eq!(
        run(&mut protocol, &format!("position sfen {initial}\n")),
        ""
    );
    assert_ended(&run(&mut protocol, "perft 1\n"));
}

fn positions(output: &str) -> Vec<&str> {
    output
        .lines()
        .filter(|line| line.starts_with("info string position="))
        .map(|line| line.split_once(" elapsed=").unwrap().0)
        .collect()
}

#[test]
fn bench_needs_no_setup_and_is_reproducible() {
    let mut protocol = test_protocol();
    let first = run(&mut protocol, "bench depth 1\n");
    assert_ended(&first);
    assert_eq!(
        positions(&first).len(),
        minase_core::test_util::BENCH_SFENS.len()
    );
    assert_eq!(
        first
            .lines()
            .filter(|line| line.starts_with("info string summary:"))
            .count(),
        1
    );
    assert_eq!(
        first
            .lines()
            .filter(|line| line.starts_with("info string accumulators:"))
            .count(),
        1
    );
    let second = run(&mut protocol, "bench threads 1 repetitions 1 depth 1\n");
    assert_ended(&second);
    assert_eq!(positions(&first), positions(&second));
    assert!(protocol.engine().is_err());
}

#[test]
fn bench_repetitions_report_runs_and_median() {
    let output = run(&mut test_protocol(), "bench repetitions 2 depth 1\n");
    assert_ended(&output);
    let mut runs = output
        .lines()
        .filter(|line| line.starts_with("info string run="));
    let first = runs
        .next()
        .unwrap()
        .strip_prefix("info string run=1 ")
        .unwrap();
    let second = runs
        .next()
        .unwrap()
        .strip_prefix("info string run=2 ")
        .unwrap();
    assert_eq!(runs.next(), None);
    let mut medians = output
        .lines()
        .filter_map(|line| line.strip_prefix("info string median: "));
    let median = medians.next().unwrap();
    assert_eq!(medians.next(), None);
    let metric = |line: &str, field: &str| -> u64 {
        line.split_whitespace()
            .filter_map(|word| word.split_once('='))
            .find_map(|(key, value)| (key == field).then_some(value))
            .unwrap()
            .parse()
            .unwrap()
    };
    for field in ["depth", "nodes"] {
        assert_eq!(
            metric(median, field),
            metric(first, field).midpoint(metric(second, field)),
            "{field}: {output}"
        );
    }
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("info string accumulators:"))
            .count(),
        3
    );
    #[cfg(feature = "search-stats")]
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("info string stats:"))
            .count(),
        3
    );
}

#[test]
fn bench_and_perft_preserve_game_settings_and_search_state() {
    for diagnostic in ["bench depth 1", "perft 1", "random-play max-ply 2 seed 7"] {
        let mut protocol = test_protocol();
        run(
            &mut protocol,
            concat!(
                "setoption name USI_Hash value 1\nsetoption name Threads value 2\n",
                "setoption name ResignValue value 10000\nsetoption name DrawValueBlack value 12\n",
                "setoption name RuleSet value L1,P0,R2,E2\nposition startpos moves 6i6h\n",
                "setoption name RuleSet value JCSA\nisready\ngo depth 1\n"
            ),
        );
        let before = run(&mut protocol, "state\nd\ntt\n");
        assert!(!before.contains("error:"), "{before}");
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 2);
        assert_ended(&run(&mut protocol, &format!("{diagnostic}\n")));
        assert_eq!(run(&mut protocol, "state\nd\ntt\n"), before);
        assert_eq!(protocol.searcher.as_ref().unwrap().threads().get(), 2);
        assert_eq!(protocol.resign_value, 10000);
        assert_eq!(protocol.draw_value_black, 12);
        let next = run(&mut protocol, "usinewgame\nposition startpos\nstate\n");
        assert!(next.starts_with("state rules L0,P0,R1,E0 "), "{next}");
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

/// 各行が次の行を書き始める前にフラッシュされることを観測する。
#[test]
fn diagnostics_flush_every_line() {
    #[derive(Default)]
    struct FlushedLines {
        pending: Vec<u8>,
        lines: Vec<String>,
    }
    impl Write for FlushedLines {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert!(
                !self.pending.contains(&b'\n'),
                "previous line was not flushed"
            );
            self.pending.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            if !self.pending.is_empty() {
                let line = String::from_utf8(std::mem::take(&mut self.pending)).unwrap();
                assert_eq!(line.lines().count(), 1);
                self.lines.push(line);
            }
            Ok(())
        }
    }
    for input in [
        "setoption name RuleSet value JCSA\nposition startpos\nperft 1\n",
        "bench depth 1\n",
        "setoption name RuleSet value JCSA\nrandom-play max-ply 2 seed 7\n",
    ] {
        let mut output = FlushedLines::default();
        test_protocol()
            .run(&mut Cursor::new(input), &mut output)
            .unwrap();
        assert!(output.pending.is_empty());
        assert_eq!(output.lines.last().unwrap(), "info string end\n");
    }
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
            "info string bench mcts nodes 4 batch 2 capacity-bytes {} policy-temperature {} c-init {} c-base {} c-fpu {} c-init-root {} c-base-root {} c-fpu-root {}",
            config.capacity_bytes,
            config.policy_temperature,
            p.c_init,
            p.c_base,
            p.c_fpu,
            p.c_init_root,
            p.c_base_root,
            p.c_fpu_root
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

#[test]
fn mcts_bench_preserves_session_and_ignores_policy_temperature() {
    let mut protocol = mcts_bench_protocol();
    run(
        &mut protocol,
        "setoption name RuleSet value L1,P0,R2,E2\nusinewgame\nposition startpos moves 6i6h\n",
    );
    let before = run(&mut protocol, "state\n");
    assert!(!before.contains("error:"));
    let first = run(&mut protocol, "bench nodes 4 batch 2\n");
    assert_eq!(run(&mut protocol, "state\n"), before);
    assert_eq!(
        run(
            &mut protocol,
            "setoption name PolicyTemperature value 100\n"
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
