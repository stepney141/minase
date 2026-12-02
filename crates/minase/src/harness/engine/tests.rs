//! エンジンの先読みと初期化順序の試験。

use crate::harness::clock::GameClocks;
use crate::harness::engine::process::{EngineProcess, InitializationError};
use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
use crate::harness::engine::{
    EngineResourceUsage, EngineResponse, EngineScore, Link, ThinkRequest, ThinkResult,
};
use crate::harness::failure::EngineFailure;
use crate::harness::game::{PlayedGame, play_game, play_started_game};
use crate::harness::limit::parse_search_limit;
use crate::harness::player::{PlayerConfig, Protocol, parse_player_spec, resolve_player};
use crate::harness::ponder_stats::{PonderCounts, count_ponder_game};
use crate::harness::records::convert::recorded_game;
use crate::harness::records::{
    EngineIdentity, FailureKind, ScoreRecord, StopReasonRecord, StoredColor, TerminationRecord,
    TurnResponse,
};
use crate::harness::referee::ponder_move;
use minase_core::notation::usi;
use minase_core::test_util::{position as test_position, sq};
use minase_core::{Color, Game, GameStatus, Move, MoveGenerator, PieceKind, Rules};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

// 台本の各要素は受信行の接頭辞、応答前の遅延(ms)、出力行、CPU消費(ms)。
fn fake(steps: Vec<(&str, u64, String, u64)>, limit: &str) -> PlayerConfig {
    let script = format!(
        r#"import sys,json,time,os
# 資源記録と同じOSのtick単位でCPU時間を待つ。高精度時計との差による過少記録を避ける。
def cpu_time():
    usage = os.times()
    return usage.user + usage.system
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
    expected, delay, output, cpu = steps.pop(0)
    if not line.startswith(expected):
        print('expected ' + expected + ', received ' + line, file=sys.stderr, flush=True)
        sys.exit(1)
    if delay:
        time.sleep(delay / 1000)
    end = cpu_time() + cpu / 1000
    remaining = end - cpu_time()
    while remaining > 0:
        deadline = time.process_time() + remaining
        while time.process_time() < deadline:
            pass
        remaining = end - cpu_time()
    if output:
        print(output.replace('$INPUT', line), flush=True)
"#,
        steps = serde_json::to_string(&steps).unwrap()
    );
    PlayerConfig {
        text: "scripted USI".to_owned(),
        identity: EngineIdentity::Random,
        path: PathBuf::from("python3"),
        args: vec!["-u".to_owned(), "-c".to_owned(), script],
        protocol: Protocol::Usi,
        is_random: false,
        limit: parse_search_limit(limit).unwrap(),
        hash_mb: None,
        rules_source: "JCSA".to_owned(),
        options: Vec::new(),
        network_sha256: None,
    }
}

