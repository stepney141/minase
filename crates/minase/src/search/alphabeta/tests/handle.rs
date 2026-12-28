//! 探索の開始と停止を検査する。

use super::*;

#[test]
fn current_thread_search_matches_the_threaded_single_worker() {
    use crate::search::{
        CurrentThreadSearchControl, HistoryTables, search, search_on_current_thread,
    };
    use minase_core::{Game, Rules};

    let snapshot =
        SearchSnapshot::from_game(&Game::from_position(Rules::JCSA, quiet_midgame())).unwrap();
    let limits = depth_limits(3);
    let expected = search(
        test_network(),
        &snapshot,
        &limits,
        NonZeroUsize::MIN,
        &mut small_tt(),
        &mut HistoryTables::new(NonZeroUsize::MIN),
    )
    .unwrap();

    let mut histories = HistoryTables::new(NonZeroUsize::MIN);
    let elapsed = Duration::from_millis(23);
    let caller = thread::current().id();
    let mut progress = Vec::new();
    let completed = search_on_current_thread(
        test_network(),
        &snapshot,
        &limits,
        &mut small_tt(),
        &mut histories,
        &ManualClock::new(elapsed),
        &CurrentThreadSearchControl::new(false),
        Some(&mut |event| {
            assert_eq!(thread::current().id(), caller);
            progress.push(event);
        }),
        None,
    )
    .unwrap();

    assert_eq!(histories.workers.len(), 1);
    assert_eq!(completed.result, expected);
    assert_eq!(completed.result.depth, 3);
    assert_eq!(completed.elapsed, elapsed);
    assert_eq!(completed.stop_reason, StopReason::DepthCompleted);
    assert_eq!(completed.partial_score, None);
    assert_eq!(completed.lines[0].moves.first(), Some(&expected.best_move));
    assert_eq!(progress.len(), 3);
    for (depth, event) in (1..=3).zip(progress.iter()) {
        assert_eq!(event.lines[0].depth, depth);
        assert_eq!(event.elapsed, elapsed);
    }
    let last = progress.last().unwrap();
    assert_eq!(last.nodes, completed.result.nodes);
    assert_eq!(last.lines, completed.lines);
}

// Threads=1で深さまたはノード数だけを制限した探索は、同じ入力と初期状態で結果が再現する。
// 経過時間の値を除く全観測を比較する。
#[test]
fn search_with_node_limit_is_deterministic() {
    #[expect(
        clippy::type_complexity,
        reason = "決定性の検査で反復ごとの進捗と最終結果の各項目をまとめて比較する"
    )]
    fn run(
        position: &Position,
        limits: SearchLimits,
        id: u64,
    ) -> (
        Vec<(u32, i32, u64, Vec<Move>)>,
        (Move, i32, u32, u64, Vec<Move>, StopReason),
    ) {
        let handle = start(
            snapshot_for(position),
            limits,
            id,
            DEFAULT_THREADS,
            small_tt(),
        );
        let (progress, finished) = event_reports(drain_raw(&handle));
        handle.join().expect("search thread must not panic");
        (
            progress
                .into_iter()
                .map(|(depth, score, nodes, _, pv)| (depth, score, nodes, pv))
                .collect(),
            (
                finished.best_move,
                finished.score,
                finished.depth,
                finished.nodes,
                finished.pv,
                finished.stop_reason,
            ),
        )
    }

    // 中盤フィクスチャで探索結果と全通知の再現性を確認する。
    let midgame = quiet_midgame();
    let first = run(&midgame, nodes_limits(30_000), 73);
    let second = run(&midgame, nodes_limits(30_000), 74);
    assert_eq!(first, second);
}

