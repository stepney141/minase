//! 時間管理を検査する。

use super::*;

/// 進捗通知後の反復境界では、的中時刻を読んだ後の新しい時刻で継続を判定する。
#[test]
fn iteration_boundary_rereads_the_clock_after_progress() {
    let position = bare_kings();
    let root_moves = legal_moves(&position);
    let budget = TimeBudget {
        deadline: false,
        soft: Duration::from_millis(500),
        hard: Duration::from_secs(5),
    };
    let clock = ManualClock::new(Duration::from_millis(100));
    let hit_ns = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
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
            duration: budget.hard,
            hit_ns: &hit_ns,
        }),
    };
    let mut progress = Vec::new();
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let outcome = run_main_worker(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &root_moves,
        1,
        &RepetitionHistory::new(&[search_key(&position)]),
        2,
        Some(budget),
        None,
        &shared,
        &small_tt(),
        &mut Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]),
        &mut empty_capture_history(),
        &new_correction_values(),
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
        Some(&mut |event| {
            progress.push(event);
            clock.set(Duration::from_millis(600));
        }),
        None,
        false,
        false,
    );

    assert_eq!(outcome.result.depth, 1);
    assert_eq!(shared.reason(), StopReason::SoftLimit);
    assert!(matches!(
        progress.as_slice(),
        [crate::search::SearchProgress { elapsed, .. }] if *elapsed == Duration::from_millis(100)
    ));
}

/// increaseDepthは進捗通知の時刻ではなく、同じ反復境界で読み直した時刻を使う。
#[test]
fn increase_depth_uses_the_refreshed_iteration_boundary_time() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let budget = TimeBudget {
        deadline: false,
        soft: Duration::from_secs(400),
        hard: Duration::from_secs(500),
    };
    // 根の候補が1手なので500 msの上限が働く。進捗通知を挟んでその半分をまたぐ。
    let boundary = Duration::from_millis(500) / 2;
    let before = boundary - Duration::from_nanos(1);
    let after = boundary + Duration::from_nanos(1);
    let clock = ManualClock::new(before);
    let hit_ns = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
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
            duration: budget.hard,
            hit_ns: &hit_ns,
        }),
    };
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let history = repeated_root_children(&position, &root_moves);
    let table = small_tt();
    let mut progress = Vec::new();
    let outcome = run_main_worker(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &root_moves,
        1,
        &RepetitionHistory::new(&history),
        2,
        Some(budget),
        Some(InstabilityScaling::new(
            PreviousSearch::default(),
            DEFAULT_THREADS,
        )),
        &shared,
        &table,
        &mut Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]),
        &mut empty_capture_history(),
        &new_correction_values(),
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
        Some(&mut |event| {
            progress.push((event.lines[0].depth, event.elapsed));
            clock.set(after);
        }),
        None,
        false,
        false,
    );

    assert_eq!(outcome.result.depth, 2);
    assert!(!shared.increase_depth.load(AtomicOrdering::Relaxed));
    assert_eq!(progress, [(1, before), (2, after)]);
    let searched_depth = table
        .probe(search_key(&position), 0)
        .unwrap()
        .value
        .unwrap()
        .depth;
    assert!(u32::from(searched_depth) < outcome.result.depth);
}

/// 時計予算の内側でも、完了反復が詰みの条件を満たせばその境界で停止する。
#[test]
fn mate_early_stop_stops_a_timed_search_inside_the_budget() {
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
    let limits = SearchLimits::new(Some(2), None, None, Some(clock(1_000_000, 0, 0)))
        .expect("the test clock must be valid");
    let budget = time_budget(&limits).expect("the timed search must have a budget");
    assert!(Duration::ZERO < budget.soft);

    let outcome = run_search_team(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &[root_move],
        NonZeroUsize::MIN,
        &[search_key(&position)],
        &limits,
        &AtomicBool::new(false),
        DEFAULT_THREADS,
        &small_tt(),
        &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        None,
        &ManualClock::new(Duration::ZERO),
        &AtomicU64::new(0),
        false,
    );

    assert_eq!(outcome.result.depth, 1);
    assert_eq!(outcome.result.score, MATE - 1);
    assert_eq!(outcome.stop_reason, StopReason::SoftLimit);
}

