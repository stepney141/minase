//! MultiPVの設定、順位つき出力、および探索終了の各経路を検査する。

use super::*;

fn assert_info_format(output: &str, multipv: bool) {
    let lines: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("info depth "))
        .collect();
    assert_eq!(lines.len(), 2, "{output}");
    for (line, depth) in lines.iter().zip([1, 2]) {
        let prefix = if multipv {
            format!("info depth {depth} multipv 1 score ")
        } else {
            format!("info depth {depth} score ")
        };
        assert!(line.starts_with(&prefix), "{output}");
        assert_eq!(line.contains(" multipv "), multipv, "{output}");
    }
    assert_bestmove_matches_final_pv(output);
}

#[test]
fn multipv_accepts_bounds_and_restores_single_pv_output() {
    assert_info_format(
        &single_root_session("position startpos\ngo depth 2\n"),
        false,
    );
    for value in [1, 2, 35856] {
        let output = single_root_session(&format!(
            "setoption name mUlTiPv value {value}\nposition startpos\ngo depth 2\n"
        ));
        assert!(error_lines(&output).is_empty(), "{output}");
        assert_info_format(&output, value >= 2);
    }
    let output = single_root_session(
        "setoption name MultiPV value 2\nsetoption name MultiPV value 1\nposition startpos\ngo depth 2\n",
    );
    assert!(error_lines(&output).is_empty(), "{output}");
    assert_info_format(&output, false);
}

#[test]
fn multipv_rejects_bad_values_and_preserves_the_previous_setting() {
    for value in [
        "0",
        "35857",
        "abc",
        "1.5",
        "-1",
        "２",
        "9999999999999999999999999999999999999999",
    ] {
        let output = single_root_session(&format!(
            "setoption name MultiPV value 2\nsetoption name MultiPV value {value}\nposition startpos\ngo depth 2\n"
        ));
        assert_eq!(
            error_lines(&output),
            ["info string error: MultiPV must be an integer from 1 to 35856"]
        );
        assert_info_format(&output, true);
    }
    let output = single_root_session(
        "setoption name MultiPV value 2\nsetoption name MultiPV\nposition startpos\ngo depth 2\n",
    );
    assert_eq!(
        error_lines(&output),
        ["info string error: MultiPV requires a value"]
    );
    assert_info_format(&output, true);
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
    let mut protocol = test_protocol();
    run(
        &mut protocol,
        &format!(
            "setoption name RuleSet value lishogi\nsetoption name USI_Hash value 1\n{}\n",
            single_root_position()
        ),
    );
    let output = run(
        &mut protocol,
        "go depth 2\nsetoption name MultiPV value 2\n",
    );
    assert_info_format(&output, false);
    assert_info_format(&run(&mut protocol, "go depth 2\n"), true);
    let before = run(&mut protocol, "tt\n");
    assert!(before.contains("current depth "), "{before}");
    protocol
        .searcher
        .as_mut()
        .unwrap()
        .histories_mut_for_test()
        .workers[0][0][60][60] = 123;
    assert_eq!(
        run(&mut protocol, "setoption name MultiPV value 35856\n"),
        ""
    );
    assert_eq!(run(&mut protocol, "tt\n"), before);
    assert_eq!(
        protocol
            .searcher
            .as_ref()
            .unwrap()
            .histories_for_test()
            .workers[0][0][60][60],
        123
    );
    assert_info_format(&run(&mut protocol, "go depth 2\n"), true);
}

/// 本数オプションの境界値を、探索候補が1手の局面で検査する。
fn single_root_position() -> String {
    use minase_core::PieceKind;
    use minase_core::test_util::{position, sq};
    let board = position(
        Color::Black,
        &[
            (sq(10, 11), Color::Black, PieceKind::King),
            (sq(9, 11), Color::Black, PieceKind::Pawn),
            (sq(11, 11), Color::Black, PieceKind::Pawn),
            (sq(9, 10), Color::Black, PieceKind::Pawn),
            (sq(10, 10), Color::Black, PieceKind::Pawn),
            (sq(11, 10), Color::Black, PieceKind::Pawn),
            (sq(0, 10), Color::Black, PieceKind::Pawn),
            (sq(0, 11), Color::Black, PieceKind::GoldGeneral),
            (sq(11, 0), Color::White, PieceKind::King),
            (sq(6, 3), Color::White, PieceKind::GoldGeneral),
        ],
    );
    assert_eq!(
        Game::from_position(Rules::LISHOGI, board.clone())
            .legal_moves()
            .len(),
        1
    );
    format!("position sfen {} - 1", to_sfen(&board))
}

fn single_root_session(input: &str) -> String {
    lishogi_session(&input.replace("position startpos", &single_root_position()))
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
fn multipv_natural_stop_and_ponderhit_emit_complete_legal_groups() {
    for count in [1, 3] {
        let output = lishogi_session(&format!(
            "setoption name MultiPV value {count}\nposition startpos\ngo depth 3\n"
        ));
        assert_ranked_output(&output, count);
        for ponder in [false, true] {
            ponder_dialogue(|commands, lines| {
                for command in [
                    format!("setoption name MultiPV value {count}"),
                    "position startpos".to_owned(),
                    if ponder {
                        "go ponder depth 3"
                    } else {
                        "go infinite"
                    }
                    .to_owned(),
                ] {
                    commands.send(Ok(command)).unwrap();
                }
                let mut output = String::new();
                loop {
                    let line = receive_line(lines);
                    assert!(!line.starts_with("bestmove "));
                    let reached = line.starts_with("info depth 3 ")
                        && (count == 1 || line.contains(&format!(" multipv {count} ")));
                    output.push_str(&line);
                    if reached {
                        break;
                    }
                }
                commands
                    .send(Ok(if ponder { "ponderhit" } else { "stop" }.to_owned()))
                    .unwrap();
                loop {
                    let line = receive_line(lines);
                    let done = line.starts_with("bestmove ");
                    output.push_str(&line);
                    if done {
                        break;
                    }
                }
                assert_ranked_output(&output, count);
            });
        }
    }
}

#[test]
fn multipv_finished_prints_all_lines_only_when_the_selected_worker_is_deeper() {
    for final_depth in [2, 3] {
        let mut protocol = test_protocol();
        run(
            &mut protocol,
            "setoption name RuleSet value lishogi\nsetoption name USI_Hash value 1\nsetoption name MultiPV value 3\nposition startpos\n",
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
