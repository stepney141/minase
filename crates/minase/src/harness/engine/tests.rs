//! エンジンの先読みと初期化順序の試験。

use crate::harness::clock::GameClocks;
use crate::harness::engine::process::{EngineProcess, InitializationError};
use crate::harness::engine::test_support::{ScriptStep, ScriptedLink, cecp_initialization_steps};
use crate::harness::engine::{
    EngineResourceUsage, EngineResponse, EngineScore, Link, ThinkRequest, ThinkResult,
};
use crate::harness::failure::EngineFailure;
use crate::harness::game::{play_game, play_started_game};
use crate::harness::limit::parse_search_limit;
use crate::harness::player::{PlayerConfig, Protocol, parse_player_spec, resolve_player};
use crate::harness::records::{
    EngineIdentity, FailureKind, ScoreRecord, StopReasonRecord, StoredColor, TerminationRecord,
    TurnResponse,
};
use crate::harness::{EngineSide, MatchEngineError, MatchInitializationError};
use crate::test_util::{instant_anchor, receive};
use minase_core::notation::usi;
use minase_core::test_util::{position as test_position, sq};
use minase_core::{Color, Game, GameStatus, Move, MoveGenerator, PieceKind, Rules};
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

// 即答する子プロセスの台本。各要素は受信行の接頭辞と応答。
fn fake(steps: Vec<(&str, String)>, limit: &str) -> PlayerConfig {
    let script = format!(
        r#"import sys,json
steps = json.loads({steps:?})
for raw in sys.stdin:
    line = raw.strip()
    if line == 'usi':
        print('option name Threads type spin default 1 min 1 max 4\nusiok', flush=True)
        continue
    if line == 'isready':
        print('readyok', flush=True)
        continue
    if line.startswith('setoption ') or line == 'usinewgame':
        continue
    if not steps:
        print('unexpected command: ' + line, file=sys.stderr, flush=True)
        sys.exit(1)
    expected, output = steps.pop(0)
    if not line.startswith(expected):
        print('expected ' + expected + ', received ' + line, file=sys.stderr, flush=True)
        sys.exit(1)
    if output:
        print(output.replace('$INPUT', line), flush=True)
"#,
        steps = serde_json::to_string(&steps).unwrap()
    );
    PlayerConfig {
        args: vec!["-u".to_owned(), "-c".to_owned(), script],
        ..script_config(Protocol::Usi, limit)
    }
}

fn script_config(protocol: Protocol, limit: &str) -> PlayerConfig {
    PlayerConfig {
        text: "scripted USI".to_owned(),
        identity: EngineIdentity::Random,
        path: PathBuf::from("python3"),
        args: Vec::new(),
        protocol,
        is_random: false,
        limit: parse_search_limit(limit).unwrap(),
        hash_mb: None,
        rule_set_text: "JCSA".to_owned(),
        options: Vec::new(),
        network_sha256: None,
    }
}

fn step(expected: &str, output: impl Into<String>) -> (&str, String) {
    (expected, output.into())
}

fn position(history: &[String]) -> String {
    if history.is_empty() {
        "position startpos".to_owned()
    } else {
        format!("position startpos moves {}", history.join(" "))
    }
}

fn line_of_play(count: usize) -> (Vec<String>, Vec<Move>) {
    let mut game = Game::new(Rules::JCSA);
    let mut text = Vec::new();
    let mut moves = Vec::new();
    for _ in 0..count {
        let selected = game.legal_moves()[0];
        text.push(
            usi::text(
                game.position(),
                selected,
                &MoveGenerator::new(game.rules().moves),
            )
            .unwrap(),
        );
        moves.push(selected);
        assert!(!matches!(
            game.play(selected).unwrap(),
            GameStatus::Finished(_)
        ));
    }
    (text, moves)
}

fn seed() -> NonZeroU64 {
    NonZeroU64::new(1).unwrap()
}