/// 前の評価値と現在値の差はi32を超えてもよく、因子は上下限に収まる。
#[test]
fn falling_eval_factor_stays_bounded_at_signed_extremes() {
    let coefficients = FallingEvalCoefficients {
        base: 1000,
        previous: 200,
        iteration: 100,
    };
    let factor =
        |previous, current| falling_eval_factor(Some(previous), 0, current, 100, coefficients);
    let low = factor(-100_000, 100_000);
    let high = factor(100_000, -100_000);
    let neutral = factor(0, 0);
    assert!(0 < low && low < neutral && neutral < high);
    assert_eq!(factor(i32::MIN, i32::MAX), low);
    assert_eq!(factor(i32::MAX, i32::MIN), high);
    assert_eq!(
        falling_eval_factor(None, i32::MIN, i32::MAX, 1, coefficients),
        high
    );
}

#[test]
fn best_move_stability_uses_previous_search_reduction() {
    let mv = legal_moves(&bare_kings())[0];
    let coefficients = TimeReductionCoefficients {
        intercept: 1000,
        slope: 100,
        scale: 2000,
    };
    let run = |bests: &[Move], time_reduction| {
        let mut scaling = InstabilityScaling::new(
            PreviousSearch {
                time_reduction,
                ..PreviousSearch::default()
            },
            worker_count(1),
        );
        assert_eq!(scaling.time_reduction, 1000);
        let factor = scaling.update_best_move_stability(bests, coefficients);
        (factor, scaling.time_reduction)
    };
    let check = |bests: &[Move]| {
        let (shorter, current_with_shorter) = run(bests, 700);
        let (longer, current_with_longer) = run(bests, 1300);
        assert_eq!(current_with_shorter, current_with_longer, "bests={bests:?}");
        assert!(shorter < longer, "bests={bests:?}: {shorter} < {longer}");
        current_with_shorter
    };
    check(&[mv]);
    assert_ne!(
        check(&[mv, mv]),
        1000,
        "the completed iterations must update the current reduction"
    );
}

/// 最善手が同じ末尾の長さから1を引き、直前の反復で変わった場合は0へ戻す。
#[test]
fn best_move_stability_distance_counts_the_equal_suffix() {
    let moves = legal_moves(&Position::initial());
    let [a, b] = [moves[0], moves[1]];
    assert_eq!(best_move_stability_distance(&[a]), 0);
    assert_eq!(best_move_stability_distance(&[a, b, b, b]), 2);
    assert_eq!(best_move_stability_distance(&[a, a, b]), 0);
}

/// 全ノード数が0でも計算でき、最善手のノード数に応じる。
#[test]
fn best_move_effort_ratio_handles_zero_total() {
    assert_eq!(best_move_effort_ratio(0, 0), best_move_effort_ratio(0, 1));
    assert_eq!(best_move_effort_ratio(1, 0), best_move_effort_ratio(1, 1));
    assert!(best_move_effort_ratio(0, 1) < best_move_effort_ratio(1, 1));
}

/// 時間因子の積は基礎softから求め、積があふれた後もu128の時間としてhardまで保持する。
#[test]
fn scaled_soft_time_handles_multiple_and_saturating_factors() {
    assert_eq!(
        scaled_soft_millis(Duration::from_millis(2000), &[1500, 800], 2),
        2400
    );

    let maximum = u128::from(u64::MAX);
    let saturated = scaled_soft_millis(Duration::from_millis(u64::MAX), &[maximum, maximum, 2], 2);
    assert_eq!(saturated, u128::MAX / 1_000_000_000);
    assert!(saturated > u128::from(u64::MAX));

    let base = TimeBudget {
        soft: Duration::from_millis(u64::MAX),
        hard: Duration::from_millis(u64::MAX),
        deadline: false,
    };
    let scaled = scaled_time_budget(base, saturated);
    assert_eq!(scaled.soft, base.hard);
    assert_eq!(scaled.hard, base.hard);
    assert_eq!(scaled.deadline, base.deadline);
}

/// 先読み後の基礎softは25%増しをミリ秒単位で床方向へ丸め、hardを超えない。
#[test]
fn ponder_bonus_adds_one_quarter_with_floor_and_hard_cap() {
    let base = TimeBudget {
        soft: Duration::from_millis(100),
        hard: Duration::from_millis(200),
        deadline: false,
    };
    assert_eq!(
        ponder_bonus_time_budget(base),
        TimeBudget {
            soft: Duration::from_millis(125),
            ..base
        }
    );

    let uncapped = TimeBudget {
        soft: Duration::from_millis(11),
        hard: Duration::from_millis(20),
        deadline: false,
    };
    assert_eq!(
        ponder_bonus_time_budget(uncapped),
        TimeBudget {
            soft: Duration::from_millis(13),
            ..uncapped
        }
    );

    let capped = TimeBudget {
        soft: Duration::from_millis(80),
        hard: Duration::from_millis(90),
        deadline: false,
    };
    assert_eq!(
        ponder_bonus_time_budget(capped),
        TimeBudget {
            soft: capped.hard,
            ..capped
        }
    );
}