// 同期版の探索APIとαβ探索の注入用の入口は、呼び出し側が明示した検証済みNNUEで葉を評価する。
#[test]
fn search_apis_use_the_supplied_nnue() {
    let position = position(
        Color::Black,
        &[
            (fs(6, 12), Color::Black, PieceKind::King),
            (fs(6, 1), Color::White, PieceKind::King),
        ],
    );
    // 固定ネットの出力バイアスだけを変え、注入した重みを区別する。
    let baseline = fixed_network();
    let mut parameters = crate::eval::nnue::test_util::layer_stack_parameters();
    parameters.output_bias = 128 * 100;
    let supplied =
        Network::LayerStack(crate::eval::nnue::LayerStackNetwork::new(parameters).unwrap());
    let mut child = position.clone();
    let root_move = legal_moves(&position)
        .into_iter()
        .find(|&mv| {
            let undo = child.make_move_unchecked(mv, engine_rules());
            let differs = evaluate(&supplied, &child) != evaluate(&baseline, &child);
            child.unmake_move(undo);
            differs
        })
        .expect("fixture must distinguish the supplied and fixed networks");
    let undo = child.make_move_unchecked(root_move, engine_rules());
    let expected = -evaluate(&supplied, &child);
    child.unmake_move(undo);
    let snapshot = SearchSnapshot::from_parts(
        position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        Vec::new(),
        vec![root_move],
    )
    .unwrap();

    let synchronous = {
        let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
        zero_correction_histories(&mut histories);
        crate::search::search(
            &supplied,
            &snapshot,
            &depth_limits(1),
            DEFAULT_THREADS,
            &mut small_tt(),
            &mut histories,
        )
        .unwrap()
    };
    assert_eq!(synchronous.score, expected);

    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    zero_correction_histories(&mut histories);
    let handle = start_search_with_clock(
        crate::search::alphabeta::Engine {
            settings: Settings::Native {
                eval_file: String::new(),
            },
            evaluation: None,
            transposition_table: Some(small_tt()),
            hash_size_mib: 1,
            histories: Some(histories),
            threads: DEFAULT_THREADS,
        },
        Arc::new(supplied),
        snapshot,
        depth_limits(1),
        7,
        false,
        Arc::new(ManualClock::new(Duration::ZERO)),
    );
    let (_, asynchronous) = event_reports(drain_raw(&handle));
    handle.join().unwrap();

    assert_eq!(asynchronous.score, expected);
}

// ノード予約の合計が上限に達するとNodeLimitで停止し、根の合法手を返す。
#[test]
fn node_limit_stops_the_search_with_a_legal_best_move() {
    let initial = Position::initial();
    let snapshot = snapshot_for(&initial);
    let root_moves = snapshot.root_moves.clone();

    let handle = start(
        snapshot,
        nodes_limits(5_000),
        31,
        DEFAULT_THREADS,
        small_tt(),
    );
    let (_, finished) = event_reports(drain_raw(&handle));
    handle.join().expect("search thread must not panic");

    assert_eq!(finished.stop_reason, StopReason::NodeLimit);
    assert_eq!(finished.nodes, 5_000);
    assert!(root_moves.contains(&finished.best_move));

    // 反復を完了できない1ノードの予算では最初の根候補へ退避する。
    let moves = legal_moves(&initial);
    let result = run_search(
        &initial,
        engine_rules(),
        &moves,
        &[],
        &nodes_limits(1),
        DEFAULT_THREADS,
        &mut small_tt(),
    );
    assert_eq!(result.nodes, 1);
    assert_eq!(result.depth, 0);
    assert_eq!(result.best_move, moves[0]);
}

// 即時停止でも合法手を返し、Finishedを1回だけ送り、共有表を回収する。
#[test]
fn immediate_stop_request_finishes_with_a_legal_best_move() {
    let initial = Position::initial();
    for threads in [worker_count(1), worker_count(4)] {
        let snapshot = snapshot_for(&initial);
        let root_moves = snapshot.root_moves.clone();
        let handle = start(snapshot, infinite_limits(), 41, threads, small_tt());
        handle.request_stop();
        let events = drain_raw(&handle);
        assert!(
            events.iter().all(|event| event.search_id() == 41),
            "threads={threads}"
        );
        let (_, finished) = event_reports(events);
        assert_eq!(
            finished.stop_reason,
            StopReason::ExternalStop,
            "threads={threads}"
        );
        assert!(
            root_moves.contains(&finished.best_move),
            "threads={threads}"
        );
        assert_eq!(
            finished.pv.first(),
            Some(&finished.best_move),
            "threads={threads}"
        );
        assert_pv_is_legal(&initial, &finished.pv);
        assert!(
            matches!(
                receive(handle.events(), Duration::from_secs(1)),
                Err(mpsc::RecvError)
            ),
            "threads={threads}"
        );
        let returned = handle.join().expect("search team must not panic");
        let table = returned.transposition_table().unwrap();
        assert_eq!(table.generation(), 1, "threads={threads}");
    }
}

