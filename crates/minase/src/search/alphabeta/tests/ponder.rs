//! 先読みを検査する。

use super::*;
use crate::search::SearchProgress;
use crate::search::alphabeta::root::RootMoveStats;
use crate::search::params;

/// 完了通知の後、境界の時間を取得するときに的中を届ける。
/// 境界は時刻より先に的中を読むため、通知を受け取るのは次の反復の開始判定。
struct HitAfterProgressClock<'a> {
    clock: &'a ManualClock,
    completed: AtomicBool,
    hit_ns: &'a AtomicU64,
}

impl SearchClock for HitAfterProgressClock<'_> {
    fn elapsed(&self) -> Duration {
        let now = self.clock.elapsed();
        if self.completed.swap(false, AtomicOrdering::Relaxed) {
            self.hit_ns
                .store(now.as_nanos().try_into().unwrap(), AtomicOrdering::Relaxed);
        }
        now
    }
}

/// 基礎softを伸ばし、直近2反復の最善手が同じなら安定と判定する係数。
fn fixed_ponder_scaling_coefficients() -> IterationScalingCoefficients {
    IterationScalingCoefficients {
        falling_eval: FallingEvalCoefficients {
            base: 1_000,
            previous: 0,
            iteration: 0,
        },
        best_move_stability: TimeReductionCoefficients {
            intercept: 1_000,
            slope: 0,
            scale: 2_468,
        },
        best_move_instability: TimeInstabilityCoefficients {
            base: 1_500,
            slope: 0,
        },
        best_move_effort: TimeEffortCoefficients {
            intercept: 1_000,
            slope: 0,
        },
        stable_iterations: 2,
    }
}

fn fixed_ponder_budget() -> TimeBudget {
    TimeBudget {
        deadline: false,
        soft: Duration::from_millis(1_000),
        hard: Duration::from_secs(60),
    }
}

/// 基礎予算と伸縮係数を固定し、先読みの主ワーカーを実行する。
fn run_fixed_ponder(
    depth_limit: u32,
    scale_budget: bool,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    on_progress: Option<&mut dyn FnMut(SearchProgress)>,
    on_poll: Option<&mut dyn FnMut(u32)>,
    iteration_hook: impl FnMut(u32, bool) -> bool,
) -> (WorkerOutcome, StopReason) {
    let position = bare_kings();
    let root_moves = legal_moves(&position);
    assert!(root_moves.len() > 1);
    let budget = fixed_ponder_budget();
    let stop = AtomicBool::new(false);
    let shared = SharedSearch {
        external_stop: &stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock,
        hard_limit: Some(HardLimit {
            duration: budget.hard,
            hit_ns,
        }),
    };
    let threads = worker_count(1);
    let mut histories = crate::search::HistoryTables::new(threads);
    let previous = PreviousSearch {
        score_and_average: Some((0, 0)),
        time_reduction: 1_000,
        ponder_search_started: false,
    };
    let outcome = run_main_worker_with_iteration_hook(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &root_moves,
        1,
        &RepetitionHistory::new(&[search_key(&position)]),
        depth_limit,
        Some(budget),
        scale_budget.then(|| InstabilityScaling::new(previous, threads)),
        &shared,
        &small_tt(),
        &mut Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]),
        &mut empty_capture_history(),
        &new_correction_values(),
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
        on_progress,
        on_poll,
        true,
        false,
        fixed_ponder_scaling_coefficients(),
        iteration_hook,
    );
    (outcome, shared.reason())
}

/// 完了反復で伸ばしたsoftは、的中後に次の反復を始める判定へ渡す。
#[test]
fn scaled_ponder_budget_reaches_the_post_hit_iteration_boundary() {
    let hit = Duration::from_secs(10);
    let elapsed = hit + fixed_ponder_budget().soft;
    let hit_at = u64::try_from(hit.as_nanos()).unwrap();

    for (scale_budget, expected_depths, expected_early_stop) in [
        (false, &[1][..], Some(StopReason::SoftLimit)),
        (true, &[1, 2][..], None),
    ] {
        let hit_ns = AtomicU64::new(u64::MAX);
        let clock = ManualClock::new(Duration::ZERO);
        let mut depths = Vec::new();
        let mut completed = |progress: SearchProgress| {
            let depth = progress.lines[0].depth;
            depths.push(depth);
            if depth == 1 {
                clock.set(elapsed);
                hit_ns.store(hit_at, AtomicOrdering::Relaxed);
            }
        };
        let (outcome, reason) = run_fixed_ponder(
            2,
            scale_budget,
            &clock,
            &hit_ns,
            Some(&mut completed),
            None,
            |_, _| false,
        );
        assert_eq!(
            hit_ns.load(AtomicOrdering::Relaxed),
            hit_at,
            "scale_budget={scale_budget}"
        );
        assert_eq!(depths, expected_depths, "scale_budget={scale_budget}");
        assert_eq!(
            outcome.result.depth,
            *expected_depths.last().unwrap(),
            "scale_budget={scale_budget}"
        );
        assert_eq!(
            (outcome.result.depth < 2).then_some(reason),
            expected_early_stop,
            "scale_budget={scale_budget}"
        );
    }
}