// docs/plans/archived/movetime-deadline.md: 1 nsでも遅れた投了は時間切れとして記録する。
#[test]
fn movetime_forfeit_takes_precedence_over_resignation() {
    let limit = parse_search_limit("movetime=1,timemargin=0").unwrap();
    let mut a = scripted(
        Protocol::Usi,
        [
            ScriptStep::new("position startpos"),
            ScriptStep::new("go movetime 1")
                .reply(Duration::from_nanos(1_000_001), "bestmove resign"),
        ],
    );
    let mut b = scripted(Protocol::Usi, []);
    let result = play_started_game(
        Game::new(Rules::JCSA),
        vec![],
        vec![],
        100,
        Color::Black,
        limit,
        seed(),
        &mut a,
        limit,
        seed(),
        &mut b,
        false,
        &AtomicBool::new(false),
        instant_anchor(),
    )
    .unwrap();
    let [turn] = result.record.turns.as_slice() else {
        panic!("a forfeit after the first response must record one turn");
    };
    assert_eq!(turn.side, StoredColor::Black);
    assert_eq!(turn.think_time_ns, 1_000_001);
    assert_eq!(
        turn.response,
        TurnResponse::Failure {
            reason: FailureKind::TimeForfeit
        }
    );
    assert_eq!(
        result.record.termination,
        TerminationRecord::Forfeit {
            loser: StoredColor::Black,
            reason: FailureKind::TimeForfeit,
        }
    );
}

#[test]
fn movetime_sends_go_to_the_engine_process() {
    let config = fake(
        vec![
            step("position startpos", ""),
            step("go movetime 1", "bestmove resign\n$INPUT"),
        ],
        "movetime=1,timemargin=0",
    );
    let mut process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    let clocks = GameClocks::new(Color::Black, config.limit, config.limit);
    let result = process
        .bestmove(&[], &[], &clocks, Color::Black, config.limit)
        .map(|result| result.response);
    assert_eq!(result, Ok(EngineResponse::Resigned));
    assert_eq!(
        process.receive_until(|_| true).as_deref(),
        Ok("go movetime 1")
    );
}