fn step(expected: &str, output: impl Into<String>) -> (&str, u64, String, u64) {
    (expected, 0, output.into(), 0)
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
        Instant::now(),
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
            step("go movetime 1", "bestmove resign"),
        ],
        "movetime=1,timemargin=0",
    );
    let mut process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    let clocks = GameClocks::new(Color::Black, config.limit, config.limit);
    let result = process
        .bestmove(&[], &[], &clocks, Color::Black, config.limit)
        .unwrap();
    assert_eq!(result.response, EngineResponse::Resigned);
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
// 双方の台本がposition/go/ponderhit/stopの順序と、的中前のinfoの保持を検査する。
#[test]
fn both_engines_ponder_hit_and_stop_on_resignation() {
    let (m, _) = line_of_play(4);
    let a = fake(
        vec![
            step("position startpos", ""),
            step(
                "go btime 10000 wtime 10000",
                format!("bestmove {} ponder {}", m[0], m[1]),
            ),
            step(&position(&m[..2]), ""),
            step(
                "go ponder btime ",
                "info depth 3 score cp 71 time 30\ninfo string stop soft",
            ),
            step("ponderhit", format!("bestmove {} ponder {}", m[2], m[3])),
            step(&position(&m), ""),
            step("go ponder btime ", ""),
            ("stop", 0, "bestmove discarded".to_owned(), 80),
        ],
        "time=10000+50",
    );
    let b = fake(
        vec![
            step(&position(&m[..1]), ""),
            step("go btime ", format!("bestmove {} ponder {}", m[1], m[2])),
            step(&position(&m[..3]), ""),
            step("go ponder btime ", "info depth 4 score cp 82 time 40"),
            step("ponderhit", "bestmove resign"),
        ],
        "time=10000+50",
    );
    let result = play_game(
        Game::new(Rules::JCSA),
        vec![],
        vec![],
        100,
        Color::Black,
        &a,
        seed(),
        &b,
        seed(),
        Duration::from_secs(2),
        true,
        &AtomicBool::new(false),
    )
    .unwrap()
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
    // CPUを消費するstop応答の後で資源を読まなければ、この下限を満たせない。
    #[cfg(target_os = "linux")]
    assert!(result.record.candidate_cpu_time_ns.unwrap() >= 80_000_000);
    let mut counts = [PonderCounts::default(), PonderCounts::default()];
    count_ponder_game(
        &result.record,
        Game::new(Rules::JCSA),
        true,
        100,
        &mut counts,
    )
    .unwrap();
    assert_eq!(
        counts[0],
        PonderCounts {
            predictions: 2,
            illegal_predictions: 0,
            starts: 2,
            hits: 1,
            moves: 2
        }
    );
    assert_eq!(
        counts[1],
        PonderCounts {
            predictions: 1,
            illegal_predictions: 0,
            starts: 1,
            hits: 1,
            moves: 1
        }
    );
    let mut off = [PonderCounts::default(), PonderCounts::default()];
    count_ponder_game(&result.record, Game::new(Rules::JCSA), false, 100, &mut off).unwrap();
    assert_eq!(off[0].predictions, 2);
    assert_eq!(off[0].starts + off[0].hits + off[1].starts + off[1].hits, 0);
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

// [`super::ponder`]の契約を検査する。
#[test]
fn absent_illegal_and_terminal_predictions_do_not_start_ponder() {
    let (m, _) = line_of_play(1);
    for prediction in [None, Some("not-a-move")] {
        let response = match prediction {
            Some(p) => format!("bestmove {} ponder {p}", m[0]),
            None => format!("bestmove {}", m[0]),
        };
        let a = fake(
            vec![step("position startpos", ""), step("go btime", response)],
            "time=1000+0",
        );
        let b = fake(
            vec![step(&position(&m), ""), step("go btime", "bestmove resign")],
            "time=1000+0",
        );
        let result = play_game(
            Game::new(Rules::JCSA),
            vec![],
            vec![],
            100,
            Color::Black,
            &a,
            seed(),
            &b,
            seed(),
            Duration::from_secs(2),
            true,
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            result.record.termination,
            TerminationRecord::Resigned {
                loser: StoredColor::White
            }
        ));
        let mut counts = [PonderCounts::default(), PonderCounts::default()];
        count_ponder_game(
            &result.record,
            Game::new(Rules::JCSA),
            true,
            100,
            &mut counts,
        )
        .unwrap();
        assert_eq!(counts[0].starts, 0);
        assert_eq!(
            counts[0].illegal_predictions,
            u64::from(prediction.is_some())
        );
        let mut game = Game::new(Rules::JCSA);
        let played = usi::parse(game.position(), &m[0]).unwrap();
        game.play(played).unwrap();
        assert_no_ponder_sent(&game, &m, prediction);
    }
    let board = test_position(
        Color::Black,
        &[
            (sq(5, 8), Color::White, PieceKind::King),
            (sq(5, 5), Color::Black, PieceKind::Rook),
            (sq(0, 0), Color::Black, PieceKind::King),
        ],
    );
    let game = Game::from_position(Rules::JCSA, board);
    assert!(matches!(ponder_move(&game, "7g7d"), Ok((_, false))));
    assert_no_ponder_sent(&game, &[], Some("7g7d"));
}