/// 完了反復で伸ばしたsoftは先読み反復へ保存し、的中後の時計検査で予測を当て直す。
#[test]
fn scaled_ponder_budget_reaches_the_in_iteration_hit_recheck() {
    let base = fixed_ponder_budget();
    let hit = Duration::from_secs(10);
    let ratio = params::iteration_ratio() as u128;
    let base_boundary = (hit.as_nanos() + base.soft.as_nanos()).saturating_mul(100) / ratio;
    let started = Duration::from_nanos(u64::try_from(base_boundary + 1).unwrap());
    assert!(started < hit);
    assert!(!iteration_prediction_fits(started, hit, base, true));
    let clock = ManualClock::new(started);
    let hit_ns = AtomicU64::new(u64::MAX);
    let checked = std::cell::Cell::new(false);
    let (outcome, _) = run_fixed_ponder(3, true, &clock, &hit_ns, None, None, |depth, stable| {
        if depth != 3 {
            return false;
        }
        assert!(stable);
        clock.set(hit + Duration::from_millis(1));
        hit_ns.store(hit.as_nanos().try_into().unwrap(), AtomicOrdering::Relaxed);
        checked.set(true);
        true
    });
    assert!(checked.get());
    assert_eq!(outcome.result.depth, 3);
}

/// 最新の完了反復で、詰みの早期停止を的中時に行うかどうかを上書きする。
#[test]
fn completed_ponder_iteration_clears_mate_stop_before_hit() {
    let mut recorded = false;
    for (enabled, score, expected) in [
        (true, MATE - 1, true),
        (true, DRAW_SCORE, false),
        (true, MATE - 1, true),
        (false, MATE - 1, false),
    ] {
        let current = update_ponder_mate_early_stop(&mut recorded, enabled, score, score);
        assert_eq!(current, expected, "enabled={enabled}, score={score}");
        assert_eq!(
            recorded, expected,
            "record after enabled={enabled}, score={score}"
        );
    }
}

// 予測完了時刻は探索開始からの累積時間に比例し、的中までの時間を引いて予算と比べる。
// 予測の等号は継続を認め、soft limitの経過時間の等号は停止する。
#[test]
fn ponder_iteration_predictions_obey_hit_offset_and_exact_boundaries() {
    let ms = Duration::from_millis;
    let ns = Duration::from_nanos;
    let ratio = crate::search::params::iteration_ratio() as u64;
    let budget = TimeBudget {
        deadline: false,
        soft: ms(100),
        hard: ms(2 * ratio),
    };
    // 通常のsoft境界は未満、安定時は予測上限以下となる最後の整数nsを検査する。
    let stable_boundary = ns(100_000_000 * 100 / ratio);
    for (elapsed, stable, expected) in [
        (ms(99), false, true),
        (ms(100), false, false),
        (stable_boundary, true, true),
        (stable_boundary + ns(1), true, false),
    ] {
        assert_eq!(
            should_start_next_iteration(elapsed, Duration::ZERO, budget, stable),
            expected
        );
    }
    // 的中後の経過時間に対してもsoftの未満境界を適用する。
    let shifted = TimeBudget {
        deadline: false,
        soft: ms(100),
        hard: ms(3 * ratio),
    };
    assert!(should_start_next_iteration(
        ms(199),
        ms(100),
        shifted,
        false
    ));
    assert!(!should_start_next_iteration(
        ms(200),
        ms(100),
        shifted,
        false
    ));
    // 割り切れる予算で、安定時の予測境界が等号を含むことを検査する。
    let exact_soft = TimeBudget {
        deadline: false,
        soft: ms(ratio),
        hard: ms(2 * ratio),
    };
    assert!(should_start_next_iteration(
        ms(100),
        Duration::ZERO,
        exact_soft,
        true
    ));
    assert!(!should_start_next_iteration(
        ms(100) + ns(1),
        Duration::ZERO,
        exact_soft,
        true
    ));
    // 深さやノード数と併用する固定時間では、安定性によらずhardの予測境界が拘束する。
    let fixed = TimeBudget {
        deadline: false,
        soft: ms(100),
        hard: ms(100),
    };
    for stable in [false, true] {
        assert!(should_start_next_iteration(
            stable_boundary,
            Duration::ZERO,
            fixed,
            stable
        ));
        assert!(!should_start_next_iteration(
            stable_boundary + ns(1),
            Duration::ZERO,
            fixed,
            stable
        ));
    }
    // 的中が100msなら、T=200msの予測境界はhard=2×比−100msとなる。
    let wide_soft = TimeBudget {
        deadline: false,
        soft: ms(2 * ratio - 100),
        hard: ms(2 * ratio - 100),
    };
    assert!(should_start_next_iteration(
        ms(200),
        ms(100),
        wide_soft,
        false
    ));
    assert!(!should_start_next_iteration(
        ms(200) + ns(1),
        ms(100),
        wide_soft,
        false
    ));
    // 的中前に始めた反復にも、開始時刻からの予測と的中後の予算を使う。
    let hit = ms(10 * ratio);
    let budget = TimeBudget {
        deadline: false,
        soft: ms(ratio),
        hard: ms(2 * ratio),
    };
    for (started, stable, expected) in [
        (ms(1200), false, true),
        (ms(1200) + ns(1), false, false),
        (ms(1100), true, true),
        (ms(1100) + ns(1), true, false),
    ] {
        assert_eq!(
            iteration_prediction_fits(started, hit, budget, stable),
            expected
        );
    }
}

