//! 受信箱の行と時計を固定し、実際のαβ探索でUSIの順序を検査する。

use std::collections::VecDeque;
use std::sync::Mutex;

use super::*;

const NETWORK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/nets/test-layer-stack.bin"
));
const SHA256: [u8; 32] = [
    0x1a, 0xae, 0x95, 0xc6, 0x31, 0xa2, 0x58, 0x00, 0xcd, 0x27, 0x7b, 0x18, 0x5b, 0xe1, 0xf4, 0xa9,
    0x54, 0x7a, 0xea, 0x48, 0x51, 0x11, 0x05, 0xff, 0xd8, 0x86, 0xc5, 0x6a, 0xe7, 0x49, 0x16, 0xb3,
];
const NETWORK_LINE: &str =
    "info string network_sha256 1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";
const RULES: &str = "setoption name RuleSet value lishogi";
const PONDER: &str = "go ponder btime 0 wtime 0 byoyomi 1000 nodes 4097";
const START_MS: f64 = 1000.0;
const CLOSED_GO_ERROR: &str = "info string error: go requires an active game";

fn config() -> LocalSessionConfig<'static> {
    LocalSessionConfig {
        evaluation: LocalEvaluation::Nnue {
            bytes: NETWORK,
            expected_sha256: SHA256,
        },
        hash_default_mib: 2,
        hash_max_mib: 4,
        poll_interval: Duration::ZERO,
        byoyomi_margin_ms: 70,
    }
}

struct Delivery {
    poll: usize,
    now_ms: f64,
    lines: Vec<ReceivedLine>,
}

#[derive(Debug)]
enum Trace {
    Take(String),
    Emit(String),
}

struct HostState {
    now_ms: f64,
    clock_step_ms: f64,
    inbox: VecDeque<ReceivedLine>,
    deliveries: VecDeque<Delivery>,
    plies: Vec<u32>,
    trace: Vec<Trace>,
}

struct FakeHost(Mutex<HostState>);

impl FakeHost {
    fn new() -> Self {
        Self(Mutex::new(HostState {
            now_ms: START_MS,
            clock_step_ms: 0.0,
            inbox: VecDeque::new(),
            deliveries: VecDeque::new(),
            plies: Vec::new(),
            trace: Vec::new(),
        }))
    }

    fn enqueue(&self, commands: &[&str]) {
        let mut host = self.0.lock().unwrap();
        let received_ms = host.now_ms;
        host.inbox.extend(commands.iter().map(|&line| ReceivedLine {
            line: line.to_owned(),
            received_ms,
        }));
    }

    fn deliver_at(&self, poll: usize, now_ms: f64, commands: &[(&str, f64)]) {
        self.0.lock().unwrap().deliveries.push_back(Delivery {
            poll,
            now_ms,
            lines: commands
                .iter()
                .map(|&(line, received_ms)| ReceivedLine {
                    line: line.to_owned(),
                    received_ms,
                })
                .collect(),
        });
    }

    fn output(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .trace
            .iter()
            .filter_map(|event| match event {
                Trace::Emit(line) => Some(line.clone()),
                Trace::Take(_) => None,
            })
            .collect()
    }

    fn clear_trace(&self) {
        self.0.lock().unwrap().trace.clear();
    }
}

impl LocalHost for FakeHost {
    fn take_line(&self) -> Option<ReceivedLine> {
        let mut host = self.0.lock().unwrap();
        let line = host.inbox.pop_front()?;
        host.trace.push(Trace::Take(line.line.clone()));
        Some(line)
    }

    fn emit_line(&self, line: &str) {
        self.0
            .lock()
            .unwrap()
            .trace
            .push(Trace::Emit(line.to_owned()));
    }

    fn now_ms(&self) -> f64 {
        let mut host = self.0.lock().unwrap();
        let now = host.now_ms;
        host.now_ms += host.clock_step_ms;
        now
    }

    fn yield_to_host(&self, ply: u32) {
        let mut host = self.0.lock().unwrap();
        host.plies.push(ply);
        if host
            .deliveries
            .front()
            .is_some_and(|delivery| delivery.poll == host.plies.len())
        {
            let delivery = host.deliveries.pop_front().unwrap();
            host.now_ms = delivery.now_ms;
            host.inbox.extend(delivery.lines);
        }
    }
}