fn assert_no_ponder_sent(game: &Game, history: &[String], prediction: Option<&str>) {
    let config = fake(vec![], "time=1000+0");
    let mut process = EngineProcess::start(&config, 1, Duration::from_secs(2)).unwrap();
    let clocks = GameClocks::new(Color::White, config.limit, config.limit);
    process.start_ponder(
        game,
        history,
        prediction,
        &clocks.think_request(Color::White, config.limit),
    );
    // 台本は思考命令を受ければ終了する。同期応答は、それ以前に送信がないことを示す。
    process.send("isready").unwrap();
    assert_eq!(process.receive_until(|_| true).unwrap(), "readyok");
}

// [`super::ponder`]の契約を検査する。
#[test]
fn ponder_cleanup_keeps_result_when_stop_times_out_and_drop_reaps() {
    let (m, moves) = line_of_play(3);
    let a = fake(
        vec![
            step(&position(&m[..2]), ""),
            step("go ponder", ""),
            step("stop", ""),
        ],
        "time=1000+0",
    );
    let mut process = EngineProcess::start(&a, 1, Duration::from_secs(2)).unwrap();
    process.timeout = Duration::from_millis(100);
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
    let recorded = recorded_game(
        PlayedGame::Cutoff { plies: 1 },
        Color::Black,
        seed(),
        seed(),
        vec![],
        Instant::now(),
        Some(&mut process),
        None,
    );
    assert_eq!(recorded.record.termination, TerminationRecord::Cutoff);
    drop(process);
    #[cfg(target_os = "linux")]
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    // 測定中断の早期returnでも、Dropが先読みを止めてプロセスを回収する。
    let a = fake(
        vec![
            step(&position(&m[..2]), ""),
            step("go ponder", ""),
            step("stop", format!("bestmove {}", m[2])),
        ],
        "time=1000+0",
    );
    let mut process = EngineProcess::start(&a, 1, Duration::from_secs(2)).unwrap();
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
        let response = from_child
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert!(response.starts_with("bestmove "));
        sender
            .send(Ok(response))
            .expect("Drop must consume the stopped search response");
    });
    drop(process);
    stopped.join().unwrap();
}

// [`super::ponder`]に従い、送信失敗は次の手番で通常の異常とする。
#[test]
fn ponder_start_send_failure_allows_normal_search_and_reports_closed_input() {
    let (m, moves) = line_of_play(2);
    let a = fake(
        vec![step(&position(&m), ""), step("go btime", "bestmove resign")],
        "time=1000+0",
    );
    let mut process = EngineProcess::start(&a, 1, Duration::from_secs(2)).unwrap();
    let mut game = Game::new(Rules::JCSA);
    game.play(moves[0]).unwrap();
    let clocks = GameClocks::new(Color::Black, a.limit, a.limit);
    let input = process.link.input.take().unwrap();
    process.start_ponder(
        &game,
        &m[..1],
        Some(&m[1]),
        &clocks.think_request(Color::Black, a.limit),
    );
    process.link.input = Some(input);
    let result = process
        .bestmove(&m, &moves, &clocks, Color::Black, a.limit)
        .unwrap();
    assert!(matches!(result.response, EngineResponse::Resigned));
    drop(process.link.input.take());
    assert!(matches!(
        process.bestmove(&m, &moves, &clocks, Color::Black, a.limit),
        Err(EngineFailure::Crash)
    ));
}