/// increaseDepthは的中後の経過時間をhardで抑える前の時間と比べ、50%ちょうどを含む。
#[test]
fn increase_depth_uses_half_of_unclamped_scaled_time_without_rounding() {
    let hit = Duration::from_secs(1);
    assert!(should_increase_depth(
        Duration::from_millis(1500),
        Some(hit),
        1000
    ));
    assert!(!should_increase_depth(
        Duration::from_millis(1500) + Duration::from_nanos(1),
        Some(hit),
        1000
    ));
    assert!(should_increase_depth(Duration::from_secs(100), None, 1));

    let hard_capped = scaled_time_budget(
        TimeBudget {
            soft: Duration::from_millis(100),
            hard: Duration::from_millis(400),
            deadline: false,
        },
        1000,
    );
    assert_eq!(hard_capped.soft, Duration::from_millis(400));
    assert!(Duration::from_millis(450) > hard_capped.soft);
    assert!(should_increase_depth(
        Duration::from_millis(450),
        Some(Duration::ZERO),
        1000
    ));
}

/// 根の候補が1手なら因子の積を求めた後の時間を500 msで抑え、2手以上と500 ms未満は変えない。
#[test]
fn single_root_move_caps_scaled_soft_time_after_factor_product() {
    assert_eq!(
        scaled_soft_millis(Duration::from_millis(2000), &[1500], 1),
        500
    );
    assert_eq!(
        scaled_soft_millis(Duration::from_millis(2000), &[1500], 2),
        3000
    );
    assert_eq!(
        scaled_soft_millis(Duration::from_millis(250), &[1500], 1),
        375
    );

    let maximum = u128::from(u64::MAX);
    assert_eq!(
        scaled_soft_millis(Duration::from_millis(u64::MAX), &[maximum, maximum, 2], 1),
        500
    );
}

/// 評価値の下落の因子の環状配列は前の探索の評価値で始まり、4反復後に最初の完了値を再び参照する。
#[test]
fn falling_eval_ring_uses_previous_score_then_the_value_from_four_iterations_ago() {
    let coefficients = FallingEvalCoefficients {
        base: 1000,
        previous: 0,
        iteration: 100,
    };
    let trace = |previous_score, values: [i32; 6]| {
        let mut scaling = InstabilityScaling::new(
            PreviousSearch {
                score_and_average: Some((previous_score, 0)),
                ..PreviousSearch::default()
            },
            worker_count(1),
        );
        values.map(|value| scaling.update_falling_eval(value, 100, coefficients))
    };
    let scores = [10, 20, 30, 40, 50, 60];
    let baseline = trace(40, scores);
    let different_previous = trace(140, scores);
    for (baseline, different) in baseline[..4].iter().zip(&different_previous[..4]) {
        assert!(baseline < different);
    }
    assert_eq!(baseline[4..], different_previous[4..]);

    let mut different_first = scores;
    different_first[0] += 100;
    let different_first = trace(40, different_first);
    assert_eq!(baseline[1..4], different_first[1..4]);
    assert!(baseline[4] < different_first[4]);
    assert_eq!(baseline[5], different_first[5]);

    let mut missing = InstabilityScaling::new(PreviousSearch::default(), worker_count(1));
    assert_eq!(
        missing.update_falling_eval(9, 100, coefficients),
        falling_eval_factor(None, 0, 9, 100, coefficients)
    );
}

// 固定時間だけを指定した探索は、的中時刻と最善手の安定性によらず、指定時間を締切にする。
#[test]
fn movetime_budget_uses_only_the_deadline() {
    let ms = Duration::from_millis;
    for movetime in [1, 30, 1000, 60_000, u64::MAX] {
        let budget = time_budget(&movetime_limits(movetime)).unwrap();
        let deadline = ms(movetime);
        assert_eq!(budget.soft, deadline);
        assert_eq!(budget.hard, deadline);
        assert!(budget.deadline);
    }
}

#[test]
fn deadline_gate_is_strict_regardless_of_ponder_hit_or_stability() {
    let deadline = Duration::from_secs(1);
    let budget = TimeBudget {
        soft: deadline,
        hard: deadline,
        deadline: true,
    };
    let one_ns = Duration::from_nanos(1);
    for hit in [Duration::ZERO, Duration::from_secs(10)] {
        for stable in [false, true] {
            for (elapsed, expected) in [
                (deadline - one_ns, true),
                (deadline, false),
                (deadline + one_ns, false),
            ] {
                assert_eq!(
                    should_start_next_iteration(hit + elapsed, hit, budget, stable),
                    expected
                );
            }
        }
    }
}