fn wait(session: &mut LocalUsiSession, host: &FakeHost) {
    assert_eq!(session.drive(host).unwrap(), DriveStatus::Waiting);
}

fn new_game() -> (LocalUsiSession, FakeHost) {
    let mut session = LocalUsiSession::new(config()).unwrap();
    let host = FakeHost::new();
    host.enqueue(&[RULES, "position startpos"]);
    wait(&mut session, &host);
    assert!(host.output().is_empty());
    (session, host)
}

fn assert_replies(host: &FakeHost, expected: &[&str]) {
    let output = host.output();
    let replies: Vec<_> = output
        .iter()
        .filter_map(|line| {
            if line.starts_with("bestmove ") {
                Some("bestmove")
            } else if line == "readyok" || line.starts_with("info string error:") {
                Some(line.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(replies, expected, "{output:?}");
}

fn assert_game_ended(session: &mut LocalUsiSession, host: &FakeHost) {
    host.clear_trace();
    host.enqueue(&["go depth 1", "position startpos", "go depth 1"]);
    wait(session, host);
    assert_replies(host, &[CLOSED_GO_ERROR, "bestmove"]);
}

#[test]
fn running_ponder_stops_at_the_first_clock_check() {
    let (mut session, host) = new_game();
    host.enqueue(&[PONDER]);
    host.deliver_at(1, START_MS, &[("stop", START_MS)]);
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove"]);
    assert!(
        host.output()
            .iter()
            .any(|line| line == "info string stop external")
    );
    assert_eq!(host.0.lock().unwrap().plies.len(), 1);
}

#[test]
fn polling_after_a_stop_decision_leaves_the_mailbox_unread() {
    for command in ["stop", "gameover win", "quit"] {
        let (mut session, host) = new_game();
        let mut output = Vec::new();
        let IdleAction::Start(request) = session
            .protocol
            .handle_idle_line(PONDER, &mut output)
            .unwrap()
        else {
            panic!("ponder search must start");
        };
        let control = CurrentThreadSearchControl::new(request.ponder);
        let clock = HostClock::new(&host, &control, timestamp_ns(START_MS).unwrap()).unwrap();
        let mut callbacks = SearchCallbacks {
            protocol: &mut session.protocol,
            output: &mut output,
            clock: &clock,
            search_id: request.search_id,
            poll_interval: Duration::ZERO,
            last_poll: Duration::ZERO,
            stop_requested: false,
            error: None,
        };
        host.deliver_at(1, START_MS, &[(command, START_MS), ("isready", START_MS)]);

        callbacks.poll(0);
        callbacks.poll(1);

        let host = host.0.lock().unwrap();
        assert_eq!(host.inbox.len(), 1, "{command}");
        assert_eq!(host.inbox[0].line, "isready", "{command}");
        assert_eq!(host.plies, [0], "{command}");
    }
}

#[test]
fn running_ponder_uses_the_receipt_time_and_continues_the_same_search() {
    let (mut session, host) = new_game();
    host.enqueue(&[PONDER]);
    host.deliver_at(1, 1100.0, &[("ponderhit", 1050.0)]);
    // 受領からは秒読み−余裕に達するが、処理時刻からはまだ達しない。
    host.deliver_at(2, 1980.0, &[]);
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove"]);
    assert!(
        host.output()
            .iter()
            .any(|line| line == "info string stop hard")
    );
    assert_eq!(host.0.lock().unwrap().plies.len(), 2);
}

#[test]
fn held_ponder_releases_a_single_result_on_stop_or_ponderhit() {
    let (mut session, host) = new_game();
    for release in ["stop", "ponderhit"] {
        host.clear_trace();
        host.enqueue(&["go ponder depth 1"]);
        wait(&mut session, &host);
        assert_replies(&host, &[]);
        assert!(
            host.output()
                .iter()
                .any(|line| line.starts_with("info depth 1 "))
        );

        host.enqueue(&[release]);
        wait(&mut session, &host);
        assert_replies(&host, &["bestmove"]);
        assert!(
            host.output()
                .iter()
                .any(|line| line == "info string stop depth")
        );
    }
}

#[test]
fn stop_returns_bestmove_before_taking_gameover_and_isready() {
    let (mut session, host) = new_game();
    host.enqueue(&[PONDER]);
    host.deliver_at(
        1,
        START_MS,
        &[
            ("stop", START_MS),
            ("gameover win", START_MS),
            ("isready", START_MS),
        ],
    );
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove", "readyok"]);
    {
        let host = host.0.lock().unwrap();
        let bestmove = host
            .trace
            .iter()
            .position(|event| matches!(event, Trace::Emit(line) if line.starts_with("bestmove ")))
            .unwrap();
        let gameover = host
            .trace
            .iter()
            .position(|event| matches!(event, Trace::Take(line) if line == "gameover win"))
            .unwrap();
        assert!(bestmove < gameover, "{:?}", host.trace);
    }
    assert_game_ended(&mut session, &host);
}

#[test]
fn gameover_discards_running_or_held_results_before_readyok() {
    for go in [PONDER, "go movetime 1000 nodes 4097", "go ponder depth 1"] {
        let (mut session, host) = new_game();
        host.enqueue(&[go]);
        if go == "go ponder depth 1" {
            wait(&mut session, &host);
            assert_replies(&host, &[]);
            host.enqueue(&["gameover win", "isready"]);
        } else {
            host.deliver_at(
                1,
                START_MS,
                &[("gameover win", START_MS), ("isready", START_MS)],
            );
        }
        wait(&mut session, &host);
        assert_replies(&host, &["readyok"]);
        assert_game_ended(&mut session, &host);
    }
}

#[test]
fn infinite_stop_emits_bestmove_before_deferred_isready() {
    let (mut session, host) = new_game();
    host.enqueue(&["go infinite"]);
    host.deliver_at(1, START_MS, &[("isready", START_MS), ("stop", START_MS)]);
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove", "readyok"]);
    assert_eq!(host.0.lock().unwrap().plies.len(), 1);
}

#[test]
fn duplicate_go_is_rejected_without_interrupting_the_first_search() {
    let (mut session, host) = new_game();
    host.enqueue(&["go ponder nodes 2"]);
    host.deliver_at(1, START_MS, &[("go depth 1", START_MS)]);
    wait(&mut session, &host);
    let duplicate_error = "info string error: go is already running";
    assert_replies(&host, &[duplicate_error]);

    host.enqueue(&["stop"]);
    wait(&mut session, &host);
    assert_replies(&host, &[duplicate_error, "bestmove"]);
    assert!(
        host.output()
            .iter()
            .any(|line| line == "info string stop nodes")
    );
}

#[test]
fn quit_discards_the_search_and_leaves_later_mailbox_lines_unread() {
    let (mut session, host) = new_game();
    host.enqueue(&[PONDER]);
    host.deliver_at(
        1,
        START_MS,
        &[
            ("isready", START_MS),
            ("quit", START_MS),
            ("isready", START_MS),
        ],
    );
    assert_eq!(session.drive(&host).unwrap(), DriveStatus::Quit);
    assert_eq!(session.drive(&host).unwrap(), DriveStatus::Quit);
    assert_replies(&host, &["readyok"]);
    let host = host.0.lock().unwrap();
    assert_eq!(host.inbox.len(), 1);
    assert_eq!(host.inbox[0].line, "isready");
}

#[test]
fn timed_go_counts_time_spent_waiting_in_the_mailbox() {
    let (mut session, host) = new_game();
    host.enqueue(&["go movetime 10 nodes 3"]);
    host.0.lock().unwrap().now_ms += 10.0;
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove"]);
    assert!(
        host.output()
            .iter()
            .any(|line| line == "info string stop hard")
    );
}

#[test]
fn nonzero_poll_interval_uses_the_elapsed_clock_time() {
    let mut config = config();
    config.poll_interval = Duration::from_millis(10);
    let mut session = LocalUsiSession::new(config).unwrap();
    let host = FakeHost::new();
    host.enqueue(&[RULES, "position startpos", "go depth 1"]);
    wait(&mut session, &host);
    assert!(host.0.lock().unwrap().plies.is_empty());
    assert_replies(&host, &["bestmove"]);

    host.clear_trace();
    host.enqueue(&["go ponder depth 1"]);
    host.0.lock().unwrap().now_ms += 10.0;
    host.deliver_at(1, 1010.0, &[("stop", 1010.0)]);
    wait(&mut session, &host);
    assert_eq!(host.0.lock().unwrap().plies.len(), 1);
    assert_replies(&host, &["bestmove"]);
}

#[test]
fn invalid_host_timestamps_return_typed_errors_without_a_bestmove() {
    let (mut session, host) = new_game();
    host.0.lock().unwrap().inbox.push_back(ReceivedLine {
        line: "go depth 1".to_owned(),
        received_ms: f64::NAN,
    });
    let error = session.drive(&host).unwrap_err();
    assert!(
        matches!(error.get_ref().unwrap().downcast_ref::<HostTimeError>(), Some(HostTimeError::InvalidMilliseconds(ms)) if ms.is_nan())
    );

    host.enqueue(&["go movetime 1000 nodes 2"]);
    host.deliver_at(1, START_MS - 1.0, &[]);
    let error = session.drive(&host).unwrap_err();
    assert_eq!(
        error.get_ref().unwrap().downcast_ref::<HostTimeError>(),
        Some(&HostTimeError::ClockWentBackwards)
    );
    assert_replies(&host, &[]);
}

fn hash_capacity(session: &LocalUsiSession) -> Option<usize> {
    session
        .protocol
        .searcher
        .as_ref()
        .unwrap()
        .transposition_table()
        .map(|table| table.capacity_mib())
}

#[test]
fn local_options_use_configured_declarations_and_reject_undeclared_options() {
    let mut session = LocalUsiSession::new(config()).unwrap();
    let host = FakeHost::new();
    host.enqueue(&["usi"]);
    wait(&mut session, &host);
    let output = host.output();
    assert!(
        output
            .iter()
            .any(|line| line == "option name USI_Hash type spin default 2 min 1 max 4")
    );
    assert!(
        output
            .iter()
            .any(|line| line == "option name ByoyomiMargin type spin default 70 min 0 max 60000")
    );
    assert!(output.iter().any(|line| line == "usiok"));
    assert!(!output.iter().any(|line| {
        [
            "option name Threads ",
            "option name EvalFile ",
            "option name Nn",
            "option name VerboseMoveStats ",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
    }));

    host.enqueue(&[
        "setoption name USI_Hash value 0",
        "setoption name USI_Hash value 5",
        "setoption name Threads value 2",
        "setoption name EvalFile value nonexistent",
        "setoption name USI_Ponder value true",
    ]);
    wait(&mut session, &host);
    assert_replies(
        &host,
        &[
            "info string error: USI_Hash must be an integer from 1 to 4",
            "info string error: USI_Hash must be an integer from 1 to 4",
            "info string error: unknown search option Threads",
            "info string error: unknown search option EvalFile",
            "info string error: unknown search option USI_Ponder",
        ],
    );
    assert_eq!(hash_capacity(&session), None);

    host.clear_trace();
    host.enqueue(&[RULES, "isready", "isready"]);
    wait(&mut session, &host);
    assert_eq!(
        host.output(),
        [NETWORK_LINE, "readyok", NETWORK_LINE, "readyok"]
    );
    assert_eq!(hash_capacity(&session), Some(2));

    host.enqueue(&["setoption name USI_Hash value 4", "isready"]);
    wait(&mut session, &host);
    assert_replies(&host, &["readyok", "readyok", "readyok"]);
    assert_eq!(hash_capacity(&session), Some(4));
}

#[test]
fn local_searcher_owns_history_before_ready_or_go() {
    let session = LocalUsiSession::new(config()).unwrap();
    let searcher = session.protocol.searcher.as_ref().unwrap();
    assert_eq!(searcher.network_sha256(), Some(&SHA256));
    assert_eq!(searcher.histories_for_test().workers.len(), 1);
    assert_eq!(hash_capacity(&session), None);
}

#[test]
fn go_allocates_the_configured_default_without_isready() {
    let (mut session, host) = new_game();
    assert_eq!(hash_capacity(&session), None);
    host.enqueue(&["go depth 1"]);
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove"]);
    assert_eq!(hash_capacity(&session), Some(2));
}

#[test]
fn local_session_rejects_a_network_with_the_wrong_checksum_or_format() {
    let mut config = config();
    config.evaluation = LocalEvaluation::Nnue {
        bytes: NETWORK,
        expected_sha256: [0; 32],
    };
    assert!(
        matches!(LocalUsiSession::new(config), Err(LocalSessionConfigError::NetworkChecksum { expected, actual }) if expected == [0; 32] && actual == SHA256)
    );

    let mut invalid = self::config();
    invalid.evaluation = LocalEvaluation::Nnue {
        bytes: &[],
        expected_sha256: SHA256,
    };
    assert!(matches!(
        LocalUsiSession::new(invalid),
        Err(LocalSessionConfigError::NetworkFormat(
            FormatError::Truncated { section: "version" }
        ))
    ));
}

#[cfg(feature = "embedded-pst-search")]
#[test]
fn embedded_pst_session_searches_without_reporting_a_network_checksum() {
    let mut session = LocalUsiSession::new(LocalSessionConfig {
        evaluation: LocalEvaluation::EmbeddedPstFm,
        ..config()
    })
    .unwrap();
    let host = FakeHost::new();
    host.enqueue(&[
        "usi",
        RULES,
        "isready",
        "isready",
        "usinewgame",
        "position startpos",
        "go depth 2",
    ]);
    wait(&mut session, &host);
    assert_replies(&host, &["readyok", "readyok", "bestmove"]);
    let output = host.output();
    assert!(output.iter().any(|line| line == "usiok"));
    assert!(!output.iter().any(|line| line.contains("network_sha256")));

    host.clear_trace();
    host.enqueue(&["eval"]);
    wait(&mut session, &host);
    let output = host.output();
    assert_eq!(output.len(), 1);
    assert!(output[0].starts_with("info string error:"));
    assert!(output[0].contains("PST+FM"));
}

const MATE_IN_ONE: &str = "position sfen 11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1";
const DEEP_MATE_SEARCH: &str = "position sfen 12/12/9k2/12/12/12/6R5/12/12/12/12/K11 b - 1";

fn mate_session(position: &str) -> (LocalUsiSession, FakeHost) {
    let mut session = LocalUsiSession::new(LocalSessionConfig {
        hash_default_mib: 1,
        ..config()
    })
    .unwrap();
    let host = FakeHost::new();
    host.enqueue(&[
        "setoption name RuleSet value L0,P0,R1,E2",
        "isready",
        position,
    ]);
    wait(&mut session, &host);
    assert_eq!(host.output(), [NETWORK_LINE, "readyok"]);
    host.clear_trace();
    (session, host)
}

fn assert_mate_completion(host: &FakeHost, expected: &str, stats: &str) {
    let output = host.output();
    assert!(
        !output.iter().any(|line| line.starts_with("bestmove ")),
        "{output:?}"
    );
    let replies: Vec<_> = output
        .iter()
        .filter(|line| line.starts_with("checkmate "))
        .collect();
    assert_eq!(replies, [expected], "{output:?}");
    let stats_lines: Vec<_> = output
        .iter()
        .filter(|line| line.starts_with("info string mate-stats "))
        .collect();
    let [line] = stats_lines.as_slice() else {
        panic!("expected a single mate-stats line: {output:?}");
    };
    assert!(line.contains(stats), "{output:?}");
    assert!(
        output
            .windows(2)
            .any(|lines| &lines[0] == *line && lines[1] == expected),
        "{output:?}"
    );
}

#[test]
fn local_mate_alone_requires_the_isready_handshake() {
    let mut session = LocalUsiSession::new(LocalSessionConfig {
        hash_default_mib: 1,
        ..config()
    })
    .unwrap();
    let host = FakeHost::new();
    host.enqueue(&[RULES, MATE_IN_ONE, "go depth 1"]);
    wait(&mut session, &host);
    host.enqueue(&["go mate infinite nodes 100"]);
    wait(&mut session, &host);
    assert_replies(
        &host,
        &["bestmove", "info string error: go requires isready"],
    );
    assert!(
        !host
            .output()
            .iter()
            .any(|line| line.starts_with("checkmate "))
    );
    host.clear_trace();
    host.enqueue(&[
        "isready",
        "setoption name USI_Hash value 1",
        "go mate infinite nodes 100",
    ]);
    wait(&mut session, &host);
    assert_mate_completion(&host, "checkmate 1b1a", "verification=passed reason=none");
}

#[test]
fn local_go_after_mate_reallocates_the_table_without_another_isready() {
    let (mut session, host) = mate_session(MATE_IN_ONE);
    assert_eq!(hash_capacity(&session), Some(1));
    host.enqueue(&["setoption name USI_Hash value 2"]);
    wait(&mut session, &host);
    assert_eq!(hash_capacity(&session), Some(2));
    host.enqueue(&["go mate infinite nodes 100"]);
    wait(&mut session, &host);
    assert_mate_completion(&host, "checkmate 1b1a", "verification=passed reason=none");
    assert_eq!(hash_capacity(&session), None);

    host.clear_trace();
    host.enqueue(&["go depth 1"]);
    wait(&mut session, &host);
    assert_replies(&host, &["bestmove"]);
    assert_eq!(hash_capacity(&session), Some(2));
}

#[test]
fn local_mate_checks_deadlines_before_search_and_before_accepting_a_short_result() {
    let (mut session, host) = mate_session(MATE_IN_ONE);
    host.enqueue(&["go mate 10 nodes 100"]);
    host.0.lock().unwrap().now_ms += 10.0;
    wait(&mut session, &host);
    assert_mate_completion(
        &host,
        "checkmate timeout",
        "verified=unknown core=unknown verification=not_started reason=timeout visits=0",
    );

    host.clear_trace();
    host.enqueue(&["go nodes 100 mate 2"]);
    // 最初の期限判定は受信時刻 + 1 ms、探索中の時計の読み取りで期限に達する。
    host.0.lock().unwrap().clock_step_ms = 1.0;
    wait(&mut session, &host);
    assert_mate_completion(
        &host,
        "checkmate timeout",
        "verified=unknown core=mate verification=incomplete reason=timeout",
    );
    assert!(host.0.lock().unwrap().plies.is_empty());
}

#[test]
fn local_shortest_retains_accepted_mate_when_a_later_conclusion_misses_the_deadline() {
    for (poll, expected_stages, status) in [
        (2, &["exists"][..], "upper_bound"),
        (3, &["exists", "shortest"][..], "exact"),
    ] {
        let (mut session, host) = mate_session(MATE_IN_ONE);
        host.deliver_at(poll, START_MS + 10.0, &[]);
        host.enqueue(&[
            "setoption name MateGoal value shortest",
            "go mate 10 nodes 100",
        ]);
        wait(&mut session, &host);
        let output = host.output();
        let (stages, tail) = output.split_at(expected_stages.len());
        for (line, stage) in stages.iter().zip(expected_stages) {
            assert_eq!(
                line,
                &format!("info string mate-stage name={stage} plies=1 visits=2 time_us=0")
            );
        }
        let [stats, shortest, checkmate] = tail else {
            panic!("{output:?}");
        };
        assert!(stats.starts_with("info string mate-stats verified=mate core=mate verification=passed reason=none visits=2 "));
        assert_eq!(
            shortest,
            &format!(
                "info string mate-shortest status={status} plies=1 line=upper_bound reason=timeout"
            )
        );
        assert_eq!(checkmate, "checkmate 1b1a");
    }
}

#[test]
fn local_one_ply_alternative_emits_the_cooks_stage_and_counts_the_final_move() {
    let (mut session, host) =
        mate_session("position sfen 11k/12/12/12/11R/12/12/12/12/12/12/K11 b - 1");
    host.enqueue(&[
        "setoption name MateGoal value shortest_and_cooks",
        "setoption name MateCookFinalMove value false",
        "go mate infinite nodes 100",
    ]);
    wait(&mut session, &host);
    let output = host.output();
    let [_, _, _, cooks, stats, shortest, cook, checkmate] = output.as_slice() else {
        panic!("{output:?}");
    };
    assert_eq!(
        cooks,
        "info string mate-stage name=cooks plies=1 visits=2 time_us=0"
    );
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none "
    ));
    assert_eq!(
        shortest,
        "info string mate-shortest status=exact plies=1 line=restored"
    );
    let alternative = match checkmate.as_str() {
        "checkmate 1e1a" => "1e1a+",
        "checkmate 1e1a+" => "1e1a",
        _ => panic!("{checkmate}"),
    };
    assert_eq!(
        cook,
        &format!(
            "info string mate-cook status=found limit=1 final_move=counted ply=0 move={alternative} plies=1 plies_status=exact line=restored moves {alternative}"
        )
    );
}

#[test]
fn local_cook_deadline_preserves_the_accepted_main_line() {
    let (mut session, host) = mate_session(MATE_IN_ONE);
    host.deliver_at(4, START_MS + 10.0, &[]);
    host.enqueue(&[
        "setoption name MateGoal value shortest_and_cooks",
        "go mate 10 nodes 100",
    ]);
    wait(&mut session, &host);
    let output = host.output();
    let [exists, shortest, main_line, stats, length, cook, checkmate] = output.as_slice() else {
        panic!("{output:?}");
    };
    for (line, stage) in [
        (exists, "exists"),
        (shortest, "shortest"),
        (main_line, "main_line"),
    ] {
        assert_eq!(
            line,
            &format!("info string mate-stage name={stage} plies=1 visits=2 time_us=0")
        );
    }
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none "
    ));
    assert_eq!(
        length,
        "info string mate-shortest status=exact plies=1 line=restored"
    );
    assert_eq!(
        cook,
        "info string mate-cook status=unknown limit=1 final_move=counted reason=timeout"
    );
    assert_eq!(checkmate, "checkmate 1b1a");
}

#[test]
fn local_shortest_honors_stop_at_a_conclusion_poll() {
    let (mut session, host) = mate_session(MATE_IN_ONE);
    host.deliver_at(3, START_MS, &[("stop", START_MS)]);
    host.enqueue(&[
        "setoption name MateGoal value shortest",
        "go mate infinite nodes 2",
    ]);
    wait(&mut session, &host);
    let output = host.output();
    let [exists, shortest, stats, line, checkmate] = output.as_slice() else {
        panic!("{output:?}");
    };
    assert_eq!(
        exists,
        "info string mate-stage name=exists plies=1 visits=2 time_us=0"
    );
    assert_eq!(
        shortest,
        "info string mate-stage name=shortest plies=1 visits=2 time_us=0"
    );
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none visits=2 "
    ));
    assert_eq!(
        line,
        "info string mate-shortest status=exact plies=1 line=upper_bound reason=stopped"
    );
    assert_eq!(checkmate, "checkmate 1b1a");
}