fn scripted(
    protocol: Protocol,
    steps: impl IntoIterator<Item = ScriptStep>,
) -> EngineProcess<ScriptedLink> {
    EngineProcess::connected(
        ScriptedLink::new(steps, EngineResourceUsage::default()),
        protocol,
        Duration::from_millis(300),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn live_engine_resources_are_read_from_proc() {
    let config = fake(vec![], "depth=1");
    let process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    let usage = process.resource_usage();
    assert!(usage.cpu_time_ns.is_some());
    assert!(usage.peak_rss_bytes.unwrap() > 0);
}

// [`super::ponder`]の契約を検査する。
// 双方の的中と、投了時に残った先読みの応答を最後まで捨てることを検査する。
#[test]
fn both_engines_ponder_hit_and_stop_on_resignation() {
    let (m, _) = line_of_play(4);
    let limit = parse_search_limit("depth=1").unwrap();
    let mut a = scripted(
        Protocol::Usi,
        [
            ScriptStep::new("position startpos"),
            ScriptStep::new("go depth 1")
                .reply(Duration::ZERO, format!("bestmove {} ponder {}", m[0], m[1])),
            ScriptStep::new(position(&m[..2])),
            ScriptStep::new("go ponder depth 1")
                .reply(Duration::ZERO, "info depth 3 score cp 71 time 30")
                .reply(Duration::ZERO, "info string stop soft"),
            ScriptStep::new("ponderhit")
                .reply(Duration::ZERO, format!("bestmove {} ponder {}", m[2], m[3])),
            ScriptStep::new(position(&m)),
            ScriptStep::new("go ponder depth 1"),
            ScriptStep::new("stop")
                .reply(Duration::ZERO, "bestmove discarded")
                .reply(Duration::ZERO, "# after bestmove"),
        ],
    );
    let mut b = scripted(
        Protocol::Usi,
        [
            ScriptStep::new(position(&m[..1])),
            ScriptStep::new("go depth 1")
                .reply(Duration::ZERO, format!("bestmove {} ponder {}", m[1], m[2])),
            ScriptStep::new(position(&m[..3])),
            ScriptStep::new("go ponder depth 1")
                .reply(Duration::ZERO, "info depth 4 score cp 82 time 40"),
            ScriptStep::new("ponderhit").reply(Duration::ZERO, "bestmove resign"),
        ],
    );
    let result = play_started_game(
        Game::new(Rules::JCSA),
        vec![],
        vec![],
        100,
        Color::Black,
        limit,
        seed(),
        &mut a,
        limit,
        seed(),
        &mut b,
        true,
        &AtomicBool::new(false),
        instant_anchor(),
    )
    .unwrap();
    assert_eq!(result.record.turns.len(), 4);
    assert!(matches!(
        result.record.termination,
        TerminationRecord::Resigned {
            loser: StoredColor::White
        }
    ));
    assert_eq!(result.record.turns[0].ponder.as_ref(), Some(&m[1]));
    assert_eq!(
        result.record.turns[2].stop_reason,
        Some(StopReasonRecord::Soft)
    );
    assert_eq!(result.record.turns[2].completed_time_ms, Some(30));
    assert_eq!(
        result.record.turns[2].evaluation.as_ref().unwrap().score,
        ScoreRecord::Cp { value: 71 }
    );
    assert_eq!(
        result.record.turns[3].evaluation.as_ref().unwrap().score,
        ScoreRecord::Cp { value: 82 }
    );
    assert_eq!(a.link.receive(Duration::ZERO).unwrap(), "# after bestmove");
}

fn unexpected_reply(game: &Game, predicted: Move) -> (String, Move) {
    let actual = game
        .legal_moves()
        .into_iter()
        .find(|mv| *mv != predicted)
        .unwrap();
    let text = usi::text(
        game.position(),
        actual,
        &MoveGenerator::new(game.rules().moves),
    )
    .unwrap();
    (text, actual)
}

// 即答する実プロセスで、stopのbestmoveまで古い探索情報を捨てる。
#[test]
fn ponder_miss_discards_old_output_from_engine_process() {
    let (history, moves) = line_of_play(2);
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let (actual, actual_move) = unexpected_reply(&game, moves[1]);
    let actual_history = [history[0].clone(), actual];
    let config = fake(
        vec![
            step(&position(&history), ""),
            step("go ponder", ""),
            step(
                "stop",
                "info depth 99 score cp 999 time 999\ninfo string stop hard\nbestmove invalid",
            ),
            step(&position(&actual_history), ""),
            step("go btime ", "bestmove resign"),
        ],
        "time=1000+50",
    );
    let mut process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    let clocks = GameClocks::new(Color::Black, config.limit, config.limit);
    process.start_ponder(
        &game,
        &history[..1],
        Some(&history[1]),
        &clocks.think_request(Color::Black, config.limit),
    );
    let response = process
        .bestmove(
            &actual_history,
            &[moves[0], actual_move],
            &clocks,
            Color::Black,
            config.limit,
        )
        .unwrap();
    assert_eq!(response.response, EngineResponse::Resigned);
    assert!(response.evaluation.is_none());
    assert!(response.stop_reason.is_none());
    assert!(response.completed_time_ms.is_none());
}

fn scripted_ponder_miss(
    stop: ScriptStep,
    position_time: Duration,
    go: ScriptStep,
) -> (
    EngineProcess<ScriptedLink>,
    Result<ThinkResult, EngineFailure>,
) {
    let (history, moves) = line_of_play(2);
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let (actual, actual_move) = unexpected_reply(&game, moves[1]);
    let actual_history = [history[0].clone(), actual];
    let mut process = scripted(
        Protocol::Usi,
        [
            ScriptStep::new(position(&history)),
            ScriptStep::new("go ponder btime 1000 wtime 1000 binc 50 winc 50 byoyomi 0"),
            stop,
            ScriptStep::new(position(&actual_history)).taking(position_time),
            go,
        ],
    );
    let limit = parse_search_limit("time=1000+50").unwrap();
    let clocks = GameClocks::new(Color::Black, limit, limit);
    process.start_ponder(
        &game,
        &history[..1],
        Some(&history[1]),
        &clocks.think_request(Color::Black, limit),
    );
    let response = process.bestmove(
        &actual_history,
        &[moves[0], actual_move],
        &clocks,
        Color::Black,
        limit,
    );
    (process, response)
}

#[test]
fn ponder_miss_uses_one_response_deadline() {
    let (process, response) = scripted_ponder_miss(
        ScriptStep::new("stop")
            .taking(Duration::from_millis(40))
            .reply(Duration::from_millis(180), "bestmove stale"),
        Duration::ZERO,
        ScriptStep::new("go btime 820 wtime 1000 binc 50 winc 50 byoyomi 0")
            .reply(Duration::from_millis(360), "bestmove resign"),
    );
    assert!(matches!(response, Err(EngineFailure::Timeout)));
    assert_eq!(process.link.elapsed(), Duration::from_millis(300));
    assert_eq!(
        process.link.receive(Duration::from_millis(60)).unwrap(),
        "bestmove resign"
    );
}

#[test]
fn ponder_miss_debits_stop_and_position_time_and_counts_thinking_from_stop() {
    let (process, response) = scripted_ponder_miss(
        ScriptStep::new("stop")
            .taking(Duration::from_millis(30))
            .reply(Duration::from_millis(90), "info depth 99 score cp 999")
            .reply(Duration::from_millis(100), "bestmove stale"),
        Duration::from_millis(20),
        ScriptStep::new("go btime 880 wtime 1000 binc 50 winc 50 byoyomi 0")
            .reply(Duration::from_millis(200), "bestmove resign")
            .reply(Duration::from_millis(200), "# after bestmove"),
    );
    let response = response.unwrap();
    assert_eq!(response.response, EngineResponse::Resigned);
    assert_eq!(response.elapsed, Duration::from_millis(200));
    assert_eq!(
        process.link.receive(Duration::ZERO).unwrap(),
        "# after bestmove"
    );
}

#[test]
fn ponder_hit_excludes_opponent_time_and_uses_updated_clock() {
    let (history, moves) = line_of_play(2);
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let mut process = scripted(
        Protocol::Usi,
        [
            ScriptStep::new(position(&history)),
            ScriptStep::new("go ponder btime 950 wtime 1000 binc 50 winc 50 byoyomi 0")
                .reply(Duration::from_millis(20), "info depth 3 score cp 7 time 20"),
            ScriptStep::new("ponderhit")
                .taking(Duration::from_millis(30))
                .reply(Duration::from_millis(275), "bestmove resign")
                .reply(Duration::from_millis(280), "# after bestmove"),
        ],
    );
    let limit = parse_search_limit("time=1000+50").unwrap();
    let mut clocks = GameClocks::new(Color::Black, limit, limit);
    clocks
        .get_mut(Color::Black)
        .unwrap()
        .update(Duration::from_millis(100))
        .unwrap();
    process.start_ponder(
        &game,
        &history[..1],
        Some(&history[1]),
        &clocks.think_request(Color::Black, limit),
    );
    process.link.advance(Duration::from_millis(250));
    let result = process
        .bestmove(&history, &moves, &clocks, Color::Black, limit)
        .unwrap();
    assert_eq!(result.response, EngineResponse::Resigned);
    assert_eq!(result.elapsed, Duration::from_millis(30));
    assert_eq!(result.evaluation.unwrap().score, EngineScore::Cp(7));
    assert_eq!(
        process.link.receive(Duration::ZERO).unwrap(),
        "# after bestmove"
    );
}

#[test]
fn terminal_prediction_does_not_send_ponder() {
    let limit = parse_search_limit("depth=1").unwrap();
    let board = test_position(
        Color::Black,
        &[
            (sq(5, 8), Color::White, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(0, 0), Color::Black, PieceKind::King),
        ],
    );
    let game = Game::from_position(Rules::JCSA, board);
    let mut process = scripted(
        Protocol::Usi,
        [ScriptStep::new("isready").reply(Duration::ZERO, "readyok")],
    );
    let clocks = GameClocks::new(Color::Black, limit, limit);
    process.start_ponder(
        &game,
        &[],
        Some("7g7d"),
        &clocks.think_request(Color::Black, limit),
    );
    process.send("isready").unwrap();
    assert_eq!(process.receive_until(|_| true).unwrap(), "readyok");
}

// 測定中断で記録を作らなくても、Dropは停止の応答を回収してから子を片付ける。
#[test]
fn drop_waits_for_stop_response_and_reaps_engine() {
    let (m, moves) = line_of_play(3);
    let a = fake(
        vec![
            step(&position(&m[..2]), ""),
            step("go ponder", ""),
            step("stop", format!("bestmove {}", m[2])),
        ],
        "time=1000+0",
    );
    let mut process = EngineProcess::start(&a, 1, Duration::from_secs(2)).unwrap();
    #[cfg(target_os = "linux")]
    let pid = process.link.child.id();
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let clocks = GameClocks::new(Color::Black, a.limit, a.limit);
    process.start_ponder(
        &game,
        &m[..1],
        Some(&m[1]),
        &clocks.think_request(Color::Black, a.limit),
    );
    // 子からの本物の応答を、受信側が読み取るまで送信が完了しないチャネルへ中継する。
    // Dropが応答を捨てずに終了すると、このチャネルは送信を拒否する。
    let (sender, observer) = std::sync::mpsc::sync_channel(0);
    let from_child = std::mem::replace(&mut process.link.lines, observer);
    let stopped = std::thread::spawn(move || {
        let response = receive(&from_child, Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert!(response.starts_with("bestmove "));
        sender
            .send(Ok(response))
            .expect("Drop must consume the stopped search response");
    });
    drop(process);
    stopped.join().unwrap();
    #[cfg(target_os = "linux")]
    assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
}

// [`super::ponder`]に従い、送信失敗後は待機状態から通常探索を始める。
#[test]
fn ponder_start_send_failure_allows_normal_search() {
    let (m, moves) = line_of_play(2);
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let limit = parse_search_limit("time=1000+0").unwrap();
    let clocks = GameClocks::new(Color::Black, limit, limit);
    for (failed_command, steps) in [
        ("position", vec![ScriptStep::new(position(&m)).failing()]),
        (
            "go ponder",
            vec![
                ScriptStep::new(position(&m)),
                ScriptStep::new("go ponder btime 1000 wtime 1000 binc 0 winc 0 byoyomi 0")
                    .failing(),
            ],
        ),
    ] {
        let mut process = scripted(
            Protocol::Usi,
            steps.into_iter().chain([
                ScriptStep::new(position(&m)),
                ScriptStep::new("go btime 1000 wtime 1000 binc 0 winc 0 byoyomi 0")
                    .reply(Duration::ZERO, "bestmove resign"),
            ]),
        );
        process.start_ponder(
            &game,
            &m[..1],
            Some(&m[1]),
            &clocks.think_request(Color::Black, limit),
        );
        let response = process
            .bestmove(&m, &moves, &clocks, Color::Black, limit)
            .map(|result| result.response);
        assert_eq!(response, Ok(EngineResponse::Resigned), "{failed_command}");
    }
}

#[test]
fn bestmove_reports_crash_when_engine_has_closed_its_input() {
    let mut config = script_config(Protocol::Usi, "depth=1");
    config.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r"
import os, sys
for raw in sys.stdin:
    line = raw.strip()
    if line == 'usi':
        print('usiok')
    elif line == 'isready':
        print('readyok')
    elif line == 'usinewgame':
        os.close(0)
        print('# stdin closed')
        print('bestmove resign')
        break
"
        .to_owned(),
    ];
    let mut process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    process
        .receive_until(|line| line == "# stdin closed")
        .unwrap();
    let clocks = GameClocks::new(Color::Black, config.limit, config.limit);

    let response = process
        .bestmove(&[], &[], &clocks, Color::Black, config.limit)
        .map(|result| result.response);

    assert_eq!(response, Err(EngineFailure::Crash));
}

// [`super::ponder`]の契約を検査する。
#[test]
fn ponder_stops_on_opponent_terminal_move_and_never_starts_after_terminal_move() {
    let board = test_position(
        Color::White,
        &[
            (sq(0, 8), Color::White, PieceKind::Pawn),
            (sq(5, 8), Color::White, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(0, 0), Color::Black, PieceKind::King),
        ],
    );
    let game = Game::from_position(Rules::JCSA, board);
    let limit = parse_search_limit("depth=1").unwrap();
    let mut a = scripted(
        Protocol::Usi,
        [
            ScriptStep::new("position startpos"),
            ScriptStep::new("go depth 1").reply(Duration::ZERO, "bestmove 12d12e ponder 7g7h"),
            ScriptStep::new("position startpos moves 12d12e 7g7h"),
            ScriptStep::new("go ponder depth 1"),
            ScriptStep::new("stop")
                .reply(Duration::ZERO, "info depth 1 score cp 0")
                .reply(Duration::ZERO, "bestmove stale")
                .reply(Duration::ZERO, "# after bestmove"),
        ],
    );
    let mut b = scripted(
        Protocol::Usi,
        [
            ScriptStep::new("position startpos moves 12d12e"),
            ScriptStep::new("go depth 1").reply(Duration::ZERO, "bestmove 7g7d ponder 12e12f"),
        ],
    );
    let result = play_started_game(
        game,
        vec![],
        vec![],
        100,
        Color::White,
        limit,
        seed(),
        &mut a,
        limit,
        seed(),
        &mut b,
        true,
        &AtomicBool::new(false),
        instant_anchor(),
    )
    .unwrap();
    assert_eq!(
        result.record.termination,
        TerminationRecord::AdjudicatedWin {
            winner: StoredColor::Black,
            reason: "RoyalCapture".to_owned(),
        }
    );
    assert_eq!(result.record.turns.len(), 2);
    assert_eq!(a.link.receive(Duration::ZERO).unwrap(), "# after bestmove");
}

// [`crate::harness::TurnRecord::ponder`]は--ponderを省いても予想手を保存する。
#[test]
fn predictions_are_saved_when_ponder_is_disabled() {
    let (m, _) = line_of_play(2);
    let limit = parse_search_limit("depth=1").unwrap();
    let mut a = scripted(
        Protocol::Usi,
        [
            ScriptStep::new("position startpos"),
            ScriptStep::new("go depth 1")
                .reply(Duration::ZERO, format!("bestmove {} ponder {}", m[0], m[1])),
        ],
    );
    let mut b = scripted(
        Protocol::Usi,
        [
            ScriptStep::new(position(&m[..1])),
            ScriptStep::new("go depth 1").reply(Duration::ZERO, "bestmove resign"),
        ],
    );
    let result = play_started_game(
        Game::new(Rules::JCSA),
        vec![],
        vec![],
        100,
        Color::Black,
        limit,
        seed(),
        &mut a,
        limit,
        seed(),
        &mut b,
        false,
        &AtomicBool::new(false),
        instant_anchor(),
    )
    .unwrap();
    assert!(matches!(
        result.record.termination,
        TerminationRecord::Resigned {
            loser: StoredColor::White
        }
    ));
    assert_eq!(result.record.turns[0].ponder.as_ref(), Some(&m[1]));
}

// [`PlayerConfig::options`]は握手後、isreadyより前に、同名の重複も含め列順で送る。
#[test]
fn usi_options_are_sent_in_order_before_isready() {
    let mut player = resolve_player(
        parse_player_spec("python3").unwrap(),
        parse_search_limit("depth=1").unwrap(),
        Some(64),
        "JCSA",
        vec![
            ("Tune_First".to_owned(), "17".to_owned()),
            ("Tune_Second".to_owned(), "-3".to_owned()),
            ("Tune_First".to_owned(), "19".to_owned()),
        ],
        None,
    )
    .unwrap();
    player.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r#"
import sys
expected = [
    'usi',
    'setoption name RuleSet value JCSA',
    'setoption name USI_Hash value 64',
    'setoption name ResignValue value 99999',
    'setoption name Tune_First value 17',
    'setoption name Tune_Second value -3',
    'setoption name Tune_First value 19',
    'isready',
    'usinewgame',
]
for command in expected:
    actual = sys.stdin.readline().strip()
    assert actual == command, (command, actual)
    if command == 'usi':
        print('usiok', flush=True)
    elif command == 'isready':
        print('readyok', flush=True)
print('initialized', flush=True)
for _ in sys.stdin:
    pass
"#
        .to_owned(),
    ];
    let process = EngineProcess::start(&player, 1, Duration::from_secs(2)).unwrap();
    process
        .receive_until(|line| line.trim() == "initialized")
        .unwrap();
}

// CECPのfeature宣言にRuleSetがある場合だけ、PlayerConfig::rule_set_textをnewより前に送る。
#[test]
fn cecp_initialization_sends_ruleset_only_when_declared() {
    for (features, supported) in [
        ("feature option=\"RuleSet -string \"\nfeature done=1", true),
        (
            "feature option=\"RuleSetExtra -string x\" option=\"Other -string RuleSet -string x\" done=1",
            false,
        ),
    ] {
        let mut config = script_config(Protocol::Cecp, "depth=1");
        config.rule_set_text = "lIsHoGi".to_owned();
        let mut process = scripted(
            config.protocol,
            cecp_initialization_steps(
                features,
                supported.then_some("option RuleSet=lIsHoGi"),
                ScriptStep::new("ping 0").reply(Duration::ZERO, "pong 0"),
            ),
        );
        process.initialize(&config, 0).unwrap();
        assert_eq!(
            process.link.sent().last().map(String::as_str),
            Some("ping 0")
        );
    }
}

#[test]
fn cecp_initialization_consumes_only_through_matching_pong() {
    let mut config = script_config(Protocol::Cecp, "depth=1");
    config.options = vec![
        ("EvalFile".to_owned(), "/net with spaces.bin".to_owned()),
        ("Other Name".to_owned(), "value=2".to_owned()),
    ];
    let mut process = scripted(
        config.protocol,
        cecp_initialization_steps(
            r#"feature option="EvalFile -file " option="Other Name -string " done=1"#,
            [
                "option EvalFile=/net with spaces.bin",
                "option Other Name=value=2",
            ],
            ScriptStep::new("ping 0")
                .reply(Duration::from_millis(10), "initialization complete")
                .reply(Duration::from_millis(20), "pong 19")
                .reply(Duration::from_millis(30), "pong 0")
                .reply(Duration::from_millis(30), "# after pong"),
        ),
    );
    process.initialize(&config, 0).unwrap();
    assert_eq!(
        process.link.receive(Duration::ZERO).unwrap(),
        "# after pong"
    );
}

#[test]
fn cecp_initialization_times_out_without_matching_pong() {
    let config = script_config(Protocol::Cecp, "depth=1");
    let mut process = scripted(
        config.protocol,
        cecp_initialization_steps(
            "feature done=1",
            [],
            ScriptStep::new("ping 0").reply(Duration::from_millis(20), "pong 19"),
        ),
    );
    assert!(matches!(
        process.initialize(&config, 0),
        Err(InitializationError::Failure(EngineFailure::Timeout))
    ));
    assert_eq!(process.link.elapsed(), Duration::from_millis(300));
}

#[test]
fn cecp_turn_sends_go_before_ping_and_reads_through_the_matching_pong() {
    let mut config = script_config(Protocol::Cecp, "time=7000+0");
    config.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r#"
import sys
def receive(expected):
    line = sys.stdin.readline().strip()
    if line != expected:
        sys.exit(f'expected {expected!r}, received {line!r}')

receive('xboard')
receive('protover 2')
print('feature ping=1 done=1', flush=True)
for command in ['memory 256', 'new', 'variant chu', 'easy', 'nopost', 'force', 'level 0 0:07 0', 'ping 0']:
    receive(command)
print('pong 0', flush=True)

for command in ['usermove f4f5', 'time 700', 'otim 900', 'go', 'ping 1']:
    receive(command)
print('move g9g8\npong 99\npong 1', flush=True)
receive('force')
print('# turn complete', flush=True)
"#
        .to_owned(),
    ];
    let mut process = EngineProcess::start(&config, 0, Duration::from_secs(5)).unwrap();
    let previous =
        minase_core::notation::cecp::parse(&minase_core::Position::initial(), "f4f5").unwrap();
    let opponent_limit = parse_search_limit("time=9000+0").unwrap();
    let clocks = GameClocks::new(Color::White, config.limit, opponent_limit);

    let result = process
        .bestmove(&[], &[previous], &clocks, Color::White, config.limit)
        .map(|result| result.response);

    assert_eq!(result, Ok(EngineResponse::Move("g9g8".to_owned())));
    assert_eq!(
        process.receive_until(|_| true).as_deref(),
        Ok("# turn complete")
    );
}

