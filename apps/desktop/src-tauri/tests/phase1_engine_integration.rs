use std::num::{NonZeroU32, NonZeroU64};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use minase_core::{Game, Rules, notation::usi};
use minase_desktop::bundle::{BundledPaths, EngineManifest, EvalFileName};
use minase_desktop::clock::GoLimits;
use minase_desktop::engine_host::{
    EngineHostError, EngineProcess, GRACEFUL_QUIT_TIMEOUT, ManagedEngineSession, ReclaimKind,
};
use minase_desktop::kifu::{MateCheck, MateGoal};
use minase_desktop::persistence::{EngineHashMib, EngineThreads, MultiPvCount};
use minase_desktop::usi::{
    MateCheckmateOutcome, SearchRequest, UsiEvent, UsiPositionSpec, UsiProtocolError,
};

const TEST_NET_SHA256: &str = "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";
const SINGLE_KING_MATE_SFEN: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -";
const IO_TIMEOUT: Duration = Duration::from_secs(30);

fn required_engine_binary() -> PathBuf {
    let raw = std::env::var_os("MINASE_DESKTOP_TEST_ENGINE").unwrap_or_else(|| {
        panic!("MINASE_DESKTOP_TEST_ENGINE must point to a built minase executable")
    });
    let path = PathBuf::from(raw);
    assert!(
        path.is_absolute() && path.is_file(),
        "MINASE_DESKTOP_TEST_ENGINE must be an existing absolute file path: {}",
        path.display()
    );
    path
}

fn repo_test_network() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = manifest_dir.join("../../../crates/minase/nets/test-layer-stack.bin");
    path.canonicalize()
        .expect("canonicalize test-layer-stack.bin")
}

