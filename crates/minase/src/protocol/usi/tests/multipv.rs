//! MultiPVの設定、順位つき出力、および探索終了の各経路を検査する。

use super::*;

#[test]
fn multipv_setting_reaches_the_request_at_both_bounds() {
    let mut protocol = rules_only_protocol();
    assert_eq!(run(&mut protocol, "position startpos\n"), "");
    let requested = |protocol: &mut UsiProtocol| {
        inspect_go(protocol, "go depth 1", |request| {
            request.snapshot.multi_pv().get()
        })
    };
    assert_eq!(requested(&mut protocol), 1);
    for value in [2, 35856, 1] {
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name mUlTiPv value {value}\n")
            ),
            ""
        );
        assert_eq!(requested(&mut protocol), value);
    }
}

#[test]
fn rejected_multipv_keeps_the_previous_request_value() {
    let mut protocol = rules_only_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "position startpos\nsetoption name MultiPV value 2\n"
        ),
        ""
    );
    for (value, expected) in [
        ("", "MultiPV requires a value"),
        (" value 0", "MultiPV must be an integer from 1 to 35856"),
        (" value 35857", "MultiPV must be an integer from 1 to 35856"),
        (" value abc", "MultiPV must be an integer from 1 to 35856"),
        (" value 1.5", "MultiPV must be an integer from 1 to 35856"),
        (" value -1", "MultiPV must be an integer from 1 to 35856"),
        (" value ２", "MultiPV must be an integer from 1 to 35856"),
        (
            " value 9999999999999999999999999999999999999999",
            "MultiPV must be an integer from 1 to 35856",
        ),
    ] {
        assert_eq!(
            run(&mut protocol, &format!("setoption name MultiPV{value}\n")),
            format!("info string error: {expected}\n")
        );
        assert_eq!(
            inspect_go(&mut protocol, "go depth 1", |request| request
                .snapshot
                .multi_pv()
                .get()),
            2
        );
    }
}

#[test]
fn fixed_pv_events_display_rank_only_for_multi_pv() {
    let mut protocol = rules_only_protocol();
    assert_eq!(run(&mut protocol, "position startpos\n"), "");
    let mv = usi::parse(&Position::initial(), "6i6h").unwrap();
    for (value, expected_rank) in [(2, " multipv 1"), (1, "")] {
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name MultiPV value {value}\n")
            ),
            ""
        );
        let request = go_request(&mut protocol, "go depth 1");
        let mut output = Vec::new();
        protocol
            .handle_search_event(
                SearchEvent::Progress {
                    search_id: request.search_id,
                    nodes: 20,
                    elapsed: Duration::ZERO,
                    lines: fixed_pv(mv, 1, 30),
                },
                None,
                &mut output,
            )
            .unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("info depth 1{expected_rank} score cp 30 nodes 20 nps 0 time 0 pv 6i6h\n")
        );
        protocol.abandon_search(request.search_id, request.searcher);
    }
}