#[test]
fn stop_requested_before_current_thread_search_returns_the_first_root_move_without_searching() {
    use crate::search::{CurrentThreadSearchControl, HistoryTables, search_on_current_thread};

    let snapshot = snapshot_for(&Position::initial());
    let first_root_move = snapshot.root_moves()[0];
    let control = CurrentThreadSearchControl::new(false);
    control.request_stop();

    let completion = search_on_current_thread(
        test_network(),
        &snapshot,
        &depth_limits(1),
        &mut small_tt(),
        &mut HistoryTables::new(DEFAULT_THREADS),
        &ManualClock::new(Duration::ZERO),
        &control,
        None,
        None,
    )
    .unwrap();

    assert_eq!(completion.stop_reason, StopReason::ExternalStop);
    assert_eq!(completion.result.nodes, 0);
    assert_eq!(completion.result.depth, 0);
    assert_eq!(completion.result.best_move, first_root_move);
    assert_eq!(completion.lines.len(), 1);
    assert_eq!(completion.lines[0].moves, [first_root_move]);
}

// 無期限ではProgressを送って探索を続け、外部停止要求で停止する。
#[test]
fn infinite_limits_stop_only_on_external_request() {
    let limits = infinite_limits();
    let initial = Position::initial();
    let snapshot = snapshot_for(&initial);
    let root_moves = snapshot.root_moves.clone();
    let handle = start(snapshot, limits, 51, DEFAULT_THREADS, small_tt());
    assert!(matches!(
        receive(handle.events(), Duration::from_secs(60)),
        Ok(SearchEvent::Progress { search_id: 51, .. })
    ));
    handle.request_stop();
    let (_, finished) = event_reports(drain_raw(&handle));
    handle.join().expect("search thread must not panic");
    assert_eq!(finished.stop_reason, StopReason::ExternalStop);
    assert!(root_moves.contains(&finished.best_move));
}