#[test]
fn local_shortest_accepts_the_main_line_at_the_visit_limit() {
    let (mut session, host) = mate_session(MATE_IN_ONE);
    host.enqueue(&[
        "setoption name MateGoal value shortest",
        "go mate infinite nodes 2",
    ]);
    wait(&mut session, &host);
    let output = host.output();
    let [_, _, main_line, stats, line, checkmate] = output.as_slice() else {
        panic!("{output:?}");
    };
    assert_eq!(
        main_line,
        "info string mate-stage name=main_line plies=1 visits=2 time_us=0"
    );
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none visits=2 "
    ));
    assert_eq!(
        line,
        "info string mate-shortest status=exact plies=1 line=restored"
    );
    assert_eq!(checkmate, "checkmate 1b1a");
}

#[test]
fn local_mate_uses_the_limit_that_expires_first() {
    let (mut session, host) = mate_session(DEEP_MATE_SEARCH);
    host.enqueue(&["go mate 10 nodes 4097"]);
    wait(&mut session, &host);
    assert_mate_completion(
        &host,
        "checkmate timeout",
        "reason=node_budget visits=4097 ",
    );

    host.clear_trace();
    host.deliver_at(2, START_MS + 10.0, &[]);
    host.enqueue(&["go mate 10 nodes 4097"]);
    wait(&mut session, &host);
    assert_mate_completion(&host, "checkmate timeout", "reason=timeout visits=4096 ");
}