#[test]
fn multipv_lines_are_ranked_and_share_statistics_even_without_a_score() {
    let mut protocol = rules_only_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name MultiPV value 18\nposition startpos\n"
        ),
        ""
    );
    let request = go_request(&mut protocol, "go depth 2");
    let cases = [
        (Some(30), " score cp 30"),
        (None, ""),
        (Some(search::MATE - 1), " score mate +0"),
        (Some(search::MATE - 3), " score mate 1"),
        (Some(search::MATE - 5), " score mate 3"),
        (Some(-search::MATE), " score mate -0"),
        (Some(-search::MATE + 2), " score mate -0"),
        (Some(-search::MATE + 4), " score mate -2"),
        (Some(-search::MATE + 5), " score mate -3"),
        (Some(search::MATE_THRESHOLD), " score mate 254"),
        (Some(-search::MATE_THRESHOLD), " score mate -254"),
        (Some(0), " score cp 0"),
        (Some(100), " score cp 100"),
        (Some(-100), " score cp -100"),
        (Some(search::MATE_THRESHOLD - 1), " score cp 29743"),
        (Some(-search::MATE_THRESHOLD + 1), " score cp -29743"),
        (Some(search::REPETITION_WIN - 5), " score cp 29738"),
        (Some(-search::REPETITION_WIN + 5), " score cp -29738"),
    ];
    let rank_depth = |index| if index == 0 { 2 } else { 1 };
    let mut output = Vec::new();
    protocol
        .handle_search_event(
            SearchEvent::Progress {
                search_id: request.search_id,
                nodes: 10,
                elapsed: Duration::from_millis(100),
                lines: cases
                    .iter()
                    .enumerate()
                    .map(|(index, &(score, _))| PvLine {
                        depth: rank_depth(index),
                        score,
                        moves: vec![],
                    })
                    .collect(),
            },
            None,
            &mut output,
        )
        .unwrap();
    let text = String::from_utf8(output).unwrap();
    let mut lines = text.lines();
    for (index, (_, score)) in cases.iter().enumerate() {
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "info depth {} multipv {}{score} nodes 10 nps 100 time 100 pv",
                rank_depth(index),
                index + 1
            )
        );
    }
    assert_eq!(lines.next(), None);
    protocol.abandon_search(request.search_id, request.searcher);
}

#[test]
fn multipv_changes_preserve_tables_and_take_effect_after_the_current_search() {
    use crate::search::history_test_support::{
        TT_SENTINEL, history_samples, seed_histories, seed_tt, tt_sample,
    };
    let mut protocol = history::setup(1);
    let searcher = protocol.searcher.as_mut().unwrap();
    let before = seed_histories(searcher.histories_mut_for_test());
    seed_tt(searcher);
    let request = go_request(&mut protocol, "go depth 1");
    let mut output = Vec::new();
    assert_eq!(
        protocol
            .handle_searching_line("setoption name MultiPV value 2".into(), &mut output)
            .unwrap(),
        SearchAction::Continue
    );
    let mv = usi::parse(&Position::initial(), "6i6h").unwrap();
    deliver_finished(
        &mut protocol,
        request,
        &mut output,
        mv,
        fixed_pv(mv, 1, 30),
        30,
        None,
    );
    let text = std::str::from_utf8(&output).unwrap();
    let info: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("info depth "))
        .collect();
    assert_eq!(info.len(), 1, "{text}");
    assert!(info[0].starts_with("info depth 1 "), "{text}");
    assert!(!info[0].contains(" multipv "), "{text}");
    let (_, pv) = info[0].split_once(" pv ").unwrap();
    let bestmove = text
        .lines()
        .find_map(|line| line.strip_prefix("bestmove "))
        .unwrap();
    assert_eq!(pv.split_whitespace().next(), Some("6i6h"), "{text}");
    assert_eq!(
        pv.split_whitespace().next(),
        bestmove.split_whitespace().next(),
        "{text}"
    );
    let command = protocol.take_deferred_line().unwrap();
    assert_eq!(run(&mut protocol, &command), "");
    let searcher = protocol.searcher.as_ref().unwrap();
    assert_eq!(history_samples(searcher.histories_for_test()), before);
    assert_eq!(tt_sample(searcher), Some(TT_SENTINEL));
    assert_eq!(
        inspect_go(&mut protocol, "go depth 1", |request| request
            .snapshot
            .multi_pv()
            .get()),
        2
    );
}