// 70 msのhard limitを
// 超えても先読みは続き、深さとノード数の上限は的中前から働く。
#[test]
fn ponder_ignores_time_until_hit_but_obeys_depth_and_nodes() {
    let clock = ClockLimits::new(0, 0, 100, None, 0).unwrap();
    let snapshot = snapshot_for(&Position::initial());
    let table = small_tt();
    let stop = AtomicBool::new(false);
    let hit_ns = AtomicU64::new(u64::MAX);
    let outcome = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        &snapshot.root_moves,
        NonZeroUsize::MIN,
        &snapshot.history_keys,
        &SearchLimits::new(Some(3), None, None, Some(clock)).unwrap(),
        &stop,
        DEFAULT_THREADS,
        &table,
        &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        None,
        &ManualClock::new(Duration::from_secs(10)),
        &hit_ns,
        true,
    );
    assert_eq!(outcome.stop_reason, StopReason::DepthCompleted);
    assert_eq!(outcome.result.depth, 3);
    for (depth, nodes, reason) in [
        (Some(1), None, StopReason::DepthCompleted),
        (None, Some(5000), StopReason::NodeLimit),
    ] {
        let handle = start_ponder(
            SearchLimits::new(depth, nodes, None, Some(clock)).unwrap(),
            1,
        );
        let (_, result) = event_reports(drain_raw(&handle));
        assert_eq!(result.stop_reason, reason);
        handle.join().unwrap();
    }
}

#[test]
fn spawned_ponder_handle_records_only_the_first_notification() {
    let clock = Arc::new(ManualClock::new(Duration::from_millis(300)));
    let handle = SearchHandle::spawn(clock.clone(), true, |_, _, _, _| {
        Ok(crate::search::Searcher::alpha_beta())
    });
    handle.ponderhit();
    assert_eq!(handle.hit_ns.load(AtomicOrdering::Relaxed), 300_000_000);
    clock.set(Duration::from_millis(600));
    handle.ponderhit();
    assert_eq!(handle.hit_ns.load(AtomicOrdering::Relaxed), 300_000_000);
    handle.join().unwrap();
}

#[test]
fn spawned_handles_begin_with_the_correct_hit_state() {
    for (ponder, expected) in [(false, 0), (true, u64::MAX)] {
        let (tx, rx) = mpsc::channel();
        let handle = SearchHandle::spawn(
            Arc::new(ManualClock::new(Duration::from_millis(300))),
            ponder,
            move |_, hit, _, _| {
                tx.send(hit.load(AtomicOrdering::Relaxed)).unwrap();
                Ok(crate::search::Searcher::alpha_beta())
            },
        );
        assert_eq!(receive(&rx, Duration::from_secs(5)).unwrap(), expected);
        assert_eq!(handle.hit_ns.load(AtomicOrdering::Relaxed), expected);
        if !ponder {
            handle.ponderhit();
            assert_eq!(handle.hit_ns.load(AtomicOrdering::Relaxed), 0);
        }
        handle.join().unwrap();
    }
}

#[test]
fn spawned_worker_observes_the_handle_hit_notification() {
    let (read_tx, read_rx) = mpsc::channel();
    let (seen_tx, seen_rx) = mpsc::channel();
    let clock = Arc::new(ManualClock::new(Duration::ZERO));
    let handle = SearchHandle::spawn(clock.clone(), true, move |_, hit, _, _| {
        receive(&read_rx, Duration::from_secs(5)).unwrap();
        seen_tx.send(hit.load(AtomicOrdering::Relaxed)).unwrap();
        Ok(crate::search::Searcher::alpha_beta())
    });
    clock.set(Duration::from_millis(42));
    handle.ponderhit();
    read_tx.send(()).unwrap();
    assert_eq!(
        receive(&seen_rx, Duration::from_secs(5)).unwrap(),
        42_000_000
    );
    handle.join().unwrap();
}