#[test]
fn local_mate_yields_from_a_deep_search_and_reports_stop_once() {
    use crate::search::mate::{MateGoal, MateSolver, ZeroClock};
    use minase_core::{Rules, notation::sfen::parse_extended_sfen, rules::parse_rule_set};
    use std::{
        num::NonZeroU32,
        sync::atomic::{AtomicBool, Ordering},
    };

    let rules = Rules::from_codes(&parse_rule_set("L0,P0,R1,E2").unwrap()).unwrap();
    let sfen = DEEP_MATE_SEARCH.strip_prefix("position sfen ").unwrap();
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    let stop = AtomicBool::new(false);
    let mut depth = None;
    MateSolver::new(1)
        .unwrap()
        .solve_with_callbacks(
            &position,
            rules.into(),
            MateGoal::Any,
            4097,
            NonZeroU32::new(8192).unwrap(),
            &stop,
            &ZeroClock,
            None,
            Some(&mut |ply| {
                depth.get_or_insert(ply);
                stop.store(true, Ordering::Relaxed);
            }),
        )
        .unwrap();
    let expected_ply = depth.expect("the solver should poll before reaching the visit limit");

    let (mut session, host) = mate_session(DEEP_MATE_SEARCH);
    host.deliver_at(
        1,
        START_MS,
        &[
            ("go mate infinite", START_MS),
            ("ponderhit", START_MS),
            ("stop", START_MS),
            ("stop", START_MS),
        ],
    );
    host.enqueue(&["go mate infinite nodes 4097"]);
    wait(&mut session, &host);
    let output = host.output();
    assert!(
        output
            .iter()
            .any(|line| line == "info string error: go is already running"),
        "{output:?}"
    );
    assert!(
        output
            .iter()
            .any(|line| line == "info string error: ponderhit requires an active ponder search"),
        "{output:?}"
    );
    assert_mate_completion(&host, "checkmate timeout", "reason=stopped");
    let host = host.0.lock().unwrap();
    let [ply] = host.plies.as_slice() else {
        panic!("expected one host yield, got {:?}", host.plies);
    };
    assert_eq!(*ply, expected_ply);
}