/// USIのまとめ送信と、根からの合法な読み筋を検査する。
fn assert_ranked_output(output: &str, count: usize) {
    let info: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("info depth "))
        .collect();
    assert!(!info.is_empty(), "{output}");
    assert_eq!(info.len() % count, 0, "{output}");
    let mut best = None;
    for group in info.chunks(count) {
        let depth = group[0].split_whitespace().nth(2).unwrap();
        let mut first_moves = Vec::new();
        for (rank, line) in group.iter().enumerate() {
            let expected = if count == 1 {
                format!("info depth {depth} score ")
            } else {
                format!("info depth {depth} multipv {} score ", rank + 1)
            };
            assert!(line.starts_with(&expected), "{output}");
            assert_eq!(line.contains(" multipv "), count > 1);
            let (_, pv) = line.split_once(" pv ").unwrap();
            let moves: Vec<_> = pv.split_whitespace().collect();
            assert!(!first_moves.contains(&moves[0]));
            first_moves.push(moves[0]);
            let mut game = Game::new(Rules::LISHOGI);
            for text in &moves {
                let mv = usi::parse(game.position(), text).unwrap();
                assert!(game.legal_moves().contains(&mv));
                game.play(mv).unwrap();
            }
            if rank == 0 {
                best = Some(moves[0]);
            }
        }
    }
    let returned = bestmoves(output);
    assert_eq!(returned.len(), 1, "{output}");
    assert_eq!(returned[0].split_whitespace().nth(1), best);
}

#[test]
fn real_worker_produces_a_distinct_second_pv() {
    let output =
        lishogi_search_session("setoption name MultiPV value 2\nposition startpos\ngo depth 2\n");
    assert_ranked_output(&output, 2);
}

#[test]
fn fixed_multipv_completion_holds_until_release_and_keeps_ranks() {
    for release in ["ponderhit", "stop", "gameover win", "quit"] {
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                "setoption name RuleSet value lishogi\nsetoption name MultiPV value 2\nposition startpos\n"
            ),
            ""
        );
        let request = go_request(&mut protocol, "go ponder depth 1");
        let first = usi::parse(&Position::initial(), "6i6h").unwrap();
        let second = usi::parse(&Position::initial(), "5i5h").unwrap();
        let lines = [first, second]
            .into_iter()
            .map(|mv| PvLine {
                depth: 1,
                score: Some(0),
                moves: vec![mv],
            })
            .collect();
        let mut output = Vec::new();
        deliver_finished(&mut protocol, request, &mut output, first, lines, 0, None);
        let held = std::str::from_utf8(&output).unwrap();
        assert!(
            held.lines()
                .next()
                .unwrap()
                .starts_with("info depth 1 multipv 1 ")
        );
        assert!(
            held.lines()
                .nth(1)
                .unwrap()
                .starts_with("info depth 1 multipv 2 ")
        );
        assert_eq!(held.lines().count(), 2);
        let before = output.len();
        protocol
            .handle_searching_line(release.into(), &mut output)
            .unwrap();
        if matches!(release, "ponderhit" | "stop") {
            assert_ranked_output(std::str::from_utf8(&output).unwrap(), 2);
        } else {
            assert_eq!(output.len(), before);
        }
    }
}

#[test]
fn multipv_finished_prints_all_lines_only_when_the_selected_worker_is_deeper() {
    for final_depth in [2, 3] {
        let mut protocol = test_protocol();
        run(
            &mut protocol,
            "setoption name RuleSet value lishogi\nsetoption name MultiPV value 3\nposition startpos\n",
        );
        let mut output = Vec::new();
        let request = go_request(&mut protocol, "go depth 3");
        let roots = Game::new(Rules::LISHOGI).legal_moves();
        let lines = |depth| {
            roots[..3]
                .iter()
                .map(|&mv| PvLine {
                    depth,
                    score: Some(0),
                    moves: vec![mv],
                })
                .collect::<Vec<_>>()
        };
        protocol
            .handle_search_event(
                SearchEvent::Progress {
                    search_id: request.search_id,
                    nodes: 10,
                    elapsed: Duration::ZERO,
                    lines: lines(2),
                },
                None,
                &mut output,
            )
            .unwrap();
        deliver_finished(
            &mut protocol,
            request,
            &mut output,
            roots[0],
            lines(final_depth),
            0,
            None,
        );
        let text = String::from_utf8(output).unwrap();
        let expected_groups = if final_depth == 2 { 1 } else { 2 };
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("info depth "))
                .count(),
            3 * expected_groups
        );
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("info depth 3 "))
                .count(),
            if final_depth == 3 { 3 } else { 0 }
        );
        assert_ranked_output(&text, 3);
    }
}