// 時計だけの探索では最初の完了反復後に時間伸縮の因子を適用する。
// 同じ基礎予算でもmovetimeを併用すれば因子を使わず、基礎softで止まる。
#[cfg(feature = "tuning")]
pub(super) fn instability_scaling_starts_an_iteration_that_the_base_soft_rejects() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let history_keys = [search_key(&position)];
    let clock_limits = clock(100_000, 0, 0);
    let scaled_limits = SearchLimits::new(Some(2), None, None, Some(clock_limits)).unwrap();
    let base = time_budget(&scaled_limits).unwrap();
    let coefficients = TimeReductionCoefficients::current();
    let reduction = time_reduction(0, coefficients);
    let stability = best_move_stability_factor(850, reduction, coefficients.scale);
    let instability = best_move_instability_factor(
        0,
        DEFAULT_THREADS.get(),
        TimeInstabilityCoefficients::current(),
    );
    let effort = best_move_effort_factor(1, 1, TimeEffortCoefficients::current());
    let scaled = scaled_time_budget(
        base,
        scaled_soft_millis(
            base.soft,
            &[1728, stability as u128, instability, effort as u128],
            root_moves.len(),
        ),
    );
    assert!(scaled.soft > base.soft);
    assert!(iteration_prediction_fits(
        base.soft,
        Duration::ZERO,
        base,
        false
    ));

    let fixed_ms = u64::try_from(base.hard.as_millis()).unwrap();
    let excluded_limits =
        SearchLimits::new(Some(2), None, Some(fixed_ms), Some(clock_limits)).unwrap();
    assert_eq!(time_budget(&excluded_limits), Some(base));

    let run = |limits: &SearchLimits| {
        let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
        run_search_team(
            test_network().into(),
            &position,
            engine_rules(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            &root_moves,
            NonZeroUsize::MIN,
            &history_keys,
            limits,
            &AtomicBool::new(false),
            DEFAULT_THREADS,
            &small_tt(),
            &mut histories,
            None,
            &ManualClock::new(base.soft),
            &AtomicU64::new(0),
            false,
        )
    };
    let scaled_outcome = run(&scaled_limits);
    assert_eq!(scaled_outcome.result.depth, 2);
    assert_eq!(scaled_outcome.stop_reason, StopReason::DepthCompleted);

    let excluded_outcome = run(&excluded_limits);
    assert_eq!(excluded_outcome.result.depth, 1);
    assert_eq!(excluded_outcome.stop_reason, StopReason::SoftLimit);
}

// 最初の反復の時間伸縮には、前の探索が残した短縮率を使う。
#[test]
fn effective_time_budget_carries_previous_time_reduction() {
    use crate::search::alphabeta::time::effective_time_budget;

    let limits = SearchLimits::new(None, None, None, Some(clock(20_000, 0, 0))).unwrap();
    for rate in [850, 1000] {
        let previous = PreviousSearch {
            time_reduction: rate,
            ..PreviousSearch::default()
        };
        let (budget, scaling) = effective_time_budget(&limits, previous, false, DEFAULT_THREADS);
        assert_eq!(budget, time_budget(&limits));
        assert_eq!(scaling.unwrap().previous_time_reduction, rate);
    }
}