#[test]
fn local_mate_cancels_at_a_yield_before_processing_gameover_or_quit() {
    for command in ["gameover", "quit"] {
        let (mut session, host) = mate_session(DEEP_MATE_SEARCH);
        host.deliver_at(
            1,
            START_MS,
            &[(command, START_MS), ("go mate infinite", START_MS)],
        );
        host.enqueue(&["go mate infinite nodes 4097"]);
        let status = session.drive(&host).unwrap();
        if command == "quit" {
            assert_eq!(status, DriveStatus::Quit);
            assert!(host.output().is_empty(), "{:?}", host.output());
            assert_eq!(
                host.0.lock().unwrap().inbox.front().unwrap().line,
                "go mate infinite"
            );
        } else {
            assert_eq!(status, DriveStatus::Waiting);
            assert_eq!(host.output(), [CLOSED_GO_ERROR]);
        }
    }
}

#[test]
fn local_mate_abandons_the_result_if_the_host_clock_moves_backwards() {
    let (mut session, host) = mate_session(DEEP_MATE_SEARCH);
    host.deliver_at(1, START_MS - 1.0, &[]);
    host.enqueue(&["go mate 100 nodes 4097"]);
    let error = session.drive(&host).unwrap_err();
    assert_eq!(
        error.get_ref().unwrap().downcast_ref::<HostTimeError>(),
        Some(&HostTimeError::ClockWentBackwards)
    );
    assert!(host.output().is_empty(), "{:?}", host.output());
    host.enqueue(&[MATE_IN_ONE, "go mate infinite nodes 100"]);
    wait(&mut session, &host);
    assert_mate_completion(&host, "checkmate 1b1a", "verification=passed reason=none");
}

