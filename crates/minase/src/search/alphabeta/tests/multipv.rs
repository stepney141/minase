//! docs/plans/archived/multipv.mdの検証6〜10と、Stockfish 5c4cef0b:624の停止条件を検査する。

use super::*;

fn events(snapshot: SearchSnapshot, limits: SearchLimits) -> Vec<SearchEvent> {
    let handle = start_search_with_clock(
        crate::search::alphabeta::Engine {
            settings: Settings::Native {
                eval_file: String::new(),
            },
            evaluation: None,
            transposition_table: Some(small_tt()),
            hash_size_mib: 1,
            histories: Some(crate::search::HistoryTables::new(worker_count(1))),
            threads: worker_count(1),
        },
        Arc::clone(shared_test_network()),
        snapshot,
        limits,
        301,
        false,
        Arc::new(ManualClock::new(Duration::ZERO)),
    );
    let events = drain_raw(&handle);
    handle.join().unwrap();
    events
}

/// 本数、根の候補、順位、深さ、および最終通知を同じ契約で検査する。
pub(super) fn assert_ranked_search(snapshot: SearchSnapshot, count: usize) {
    let n = count.min(snapshot.root_moves().len());
    let output = events(
        snapshot.clone().with_multi_pv(count).unwrap(),
        depth_limits(4),
    );
    let mut last = None;
    for event in output {
        match event {
            SearchEvent::Progress { lines, .. } => {
                assert_eq!(lines.len(), n);
                let depth = lines[0].depth;
                for (index, line) in lines.iter().enumerate() {
                    assert_eq!(line.depth, depth);
                    assert!(snapshot.root_moves().contains(&line.moves[0]));
                    assert!(
                        !lines[..index]
                            .iter()
                            .any(|prior| prior.moves[0] == line.moves[0])
                    );
                    assert_pv_is_legal(&snapshot.position, &line.moves);
                }
                assert!(
                    lines
                        .windows(2)
                        .all(|pair| pair[0].score.unwrap() >= pair[1].score.unwrap())
                );
                last = Some(lines);
            }
            SearchEvent::Finished {
                lines,
                best_move,
                depth,
                partial_score,
                ..
            } => {
                assert_eq!(depth, 4);
                assert_eq!(partial_score, None);
                assert_eq!(lines[0].moves[0], best_move);
                assert_eq!(Some(lines), last);
            }
        }
    }
}

#[test]
fn multipv_progress_contains_distinct_ranked_candidates_at_one_depth() {
    assert_ranked_search(snapshot_for(&quiet_midgame()), 3);
    // 隅の王には3手しかなく、要求本数より候補数が少ない。
    let snapshot = snapshot_for(&bare_kings());
    assert_eq!(snapshot.root_moves().len(), 3);
    assert_ranked_search(snapshot, 8);
}

#[test]
fn multipv_two_royal_captures_precede_an_ordinary_line() {
    // 成りのない金2枚だけが中央の王を取れる。自王は遠く離す。
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 5), Color::White, PieceKind::King),
            (sq(4, 5), Color::Black, PieceKind::GoldGeneral),
            (sq(6, 5), Color::Black, PieceKind::GoldGeneral),
        ],
    );
    let captures = [step(sq(4, 5), sq(5, 5)), step(sq(6, 5), sq(5, 5))];
    let output = events(
        snapshot_for(&board).with_multi_pv(3).unwrap(),
        depth_limits(1),
    );
    let SearchEvent::Finished { lines, .. } = output.last().unwrap() else {
        panic!()
    };
    assert_eq!(lines.len(), 3);
    assert_ne!(lines[0].moves[0], lines[1].moves[0]);
    for line in &lines[..2] {
        assert!(captures.contains(&line.moves[0]));
        assert_eq!(line.score, Some(MATE - 1));
    }
    assert!(lines[2].score.unwrap().abs() < MATE_THRESHOLD);
}