// 的中前に始まった反復は、主ワーカーが最初の時計検査点で開始判定を1回だけ当て直す。
// 既存のノード検査点へ時刻を注入し、負荷に依存せず当て直しの停止、継続、
// hard優先、詰みによる停止、的中後の開始、1回性を検査する。反復の状態は仕様で明示された境界。
#[test]
fn ponder_rechecks_pre_hit_iterations_once_and_checks_hard_first() {
    let ms = Duration::from_millis;
    let position = Position::initial();
    let nnue = test_network();
    let table = small_tt();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let stop = AtomicBool::new(false);
    let stable_boundary = 1100 * 100 / params::iteration_ratio() as u64;
    let hard_boundary = 1400 * 100 / params::iteration_ratio() as u64;
    for (t, hit, elapsed, stable, mate_early_stop, expected) in [
        (
            hard_boundary + 1,
            1000,
            1010,
            false,
            false,
            Some(StopReason::SoftLimit),
        ),
        (hard_boundary, 1000, 1010, false, false, None),
        (
            stable_boundary + 1,
            1000,
            1010,
            true,
            false,
            Some(StopReason::SoftLimit),
        ),
        (stable_boundary, 1000, 1010, true, false, None),
        (600, 1000, 1500, false, false, Some(StopReason::HardLimit)),
        (1001, 1000, 1010, true, false, None),
        (600, u64::MAX, 1010, true, false, None),
        // 記録を偽に戻した後の当て直しは、IterationRatioの範囲（150〜400）のどの値でも通る開始時刻で調べる。
        (300, u64::MAX, 1010, false, true, None),
        (600, 1000, 1010, false, true, Some(StopReason::SoftLimit)),
        (600, 1000, 1400, false, true, Some(StopReason::HardLimit)),
    ] {
        let hit_ns = AtomicU64::new(if hit == u64::MAX {
            hit
        } else {
            hit * 1_000_000
        });
        let shared = SharedSearch {
            external_stop: &stop,
            team_stop: AtomicBool::new(false),
            stop_reason: AtomicU8::new(0),
            total_nodes: AtomicU64::new(0),
            best_move_changes: AtomicU64::new(0),
            increase_depth: AtomicBool::new(true),
            node_limit: None,
            clock: &ManualClock::new(ms(elapsed)),
            hard_limit: Some(HardLimit {
                duration: ms(400),
                hit_ns: &hit_ns,
            }),
        };
        let mut butterfly_history =
            Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
        let mut capture_history = empty_capture_history();
        let correction_values = new_correction_values();
        let repetition_history = RepetitionHistory::new(&[]);
        let mut searcher = new_searcher(
            nnue.into(),
            &position,
            engine_rules(),
            SearchRepetition::R1 {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            0,
            &repetition_history,
            &shared,
            &table,
            &mut butterfly_history,
            &mut capture_history,
            &correction_values,
            &mut shared_histories.continuation_correction[0],
            &shared_histories.continuation,
            &shared_histories.pawn,
        );
        searcher.ponder_iteration = Some(PonderIteration {
            started: ms(t),
            stable,
            mate_early_stop,
            checked: false,
            budget: TimeBudget {
                deadline: false,
                soft: ms(100),
                hard: ms(400),
            },
        });
        assert_eq!(searcher.enter_node(), expected.is_none());
        assert_eq!(searcher.stop_reason, expected);
        if expected.is_none() && hit != u64::MAX {
            // 一度通った反復は、開始時の判定材料を変えても再検査しない。
            searcher.ponder_iteration.as_mut().unwrap().started = ms(900);
            searcher.nodes = STOP_CHECK_INTERVAL;
            assert!(searcher.enter_node());
        } else if hit == u64::MAX && mate_early_stop {
            // 次の完了反復が条件を満たさなければ記録を偽に戻し、その後の的中では止めない。
            searcher.ponder_iteration.as_mut().unwrap().mate_early_stop = false;
            hit_ns.store(1_000_000_000, AtomicOrdering::Relaxed);
            searcher.nodes = STOP_CHECK_INTERVAL;
            assert!(searcher.enter_node());
            assert_eq!(searcher.stop_reason, None);
        }
    }
}

/// 的中前の詰み判定では探索を止めず、的中が次の反復より前なら開始判定で停止する。
#[test]
fn ponder_mate_stop_waits_for_hit_and_stops_before_the_next_iteration() {
    let position = position(
        Color::Black,
        &[
            (fs(6, 1), Color::White, PieceKind::King),
            (fs(6, 10), Color::Black, PieceKind::Rook),
            (fs(6, 12), Color::Black, PieceKind::King),
        ],
    );
    let root_move = legal_moves(&position)
        .into_iter()
        .find(|mv| mv.from == fs(6, 10) && mv.to == fs(6, 1))
        .expect("the rook must be able to capture the last royal");
    let snapshot = SearchSnapshot::from_parts(
        position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        Vec::new(),
        vec![root_move],
    )
    .unwrap();
    let limits = SearchLimits::new(Some(2), None, None, Some(clock(1_000_000, 0, 0)))
        .expect("the test clock must be valid");
    let run = |clock: &dyn SearchClock,
               control: &crate::search::CurrentThreadSearchControl,
               progress: Option<&mut dyn FnMut(SearchProgress)>| {
        crate::search::search_on_current_thread(
            test_network(),
            &snapshot,
            &limits,
            &mut small_tt(),
            &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
            clock,
            control,
            progress,
            None,
        )
        .unwrap()
    };

    let manual = ManualClock::new(Duration::from_millis(1));
    let pre_hit = run(
        &manual,
        &crate::search::CurrentThreadSearchControl::new(true),
        None,
    );
    assert_eq!(pre_hit.lines[0].depth, 2);
    assert_eq!(pre_hit.stop_reason, StopReason::DepthCompleted);

    let control = crate::search::CurrentThreadSearchControl::new(true);
    let clock = HitAfterProgressClock {
        clock: &manual,
        completed: AtomicBool::new(false),
        hit_ns: &control.hit_ns,
    };
    let mut completed = |progress: SearchProgress| {
        assert_eq!(progress.lines[0].depth, 1);
        clock.completed.store(true, AtomicOrdering::Relaxed);
    };
    let hit_before_next_iteration = run(&clock, &control, Some(&mut completed));
    assert_eq!(hit_before_next_iteration.lines[0].depth, 1);
    assert_eq!(hit_before_next_iteration.lines[0].score, Some(MATE - 1));
    assert_eq!(hit_before_next_iteration.stop_reason, StopReason::SoftLimit);
}

// 的中前に始まった反復は、主ワーカーが最初の時計検査点で開始判定を1回だけ当て直す。
// aspirationの再探索を発生させても反復の開始時刻と安定性を変えない。
#[test]
fn ponder_aspiration_research_preserves_iteration_start_and_stability() {
    let position = quiet_midgame();
    let roots = legal_moves(&position);
    let history = repeated_root_children(&position, &roots);
    with_root_searcher(&position, &history, |searcher| {
        let started = Duration::from_millis(123);
        searcher.ponder_iteration = Some(PonderIteration {
            started,
            stable: true,
            mate_early_stop: false,
            checked: false,
            budget: TimeBudget {
                deadline: false,
                soft: Duration::from_secs(1),
                hard: Duration::from_secs(4),
            },
        });
        let previous_best = roots[0];
        searcher.root_move_stats.push((
            previous_best,
            RootMoveStats {
                effort: 1,
                averages: Some((1_000, 1_000_000)),
            },
        ));
        let before = searcher.nodes;
        let (_, score) = searcher
            .search_iteration(
                &position,
                &roots,
                5,
                &previous_lines(Some((previous_best, DRAW_SCORE)), &searcher.pv[0]),
                1,
            )
            .map(|lines| (lines[0].mv, lines[0].score))
            .unwrap();
        assert_eq!(score, DRAW_SCORE);
        assert!(searcher.nodes - before > roots.len() as u64);
        let iteration = searcher.ponder_iteration.as_ref().unwrap();
        assert_eq!(iteration.started, started);
        assert!(iteration.stable);
    });
}

// 的中前の反復は最初の時計検査点で開始判定を当て直し、完了済みの深さと主変化を保つ。
// 予測完了はhardを越えるが、的中からの実経過はわずか10 ms。
#[test]
fn ponder_long_iteration_stops_on_hit_without_spending_hard_budget() {
    let started = Duration::from_secs(200);
    let hit = Duration::from_secs(201);
    let elapsed = hit + Duration::from_millis(10);
    let base = fixed_ponder_budget();
    assert!(elapsed - hit < base.hard);
    assert!(!iteration_prediction_fits(started, hit, base, false));
    let clock = ManualClock::new(started);
    let hit_ns = AtomicU64::new(u64::MAX);
    let (completed, _) = run_fixed_ponder(1, true, &clock, &hit_ns, None, None, |_, _| false);
    assert_eq!(completed.result.depth, 1);

    let later_iteration = std::cell::Cell::new(false);
    let notified = std::cell::Cell::new(false);
    let mut poll = |_| {
        if later_iteration.get() && !notified.replace(true) {
            hit_ns.store(hit.as_nanos().try_into().unwrap(), AtomicOrdering::Relaxed);
            clock.set(elapsed);
        }
    };
    let (stopped, reason) = run_fixed_ponder(
        2,
        true,
        &clock,
        &hit_ns,
        None,
        Some(&mut poll),
        |depth, _| {
            later_iteration.set(depth == 2);
            depth == 2
        },
    );
    assert!(notified.get());
    assert_eq!(stopped.result.depth, completed.result.depth);
    assert_eq!(stopped.result.score, completed.result.score);
    assert_eq!(stopped.result.best_move, completed.result.best_move);
    assert_eq!(stopped.lines[0].pv, completed.lines[0].pv);
    assert_eq!(reason, StopReason::SoftLimit);
}

// 開始判定の当て直しによる中断では、ワーカーの完了済み反復から結果を選ぶ。
// 補助ワーカーを完了させた後で主ワーカーの検査点に的中を通知し、実際の
// チーム回収と採用処理が、当て直しで中断した反復を選ばないことを固定する。
#[test]
fn ponder_team_adopts_completed_auxiliary_result_after_main_recheck() {
    use crate::search::alphabeta::deepening::main_worker_outcome;

    for targeted_with_remaining_time in [false, true] {
        let position = Position::initial();
        let roots = legal_moves(&position);
        let nnue = test_network();
        let table = small_tt();
        let stop = AtomicBool::new(false);
        let hit_ns = AtomicU64::new(u64::MAX);
        let shared = SharedSearch {
            external_stop: &stop,
            team_stop: AtomicBool::new(false),
            stop_reason: AtomicU8::new(0),
            total_nodes: AtomicU64::new(0),
            best_move_changes: AtomicU64::new(0),
            increase_depth: AtomicBool::new(true),
            node_limit: None,
            clock: &ManualClock::new(Duration::from_secs(1)),
            hard_limit: Some(HardLimit {
                duration: Duration::from_millis(400),
                hit_ns: &hit_ns,
            }),
        };
        let completed = AtomicBool::new(false);
        let mut histories = crate::search::HistoryTables::new(worker_count(2));
        let continuation_history = &histories.continuation;
        let pawn_history = &histories.pawn;
        let worker_histories = &mut histories.workers;
        let mut outcomes = run_worker_team(worker_histories, &shared, |worker_index, history| {
            let correction_values = new_correction_values();
            let mut continuation_correction =
                super::super::correction::ContinuationCorrectionHistory::new();
            if worker_index == 1 {
                let outcome = run_auxiliary_worker(
                    nnue.into(),
                    &position,
                    engine_rules(),
                    SearchRepetition::R1 {
                        consecutive_attacking_moves: [0; 2],
                    },
                    DRAW_SCORE,
                    &roots,
                    1,
                    &RepetitionHistory::new(&[]),
                    2,
                    1,
                    &shared,
                    &table,
                    history,
                    &mut empty_capture_history(),
                    &correction_values,
                    &mut continuation_correction,
                    continuation_history,
                    pawn_history,
                );
                completed.store(true, AtomicOrdering::Release);
                return outcome;
            }
            let mut butterfly_history =
                Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
            let mut capture_history = empty_capture_history();
            let repetition_history = RepetitionHistory::new(&[]);
            let mut searcher = new_searcher(
                nnue.into(),
                &position,
                engine_rules(),
                SearchRepetition::R1 {
                    consecutive_attacking_moves: [0; 2],
                },
                DRAW_SCORE,
                0,
                &repetition_history,
                &shared,
                &table,
                &mut butterfly_history,
                &mut capture_history,
                &correction_values,
                &mut continuation_correction,
                continuation_history,
                pawn_history,
            );
            if targeted_with_remaining_time {
                // 持ち時間期では対象の探索にも当て直しを適用する。
                searcher.root_results =
                    Some(crate::search::alphabeta::root::RootResults::default());
            }
            searcher.ponder_iteration = Some(PonderIteration {
                started: Duration::from_millis(1400 * 100 / params::iteration_ratio() as u64 + 1),
                stable: false,
                mate_early_stop: false,
                checked: false,
                budget: TimeBudget {
                    deadline: false,
                    soft: Duration::from_millis(100),
                    hard: Duration::from_millis(400),
                },
            });
            crate::test_util::wait_until(
                Duration::from_secs(5),
                "auxiliary worker did not finish",
                || {
                    completed.load(AtomicOrdering::Acquire)
                        || shared.team_stop.load(AtomicOrdering::Acquire)
                },
            );
            assert!(
                completed.load(AtomicOrdering::Acquire),
                "auxiliary worker failed before completing"
            );
            hit_ns.store(1_000_000_000, AtomicOrdering::Relaxed);
            assert!(
                searcher
                    .search_iteration(
                        &position,
                        &roots,
                        1,
                        &previous_lines(None, &searcher.pv[0]),
                        1
                    )
                    .map(|lines| (lines[0].mv, lines[0].score))
                    .is_none()
            );
            assert_eq!(searcher.stop_reason, Some(StopReason::SoftLimit));
            let fallback = SearchResult {
                #[cfg(feature = "search-stats")]
                stats: crate::search::SearchStats::default(),
                best_move: roots[0],
                score: -MATE,
                depth: 0,
                nodes: 0,
            };
            main_worker_outcome(
                &searcher,
                fallback,
                vec![RootLine {
                    mv: fallback.best_move,
                    score: fallback.score,
                    pv: vec![fallback.best_move],
                }],
                777,
            )
        });
        let auxiliary = outcomes
            .iter()
            .find(|outcome| outcome.worker_index == 1)
            .expect("the team must return the auxiliary worker's completed result");
        let best_move = auxiliary.result.best_move;
        let lines = auxiliary.lines.clone();
        let expected = (
            auxiliary.result.score,
            auxiliary
                .returned_move_average
                .expect("the adopted auxiliary result must have an average"),
        );
        let outcome = summarize_worker_outcomes(
            &mut outcomes,
            &mut histories.previous_search,
            shared.nodes(),
            shared.reason(),
            shared.clock,
        );
        assert_eq!(outcome.result.depth, 2);
        assert_eq!(outcome.result.best_move, best_move);
        assert_eq!(outcome.result.score, expected.0);
        assert_eq!(outcome.lines, lines);
        assert_eq!(outcome.partial_score, None);
        assert!(roots.contains(&outcome.result.best_move));
        assert_eq!(histories.previous_search.score_and_average, Some(expected));
        assert_eq!(histories.previous_search.time_reduction, 777);
        assert_eq!(outcome.stop_reason, StopReason::SoftLimit);
    }
}

// 的中後に始める反復は開始時に通常の時間判定を行う。
// スレッド生成前の的中も通常の開始判定を通し、完了済みの反復がなければ根の先頭を返す。
#[test]
fn ponder_hit_before_worker_start_obeys_the_iteration_start_budget() {
    let snapshot = snapshot_for(&Position::initial());
    let table = small_tt();
    let stop = AtomicBool::new(false);
    let hit_ns = AtomicU64::new(0);
    let outcome = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        &snapshot.root_moves,
        NonZeroUsize::MIN,
        &snapshot.history_keys,
        &SearchLimits::new(None, None, Some(70), None).unwrap(),
        &stop,
        DEFAULT_THREADS,
        &table,
        &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        None,
        &ManualClock::new(Duration::from_secs(1)),
        &hit_ns,
        true,
    );
    assert_eq!(outcome.stop_reason, StopReason::SoftLimit);
    assert_eq!(outcome.result.depth, 0);
    assert_eq!(outcome.result.nodes, 0);
    assert_eq!(outcome.result.best_move, snapshot.root_moves[0]);
}