fn scripted_cecp_turn(
    move_at: Duration,
    pong_at: Duration,
) -> (
    EngineProcess<ScriptedLink>,
    Result<ThinkResult, EngineFailure>,
) {
    let mut process = scripted(
        Protocol::Cecp,
        [
            ScriptStep::new("time 700").taking(Duration::from_millis(10)),
            ScriptStep::new("otim 900"),
            ScriptStep::new("go").taking(Duration::from_millis(40)),
            ScriptStep::new("ping 0")
                .taking(Duration::from_millis(60))
                .reply(move_at, "move g9g8")
                .reply(pong_at, "pong 0")
                .reply(pong_at, "# after pong"),
            ScriptStep::new("force"),
        ],
    );
    let request = ThinkRequest {
        go_text: String::new(),
        own_cs: 700,
        opponent_cs: 900,
    };
    let result = process.bestmove_cecp(&[], &request);
    (process, result)
}

#[test]
fn cecp_turn_uses_separate_thinking_and_receive_origins() {
    // goは10 ms開始、pingは110 ms完了。着手とpongはそれぞれの300 msの期限ちょうど。
    let (process, result) =
        scripted_cecp_turn(Duration::from_millis(410), Duration::from_millis(710));
    let result = result.unwrap();
    assert_eq!(result.response, EngineResponse::Move("g9g8".to_owned()));
    assert_eq!(result.elapsed, Duration::from_millis(400));
    assert_eq!(process.link.elapsed(), Duration::from_millis(710));
    assert_eq!(
        process.link.receive(Duration::ZERO).unwrap(),
        "# after pong"
    );
}