#[test]
fn effective_time_budget_checks_ponder_bonus_eligibility() {
    use crate::search::alphabeta::time::effective_time_budget;
    let limits = |remaining, byoyomi, movetime, depth| {
        SearchLimits::new(depth, None, movetime, Some(clock(remaining, 0, byoyomi))).unwrap()
    };
    let zero_byoyomi = limits(20_000, 0, None, None);
    let cases = [
        (zero_byoyomi, false, false, true, false),
        (zero_byoyomi, true, false, true, true),
        (zero_byoyomi, true, true, true, false),
        (limits(20_000, 0, None, Some(2)), true, false, true, true),
        (limits(20_000, 1_000, None, None), true, false, false, false),
        (limits(0, 1_000, None, None), true, false, false, false),
        (
            limits(20_000, 0, Some(1_000), None),
            true,
            false,
            false,
            false,
        ),
        (movetime_limits(1_000), true, false, false, false),
        (depth_limits(1), true, false, false, false),
        (nodes_limits(1), true, false, false, false),
        (infinite_limits(), true, false, false, false),
    ];
    for (limits, marked, ponder, scales, adds_bonus) in cases {
        let previous = PreviousSearch {
            ponder_search_started: marked,
            ..PreviousSearch::default()
        };
        let (effective, scaling) =
            effective_time_budget(&limits, previous, ponder, DEFAULT_THREADS);
        let base = time_budget(&limits);
        if adds_bonus {
            let base = base.expect("eligible clock has a base budget");
            let effective = effective.expect("eligible search has an effective budget");
            assert!(
                effective.soft > base.soft,
                "{limits:?}, marked={marked}, ponder={ponder}: soft must increase"
            );
            assert_eq!(
                (effective.hard, effective.deadline),
                (base.hard, base.deadline),
                "{limits:?}, marked={marked}, ponder={ponder}: only soft may change"
            );
        } else {
            assert_eq!(
                effective, base,
                "{limits:?}, marked={marked}, ponder={ponder}"
            );
        }
        assert_eq!(
            scaling.is_some(),
            scales,
            "{limits:?}, marked={marked}, ponder={ponder}"
        );
    }
}
#[test]
fn ponder_then_normal_search_uses_the_carried_bonus() {
    use crate::search::alphabeta::team::run_search_on_current_thread;
    use crate::search::{CurrentThreadSearchControl, HistoryTables};

    let position = bare_kings();
    let mut snapshot = snapshot_for(&position);
    snapshot.root_moves.truncate(2);
    let mut table = small_tt();
    let mut histories = HistoryTables::new(DEFAULT_THREADS);
    // 最初の反復には、捕獲のない同点の2手を1ノードずつ与える。
    let seed_static_evaluations = |table: &TranspositionTable| {
        assert!(table.store_static_eval(search_key(&position), 0, false));
        for &mv in snapshot.root_moves() {
            let mut child = position.clone();
            child.make_move_unchecked(mv, snapshot.rules());
            assert!(table.store_static_eval(search_key(&child), 0, false));
        }
    };
    zero_correction_histories(&mut histories);
    seed_static_evaluations(&table);
    let ponder = run_search_on_current_thread(
        test_network().into(),
        &snapshot,
        &depth_limits(1),
        &table,
        &mut histories,
        &ManualClock::new(Duration::ZERO),
        &CurrentThreadSearchControl::new(true),
        None,
        None,
    )
    .unwrap();
    assert_eq!((ponder.result.depth, ponder.result.score), (1, 0));
    assert!(histories.previous_search.ponder_search_started);

    table.clear();
    seed_static_evaluations(&table);
    let limits = SearchLimits::new(Some(2), None, None, Some(clock(200_000, 0, 0))).unwrap();
    let base = time_budget(&limits).unwrap();
    let coefficients = TimeReductionCoefficients::current();
    let reduction = time_reduction(0, coefficients);
    let factors = [
        falling_eval_factor(
            Some(0),
            0,
            0,
            crate::eval::piece_values::pawn_value(),
            FallingEvalCoefficients::current(),
        ) as u128,
        best_move_stability_factor(1000, reduction, coefficients.scale) as u128,
        best_move_instability_factor(0, 1, TimeInstabilityCoefficients::current()),
        best_move_effort_factor(1, 2, TimeEffortCoefficients::current()) as u128,
    ];
    let unbonused = scaled_time_budget(base, scaled_soft_millis(base.soft, &factors, 2));
    // 無加算のsoftちょうどでは反復は止まるが、25%増しなら次の反復を開始できる。
    assert!(iteration_prediction_fits(
        unbonused.soft,
        Duration::ZERO,
        base,
        false
    ));
    let normal = run_search_on_current_thread(
        test_network().into(),
        &snapshot,
        &limits,
        &table,
        &mut histories,
        &ManualClock::new(unbonused.soft),
        &CurrentThreadSearchControl::new(false),
        None,
        None,
    )
    .unwrap();
    assert_eq!(normal.result.depth, 2);
}
// 締切に達する前は継続し、通知直後に締切と同じになったら次の反復を始めない。
#[test]
fn deadline_worker_does_not_begin_an_iteration_past_its_budget() {
    use crate::search::alphabeta::team::run_search_on_current_thread;
    use crate::search::{CurrentThreadSearchControl, HistoryTables};
    let position = bare_kings();
    let snapshot = snapshot_for(&position);
    let clock = ManualClock::new(Duration::from_millis(99));
    let mut depths = Vec::new();
    let outcome = run_search_on_current_thread(
        test_network().into(),
        &snapshot,
        &movetime_limits(100),
        &small_tt(),
        &mut HistoryTables::new(DEFAULT_THREADS),
        &clock,
        &CurrentThreadSearchControl::new(false),
        Some(&mut |progress| {
            let depth = progress.lines[0].depth;
            depths.push(depth);
            if depth == 2 {
                clock.set(Duration::from_millis(100));
            }
        }),
        None,
    )
    .unwrap();
    assert_eq!(depths, [1, 2]);
    assert_eq!(outcome.result.depth, 2);
    assert_eq!(outcome.stop_reason, StopReason::SoftLimit);
}

