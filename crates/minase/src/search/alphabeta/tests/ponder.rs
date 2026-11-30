//! 先読みを検査する。

use super::*;
use crate::search::alphabeta::root::RootMoveStats;
use crate::search::params;

/// 指定した`elapsed`呼び出しで先読みの的中時刻を記録する時計。
struct HitOnElapsedCallClock<'a> {
    elapsed: Duration,
    hit: Duration,
    calls: AtomicU64,
    hit_on_call: u64,
    hit_ns: &'a AtomicU64,
}

impl SearchClock for HitOnElapsedCallClock<'_> {
    fn elapsed(&self) -> Duration {
        let call = self.calls.fetch_add(1, AtomicOrdering::Relaxed) + 1;
        if call == self.hit_on_call {
            self.hit_ns.store(
                self.hit.as_nanos().try_into().unwrap(),
                AtomicOrdering::Relaxed,
            );
        }
        self.elapsed
    }
}

/// 4因子の積を1,257‰に固定し、直近2反復の最善手が同じなら安定と判定する係数。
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

/// 固定係数で先読みの主ワーカーを実行し、完了反復の伸縮後予算を後続反復へ渡す。
fn run_fixed_scaled_ponder(
    depth_limit: u32,
    clock: &dyn SearchClock,
    hit_ns: &AtomicU64,
    iteration_hook: impl FnMut(u32, bool) -> bool,
) -> WorkerOutcome {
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
    run_main_worker_with_iteration_hook(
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
        Some(InstabilityScaling::new(previous, threads)),
        &shared,
        &small_tt(),
        &mut Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]),
        &mut empty_capture_history(),
        &new_correction_values(),
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
        None,
        None,
        true,
        false,
        fixed_ponder_scaling_coefficients(),
        iteration_hook,
    )
}

/// 指定した先読み反復を持つ主ワーカーの探索器を、的中後の時計検査に通す。
fn with_timed_ponder_searcher(
    iteration: PonderIteration,
    hit: Duration,
    elapsed: Duration,
    test: impl FnOnce(&mut Searcher<'_>),
) {
    let position = Position::initial();
    let stop = AtomicBool::new(false);
    let hit_ns = AtomicU64::new(hit.as_nanos().try_into().unwrap());
    let clock = ManualClock::new(elapsed);
    let shared = SharedSearch {
        external_stop: &stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock: &clock,
        hard_limit: Some(HardLimit {
            duration: Duration::from_secs(10),
            hit_ns: &hit_ns,
        }),
    };
    let table = small_tt();
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let mut butterfly_history =
        Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]);
    let mut capture_history = empty_capture_history();
    let correction_values = new_correction_values();
    let repetition_history = RepetitionHistory::new(&[]);
    let mut searcher = new_searcher(
        test_network().into(),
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
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
    );
    searcher.ponder_iteration = Some(iteration);
    test(&mut searcher);
}