// 秒読み期と固定時間だけを指定した探索は、的中時の当て直しを行わず、hard limitまで続ける。
#[test]
fn byoyomi_period_skips_ponder_recheck_but_keeps_hard_limit() {
    let ms = Duration::from_millis;
    let position = Position::initial();
    let nnue = test_network();
    let table = small_tt();
    let mut shared_histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let stop = AtomicBool::new(false);
    for (clock, depth, nodes, movetime, recheck) in [
        (Some(clock(0, 0, 10_030)), None, None, None, false),
        (Some(clock(1, 0, 10_030)), None, None, None, true),
        (Some(clock(60_000, 0, 0)), None, None, None, true),
        (Some(clock(0, 0, 10_030)), Some(2), None, None, true),
        (Some(clock(0, 0, 10_030)), None, Some(100), None, true),
        (Some(clock(0, 0, 10_030)), None, None, Some(5000), true),
        (None, None, None, Some(5000), false),
        (None, Some(2), None, Some(5000), true),
        (None, None, Some(100), Some(5000), true),
    ] {
        let limits = SearchLimits::new(depth, nodes, movetime, clock).unwrap();
        let budget = time_budget(&limits).unwrap();
        for stable in [false, true] {
            for expired in [false, true] {
                let hit_ns = AtomicU64::new(100_000_000_000);
                let shared = SharedSearch {
                    external_stop: &stop,
                    team_stop: AtomicBool::new(false),
                    stop_reason: AtomicU8::new(0),
                    total_nodes: AtomicU64::new(0),
                    best_move_changes: AtomicU64::new(0),
                    increase_depth: AtomicBool::new(true),
                    node_limit: None,
                    clock: &ManualClock::new(
                        ms(100_000) + if expired { budget.hard } else { ms(1) },
                    ),
                    hard_limit: Some(HardLimit {
                        duration: budget.hard,
                        hit_ns: &hit_ns,
                    }),
                };
                let mut history =
                    Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
                let mut capture_history = empty_capture_history();
                let correction_values = new_correction_values();
                let repetition_history = RepetitionHistory::new(&[]);
                let mut searcher = new_searcher(
                    nnue.into(),
                    &position,
                    engine_rules(),
                    SearchRepetition::R1 {
                        consecutive_attacking_moves: [0; 2],
                    },
                    DRAW_SCORE,
                    0,
                    &repetition_history,
                    &shared,
                    &table,
                    &mut history,
                    &mut capture_history,
                    &correction_values,
                    &mut shared_histories.continuation_correction[0],
                    &shared_histories.continuation,
                    &shared_histories.pawn,
                );
                searcher.ponder_iteration = Some(PonderIteration {
                    started: ms(90_000),
                    stable,
                    mate_early_stop: false,
                    checked: false,
                    budget,
                });
                let expected = if expired {
                    Some(StopReason::HardLimit)
                } else if recheck {
                    Some(StopReason::SoftLimit)
                } else {
                    None
                };
                assert_eq!(searcher.check_time(), expected.is_none(), "{limits:?}");
                assert_eq!(searcher.stop_reason, expected, "{limits:?}");
            }
        }
    }
}