// 共有ノード数に補助ワーカー相当の値があっても、最善手の占有率は主ワーカー自身の
// 根の手ごとの記録と全ノード数から求める。
#[cfg(feature = "tuning")]
pub(super) fn best_move_effort_scaling_ignores_shared_auxiliary_nodes() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let history_keys = repeated_root_children(&position, &root_moves);
    let budget = TimeBudget {
        soft: Duration::from_millis(500),
        hard: Duration::from_millis(10_000),
        deadline: false,
    };
    let previous = PreviousSearch {
        score_and_average: Some((DRAW_SCORE, DRAW_SCORE)),
        time_reduction: 1032,
        ponder_search_started: false,
    };
    let workers = worker_count(2);
    let mut scaling = InstabilityScaling::new(previous, workers);
    let factors = [
        scaling.update_falling_eval(
            DRAW_SCORE,
            crate::eval::piece_values::pawn_value(),
            FallingEvalCoefficients::current(),
        ) as u128,
        scaling.update_best_move_stability(&root_moves, TimeReductionCoefficients::current())
            as u128,
        scaling.update_best_move_instability(0, TimeInstabilityCoefficients::current()),
        best_move_effort_factor(1, 1, TimeEffortCoefficients::current()) as u128,
    ];
    let elapsed = scaled_time_budget(budget, scaled_soft_millis(budget.soft, &factors, 1)).soft;
    assert!(elapsed < budget.soft);
    let run = |auxiliary_nodes| {
        let shared = SharedSearch {
            external_stop: &AtomicBool::new(false),
            team_stop: AtomicBool::new(false),
            stop_reason: AtomicU8::new(0),
            total_nodes: AtomicU64::new(auxiliary_nodes),
            best_move_changes: AtomicU64::new(0),
            increase_depth: AtomicBool::new(true),
            node_limit: None,
            clock: &ManualClock::new(elapsed),
            hard_limit: Some(HardLimit {
                duration: budget.hard,
                hit_ns: &AtomicU64::new(0),
            }),
        };
        let scaling = InstabilityScaling::new(previous, workers);
        let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);

        let outcome = run_main_worker(
            test_network().into(),
            &position,
            engine_rules(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            &root_moves,
            1,
            &RepetitionHistory::new(&history_keys),
            2,
            Some(budget),
            Some(scaling),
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
            false,
            false,
        );

        assert!(outcome.nodes > 0);
        assert_eq!(shared.nodes(), auxiliary_nodes + outcome.nodes);
        (outcome.result.depth, shared.reason())
    };
    let main_only = run(0);
    assert_eq!(main_only, (1, StopReason::SoftLimit));
    assert_eq!(run(1_000_000), main_only);
}

// 基礎softでは次の反復を始められる500 msの境界で、根の候補が1手なら
// 完了反復後の伸縮によって停止する。
#[cfg(feature = "tuning")]
pub(super) fn single_root_move_scaling_stops_at_500_millis_boundary() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let history_keys = [search_key(&position)];
    let limits = SearchLimits::new(Some(2), None, None, Some(clock(1_000_000, 0, 0))).unwrap();
    let budget = time_budget(&limits).unwrap();
    let clock = ManualClock::new(Duration::from_millis(500));
    assert!(should_start_next_iteration(
        clock.elapsed(),
        Duration::ZERO,
        budget,
        false
    ));
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    histories.previous_search = PreviousSearch {
        score_and_average: Some((0, 0)),
        time_reduction: 1032,
        ponder_search_started: false,
    };

    let outcome = run_search_team(
        test_network().into(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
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
        &mut histories,
        None,
        &clock,
        &AtomicU64::new(0),
        false,
    );

    assert_eq!(outcome.result.depth, 1);
    assert_eq!(outcome.stop_reason, StopReason::SoftLimit);
}