#[test]
fn multipv_secondary_search_preserves_root_records_and_change_count() {
    let board = bare_kings();
    let candidates = legal_moves(&board);
    let roots = [candidates[0], candidates[1], candidates[2]];
    let read_correction = |searcher: &Searcher<'_>| {
        position_correction_entries(&board)
            .map(|(key, table)| searcher.correction.read(board.side_to_move(), key, table))
    };
    let [main, multi] = [1, 2].map(|count| {
        let mut learned = None;
        with_root_searcher(&board, &[], |searcher| {
            zero_depth_one_corrections(searcher, &board, &roots);
            let before = read_correction(searcher);
            let mut ordered = roots;
            searcher.order_root_moves(&board, &mut ordered, Some(roots[0]));
            let [first, best, second] = ordered;
            let previous = previous_lines(Some((first, 40)), &[first]);
            searcher.tt.store(
                search_key(&board),
                0,
                -100,
                Some(0),
                Bound::Upper,
                Some(first),
                0,
                true,
            );
            for (mv, score) in [(first, 40), (best, 500), (second, 200)] {
                let mut child = board.clone();
                child.make_move_unchecked(mv, engine_rules());
                assert!(
                    searcher
                        .tt
                        .store_static_eval(search_key(&child), -score, false)
                );
            }
            let lines = searcher
                .search_iteration(&board, &roots, 1, &previous, count)
                .unwrap();
            assert_eq!(lines.len(), count);
            for (line, &expected) in lines.iter().zip(&[(best, 500), (second, 200)][..count]) {
                assert_eq!((line.mv, line.score), expected);
            }
            let hit = searcher.tt.probe(search_key(&board), 0).unwrap();
            assert_eq!(hit.best_move, Some(best));
            assert_eq!(hit.static_eval, Some(0));
            assert!(hit.is_pv);
            let value = hit.value.unwrap();
            assert_eq!(
                (value.depth, value.bound, value.score),
                (1, Bound::Exact, 500)
            );
            assert_eq!(searcher.shared.take_best_move_changes(), 1);

            let after = read_correction(searcher);
            for (table, (before, after)) in before.into_iter().zip(after).enumerate() {
                assert!(
                    after > before,
                    "table {table}: main line must learn the positive residual ({before} → {after})"
                );
            }
            learned = Some(after);
        });
        learned.unwrap()
    });
    assert_eq!(
        multi, main,
        "a secondary line must not update the root correction"
    );
}