/// 完了反復で伸ばしたsoftは、的中後に次の反復を始める判定へ渡す。
#[test]
fn scaled_ponder_budget_reaches_the_post_hit_iteration_boundary() {
    let base = fixed_ponder_budget();
    let hit = Duration::from_secs(10);
    let elapsed = hit + Duration::from_millis(1_100);
    assert!(!should_start_next_iteration(elapsed, hit, base, false,));
    let hit_ns = AtomicU64::new(u64::MAX);
    // 深さ1の開始、進捗、境界の時計取得に続く4回目が、深さ2の開始時刻である。
    let clock = HitOnElapsedCallClock {
        elapsed,
        hit,
        calls: AtomicU64::new(0),
        hit_on_call: 4,
        hit_ns: &hit_ns,
    };

    let outcome = run_fixed_scaled_ponder(2, &clock, &hit_ns, |_depth, _stable| false);
    assert_eq!(outcome.result.depth, 2);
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
    let scaled = scaled_time_budget(base, 1_257);
    assert!(iteration_prediction_fits(started, hit, scaled, true,));
    let clock = ManualClock::new(started);
    let hit_ns = AtomicU64::new(u64::MAX);
    let checked = std::cell::Cell::new(false);
    let outcome = run_fixed_scaled_ponder(3, &clock, &hit_ns, |depth, stable| {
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

/// 最新の完了反復が詰み条件を外れた場合は記録を解除し、その後の的中では停止しない。
#[test]
fn completed_ponder_iteration_clears_mate_stop_before_hit() {
    let mut mate_early_stop_on_hit = false;
    assert!(update_ponder_mate_early_stop(
        &mut mate_early_stop_on_hit,
        true,
        MATE - 1,
        MATE - 1
    ));
    assert!(!update_ponder_mate_early_stop(
        &mut mate_early_stop_on_hit,
        true,
        DRAW_SCORE,
        DRAW_SCORE
    ));

    let hit = Duration::from_secs(1);
    let iteration = PonderIteration {
        started: hit,
        stable: false,
        mate_early_stop: mate_early_stop_on_hit,
        checked: false,
        budget: TimeBudget {
            deadline: false,
            soft: Duration::from_secs(1),
            hard: Duration::from_secs(10),
        },
    };
    with_timed_ponder_searcher(iteration, hit, hit + Duration::from_millis(1), |searcher| {
        assert!(searcher.check_time());
        assert_eq!(searcher.stop_reason, None);
    });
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

/// ワーカー数の不一致で履歴表を作り直しても、開始した先読みの印を新しい表に立てる。
#[test]
fn ponder_sets_mark_after_worker_count_rebuild() {
    let position = bare_kings();
    let root_moves = legal_moves(&position);
    let threads = worker_count(2);
    let mut histories = crate::search::HistoryTables::new(worker_count(1));
    assert!(!histories.previous_search.ponder_search_started);

    let _ = run_search_team(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::R1 {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &root_moves,
        NonZeroUsize::MIN,
        &[search_key(&position)],
        &SearchLimits::new(Some(1), None, Some(1_000), None).unwrap(),
        &AtomicBool::new(false),
        threads,
        &small_tt(),
        &mut histories,
        None,
        &ManualClock::new(Duration::ZERO),
        &AtomicU64::new(u64::MAX),
        true,
    );

    assert_eq!(histories.workers.len(), threads.get());
    assert!(histories.previous_search.ponder_search_started);
}

// 的中時刻はスレッド生成前から共有し、最初の通知だけを記録する。
// 生成前の的中は共有起点を持つハンドルをスレッドなしで構成して厳密に検査する。
#[test]
fn ponderhit_records_only_the_first_notification_even_before_worker_start() {
    let (_sender, events) = mpsc::channel();
    let clock = Arc::new(ManualClock::new(Duration::from_millis(300)));
    let handle = SearchHandle {
        events,
        clock: clock.clone(),
        hit_ns: Arc::new(AtomicU64::new(u64::MAX)),
        stop: Arc::new(AtomicBool::new(false)),
        thread: None,
    };
    handle.ponderhit();
    let first = handle.hit_ns.load(AtomicOrdering::Relaxed);
    assert_eq!(first, 300_000_000);
    clock.set(Duration::from_millis(600));
    handle.ponderhit();
    assert_eq!(handle.hit_ns.load(AtomicOrdering::Relaxed), first);
    // 通常探索への通知は時間予算の起点を動かさない。
    let handle = start(
        snapshot_for(&Position::initial()),
        depth_limits(1),
        701,
        DEFAULT_THREADS,
        small_tt(),
    );
    handle.ponderhit();
    let first = handle.hit_ns.load(AtomicOrdering::Relaxed);
    assert_eq!(first, 0);
    let (_, result) = event_reports(drain_raw(&handle));
    assert_eq!(result.stop_reason, StopReason::DepthCompleted);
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
    let root_moves = [root_move];
    let history_keys = [search_key(&position)];
    let limits = SearchLimits::new(Some(2), None, None, Some(clock(1_000_000, 0, 0)))
        .expect("the test clock must be valid");
    let run = |clock: &dyn SearchClock, hit_ns: &AtomicU64| {
        run_search_team(
            test_network().into(),
            &position,
            engine_rules(),
            SearchRepetition::R1 {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            &root_moves,
            NonZeroUsize::MIN,
            &history_keys,
            &limits,
            &AtomicBool::new(false),
            DEFAULT_THREADS,
            &small_tt(),
            &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
            None,
            clock,
            hit_ns,
            true,
        )
    };

    let pre_hit = run(
        &ManualClock::new(Duration::from_millis(1)),
        &AtomicU64::new(u64::MAX),
    );
    assert_eq!(pre_hit.result.depth, 2);
    assert_eq!(pre_hit.stop_reason, StopReason::DepthCompleted);

    let hit_ns = AtomicU64::new(u64::MAX);
    // 深さ1の開始と進捗が1、2回目であり、3回目の境界時刻の取得後に的中する。
    let clock = HitOnElapsedCallClock {
        elapsed: Duration::from_millis(1),
        hit: Duration::from_millis(1),
        calls: AtomicU64::new(0),
        hit_on_call: 3,
        hit_ns: &hit_ns,
    };
    let hit_before_next_iteration = run(&clock, &hit_ns);
    assert_eq!(hit_before_next_iteration.result.depth, 1);
    assert_eq!(hit_before_next_iteration.result.score, MATE - 1);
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

// 的中前の反復は最初の時計検査点で開始判定を当て直し、完了済みの深さを保つ。
// 的中1000 msとhard 300 msに対し、反復の予測完了が1300 msを超える開始時刻を使う。
#[test]
fn ponder_long_iteration_stops_on_hit_without_spending_hard_budget() {
    let started_ms = 1300 * 100 / params::iteration_ratio() as u64 + 1;
    for threads in [1, 2] {
        let clock = Arc::new(ManualClock::new(Duration::from_millis(started_ms)));
        let hit_ns = Arc::new(AtomicU64::new(u64::MAX));
        let stop = AtomicBool::new(false);
        let shared = SharedSearch {
            external_stop: &stop,
            team_stop: AtomicBool::new(false),
            stop_reason: AtomicU8::new(0),
            total_nodes: AtomicU64::new(0),
            best_move_changes: AtomicU64::new(0),
            increase_depth: AtomicBool::new(true),
            node_limit: None,
            clock: clock.as_ref(),
            hard_limit: Some(HardLimit {
                duration: Duration::from_millis(300),
                hit_ns: &hit_ns,
            }),
        };
        let position = Position::initial();
        let roots = legal_moves(&position);
        let table = small_tt();
        let completed_depth = AtomicU64::new(0);
        let mut histories = crate::search::HistoryTables::new(worker_count(threads));
        let continuation_history = &histories.continuation;
        let pawn_history = &histories.pawn;
        let outcomes = run_worker_team(&mut histories.workers, &shared, |worker_index, history| {
            let mut captures = empty_capture_history();
            let correction_values = new_correction_values();
            let mut continuation_correction =
                super::super::correction::ContinuationCorrectionHistory::new();
            let completed = run_auxiliary_worker(
                test_network().into(),
                &position,
                engine_rules(),
                SearchRepetition::R1 {
                    consecutive_attacking_moves: [0; 2],
                },
                DRAW_SCORE,
                &roots,
                1,
                &RepetitionHistory::new(&[]),
                1,
                worker_index.max(1),
                &shared,
                &table,
                history,
                &mut captures,
                &correction_values,
                &mut continuation_correction,
                continuation_history,
                pawn_history,
            );
            if worker_index != 0 {
                return completed;
            }
            assert_eq!(completed.result.depth, 1);
            completed_depth.store(u64::from(completed.result.depth), AtomicOrdering::Relaxed);
            let repetition_history = RepetitionHistory::new(&[]);
            let mut searcher = new_searcher(
                test_network().into(),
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
                history,
                &mut captures,
                &correction_values,
                &mut continuation_correction,
                continuation_history,
                pawn_history,
            );
            searcher.ponder_iteration = Some(PonderIteration {
                started: clock.elapsed(),
                stable: false,
                mate_early_stop: false,
                checked: false,
                budget: TimeBudget {
                    deadline: false,
                    soft: Duration::from_millis(300),
                    hard: Duration::from_millis(300),
                },
            });
            clock.set(Duration::from_millis(1000));
            let (_sender, events) = mpsc::channel();
            let notification = SearchHandle {
                events,
                clock: clock.clone(),
                hit_ns: Arc::clone(&hit_ns),
                stop: Arc::new(AtomicBool::new(false)),
                thread: None,
            };
            notification.ponderhit();
            clock.set(Duration::from_millis(1010));
            // 的中後も次の検査点までは続け、その検査点でhardを使い切らず止める。
            searcher.nodes = STOP_CHECK_INTERVAL - 1;
            assert!(searcher.enter_node());
            assert!(!searcher.enter_node());
            assert_eq!(searcher.stop_reason, Some(StopReason::SoftLimit));
            let average = completed
                .returned_move_average
                .expect("the completed depth must have an average");
            searcher.root_move_stats.push((
                completed.result.best_move,
                RootMoveStats {
                    effort: 1,
                    averages: Some((average, 0)),
                },
            ));
            crate::search::alphabeta::deepening::main_worker_outcome(
                &searcher,
                completed.result,
                completed.lines,
                1000,
            )
        });
        assert_eq!(shared.reason(), StopReason::SoftLimit);
        assert!(
            u64::from(select_worker_outcome(&outcomes).result.depth)
                >= completed_depth.load(AtomicOrdering::Relaxed)
        );
    }
}

// 開始判定の当て直しによる中断では、ワーカーの完了済み反復から結果を選ぶ。
// 補助ワーカーを完了させた後で主ワーカーの検査点に的中を通知し、実際の
// チーム回収と採用処理が、当て直しで中断した反復を選ばないことを固定する。
#[test]
fn ponder_team_adopts_completed_auxiliary_result_after_main_recheck() {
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
        let completed = std::sync::Barrier::new(2);
        let mut histories = crate::search::HistoryTables::new(worker_count(2));
        let continuation_history = &histories.continuation;
        let pawn_history = &histories.pawn;
        let outcomes = run_worker_team(&mut histories.workers, &shared, |worker_index, history| {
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
                completed.wait();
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
            completed.wait();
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
            WorkerOutcome {
                partial_score: None,
                returned_move_average: None,
                time_reduction: Some(777),
                search_again_counter: 0,
                worker_index: 0,
                result: SearchResult {
                    #[cfg(feature = "search-stats")]
                    stats: crate::search::SearchStats::default(),
                    best_move: roots[0],
                    score: 0,
                    depth: 0,
                    nodes: 0,
                },
                lines: vec![RootLine {
                    mv: roots[0],
                    score: 0,
                    pv: vec![roots[0]],
                }],
                nodes: searcher.nodes,
            }
        });
        let main = outcomes
            .iter()
            .find(|outcome| outcome.worker_index == 0)
            .unwrap();
        let adopted = select_worker_outcome(&outcomes);
        assert_eq!(adopted.worker_index, 1);
        assert_eq!(adopted.result.depth, 2);
        assert!(roots.contains(&adopted.result.best_move));
        let expected = (
            adopted.result.score,
            adopted
                .returned_move_average
                .expect("the adopted auxiliary result must have an average"),
        );
        record_previous_search(&mut histories, adopted, main);
        assert_eq!(histories.previous_search.score_and_average, Some(expected));
        assert_eq!(histories.previous_search.time_reduction, 777);
        assert_eq!(shared.reason(), StopReason::SoftLimit);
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

// 4ワーカーの秒読み探索でも最善手と予想手は合法であり、時間は先読み的中から測る。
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
                histories: crate::search::HistoryTables::new(worker_count(4)),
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
            handle
                .events()
                .recv_timeout(Duration::from_secs(5))
                .unwrap(),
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
        handle.join().unwrap();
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