/// increaseDepthの共有状態は探索ごとに真から始まり、偽で始めた反復だけを数える。
/// 主ワーカーが窓を浅く読んでも、進捗には反復の番号を1ずつ通知する。
#[test]
fn increase_depth_state_resets_and_preserves_main_progress_depths() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let history_keys = repeated_root_children(&position, &root_moves);
    let threads = worker_count(1);
    let mut histories = crate::search::HistoryTables::new(threads);

    let run = |depth, elapsed, histories: &mut crate::search::HistoryTables| {
        let table = small_tt();
        let limits =
            SearchLimits::new(Some(depth), None, None, Some(clock(10_000_000, 0, 0))).unwrap();
        let (sender, receiver) = mpsc::channel();
        let on_progress = |event: crate::search::SearchProgress| {
            sender.send(event.lines[0].depth).unwrap();
        };
        let outcome = run_search_team(
            test_network().into(),
            &position,
            engine_rules(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            &root_moves,
            NonZeroUsize::MIN,
            &history_keys,
            &limits,
            &AtomicBool::new(false),
            threads,
            &table,
            histories,
            Some(&on_progress),
            &ManualClock::new(elapsed),
            &AtomicU64::new(0),
            false,
        );
        let depths = receiver.try_iter().collect::<Vec<_>>();
        let stored_depth = table
            .probe(search_key(&position), 0)
            .unwrap()
            .value
            .unwrap()
            .depth;
        (outcome, depths, stored_depth)
    };

    // 候補1手の上限の半分を越えると、次の反復から窓を浅く読む。
    let after_boundary = Duration::from_millis(500) / 2 + Duration::from_nanos(1);
    let (first, depths, reduced_depth) = run(2, after_boundary, &mut histories);
    assert_eq!(first.result.depth, 2);
    assert_eq!(depths, [1, 2]);
    assert!(u32::from(reduced_depth) < first.result.depth);

    // 前の探索が偽で終わっても、新しい探索の最初の反復は真から始める。
    let (second, depths, stored_depth) = run(2, Duration::ZERO, &mut histories);
    assert_eq!(second.result.depth, 2);
    assert_eq!(second.stop_reason, StopReason::DepthCompleted);
    assert_eq!(depths, [1, 2]);
    assert_eq!(u32::from(stored_depth), second.result.depth);
}

/// 補助ワーカーは深さを飛ばしても、実際に始める各反復で共有状態を1回だけ読む。
#[test]
fn auxiliary_worker_counts_only_the_iterations_it_starts() {
    let position = bare_kings();
    let root_moves = vec![legal_moves(&position)[0]];
    let external_stop = AtomicBool::new(false);
    let shared = SharedSearch {
        external_stop: &external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(false),
        node_limit: None,
        clock: &ManualClock::new(Duration::ZERO),
        hard_limit: None,
    };
    let history = repeated_root_children(&position, &root_moves);

    // ADRの深さ列は1, 3, 5と1, 3, 5, 6。最初の1回を落とす場合も、
    // 飛ばした2と4で余分に数える場合も、どちらかの窓の深さが変わる。
    for (depth_limit, iterations) in [(5, 3), (6, 4)] {
        let table = small_tt();
        // 深さを飛ばす補助ワーカー番号は1だが、検査で実行するワーカーは1人だけ。
        let mut histories = crate::search::HistoryTables::new(worker_count(1));
        let outcome = run_auxiliary_worker(
            test_network().into(),
            &position,
            engine_rules(),
            SearchRepetition::FourfoldDraw {
                consecutive_attacking_moves: [0; 2],
            },
            DRAW_SCORE,
            &root_moves,
            1,
            &RepetitionHistory::new(&history),
            depth_limit,
            1,
            &shared,
            &table,
            &mut histories.workers[0],
            &mut histories.capture[0],
            &histories.correction,
            &mut histories.continuation_correction[0],
            &histories.continuation,
            &histories.pawn,
        );

        assert_eq!(outcome.result.depth, depth_limit);
        let depth = crate::search::alphabeta::root::FailHighReduction::begin(0)
            .window_depth(depth_limit, iterations);
        let stored = table
            .probe(search_key(&position), 0)
            .unwrap()
            .value
            .unwrap();
        assert_eq!(u32::from(stored.depth), depth, "depth limit={depth_limit}");
    }
}

// 指定した直近の反復数だけ最善手が同じときに安定とする。
// 採用理由はdocs/adr/scale-the-soft-limit-by-search-instability-and-keep-the-stable-best-move-rule.md。
#[test]
fn stable_signal_uses_requested_number_of_recent_best_moves() {
    let moves = legal_moves(&Position::initial());
    let [a, b] = [moves[0], moves[1]];
    for iterations in [2, 4, 8] {
        let identical = vec![a; iterations];
        assert!(!stable_signal(&identical[..iterations - 1], iterations));
        assert!(stable_signal(&identical, iterations));

        let mut different_recent = identical.clone();
        different_recent[iterations - 1] = b;
        assert!(!stable_signal(&different_recent, iterations));

        let mut different_before = vec![b];
        different_before.extend(identical);
        assert!(stable_signal(&different_before, iterations));
    }
}