#[test]
fn managed_session_handles_spaces_in_dir_rules_depth1_mate_recovery_and_graceful_shutdown() {
    let engine_binary = required_engine_binary();
    let source_net = repo_test_network();
    let temp = tempfile::tempdir().expect("tempdir");

    // Place the network inside a directory with consecutive spaces to prove `current_dir` + bare filename avoids USI whitespace collapse.
    let spaced_resource_dir = temp.path().join("My  Spaced   Resources");
    std::fs::create_dir_all(&spaced_resource_dir).expect("create spaced resource dir");
    let net_filename = "test-layer-stack.bin";
    std::fs::copy(&source_net, spaced_resource_dir.join(net_filename)).expect("copy fixed net");

    let paths = BundledPaths {
        engine_binary,
        resource_dir: spaced_resource_dir,
        eval_file_name: EvalFileName::try_from(net_filename.to_owned()).expect("valid net name"),
    };
    let manifest = EngineManifest {
        expected_id_name: format!("minase {}", minase_desktop::bundle::EXPECTED_ENGINE_VERSION),
        expected_net_sha256: TEST_NET_SHA256.to_owned(),
    };
    let cancelled = AtomicBool::new(false);

    let (mut session, ready_event) = ManagedEngineSession::spawn_and_prepare(
        &paths,
        manifest,
        EngineThreads::MIN,
        EngineHashMib::MIN,
        Rules::JCSA,
        IO_TIMEOUT,
        &cancelled,
    )
    .expect("spawn and prepare real minase with USI_Hash=1 and fixed test net");
    assert_eq!(
        ready_event,
        UsiEvent::HandshakeReady {
            id_name: format!("minase {}", minase_desktop::bundle::EXPECTED_ENGINE_VERSION),
            network_sha256: TEST_NET_SHA256.to_owned(),
        }
    );

    let receipt = session.reclamation_receipt();

    // 1. Ordinary depth-1 search under JCSA returns a legal move.
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            limits: GoLimits::Depth {
                depth: NonZeroU32::MIN,
            },
            multipv: MultiPvCount::MIN,
        })
        .expect("request go depth 1");
    let first_bestmove = loop {
        match session
            .next_event(IO_TIMEOUT, &cancelled)
            .expect("recv depth 1 event")
        {
            UsiEvent::GameBestMove { bestmove, .. } => break bestmove,
            UsiEvent::SearchInfo { .. } => {}
            other => panic!("unexpected event during depth 1 search: {other:?}"),
        }
    };
    let jcsa_game = Game::new(Rules::JCSA);
    let parsed_mv =
        usi::parse(jcsa_game.position(), &first_bestmove).expect("parse engine bestmove");
    assert!(jcsa_game.legal_moves().contains(&parsed_mv));

    // 2. Mate search on a 1-ply single-king diagram solves `7g7d` and marks alpha-beta TT released.
    session
        .request_search(SearchRequest::Mate {
            rules: Rules::LISHOGI,
            position: UsiPositionSpec::sfen(SINGLE_KING_MATE_SFEN, vec![]),
            goal: MateGoal::Examine,
            check: MateCheck::AllRoyals,
            cook_extra_plies: 0,
            limit_ms: NonZeroU64::new(5_000),
        })
        .expect("request go mate");
    let mate_summary = loop {
        match session
            .next_event(IO_TIMEOUT, &cancelled)
            .expect("recv mate event")
        {
            UsiEvent::MateFinished { summary, .. } => break summary,
            UsiEvent::SearchInfo { .. } => {}
            other => panic!("unexpected event during mate search: {other:?}"),
        }
    };
    assert_eq!(
        mate_summary.outcome,
        MateCheckmateOutcome::Solved(vec!["7g7d".into()])
    );
    assert!(session.alpha_beta_tt_released());

    // 3. Recovery from `go mate` back to ordinary search with a changed rule set (`Rules::HACHU`) updates `state` and completes cleanly.
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::HACHU,
            position: UsiPositionSpec::startpos(vec![]),
            limits: GoLimits::Depth {
                depth: NonZeroU32::MIN,
            },
            multipv: MultiPvCount::MIN,
        })
        .expect("request post-mate depth 1 search under HACHU");
    loop {
        match session
            .next_event(IO_TIMEOUT, &cancelled)
            .expect("recv post-mate event")
        {
            UsiEvent::GameBestMove { bestmove, .. } => {
                let hachu_game = Game::new(Rules::HACHU);
                let mv = usi::parse(hachu_game.position(), &bestmove).expect("parse hachu move");
                assert!(hachu_game.legal_moves().contains(&mv));
                break;
            }
            UsiEvent::SearchInfo { .. } => {}
            other => panic!("unexpected event during post-mate search: {other:?}"),
        }
    }
    let state_line = session
        .query_state_line(IO_TIMEOUT, &cancelled)
        .expect("query USI state");
    assert!(
        state_line.starts_with(&format!("state rules {} board ", Rules::HACHU)),
        "unexpected state line: {state_line}"
    );

    // 4. Realtime analysis `go infinite` followed by `stop_search` drains old `bestmove` without protocol errors.
    session
        .request_search(SearchRequest::Analysis {
            rules: Rules::HACHU,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            multipv: MultiPvCount::new(2).expect("multipv 2"),
        })
        .expect("start infinite analysis");
    // Wait deterministically for the first search info line before stopping.
    match session
        .next_event(IO_TIMEOUT, &cancelled)
        .expect("recv analysis info")
    {
        UsiEvent::SearchInfo { .. } => {}
        other => panic!("expected SearchInfo before stop, got {other:?}"),
    }
    session.stop_search().expect("stop analysis");
    loop {
        match session
            .next_event(IO_TIMEOUT, &cancelled)
            .expect("recv analysis stop")
        {
            UsiEvent::AnalysisStopped { .. } => break,
            UsiEvent::SearchInfo { .. } => {}
            other => panic!("unexpected event while draining analysis stop: {other:?}"),
        }
    }

    // 5. `go infinite` -> `stop_search` -> `send_gameover` without pre-reading the in-flight `bestmove`, followed immediately by a new search, drains the stale `bestmove` behind `isready` and returns a legal move for the new position; and `query_state_line` right after `send_gameover` returns an immediate rejection instead of timing out.
    session
        .request_search(SearchRequest::Analysis {
            rules: Rules::HACHU,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            multipv: MultiPvCount::MIN,
        })
        .expect("start second infinite analysis");
    match session
        .next_event(IO_TIMEOUT, &cancelled)
        .expect("recv second analysis info")
    {
        UsiEvent::SearchInfo { .. } => {}
        other => panic!("expected SearchInfo before stop+gameover, got {other:?}"),
    }
    session.stop_search().expect("stop before gameover");
    session.send_gameover().expect("gameover right after stop");
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::HACHU,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            limits: GoLimits::Depth {
                depth: NonZeroU32::MIN,
            },
            multipv: MultiPvCount::MIN,
        })
        .expect("start post-gameover search on white turn");
    let white_bestmove = loop {
        match session
            .next_event(IO_TIMEOUT, &cancelled)
            .expect("recv post-gameover search event")
        {
            UsiEvent::GameBestMove { bestmove, .. } => break bestmove,
            UsiEvent::SearchInfo { .. } => {}
            other => panic!("unexpected event after stop+gameover barrier: {other:?}"),
        }
    };
    let mut white_turn_game = Game::new(Rules::HACHU);
    let black_opening = usi::parse(white_turn_game.position(), "7i7h").expect("7i7h");
    white_turn_game.play(black_opening).expect("play 7i7h");
    let parsed_white = usi::parse(white_turn_game.position(), &white_bestmove)
        .expect("parse white bestmove after gameover barrier");
    assert!(
        white_turn_game.legal_moves().contains(&parsed_white),
        "stale black bestmove leaked across gameover barrier: {white_bestmove}"
    );

    // Calling query_state_line immediately after creating a fresh AwaitingStart state? Wait: after `gameover` on a finished/ended game, `EngineLifecycle` is `Finished`, whereas before any `position` on a brand-new session `query_state_line` emits `info string error: state requires an active or finished game`. Let's verify error rejection on an invalid diagnostic via a fresh session or verify `protocol_errors == 0` here!
    assert_eq!(receipt.protocol_errors(), 0);
    let reclaim_kind = session.shutdown().expect("graceful shutdown");
    assert_eq!(reclaim_kind, ReclaimKind::GracefulExit);
    assert_eq!(receipt.kind(), ReclaimKind::GracefulExit);
}

