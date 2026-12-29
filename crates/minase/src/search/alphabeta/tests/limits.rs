//! 探索制限とスナップショットを検査する。

use super::*;
use minase_core::Rules;

fn final_royal_only_snapshot() -> SearchSnapshot {
    let position = position(
        Color::Black,
        &[
            (fs(6, 1), Color::White, PieceKind::King),
            (fs(6, 10), Color::Black, PieceKind::Rook),
            (fs(6, 12), Color::Black, PieceKind::King),
        ],
    );
    let capture = legal_moves(&position)
        .into_iter()
        .find(|&mv| captures_last_royal(&position, mv))
        .unwrap();
    let key = search_key(&position);
    SearchSnapshot::from_parts(
        position,
        engine_rules(),
        SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves: [0; 2],
        },
        vec![key],
        vec![capture],
    )
    .unwrap()
}

#[test]
fn final_royal_only_main_worker_observes_stop_after_progress() {
    let snapshot = final_royal_only_snapshot();
    let control = crate::search::CurrentThreadSearchControl::new(false);
    let completion = crate::search::search_on_current_thread(
        test_network(),
        &snapshot,
        &SearchLimits::infinite(),
        &mut small_tt(),
        &mut crate::search::HistoryTables::new(worker_count(1)),
        &ManualClock::new(Duration::ZERO),
        &control,
        Some(&mut |progress| {
            if progress.lines[0].depth == 1 {
                control.request_stop();
            }
        }),
        Some(&mut |nodes| panic!("unexpected input poll at {nodes} nodes")),
    )
    .unwrap();
    assert_eq!(completion.stop_reason, StopReason::ExternalStop);
    assert_eq!(completion.result.depth, 1);
    assert_eq!(completion.result.nodes, 0);
}

fn stopped_auxiliary_worker(external_stop: bool, team_stop: bool) -> (u32, Option<StopReason>) {
    let snapshot = final_royal_only_snapshot();
    let external_stop = AtomicBool::new(external_stop);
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
    if team_stop {
        shared.stop(StopReason::ExternalStop);
    }
    let mut histories = crate::search::HistoryTables::new(worker_count(1));
    let outcome = run_auxiliary_worker(
        test_network().into(),
        snapshot.position(),
        snapshot.rules(),
        snapshot.repetition(),
        DRAW_SCORE,
        snapshot.root_moves(),
        1,
        &RepetitionHistory::new(snapshot.history_keys()),
        2,
        1,
        &shared,
        &small_tt(),
        &mut histories.workers[0],
        &mut histories.capture[0],
        &histories.correction,
        &mut histories.continuation_correction[0],
        &histories.continuation,
        &histories.pawn,
    );
    let reason = shared
        .team_stop
        .load(AtomicOrdering::Acquire)
        .then(|| shared.reason());
    (outcome.result.depth, reason)
}

#[test]
fn final_royal_only_auxiliary_worker_does_not_start_when_team_stopped() {
    let (depth, _) = stopped_auxiliary_worker(false, true);
    assert_eq!(depth, 0);
}

#[test]
fn final_royal_only_auxiliary_worker_observes_external_stop_before_starting() {
    let (depth, reason) = stopped_auxiliary_worker(true, false);
    assert_eq!((depth, reason), (0, Some(StopReason::ExternalStop)));
}

// 深さ制約は1以上、最大探索ply（256）
// 以下だけを受理し、範囲外は`SearchLimits`の検証で拒否する。
#[test]
fn depth_limit_accepts_the_1_to_256_range_only() {
    assert!(matches!(
        SearchLimits::new(Some(0), None, None, None),
        Err(SearchError::InvalidDepth { depth: 0 })
    ));
    assert!(SearchLimits::new(Some(1), None, None, None).is_ok());
    assert!(SearchLimits::new(Some(256), None, None, None).is_ok());
    assert!(matches!(
        SearchLimits::new(Some(257), None, None, None),
        Err(SearchError::InvalidDepth { depth: 257 })
    ));
}

// 制約を1つも指定しない探索は拒否し、無期限の探索は明示的な指定だけを受理する。
#[test]
fn limits_without_any_constraint_are_rejected_but_explicit_infinite_is_accepted() {
    assert!(matches!(
        SearchLimits::new(None, None, None, None),
        Err(SearchError::MissingLimit)
    ));
    assert!(infinite_limits().is_infinite());
}