#[test]
fn byoyomi_ponderhit_starts_another_iteration_only_before_its_deadline() {
    use crate::search::{CurrentThreadSearchControl, HistoryTables, search_on_current_thread};

    let ms = Duration::from_millis;
    let limits = SearchLimits::new(
        None,
        None,
        None,
        Some(ClockLimits::new(0, 0, 300, None, 0).unwrap()),
    )
    .unwrap();
    let clock = ManualClock::new(Duration::ZERO);
    let control = CurrentThreadSearchControl::new(true);
    let mut depths = Vec::new();
    let mut completed = |progress: SearchProgress| {
        let depth = progress.lines[0].depth;
        depths.push(depth);
        match depth {
            1 => {
                control.ponderhit(ms(1000));
                clock.set(ms(1269));
            }
            2 => clock.set(ms(1270)),
            _ => clock.set(ms(1271)),
        }
    };
    let result = search_on_current_thread(
        test_network(),
        &snapshot_for(&bare_kings()),
        &limits,
        &mut small_tt(),
        &mut HistoryTables::new(DEFAULT_THREADS),
        &clock,
        &control,
        Some(&mut completed),
        None,
    )
    .unwrap();

    assert_eq!(depths, [1, 2]);
    assert_eq!(result.result.depth, 2);
    assert_eq!(result.stop_reason, StopReason::SoftLimit);
    assert_eq!(result.elapsed, ms(1270));
}