#[test]
fn multipv_interruption_discards_the_entire_incomplete_iteration() {
    let snapshot = snapshot_for(&quiet_midgame()).with_multi_pv(2).unwrap();
    let output = events(snapshot.clone(), depth_limits(3));
    let progress: Vec<_> = output
        .iter()
        .filter_map(|event| match event {
            SearchEvent::Progress { nodes, lines, .. } => Some((*nodes, lines.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(progress.len(), 3);
    for index in [0, 2] {
        let limit = progress[index].0 - 1;
        let stopped = events(
            snapshot.clone(),
            SearchLimits::new(Some(3), Some(limit), None, None).unwrap(),
        );
        let SearchEvent::Finished {
            depth,
            lines,
            best_move,
            stop_reason,
            partial_score,
            ..
        } = stopped.last().unwrap()
        else {
            panic!()
        };
        assert_eq!(*stop_reason, StopReason::NodeLimit);
        assert_eq!(*partial_score, None);
        assert_eq!(*depth, index as u32);
        if index == 0 {
            assert_eq!(stopped.len(), 1);
            assert_eq!(lines.len(), 1);
            assert_eq!(*best_move, snapshot.root_moves()[0]);
            assert_eq!(lines[0].moves, [snapshot.root_moves()[0]]);
        } else {
            assert_eq!(*lines, progress[index - 1].1);
        }
    }
}

#[test]
fn multipv_summary_keeps_every_ranked_line_from_the_adopted_worker() {
    let position = Position::initial();
    let roots = legal_moves(&position);
    let line = |index: usize, score| {
        let mv = roots[index];
        let mut child = position.clone();
        child.make_move_unchecked(mv, engine_rules());
        RootLine {
            mv,
            score,
            pv: vec![mv, legal_moves(&child)[0]],
        }
    };
    let main_lines = [line(0, 42), line(1, 31)];
    let auxiliary_lines = [line(2, 210), line(3, 180)];
    let other_lines = [line(4, -10), line(5, -20)];
    let single_move = legal_moves(&bare_kings())[0];
    let single_line = previous_lines(Some((single_move, 55)), &[single_move]);
    let elapsed = Duration::from_millis(37);
    let clock = ManualClock::new(Duration::ZERO);
    clock.set(elapsed);

    let team = |main_depth| {
        let mut workers = [
            worker_outcome(2, 2, 7, other_lines.to_vec()),
            worker_outcome(0, main_depth, 11, main_lines.to_vec()),
            worker_outcome(1, 4, 13, auxiliary_lines.to_vec()),
        ];
        workers[1].time_reduction = Some(777);
        workers[1].returned_move_average = Some(30);
        workers[2].returned_move_average = Some(180);
        workers
    };

    for (case, workers, lines, (depth, nodes), (average, reduction, ponder), reason) in [
        (
            "auxiliary adopted",
            &mut team(3)[..],
            &auxiliary_lines[..],
            (4, 31),
            (180, 777, false),
            StopReason::DepthCompleted,
        ),
        (
            "main adopted",
            &mut team(4)[..],
            &main_lines[..],
            (4, 31),
            (30, 777, true),
            StopReason::NodeLimit,
        ),
        (
            "main only",
            &mut [worker_outcome(0, 1, 7, single_line.clone())][..],
            &single_line[..],
            (1, 7),
            (55, 1000, true),
            StopReason::DepthCompleted,
        ),
    ] {
        let mut previous_search = PreviousSearch {
            score_and_average: Some((123, 456)),
            time_reduction: 850,
            ponder_search_started: ponder,
        };

        let outcome =
            summarize_worker_outcomes(workers, &mut previous_search, nodes, reason, &clock);

        assert_eq!(outcome.lines, lines, "{case}");
        assert_eq!(
            outcome.result,
            SearchResult {
                #[cfg(feature = "search-stats")]
                stats: crate::search::SearchStats::default(),
                best_move: lines[0].mv,
                score: lines[0].score,
                depth,
                nodes,
            },
            "{case}"
        );
        assert_eq!(outcome.partial_score, None, "{case}");
        assert_eq!(outcome.elapsed, elapsed, "{case}");
        assert_eq!(outcome.stop_reason, reason, "{case}");
        assert_eq!(
            previous_search,
            PreviousSearch {
                score_and_average: Some((lines[0].score, average)),
                time_reduction: reduction,
                ponder_search_started: ponder,
            },
            "{case}"
        );
    }
}

#[cfg(feature = "search-stats")]
#[test]
fn multipv_summary_sums_stats_from_adopted_and_unadopted_workers() {
    let moves = legal_moves(&Position::initial());
    let lines = |first: usize| {
        [moves[first], moves[first + 1]]
            .map(|mv| RootLine {
                mv,
                score: 0,
                pv: vec![mv],
            })
            .into()
    };
    for main_depth in [3, 4] {
        let mut workers = [
            worker_outcome(2, 2, 7, lines(4)),
            worker_outcome(0, main_depth, 11, lines(0)),
            worker_outcome(1, 4, 13, lines(2)),
        ];
        workers[0].result.stats.normal_nodes = 1;
        workers[1].result.stats.normal_nodes = 2;
        workers[2].result.stats.normal_nodes = 4;

        let outcome = summarize_worker_outcomes(
            &mut workers,
            &mut PreviousSearch::default(),
            31,
            StopReason::DepthCompleted,
            &ManualClock::new(Duration::ZERO),
        );

        assert_eq!(outcome.result.nodes, 31, "main depth={main_depth}");
        assert_eq!(
            outcome.result.stats,
            crate::search::SearchStats {
                normal_nodes: 7,
                ..Default::default()
            },
            "main depth={main_depth}"
        );
    }
}

/// 早期停止は末尾の3手以内の勝ち、または先頭のちょうど2手の負けに限る。
#[test]
fn multipv_mate_early_stop_uses_last_win_and_first_loss() {
    for (first, last, expected) in [
        (MATE - 1, MATE - 1, true),
        (MATE - 1, 0, false),
        (MATE - 1, MATE - 3, true),
        (MATE - 1, MATE - 4, false),
        (-(MATE - 2), 0, true),
        (0, -(MATE - 2), false),
        (-(MATE - 1), -(MATE - 1), false),
        (-(MATE - 2), -(MATE - 2), true),
        (-(MATE - 3), -(MATE - 3), false),
        (REPETITION_BAND_START, REPETITION_BAND_START, false),
        (REPETITION_WIN, REPETITION_WIN, false),
        (-REPETITION_BAND_START, -REPETITION_BAND_START, false),
        (-REPETITION_WIN, -REPETITION_WIN, false),
        (0, 0, false),
        (123, 123, false),
    ] {
        assert_eq!(
            mate_early_stop(first, last),
            expected,
            "first={first}, last={last}"
        );
    }
}

#[test]
fn multipv_secondary_root_does_not_count_a_later_winning_move() {
    // 基準の静かな手の後で王取りが見つかっても、k≥2の変化は時間管理へ加算しない。
    let board = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 5), Color::White, PieceKind::King),
            (sq(4, 5), Color::Black, PieceKind::GoldGeneral),
        ],
    );
    let roots = legal_moves(&board);
    let reference = step(sq(0, 0), sq(0, 1));
    let capture = step(sq(4, 5), sq(5, 5));
    with_root_searcher(&board, &[], |searcher| {
        let (best, score) = searcher
            .search_root(&board, &roots, 1, 1, -INFINITY, INFINITY, Some(reference))
            .unwrap();
        assert_eq!((best, score), (capture, MATE - 1));
        assert_eq!(searcher.shared.take_best_move_changes(), 0);
        // 探索値は保存せず、根の補正前の静的評価だけを残す。
        let hit = searcher.tt.probe(search_key(&board), 0).unwrap();
        assert_eq!(hit.value, None);
        assert_eq!(hit.best_move, None);
        assert_eq!(hit.static_eval, Some(evaluate(test_network(), &board)));
    });
}