// 監査「探索条件と探索局面の不正状態」: 0ノード、0ms、および全要素が
// 0msの時計は、探索開始前の検証済みコンストラクタで拒否する。
#[test]
fn zero_search_budgets_are_rejected_at_construction() {
    assert!(matches!(
        SearchLimits::new(None, Some(0), None, None),
        Err(SearchError::ZeroNodeLimit)
    ));
    assert!(matches!(
        SearchLimits::new(None, None, Some(0), None),
        Err(SearchError::ZeroMoveTime)
    ));
    assert!(matches!(
        ClockLimits::new(0, 0, 0, None, 0),
        Err(SearchError::EmptyClock)
    ));
    assert!(matches!(
        ClockLimits::new(0, 0, 0, Some(1), 0),
        Err(SearchError::EmptyClock)
    ));
}

// 秒読み0かつmovetimeなしの時計だけが相手の残り時間を必須とする。
#[test]
fn time_advantage_clock_requires_opponent_remaining_time() {
    let without_opponent = ClockLimits::new(1_000, 0, 0, None, 0).unwrap();
    for (depth, nodes) in [(None, None), (Some(2), None), (None, Some(100))] {
        assert!(matches!(
            SearchLimits::new(depth, nodes, None, Some(without_opponent)),
            Err(SearchError::MissingOpponentClock)
        ));
    }

    let opponent_at_zero = ClockLimits::new(1_000, 0, 0, Some(0), 0).unwrap();
    assert_eq!(opponent_at_zero.opponent_remaining_ms(), Some(0));
    assert!(SearchLimits::new(None, None, None, Some(opponent_at_zero)).is_ok());

    let byoyomi = ClockLimits::new(1_000, 0, 100, None, 0).unwrap();
    assert!(SearchLimits::new(None, None, None, Some(byoyomi)).is_ok());
    assert!(SearchLimits::new(None, None, Some(20), Some(without_opponent)).is_ok());
}

// 監査「探索条件と探索局面の不正状態」: 公開スナップショットはGameが
// 確定した局面、規則、履歴およびルート合法手を一括して複製する。
#[test]
fn snapshot_is_constructed_from_one_game_state() {
    let mut game = minase_core::Game::new(Rules {
        repetition: minase_core::RepetitionRule::ForbidFourth,
        ..Rules::LISHOGI
    });
    assert_ne!(game.rules().moves, Rules::JCSA.moves);
    let first = game.legal_moves()[0];
    game.play(first).unwrap();
    assert_eq!(game.position().side_to_move(), Color::White);
    assert_ne!(game.position(), &Position::initial());
    assert_eq!(game.repetition_key_history().len(), 2);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    assert_eq!(snapshot.repetition(), SearchRepetition::ForbidFourth);

    assert_eq!(snapshot.position(), game.position());
    assert_eq!(snapshot.rules(), game.rules().moves);
    assert_eq!(snapshot.history_keys(), game.repetition_key_history());
    assert_eq!(snapshot.root_moves(), game.legal_moves());

    let empty =
        minase_core::Game::from_position(minase_core::Rules::JCSA, position(Color::Black, &[]));
    assert!(matches!(
        SearchSnapshot::from_game(&empty),
        Err(SearchError::NoLegalMoves)
    ));

    let mut finished = minase_core::Game::new(Rules::JCSA);
    finished.agree_draw().unwrap();
    assert!(matches!(
        SearchSnapshot::from_game(&finished),
        Err(SearchError::FinishedGame)
    ));
}

// 監査「start_search/searchの公開パニック」: 外部停止手段のない同期APIは
// 無期限指定をpanicせず型付きエラーとして返す。
#[test]
fn synchronous_search_rejects_infinite_limits_without_panicking() {
    let snapshot = snapshot_for(&Position::initial());
    let nnue = test_network();
    let mut tt = small_tt();
    let mut histories = crate::search::HistoryTables::new(DEFAULT_THREADS);
    let result = crate::search::search(
        nnue,
        &snapshot,
        &SearchLimits::infinite(),
        DEFAULT_THREADS,
        &mut tt,
        &mut histories,
    );
    assert!(matches!(
        result,
        Err(SearchError::InfiniteSynchronousSearch)
    ));
    assert_eq!(
        crate::search::search_on_current_thread(
            nnue,
            &snapshot,
            &SearchLimits::infinite(),
            &mut tt,
            &mut histories,
            &ManualClock::new(Duration::ZERO),
            &crate::search::CurrentThreadSearchControl::new(false),
            None,
            None,
        )
        .unwrap_err(),
        SearchError::InfiniteSynchronousSearch,
    );
}