// [`EngineProcess::stop_ponder`]の終局時の停止を検査する。
#[test]
fn ponder_stops_before_resources_on_cutoff_and_opponent_failures() {
    let (m, _) = line_of_play(2);
    for (max_ply, reply, delay, expected) in [
        (1, "bestmove resign", 0, TerminationRecord::Cutoff),
        (
            100,
            "bestmove bad-move",
            0,
            TerminationRecord::Forfeit {
                loser: StoredColor::White,
                reason: FailureKind::IllegalMove,
            },
        ),
        (
            100,
            "",
            0,
            TerminationRecord::Forfeit {
                loser: StoredColor::White,
                reason: FailureKind::Timeout,
            },
        ),
        (
            100,
            "bestmove resign",
            80,
            TerminationRecord::Forfeit {
                loser: StoredColor::White,
                reason: FailureKind::TimeForfeit,
            },
        ),
    ] {
        let a = fake(
            vec![
                step("position startpos", ""),
                step("go btime", format!("bestmove {} ponder {}", m[0], m[1])),
                step(&position(&m), ""),
                step("go ponder", ""),
                ("stop", 0, "bestmove ignored".to_owned(), 60),
            ],
            "time=1000+0",
        );
        let b = fake(
            vec![
                step(&position(&m[..1]), ""),
                ("go btime", delay, reply.to_owned(), 0),
            ],
            if delay == 0 {
                "time=1000+0"
            } else {
                "time=10+0"
            },
        );
        let result = play_game(
            Game::new(Rules::JCSA),
            vec![],
            vec![],
            max_ply,
            Color::Black,
            &a,
            seed(),
            &b,
            seed(),
            Duration::from_secs(2),
            true,
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.record.termination, expected);
        #[cfg(target_os = "linux")]
        assert!(
            result.record.candidate_cpu_time_ns.unwrap() >= 60_000_000,
            "{expected:?}: candidate CPU time {:?}",
            result.record.candidate_cpu_time_ns,
        );
    }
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
    let a = fake(
        vec![
            step("position startpos", ""),
            step("go btime", "bestmove 12d12e ponder 7g7h"),
            step("position startpos moves 12d12e 7g7h", ""),
            step("go ponder", ""),
            ("stop", 0, "bestmove stale".to_owned(), 60),
        ],
        "time=1000+0",
    );
    let b = fake(
        vec![
            step("position startpos moves 12d12e", ""),
            step("go btime", "bestmove 7g7d ponder bad-move"),
        ],
        "time=1000+0",
    );
    let result = play_game(
        game,
        vec![],
        vec![],
        100,
        Color::White,
        &a,
        seed(),
        &b,
        seed(),
        Duration::from_secs(2),
        true,
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    assert!(matches!(
        result.record.termination,
        TerminationRecord::AdjudicatedWin {
            winner: StoredColor::Black,
            ..
        }
    ));
    assert_eq!(result.record.turns.len(), 2);
    #[cfg(target_os = "linux")]
    assert!(result.record.candidate_cpu_time_ns.unwrap() >= 60_000_000);
}

// [`crate::harness::TurnRecord::ponder`]は--ponderを省いても予想手を保存する。
#[test]
fn predictions_are_saved_when_ponder_is_disabled() {
    let (m, _) = line_of_play(2);
    let a = fake(
        vec![
            step("position startpos", ""),
            step("go btime", format!("bestmove {} ponder {}", m[0], m[1])),
        ],
        "time=1000+0",
    );
    let b = fake(
        vec![
            step(&position(&m[..1]), ""),
            step("go btime", "bestmove resign"),
        ],
        "time=1000+0",
    );
    let result = play_game(
        Game::new(Rules::JCSA),
        vec![],
        vec![],
        100,
        Color::Black,
        &a,
        seed(),
        &b,
        seed(),
        Duration::from_secs(2),
        false,
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    assert!(matches!(
        result.record.termination,
        TerminationRecord::Resigned {
            loser: StoredColor::White
        }
    ));
    assert_eq!(result.record.turns[0].ponder.as_ref(), Some(&m[1]));
    let mut counts = [PonderCounts::default(), PonderCounts::default()];
    count_ponder_game(
        &result.record,
        Game::new(Rules::JCSA),
        false,
        100,
        &mut counts,
    )
    .unwrap();
    assert_eq!(
        counts[0],
        PonderCounts {
            predictions: 1,
            illegal_predictions: 0,
            starts: 0,
            hits: 0,
            moves: 1
        }
    );
}

// [`PlayerConfig::options`]は握手後、isreadyより前に、同名の重複も含め列順で送る。
#[test]
fn usi_options_are_sent_in_order_before_isready() {
    let mut player = resolve_player(
        parse_player_spec("python3").unwrap(),
        parse_search_limit("depth=1").unwrap(),
        Some(64),
        "R1",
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
    'setoption name RuleSet value R1',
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

// CECPのfeature宣言だけに基づき、規則の原文をnewより前に渡す。
#[test]
fn cecp_initialization_sends_ruleset_only_when_declared() {
    for (features, supported) in [
        ("feature option=\"RuleSet -string \"\nfeature done=1", true),
        (
            "feature done=0\nfeature myname=\"fake engine\" option=\"Other -string x\"\nfeature option=\"RuleSet -string \" ping=1\nfeature done=1",
            true,
        ),
        (
            "feature myname=\"fake engine\" done=1 option=\"RuleSet -string \"",
            true,
        ),
        ("feature myname=\"fake engine\"\nfeature done=1", false),
        (
            "feature option=\"RuleSetExtra -string x\" option=\"Other -string RuleSet -string x\" done=1",
            false,
        ),
    ] {
        let mut expected = vec![
            "memory 256".to_owned(),
            "new".to_owned(),
            "variant chu".to_owned(),
            "easy".to_owned(),
            "nopost".to_owned(),
            "force".to_owned(),
            "sd 1".to_owned(),
            "ping 0".to_owned(),
        ];
        if supported {
            expected.insert(0, "option RuleSet=lIsHoGi".to_owned());
        }
        let script = format!(
            r#"import sys,json
assert sys.stdin.readline().strip() == 'xboard'
assert sys.stdin.readline().strip() == 'protover 2'
print(json.loads({features:?}), flush=True)
for expected in json.loads({expected:?}):
    received = sys.stdin.readline().strip()
    assert received == expected, (expected, received)
print('pong 0', flush=True)
for line in sys.stdin:
    if line.strip() == 'ping 19':
        print('pong 19', flush=True)
"#,
            features = serde_json::to_string(features).unwrap(),
            expected = serde_json::to_string(&expected).unwrap()
        );
        let mut config = fake(Vec::new(), "depth=1");
        config.protocol = Protocol::Cecp;
        config.args = vec!["-u".to_owned(), "-c".to_owned(), script];
        config.rules_source = "lIsHoGi".to_owned();
        let mut process = EngineProcess::start(&config, 1, Duration::from_secs(5)).unwrap();
        process.send("ping 19").unwrap();
        process
            .receive_until(|line| line.trim() == "pong 19")
            .unwrap();
    }
}

// 外部ネットの契約: featureの名前を照合し、固定オプションをnewより前に送り、初期化のpongを消費する。
#[test]
fn cecp_options_preflight_and_initialization_synchronize_before_returning() {
    let mut config = fake(Vec::new(), "depth=1");
    config.protocol = Protocol::Cecp;
    config.options = vec![
        ("EvalFile".to_owned(), "/net with spaces.bin".to_owned()),
        ("Other Name".to_owned(), "value=2".to_owned()),
    ];
    config.args = vec!["-u".to_owned(), "-c".to_owned(), r#"
import sys
assert sys.stdin.readline().strip() == 'xboard'
assert sys.stdin.readline().strip() == 'protover 2'
print('feature option="EvalFile -file " option="Other Name -string " done=1', flush=True)
for expected in ['option EvalFile=/net with spaces.bin', 'option Other Name=value=2', 'memory 256', 'new', 'variant chu', 'easy', 'nopost', 'force', 'sd 1', 'ping 0']:
    assert sys.stdin.readline().strip() == expected
print('initialization complete\npong 0', flush=True)
for line in sys.stdin:
    if line.strip() == 'ping 0':
        print('second ping', flush=True)
"#.to_owned()];
    let defaults =
        crate::harness::probe_engine_defaults(&config, true, Duration::from_secs(5)).unwrap();
    assert_eq!(defaults.hash_mb, Some(256));
    assert_eq!(defaults.network_sha256, None);
    let mut process = EngineProcess::start(&config, 0, Duration::from_secs(5)).unwrap();
    process.send("ping 0").unwrap();
    // 初期化のpongが残っていれば、この先頭行の検査が失敗する。
    assert_eq!(process.receive_until(|_| true).unwrap(), "second ping");
}

#[test]
fn cecp_turn_sends_go_before_ping_and_reads_through_the_matching_pong() {
    let mut config = fake(Vec::new(), "depth=1");
    config.protocol = Protocol::Cecp;
    config.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r#"
import sys
def receive(expected):
    line = sys.stdin.readline().strip()
    assert line == expected, (expected, line)

receive('xboard')
receive('protover 2')
print('feature ping=1 done=1', flush=True)
for command in ['memory 256', 'new', 'variant chu', 'easy', 'nopost', 'force', 'sd 1', 'ping 0']:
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
    let request = ThinkRequest {
        go_text: String::new(),
        own_cs: 700,
        opponent_cs: 900,
    };

    let result = process.bestmove_cecp(&[previous], &request).unwrap();

    assert_eq!(result.response, EngineResponse::Move("g9g8".to_owned()));
    assert_eq!(process.receive_until(|_| true).unwrap(), "# turn complete");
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

#[test]
fn cecp_undeclared_options_abort_preflight_and_match_instead_of_forfeiting() {
    let mut config = fake(Vec::new(), "depth=1");
    config.protocol = Protocol::Cecp;
    config.options = vec![("EvalFile".to_owned(), "network.bin".to_owned())];
    config.args = vec![
        "-u".to_owned(),
        "-c".to_owned(),
        r#"
import sys
for line in sys.stdin:
    if line.strip() == 'protover 2':
        print('feature done=1', flush=True)
    elif line.startswith('option '):
        raise AssertionError('undeclared option was sent')
"#
        .to_owned(),
    ];
    let error =
        crate::harness::probe_engine_defaults(&config, true, Duration::from_secs(5)).unwrap_err();
    assert_eq!(error.to_string(), "CECP option 'EvalFile' is not declared");
    let error = crate::harness::run_pair(
        minase_core::Rules::JCSA,
        "JCSA",
        1,
        1,
        10,
        &config,
        &config,
        Duration::from_secs(5),
        false,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .err()
    .unwrap();
    assert!(
        error
            .to_string()
            .contains("CECP option 'EvalFile' is not declared")
    );
}

#[test]
fn cecp_preflight_rejects_eof_and_missing_initialization_pong() {
    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let path = std::env::temp_dir().join(format!("minase-cecp-pong-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let directory = Directory(path);
    let marker = directory.0.join("ping");
    for (mode, expected) in [
        ("eof", EngineFailure::Crash),
        ("open", EngineFailure::Timeout),
    ] {
        let mut config = fake(Vec::new(), "depth=1");
        config.protocol = Protocol::Cecp;
        config.args = vec![
            "-u".to_owned(),
            "-c".to_owned(),
            r#"
import sys
for line in sys.stdin:
    if line.strip() == 'protover 2':
        print('feature done=1', flush=True)
    elif line.strip() == 'ping 0':
        with open(sys.argv[1], 'w') as received:
            received.write(line)
        if sys.argv[2] == 'eof':
            sys.exit(0)
"#
            .to_owned(),
            marker.to_str().unwrap().to_owned(),
            mode.to_owned(),
        ];
        let error = crate::harness::probe_engine_defaults(&config, true, Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "ping 0\n");
        std::fs::remove_file(&marker).unwrap();
        assert!(
            matches!(
                error.get_ref().and_then(|e| e.downcast_ref::<InitializationError>()),
                Some(InitializationError::Failure(actual)) if *actual == expected
            ),
            "{mode}: {error:?}"
        );
    }
}