// 継続条件を満たさない主ワーカーは
// 次の深さへ入らず、softリミットとして最後の完了反復の合法手を返す。
#[test]
fn next_iteration_gate_stops_main_worker_with_a_legal_best_move() {
    let position = position(
        Color::Black,
        &[
            (fs(6, 12), Color::Black, PieceKind::King),
            (fs(6, 1), Color::White, PieceKind::King),
        ],
    );
    let root_moves = legal_moves(&position);
    let history_keys = [search_key(&position)];
    let external_stop = AtomicBool::new(false);
    let budget = TimeBudget {
        deadline: false,
        soft: Duration::from_secs(1),
        hard: Duration::from_secs(1),
    };
    let hard_limit_hit_ns = AtomicU64::new(0);
    let shared = SharedSearch {
        external_stop: &external_stop,
        team_stop: AtomicBool::new(false),
        stop_reason: AtomicU8::new(0),
        total_nodes: AtomicU64::new(0),
        best_move_changes: AtomicU64::new(0),
        increase_depth: AtomicBool::new(true),
        node_limit: None,
        clock: &ManualClock::new(Duration::from_millis(
            100000 / crate::search::params::iteration_ratio() as u64 + 1,
        )),
        hard_limit: Some(HardLimit {
            duration: budget.hard,
            hit_ns: &hard_limit_hit_ns,
        }),
    };
    let nnue = test_network();
    let tt = small_tt();
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);

    let outcome = run_main_worker(
        nnue.into(),
        &position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        DRAW_SCORE,
        &root_moves,
        1,
        &RepetitionHistory::new(&history_keys),
        2,
        Some(budget),
        None,
        &shared,
        &tt,
        &mut Box::new([[[0; BOARD_SQUARE_COUNT]; BOARD_SQUARE_COUNT]; COLOR_COUNT]),
        &mut empty_capture_history(),
        &new_correction_values(),
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
        None,
        None,
        false,
        false,
    );

    assert_eq!(shared.reason(), StopReason::SoftLimit);
    assert_eq!(outcome.result.depth, 1);
    assert!(root_moves.contains(&outcome.result.best_move));
}

// 固定時間に達した時計を渡すと、最初のノード検査点でhard limitとして止まる。
#[test]
fn movetime_search_respects_the_hard_limit_and_returns_a_legal_move() {
    let initial = Position::initial();
    let clock = Arc::new(ManualClock::new(Duration::from_millis(30)));
    let handle = start_search_with_clock(
        crate::search::alphabeta::Engine {
            settings: Settings::Native {
                eval_file: String::new(),
            },
            evaluation: None,
            transposition_table: Some(small_tt()),
            hash_size_mib: 1,
            histories: Some(crate::search::HistoryTables::new(DEFAULT_THREADS)),
            threads: DEFAULT_THREADS,
        },
        Arc::clone(shared_test_network()),
        snapshot_for(&initial),
        movetime_limits(30),
        61,
        false,
        clock,
    );
    let (_, finished) = event_reports(drain_raw(&handle));
    handle.join().expect("search thread must not panic");
    assert_eq!(finished.elapsed, Duration::from_millis(30));
    assert_eq!(finished.stop_reason, StopReason::HardLimit);
    assert_eq!(finished.depth, 0);
    assert_eq!(finished.nodes, 0);
    assert!(legal_moves(&initial).contains(&finished.best_move));
}

// 秒読み期は加算と手数によらず、締切max(1 ms, 秒読み−余裕)を使う。
#[test]
fn byoyomi_period_budget_uses_only_the_deadline() {
    let ms = Duration::from_millis;
    for byoyomi in [1_u64, 29, 30, 31, 1000, 60_000, u64::MAX] {
        for margin in [0, 30, 60_000] {
            for increment in [0, 1000] {
                for ply in [0, 36, u32::MAX] {
                    let clock =
                        clock_at_ply(0, increment, byoyomi, ply).with_byoyomi_margin_ms(margin);
                    let limits = SearchLimits::new(None, None, None, Some(clock)).unwrap();
                    let budget = time_budget(&limits).unwrap();
                    let deadline = ms(byoyomi.saturating_sub(margin).max(1));
                    assert_eq!(budget.soft, deadline);
                    assert_eq!(budget.hard, deadline);
                    assert!(budget.deadline);
                }
            }
        }
    }
}