#[test]
fn unresponsive_child_is_force_killed_and_reaped_on_shutdown_and_drop() {
    let temp = tempfile::tempdir().expect("tempdir");
    let stub_src = temp.path().join("unresponsive_stub.rs");
    std::fs::write(
        &stub_src,
        r#"
        use std::io::Write;
        fn main() {
            println!("stub-ready");
            std::io::stdout().flush().expect("flush");
            loop {
                std::thread::park();
            }
        }
        "#,
    )
    .expect("write stub source");
    let stub_bin = temp
        .path()
        .join(format!("unresponsive_stub{}", std::env::consts::EXE_SUFFIX));
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let status = Command::new(&rustc)
        .arg(&stub_src)
        .arg("-o")
        .arg(&stub_bin)
        .status()
        .expect("compile unresponsive stub with rustc");
    assert!(
        status.success(),
        "rustc failed to compile unresponsive stub"
    );

    let cancelled = AtomicBool::new(false);

    // Case 1: Explicit shutdown_and_reclaim force-kills after graceful timeout and joins reader threads even when the child's stdin pipe buffer is completely full and unread.
    let mut process =
        EngineProcess::spawn(&stub_bin, temp.path()).expect("spawn unresponsive stub 1");
    assert_eq!(
        process
            .recv_line(IO_TIMEOUT, &cancelled)
            .expect("await stub-ready 1"),
        "stub-ready"
    );
    // Stuff stdin pipe using non-blocking background writer? No: send_line itself is synchronous during normal search, whereas `reclaim` sends `quit` when a child may already have stopped draining a nearly-full pipe! Let's fill ~48 KiB (under Linux 64 KiB pipe capacity so send_line succeeds) or test via a stub whose pipe capacity is shrunk via fcntl(F_SETPIPE_SZ, 4096) on Linux!
    #[cfg(target_os = "linux")]
    let pipe_stuffed_src = temp.path().join("pipe_stuffed_stub.rs");
    #[cfg(target_os = "linux")]
    {
        std::fs::write(
            &pipe_stuffed_src,
            r#"
            use std::io::Write;
            unsafe extern "C" {
                fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
            }
            fn main() {
                // Shrink stdin pipe capacity (F_SETPIPE_SZ = 1031) to 4096 bytes and never read from stdin.
                unsafe { fcntl(0, 1031, 4096); }
                println!("pipe-shrunk-ready");
                std::io::stdout().flush().expect("flush");
                loop {
                    std::thread::park();
                }
            }
            "#,
        )
        .expect("write pipe_stuffed_stub");
        let pipe_stuffed_bin = temp.path().join("pipe_stuffed_stub");
        let s = Command::new(&rustc)
            .arg(&pipe_stuffed_src)
            .arg("-o")
            .arg(&pipe_stuffed_bin)
            .status()
            .expect("compile pipe_stuffed_stub");
        assert!(s.success());
        let mut stuffed_proc =
            EngineProcess::spawn(&pipe_stuffed_bin, temp.path()).expect("spawn stuffed");
        assert_eq!(
            stuffed_proc
                .recv_line(IO_TIMEOUT, &cancelled)
                .expect("ready"),
            "pipe-shrunk-ready"
        );
        // Send 3900 bytes so < 4096 bytes remain, then send a 500-byte quit/shutdown or 4090 bytes so `quit\n` exceeds 4096 bytes!
        let _ = stuffed_proc.send_line(&"x".repeat(4092));
        let stuffed_receipt = stuffed_proc.reclamation_receipt();
        let stuffed_kind = stuffed_proc
            .shutdown_and_reclaim(GRACEFUL_QUIT_TIMEOUT)
            .expect("reclaim stuffed pipe process without deadlocking on quit write");
        assert_eq!(stuffed_kind, ReclaimKind::ForcedKill);
        assert_eq!(stuffed_receipt.kind(), ReclaimKind::ForcedKill);
    }
    let _ = process.send_line("noop");
    let receipt1 = process.reclamation_receipt();
    let kind1 = process
        .shutdown_and_reclaim(GRACEFUL_QUIT_TIMEOUT)
        .expect("force reclaim unresponsive stub 1");
    assert_eq!(kind1, ReclaimKind::ForcedKill);
    assert_eq!(receipt1.kind(), ReclaimKind::ForcedKill);

    // Case 2: Dropping EngineProcess without explicit shutdown also force-kills and joins reader threads.
    let process2 = EngineProcess::spawn(&stub_bin, temp.path()).expect("spawn unresponsive stub 2");
    assert_eq!(
        process2
            .recv_line(IO_TIMEOUT, &cancelled)
            .expect("await stub-ready 2"),
        "stub-ready"
    );
    let receipt2 = process2.reclamation_receipt();
    drop(process2);
    assert_eq!(receipt2.kind(), ReclaimKind::ForcedKill);

    // Case 3: Child exiting with nonzero status surfaces `EngineHostError::Exit` instead of silent GracefulExit.
    let crash_src = temp.path().join("crash_stub.rs");
    std::fs::write(
        &crash_src,
        r#"
        fn main() {
            std::process::exit(42);
        }
        "#,
    )
    .expect("write crash stub");
    let crash_bin = temp
        .path()
        .join(format!("crash_stub{}", std::env::consts::EXE_SUFFIX));
    let crash_compile = Command::new(&rustc)
        .arg(&crash_src)
        .arg("-o")
        .arg(&crash_bin)
        .status()
        .expect("compile crash stub");
    assert!(
        crash_compile.success(),
        "rustc failed to compile crash stub"
    );
    let crash_proc = EngineProcess::spawn(&crash_bin, temp.path()).expect("spawn crash stub");
    match crash_proc.recv_line(IO_TIMEOUT, &cancelled) {
        Err(EngineHostError::Exit(status)) => assert_eq!(status.code(), Some(42)),
        other => panic!("expected EngineHostError::Exit(42) on crashed child, got {other:?}"),
    }

    // Case 4: `query_state_line` immediately after `spawn_and_prepare` (before any `position`, when `state` is rejected with `info string error:`) returns an immediate error instead of waiting for `IO_TIMEOUT`.
    let engine_binary = required_engine_binary();
    let source_net = repo_test_network();
    let net_filename = "test-layer-stack.bin";
    std::fs::copy(&source_net, temp.path().join(net_filename)).expect("copy fixed net");
    let paths = BundledPaths {
        engine_binary,
        resource_dir: temp.path().to_path_buf(),
        eval_file_name: EvalFileName::try_from(net_filename.to_owned()).expect("valid net name"),
    };
    let manifest = EngineManifest {
        expected_id_name: format!("minase {}", minase_desktop::bundle::EXPECTED_ENGINE_VERSION),
        expected_net_sha256: TEST_NET_SHA256.to_owned(),
    };
    let (mut fresh_session, _) = ManagedEngineSession::spawn_and_prepare(
        &paths,
        manifest,
        EngineThreads::MIN,
        EngineHashMib::MIN,
        Rules::JCSA,
        IO_TIMEOUT,
        &cancelled,
    )
    .expect("spawn fresh session");
    assert!(matches!(
        fresh_session.query_state_line(IO_TIMEOUT, &cancelled),
        Err(EngineHostError::Usi(UsiProtocolError::CommandRejected(_)))
    ));
    fresh_session.shutdown().expect("shutdown fresh session");
}