#[test]
fn local_mate_reports_progress_in_visits_without_an_evaluation_score() {
    // The rook and bishop provide checks while leaving the king room to escape.
    // The search must still be running at the first progress boundary.
    const MATE_PROGRESS_POSITION: &str =
        "position sfen 12/12/9k2/12/12/12/6R5/12/12/3B8/12/K11 b - 1";
    let (mut session, host) = mate_session(MATE_PROGRESS_POSITION);
    host.deliver_at(1, START_MS + 20.0, &[]);
    host.enqueue(&["go mate infinite nodes 65537"]);
    wait(&mut session, &host);
    assert_eq!(
        host.output()
            .into_iter()
            .filter(|line| line.starts_with("info time "))
            .collect::<Vec<_>>(),
        ["info time 20 nodes 65536 nps 3276800"],
    );
    assert_mate_completion(
        &host,
        "checkmate timeout",
        "reason=node_budget visits=65537 ",
    );
}

#[test]
fn search_poll_passes_the_maximum_ply_to_the_host_without_truncation() {
    let host = FakeHost::new();
    let control = CurrentThreadSearchControl::new(false);
    let clock = HostClock::new(&host, &control, timestamp_ns(START_MS).unwrap()).unwrap();
    let mut protocol = UsiProtocol::new();
    let mut output = io::sink();
    let mut callbacks = SearchCallbacks::new(&mut protocol, &mut output, &clock, 0, Duration::ZERO);

    let plies = [crate::search::MAX_PLY, 257, crate::search::mate::MAX_PLY];
    for ply in plies {
        callbacks.poll(ply);
    }

    assert_eq!(host.0.lock().unwrap().plies, plies);
}