// 4ワーカーの秒読み探索でも完了通知を受け取り、合法な読み筋と共有表を回収できる。
#[test]
fn four_worker_byoyomi_search_and_ponderhit_return_legal_pv_at_deadline() {
    for ponder in [false, true] {
        let initial = Position::initial();
        let limits = SearchLimits::new(
            None,
            None,
            None,
            Some(ClockLimits::new(0, 0, 300, None, 0).unwrap()),
        )
        .unwrap();
        let clock = Arc::new(ManualClock::new(Duration::ZERO));
        let handle = start_search_with_clock(
            crate::search::alphabeta::Engine {
                settings: Settings::Native {
                    eval_file: String::new(),
                },
                evaluation: None,
                transposition_table: Some(small_tt()),
                hash_size_mib: 1,
                histories: Some(crate::search::HistoryTables::new(worker_count(4))),
                threads: worker_count(4),
            },
            Arc::clone(shared_test_network()),
            snapshot_for(&initial),
            limits,
            910,
            ponder,
            clock.clone(),
        );
        assert!(matches!(
            receive(handle.events(), Duration::from_secs(5)).unwrap(),
            SearchEvent::Progress { .. }
        ));
        if ponder {
            clock.set(Duration::from_millis(1000));
            handle.ponderhit();
            clock.set(Duration::from_millis(1270));
        } else {
            clock.set(Duration::from_millis(270));
        }
        let (_, result) = event_reports(drain_raw(&handle));
        assert!(matches!(
            receive(handle.events(), Duration::from_secs(1)),
            Err(mpsc::RecvError)
        ));
        let returned = handle.join().unwrap();
        assert_eq!(returned.transposition_table().unwrap().generation(), 1);
        assert_eq!(
            result.elapsed,
            Duration::from_millis(if ponder { 1270 } else { 270 })
        );
        assert!(matches!(
            result.stop_reason,
            StopReason::HardLimit | StopReason::SoftLimit
        ));
        assert_eq!(result.pv[0], result.best_move);
        assert_pv_is_legal(&initial, &result.pv);
    }
}