#[test]
fn cecp_turn_times_out_if_move_is_late_after_ping_send() {
    let (process, result) = scripted_cecp_turn(
        Duration::from_nanos(410_000_001),
        Duration::from_millis(710),
    );
    assert!(matches!(result, Err(EngineFailure::Timeout)));
    assert_eq!(process.link.elapsed(), Duration::from_millis(410));
    assert_eq!(
        process.link.receive(Duration::from_nanos(1)).unwrap(),
        "move g9g8"
    );
}

#[test]
fn cecp_turn_times_out_if_matching_pong_is_late_after_move() {
    let (process, result) = scripted_cecp_turn(
        Duration::from_millis(410),
        Duration::from_nanos(710_000_001),
    );
    assert!(matches!(result, Err(EngineFailure::Timeout)));
    assert_eq!(process.link.elapsed(), Duration::from_millis(710));
    assert_eq!(
        process.link.sent().last().map(String::as_str),
        Some("ping 0")
    );
    assert_eq!(
        process.link.receive(Duration::from_nanos(1)).unwrap(),
        "pong 0"
    );
}

fn cecp_with_undeclared_option() -> PlayerConfig {
    let mut config = script_config(Protocol::Cecp, "depth=1");
    config.options = vec![("EvalFile".to_owned(), "network.bin".to_owned())];
    config
}