// 主ワーカーは深さ1から1ずつ深め、窓内で完了した反復ごとにProgressを1回送る。
// ノード数は累積値なので減少しない。
// 探索スレッドは受信側を待たずに通知を送るため、受信後に時計を進めても次の通知の時刻は決まらない。
// この入口では時計を固定し、進捗と完了にその値が載ることを確かめる。
#[test]
fn progress_depths_start_at_one_and_increase_by_one() {
    let midgame = quiet_midgame();
    let mut snapshot = snapshot_for(&midgame);
    snapshot.root_moves.truncate(1);
    let root_move = snapshot.root_moves[0];
    let elapsed = Duration::from_millis(23);
    let handle = start_with_clock(
        snapshot,
        depth_limits(6),
        81,
        DEFAULT_THREADS,
        small_tt(),
        Arc::new(ManualClock::new(elapsed)),
    );
    let events = drain_raw(&handle);
    assert!(events.iter().all(|event| event.search_id() == 81));
    let (progress, finished) = event_reports(events);
    handle.join().expect("search thread must not panic");

    let depths: Vec<u32> = progress.iter().map(|entry| entry.0).collect();
    assert_eq!(depths, vec![1, 2, 3, 4, 5, 6]);
    for (_, _, _, event_elapsed, pv) in &progress {
        assert_eq!(*event_elapsed, elapsed);
        assert_eq!(pv.first(), Some(&root_move));
        assert_pv_is_legal(&midgame, pv);
    }
    let nodes: Vec<u64> = progress.iter().map(|entry| entry.2).collect();
    assert!(nodes.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(finished.depth, 6);
    assert_eq!(finished.stop_reason, StopReason::DepthCompleted);
    assert_eq!(finished.pv.first(), Some(&finished.best_move));
    assert_pv_is_legal(&midgame, &finished.pv);
    assert_eq!(finished.elapsed, elapsed);

    // 境界: depth=1では深さ列は[1]のみ。
    let handle = start_with_clock(
        snapshot_for(&midgame),
        depth_limits(1),
        82,
        DEFAULT_THREADS,
        small_tt(),
        Arc::new(ManualClock::new(elapsed)),
    );
    let (progress, finished) = event_reports(drain_raw(&handle));
    handle.join().expect("search thread must not panic");
    let depths: Vec<u32> = progress.iter().map(|entry| entry.0).collect();
    assert_eq!(depths, vec![1]);
    assert_eq!(progress[0].3, elapsed);
    assert_eq!(finished.elapsed, elapsed);
}

// 深さごとに異なる時刻は、次の反復が始まる前に実行される同期コールバックで与える。
// 最後の進捗の後にも時計を進め、完了の時刻を最後の進捗と区別する。
#[test]
fn progress_and_completion_sample_the_clock_at_each_boundary() {
    let snapshot = snapshot_for(&bare_kings());
    let first = Duration::from_millis(23);
    let second = Duration::from_millis(41);
    let completion = Duration::from_millis(89);
    let clock = ManualClock::new(first);
    let outcome = run_search_team(
        test_network().into(),
        &snapshot.position,
        snapshot.rules(),
        snapshot.repetition(),
        snapshot.draw_value(),
        &snapshot.root_moves,
        snapshot.multi_pv(),
        &snapshot.history_keys,
        &depth_limits(2),
        &AtomicBool::new(false),
        DEFAULT_THREADS,
        &small_tt(),
        &mut crate::search::HistoryTables::new(DEFAULT_THREADS),
        Some(&|progress| {
            let depth = progress.lines[0].depth;
            let (expected, next) = match depth {
                1 => (first, second),
                2 => (second, completion),
                _ => panic!("unexpected progress depth: {depth}"),
            };
            assert_eq!(progress.elapsed, expected, "depth {depth}");
            clock.set(next);
        }),
        &clock,
        &AtomicU64::new(0),
        false,
    );
    assert_eq!(outcome.elapsed, completion);
}

// joinは全ワーカーの終了後に置換表を返し、次の探索で再利用できる。
#[test]
fn join_returns_the_transposition_table_for_reuse() {
    let midgame = quiet_midgame();
    let snapshot = snapshot_for(&midgame);

    let handle = start(
        snapshot.clone(),
        depth_limits(3),
        91,
        DEFAULT_THREADS,
        small_tt(),
    );
    let (_, first) = event_reports(drain_raw(&handle));
    let crate::search::Searcher::AlphaBeta(engine) =
        handle.join().expect("search thread must not panic")
    else {
        panic!("expected alpha-beta")
    };
    let mut returned_tt = engine.transposition_table.unwrap();

    // 根の探索ごとに世代を1回進め、前回の同じ深さの記録も異なるキーで置き換えられるようにする。
    assert_eq!(returned_tt.generation(), 1);

    // 返却された置換表を渡した探索も指定深さまで完了し、合法手を返す。
    let second = run_search(
        &snapshot.position,
        snapshot.rules(),
        &snapshot.root_moves,
        &snapshot.history_keys,
        &depth_limits(3),
        DEFAULT_THREADS,
        &mut returned_tt,
    );
    assert_eq!(first.depth, 3);
    assert_eq!(first.stop_reason, StopReason::DepthCompleted);
    assert_eq!(second.depth, 3);
    assert!(snapshot.root_moves.contains(&first.best_move));
    assert!(snapshot.root_moves.contains(&second.best_move));
    assert_eq!(returned_tt.generation(), 2);
}

// 監査「SearchHandle破棄後の探索スレッド」: 所有者が明示的にjoinしなくても、
// Dropが停止フラグを立て、探索スレッドの終了を待ってから戻る。
#[test]
fn dropping_search_handle_requests_stop_and_joins_the_thread() {
    let deadline = Duration::from_secs(5);
    let (started_tx, started_rx) = mpsc::sync_channel(0);
    let (stopped_tx, stopped_rx) = mpsc::sync_channel(0);
    let (release_tx, release_rx) = mpsc::sync_channel(0);
    let (finished_tx, finished_rx) = mpsc::channel();
    let handle = SearchHandle::spawn(
        Arc::new(ManualClock::new(Duration::ZERO)),
        false,
        move |_, _, stop, _| {
            let searcher = crate::search::Searcher::alpha_beta();
            started_tx.send(()).unwrap();
            crate::test_util::wait_until(
                deadline,
                "dropping the handle did not request stop",
                || stop.load(AtomicOrdering::Acquire),
            );
            stopped_tx.send(()).unwrap();
            receive(&release_rx, deadline).unwrap();
            finished_tx.send(()).unwrap();
            Ok(searcher)
        },
    );
    receive(&started_rx, deadline).unwrap();
    thread::scope(|scope| {
        scope.spawn(move || {
            receive(&stopped_rx, deadline).unwrap();
            release_tx.send(()).unwrap();
        });
        drop(handle);
        assert_eq!(finished_rx.try_recv(), Ok(()));
    });
}

// SearchHandleは調整役のパニック結果をjoinへ返し、Finishedを捏造しない。
#[test]
fn search_handle_join_returns_the_coordinator_panic() {
    let handle = SearchHandle::spawn(
        Arc::new(ManualClock::new(Duration::ZERO)),
        false,
        |_, _, _, _| panic!("injected coordinator panic"),
    );
    assert!(matches!(
        receive(handle.events(), Duration::from_secs(1)),
        Err(mpsc::RecvError)
    ));
    let Err(crate::search::SearchJoinError::Panic(payload)) = handle.join() else {
        panic!("join must return the coordinator's panic");
    };
    assert_eq!(
        payload.downcast_ref::<&str>(),
        Some(&"injected coordinator panic")
    );
}