#[test]
fn cecp_initialization_rejects_undeclared_option_before_sending_it() {
    let config = cecp_with_undeclared_option();
    let mut process = scripted(
        Protocol::Cecp,
        [
            ScriptStep::new("xboard"),
            ScriptStep::new("protover 2").reply(Duration::ZERO, "feature done=1"),
            ScriptStep::new("option EvalFile=network.bin"),
        ],
    );
    let result = process.initialize(&config, 0);
    assert_eq!(process.link.sent(), ["xboard", "protover 2"]);
    let Err(InitializationError::UndeclaredCecpOption(name)) = result else {
        panic!("expected an undeclared option, got {result:?}");
    };
    assert_eq!(name, "EvalFile");
}

#[test]
fn cecp_undeclared_option_aborts_match_instead_of_forfeiting() {
    let mut invalid = cecp_with_undeclared_option();
    invalid.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r"
import sys
for line in sys.stdin:
    if line.strip() == 'protover 2':
        print('feature done=1')
"
        .to_owned(),
    ];
    let valid = fake(Vec::new(), "depth=1");

    for (candidate, baseline, side) in [
        (&invalid, &valid, EngineSide::Candidate),
        (&valid, &invalid, EngineSide::Baseline),
    ] {
        let result = play_game(
            Game::new(Rules::JCSA),
            Vec::new(),
            Vec::new(),
            10,
            Color::Black,
            candidate,
            seed(),
            baseline,
            seed(),
            Duration::from_secs(5),
            false,
            &AtomicBool::new(false),
        );
        assert_eq!(
            result.err(),
            Some(MatchEngineError {
                side,
                source: MatchInitializationError::UndeclaredCecpOption("EvalFile".to_owned()),
            }),
            "{side:?}",
        );
    }
}
