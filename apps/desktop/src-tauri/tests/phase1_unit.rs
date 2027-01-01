use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::Path;

use minase_core::{Color, GameError, IllegalMoveCause, Rules};
use minase_desktop::bundle::{
    BundleArch, BundleError, BundlePlatform, DEFAULT_USI_HASH_MIB, EXPECTED_ENGINE_VERSION,
    EngineManifest, EvalFileName, STANDARD_NET_FILENAME, STANDARD_NET_SHA256,
    compute_and_verify_sha256, default_threads_for_logical_cores, resolve_bundled_paths,
    verify_handshake_id, verify_ready_network_sha256,
};
use minase_desktop::cli::{ArgumentError, LaunchMode, SelfTestOptions, parse_arguments};
use minase_desktop::clock::{ClockError, ClockSetting, GameClock, GoLimits, TurnClockOutcome};
use minase_desktop::cpu::{
    CpuSelectionError, X86CpuFeatures, X86EngineVariant, select_x86_64_engine_variant,
};
use minase_desktop::engine_host::{ConsoleProbeState, classify_console_probe_code};
use minase_desktop::kifu::{
    Bound, Centipawns, DiagramKind, Evaluation, Kifu, KifuError, KifuSession, MateShortest,
    MateSign, Metadata, NetSha256, Perspective, Score, normalize_score_to_black, parse_editor_sfen,
};
use minase_desktop::persistence::{
    EngineHashMib, EngineThreads, Language, MultiPvCount, PersistenceError, SettingsLoadOutcome,
    backup_and_reset_settings, default_app_data_dir, load_or_init_settings, load_versioned_json,
    save_settings, save_versioned_json,
};
use minase_desktop::usi::{
    MateCheckmateOutcome, MateLineStatus, MateNotesStatus, MateSelectionKind, SearchRequest,
    UsiEvent, UsiPositionSpec, UsiProtocolError, UsiSessionState,
};
use minase_desktop::webview2::{
    WebView2Error, WebView2Version, parse_webview2_version, select_webview2_version,
};
use serde_json::{Value, json};

const INITIAL_SFEN_5: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const CAPTURE_SFEN_5: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11 b - 1 -";
const SINGLE_KING_MATE_SFEN_5: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -";
const SAMPLE_SHA256: &str = "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";

const FULL_X86_V3: X86CpuFeatures = X86CpuFeatures {
    sse3: true,
    ssse3: true,
    sse4_1: true,
    sse4_2: true,
    popcnt: true,
    cmpxchg16b: true,
    lahf_sahf: true,
    avx: true,
    avx2: true,
    bmi1: true,
    bmi2: true,
    fma: true,
    f16c: true,
    lzcnt: true,
    movbe: true,
    xsave: true,
    osxsave: true,
    xcr0_avx: true,
};

fn valid_kifu_json() -> Value {
    json!({
        "format": "minase-chu-kifu",
        "schema_version": 1,
        "rules": Rules::JCSA.to_string(),
        "start_sfen": INITIAL_SFEN_5,
        "nodes": [
            {"parent": null, "usi": null},
            {"parent": 0, "usi": "7i7h", "comment": "opening", "elapsed_ms": 1200},
            {"parent": 0, "usi": "6i6h"},
            {"parent": 1, "usi": "6d6e"}
        ],
        "metadata": {
            "played_at_ms": 1_798_761_600_000_u64,
            "black": "先手",
            "white": "後手",
            "result": "black_win",
            "termination": "resign",
            "time_control": {"kind": "byoyomi", "main_time_ms": 600_000, "byoyomi_ms": 10_000},
            "title": "第1局",
            "notes": "テスト棋譜"
        },
        "bookmarks": [{"node": 3, "label": "検討局面"}],
        "mate_records": []
    })
}

fn valid_mate_record_json(sfen: &str, line: &[&str]) -> Value {
    json!({
        "rules": "lishogi+exhaustion:none".parse::<Rules>().expect("valid rules").to_string(),
        "start_sfen": sfen,
        "mate_goal": "shortest",
        "mate_check": "all_royals",
        "mate_cook_extra_plies": 0,
        "result": "mate",
        "shortest": {"kind": "exact", "plies": line.len()},
        "principal_line": line,
        "mate_notes": []
    })
}

// --- B1-B6: Bundled Paths, Default Profile, and Manifest Verification ---

#[test]
fn resolve_bundled_paths_handles_windows_macos_and_linux_with_consecutive_spaces() {
    let root = std::env::temp_dir().join("My  Games").join("Minase  Dir");

    let win_exe = root.join("minase-desktop.exe");
    let win_v3 = resolve_bundled_paths(
        BundlePlatform::Windows,
        BundleArch::X86_64(X86EngineVariant::V3),
        &win_exe,
        STANDARD_NET_FILENAME,
    )
    .expect("valid Windows v3 bundle layout");
    assert_eq!(win_v3.engine_binary, root.join("minase-v3.exe"));
    assert_eq!(win_v3.resource_dir, root.join("resources"));
    assert_eq!(win_v3.eval_file_name.as_str(), STANDARD_NET_FILENAME);
    assert_eq!(
        win_v3.eval_file_path(),
        root.join("resources").join(STANDARD_NET_FILENAME)
    );

    let win_arm = resolve_bundled_paths(
        BundlePlatform::Windows,
        BundleArch::Aarch64,
        &win_exe,
        STANDARD_NET_FILENAME,
    )
    .expect("valid Windows ARM64 bundle layout");
    assert_eq!(win_arm.engine_binary, root.join("minase.exe"));

    let mac_app = root.join("Minase.app");
    let mac_exe = mac_app
        .join("Contents")
        .join("MacOS")
        .join("minase-desktop");
    let mac_v2 = resolve_bundled_paths(
        BundlePlatform::MacOs,
        BundleArch::X86_64(X86EngineVariant::V2),
        &mac_exe,
        STANDARD_NET_FILENAME,
    )
    .expect("valid macOS Intel bundle layout");
    assert_eq!(
        mac_v2.engine_binary,
        mac_app.join("Contents").join("MacOS").join("minase-v2")
    );
    assert_eq!(
        mac_v2.resource_dir,
        mac_app.join("Contents").join("Resources").join("resources")
    );

    let linux_exe = root.join("bin").join("minase-desktop");
    let linux_arm = resolve_bundled_paths(
        BundlePlatform::Linux,
        BundleArch::Aarch64,
        &linux_exe,
        STANDARD_NET_FILENAME,
    )
    .expect("valid Linux unpacked zip layout");
    assert_eq!(linux_arm.engine_binary, root.join("bin").join("minase"));
    assert_eq!(
        linux_arm.resource_dir,
        root.join("lib").join("Minase").join("resources")
    );
}

#[test]
fn resolve_bundled_paths_rejects_relative_paths_invalid_layouts_and_unsafe_net_names() {
    assert!(matches!(
        resolve_bundled_paths(
            BundlePlatform::Linux,
            BundleArch::Aarch64,
            Path::new("bin/minase-desktop"),
            STANDARD_NET_FILENAME,
        ),
        Err(BundleError::RelativeExecutable(_))
    ));

    let root = std::env::temp_dir().join("MinaseInvalidLayout");
    assert!(matches!(
        resolve_bundled_paths(
            BundlePlatform::MacOs,
            BundleArch::Aarch64,
            &root.join("minase-desktop"),
            STANDARD_NET_FILENAME,
        ),
        Err(BundleError::InvalidBundleLayout(_))
    ));
    assert!(matches!(
        resolve_bundled_paths(
            BundlePlatform::Linux,
            BundleArch::Aarch64,
            &root.join("sbin").join("minase-desktop"),
            STANDARD_NET_FILENAME,
        ),
        Err(BundleError::InvalidBundleLayout(_))
    ));

    let valid_linux_exe = root.join("bin").join("minase-desktop");
    for bad_name in [
        "",
        "sub/net.nnue",
        r"sub\net.nnue",
        "..",
        ".",
        "two  spaces.nnue",
        "tab\tname.nnue",
        "line\nbreak.nnue",
        " leading.nnue",
        "trailing.nnue ",
    ] {
        assert!(
            matches!(
                resolve_bundled_paths(
                    BundlePlatform::Linux,
                    BundleArch::Aarch64,
                    &valid_linux_exe,
                    bad_name,
                ),
                Err(BundleError::InvalidEvalFileName(_))
            ),
            "expected InvalidEvalFileName for {bad_name:?}"
        );
    }
}

#[test]
fn default_profile_threads_and_hash_follow_plan_bounds() {
    assert_eq!(DEFAULT_USI_HASH_MIB, 256);
    assert_eq!(default_threads_for_logical_cores(None).get(), 1);
    for (cores, expected) in [
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 2),
        (5, 2),
        (6, 3),
        (7, 3),
        (8, 4),
        (9, 4),
        (32, 4),
    ] {
        let actual = default_threads_for_logical_cores(NonZeroUsize::new(cores)).get();
        assert_eq!(actual, expected, "cores={cores}");
    }
}

#[test]
fn manifest_verifies_file_sha256_id_name_and_ready_network_hash() {
    let standard = EngineManifest::standard();
    assert_eq!(
        standard.expected_id_name,
        format!("minase {EXPECTED_ENGINE_VERSION}")
    );
    assert_eq!(standard.expected_net_sha256, STANDARD_NET_SHA256);

    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("missing.nnue");
    assert!(matches!(
        compute_and_verify_sha256(&missing, SAMPLE_SHA256),
        Err(BundleError::MissingEvalFile(_))
    ));

    let net_path = dir.path().join("sample.nnue");
    std::fs::write(&net_path, b"minase-test-bytes").expect("write sample");
    let expected_sample_sha = "97a85d815b0f85b49d1498fad17c314e8d851e73bfa044ee8260ced32f683f52";
    assert_eq!(
        compute_and_verify_sha256(&net_path, expected_sample_sha).expect("matching sha"),
        expected_sample_sha
    );
    assert!(matches!(
        compute_and_verify_sha256(&net_path, SAMPLE_SHA256),
        Err(BundleError::EvalFileSha256Mismatch { .. })
    ));

    let manifest = EngineManifest {
        expected_id_name: "minase 4.0.0-alpha.1".into(),
        expected_net_sha256: SAMPLE_SHA256.into(),
    };
    assert!(verify_handshake_id(&manifest, Some("minase 4.0.0-alpha.1")).is_ok());
    assert!(matches!(
        verify_handshake_id(&manifest, None),
        Err(BundleError::EngineIdMismatch { actual: None, .. })
    ));
    assert!(matches!(
        verify_handshake_id(&manifest, Some("minase 3.9.0")),
        Err(BundleError::EngineIdMismatch { .. })
    ));

    assert!(verify_ready_network_sha256(&manifest, &[SAMPLE_SHA256]).is_ok());
    assert!(matches!(
        verify_ready_network_sha256(&manifest, &[]),
        Err(BundleError::NetworkSha256Mismatch { .. })
    ));
    assert!(matches!(
        verify_ready_network_sha256(&manifest, &[SAMPLE_SHA256, SAMPLE_SHA256]),
        Err(BundleError::NetworkSha256Mismatch { .. })
    ));
    assert!(matches!(
        verify_ready_network_sha256(&manifest, &[STANDARD_NET_SHA256]),
        Err(BundleError::NetworkSha256Mismatch { .. })
    ));
}

// --- C1 & W1: CPU Dispatch (including XCR0) and WebView2 Version Selection ---

#[test]
fn x86_64_cpu_selection_requires_all_v3_flags_and_xcr0_for_v3_and_rejects_below_v2() {
    use X86EngineVariant::{V2, V3};

    assert_eq!(select_x86_64_engine_variant(FULL_X86_V3, None), Ok(V3));
    assert_eq!(select_x86_64_engine_variant(FULL_X86_V3, Some(V2)), Ok(V2));
    assert_eq!(select_x86_64_engine_variant(FULL_X86_V3, Some(V3)), Ok(V3));

    for missing_v3 in [
        X86CpuFeatures {
            avx: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            avx2: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            bmi1: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            bmi2: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            fma: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            f16c: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            lzcnt: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            movbe: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            xsave: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            osxsave: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            xcr0_avx: false,
            ..FULL_X86_V3
        },
    ] {
        assert_eq!(select_x86_64_engine_variant(missing_v3, None), Ok(V2));
        assert_eq!(select_x86_64_engine_variant(missing_v3, Some(V2)), Ok(V2));
        assert_eq!(
            select_x86_64_engine_variant(missing_v3, Some(V3)),
            Err(CpuSelectionError::RequestedVariantUnsupported)
        );
    }

    for missing_v2 in [
        X86CpuFeatures {
            sse3: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            ssse3: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            sse4_1: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            sse4_2: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            popcnt: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            cmpxchg16b: false,
            ..FULL_X86_V3
        },
        X86CpuFeatures {
            lahf_sahf: false,
            ..FULL_X86_V3
        },
    ] {
        assert_eq!(
            select_x86_64_engine_variant(missing_v2, None),
            Err(CpuSelectionError::UnsupportedBaseline)
        );
        assert_eq!(
            select_x86_64_engine_variant(missing_v2, Some(V2)),
            Err(CpuSelectionError::UnsupportedBaseline)
        );
    }
}

#[test]
fn webview2_and_console_probe_classification_cover_valid_missing_and_malformed_inputs() {
    assert_eq!(
        parse_webview2_version(Some("134.0.3124.51")).expect("valid version"),
        WebView2Version([134, 0, 3124, 51])
    );
    assert!(matches!(
        parse_webview2_version(None),
        Err(WebView2Error::Missing)
    ));
    assert!(matches!(
        parse_webview2_version(Some("")),
        Err(WebView2Error::Empty)
    ));
    assert!(matches!(
        parse_webview2_version(Some("0.0.0.0")),
        Err(WebView2Error::Zero)
    ));
    for bad in [
        "1.2.3",
        "1.2.3.4.5",
        "1..3.4",
        "1.a.3.4",
        "1.+2.3.4",
        "4294967296.0.0.0",
    ] {
        assert!(matches!(
            parse_webview2_version(Some(bad)),
            Err(WebView2Error::InvalidVersion(_))
        ));
    }
    assert_eq!(
        select_webview2_version(&[None, Some("0.0.0.0"), Some("120.0.1.2")])
            .expect("fallback to second hive"),
        WebView2Version([120, 0, 1, 2])
    );
    assert!(matches!(
        select_webview2_version(&[None, Some(""), Some("0.0.0.0")]),
        Err(WebView2Error::Missing)
    ));
    assert!(matches!(
        select_webview2_version(&[Some("corrupt"), None, Some("0.0.0.0")]),
        Err(WebView2Error::InvalidVersion(v)) if v == "corrupt"
    ));

    assert_eq!(classify_console_probe_code(0), ConsoleProbeState::Absent);
    assert_eq!(classify_console_probe_code(10), ConsoleProbeState::Headless);
    assert_eq!(
        classify_console_probe_code(20),
        ConsoleProbeState::HiddenWindow
    );
    assert_eq!(
        classify_console_probe_code(21),
        ConsoleProbeState::VisibleWindow
    );
    assert_eq!(classify_console_probe_code(99), ConsoleProbeState::Error);
    assert!(ConsoleProbeState::Absent.is_hwnd_absent());
    assert!(ConsoleProbeState::VisibleWindow.has_hwnd());
}

// --- T1: Injected-Timestamp Game Clock ---

#[test]
fn byoyomi_clock_enforces_exact_boundary_ponder_non_charging_and_monotonicity() {
    let setting = ClockSetting::Byoyomi {
        main_time_ms: 60_000,
        byoyomi_seconds: NonZeroU32::new(10).expect("10s byoyomi"),
    };
    let mut clock = GameClock::new(setting);
    assert_eq!(clock.remaining_ms(Color::Black), 60_000);
    assert_eq!(clock.remaining_ms(Color::White), 60_000);
    assert_eq!(
        clock.go_limits(),
        GoLimits::Byoyomi {
            btime_ms: 60_000,
            wtime_ms: 60_000,
            byoyomi_ms: NonZeroU64::new(10_000).expect("10s in ms"),
        }
    );
    assert_eq!(
        clock.usi_go_command(false),
        "go btime 60000 wtime 60000 byoyomi 10000"
    );

    // Exact boundary: 60_000 remaining + 10_000 byoyomi = 70_000 ms is accepted (remaining becomes 0).
    clock.start_turn(Color::Black, 1_000).expect("start black");
    assert_eq!(
        clock.start_turn(Color::White, 1_100),
        Err(ClockError::AlreadyActive)
    );
    assert_eq!(
        clock.check_timeout(999),
        Err(ClockError::TimeWentBackward {
            started_at_ms: 1_000,
            now_ms: 999
        })
    );
    assert_eq!(clock.check_timeout(71_000), Ok(None));
    assert_eq!(clock.check_timeout(71_001), Ok(Some(Color::Black)));
    assert_eq!(
        clock.complete_turn(71_000),
        Ok(TurnClockOutcome::Completed {
            side: Color::Black,
            elapsed_ms: 70_000,
            remaining_ms: 0,
        })
    );
    assert_eq!(clock.remaining_ms(Color::Black), 0);

    // Ponder elapsed time before ponder_hit is never charged; cancelled ponder deducts 0 ms.
    clock
        .start_ponder(Color::White)
        .expect("start white ponder");
    assert!(clock.is_pondering());
    clock.cancel_ponder().expect("cancel white ponder");
    assert_eq!(clock.remaining_ms(Color::White), 60_000);

    clock
        .start_ponder(Color::White)
        .expect("start white ponder again");
    clock.ponder_hit(100_000).expect("ponder hit at t=100_000");
    assert!(!clock.is_pondering());
    assert_eq!(
        clock.complete_turn(115_000),
        Ok(TurnClockOutcome::Completed {
            side: Color::White,
            elapsed_ms: 15_000,
            remaining_ms: 45_000,
        })
    );

    // Black is now in pure byoyomi (remaining_ms == 0): 10_000 ms succeeds, 10_001 ms forfeits.
    clock
        .start_turn(Color::Black, 200_000)
        .expect("start black byoyomi");
    assert_eq!(
        clock.complete_turn(210_000),
        Ok(TurnClockOutcome::Completed {
            side: Color::Black,
            elapsed_ms: 10_000,
            remaining_ms: 0,
        })
    );
    clock
        .start_turn(Color::Black, 300_000)
        .expect("start black forfeit turn");
    assert_eq!(
        clock.complete_turn(310_001),
        Ok(TurnClockOutcome::TimeForfeit {
            loser: Color::Black,
            elapsed_ms: 10_001,
        })
    );

    let fixed = GameClock::new(ClockSetting::FixedMovetime {
        movetime_ms: NonZeroU64::new(3_000).expect("3s"),
    });
    assert_eq!(
        fixed.go_limits(),
        GoLimits::Movetime {
            movetime_ms: NonZeroU64::new(3_000).expect("3s"),
        }
    );
    assert_eq!(fixed.usi_go_command(false), "go movetime 3000");
    assert_eq!(fixed.usi_go_command(true), "go ponder movetime 3000");
}

// --- U1-U3: Childless USI Protocol State Machine ---

fn make_ready_usi_session() -> UsiSessionState {
    let manifest = EngineManifest {
        expected_id_name: "minase 4.0.0-alpha.1".into(),
        expected_net_sha256: SAMPLE_SHA256.into(),
    };
    let (mut session, boot_cmds) = UsiSessionState::new(
        manifest,
        EvalFileName::standard(),
        EngineThreads::new(2).expect("2 threads"),
        EngineHashMib::new(16).expect("16 MiB"),
        Rules::JCSA,
    )
    .expect("create session");
    assert_eq!(boot_cmds, vec!["usi"]);

    let (cmds, events) = session
        .on_engine_line("id name minase 4.0.0-alpha.1")
        .expect("id name");
    assert!(cmds.is_empty());
    assert!(events.is_empty());

    let (cmds, events) = session.on_engine_line("usiok").expect("usiok");
    assert!(events.is_empty());
    assert_eq!(
        cmds,
        vec![
            format!("setoption name RuleSet value {}", Rules::JCSA),
            format!("setoption name EvalFile value {STANDARD_NET_FILENAME}"),
            "setoption name Threads value 2".to_owned(),
            "setoption name USI_Hash value 16".to_owned(),
            "isready".to_owned(),
        ]
    );

    let (cmds, events) = session
        .on_engine_line(&format!("info string network_sha256 {SAMPLE_SHA256}"))
        .expect("network sha line");
    assert!(cmds.is_empty());
    assert!(events.is_empty());

    let (cmds, events) = session.on_engine_line("readyok").expect("readyok");
    assert!(cmds.is_empty());
    assert_eq!(
        events,
        vec![UsiEvent::HandshakeReady {
            id_name: "minase 4.0.0-alpha.1".into(),
            network_sha256: SAMPLE_SHA256.into(),
        }]
    );
    session
}

#[test]
fn usi_handshake_rejects_id_mismatch_isready_error_and_eval_file_uses_bare_filename() {
    let manifest = EngineManifest {
        expected_id_name: "minase 4.0.0-alpha.1".into(),
        expected_net_sha256: SAMPLE_SHA256.into(),
    };
    let (mut bad_id_session, _) = UsiSessionState::new(
        manifest.clone(),
        EvalFileName::standard(),
        EngineThreads::MIN,
        EngineHashMib::MIN,
        Rules::JCSA,
    )
    .expect("create");
    bad_id_session
        .on_engine_line("id name minase 3.9.9")
        .expect("record mismatched id");
    assert!(matches!(
        bad_id_session.on_engine_line("usiok"),
        Err(UsiProtocolError::Bundle(
            BundleError::EngineIdMismatch { .. }
        ))
    ));

    let (mut session, _) = UsiSessionState::new(
        manifest,
        EvalFileName::standard(),
        EngineThreads::MIN,
        EngineHashMib::MIN,
        Rules::JCSA,
    )
    .expect("create");
    session
        .on_engine_line("id name minase 4.0.0-alpha.1")
        .expect("id");
    session.on_engine_line("usiok").expect("usiok");
    assert!(matches!(
        session.on_engine_line("info string error: failed to load network"),
        Err(UsiProtocolError::ReadyFailed(_))
    ));
}

#[test]
fn usi_state_machine_distinguishes_bestmove_resign_across_game_ponder_and_analysis() {
    let mut session = make_ready_usi_session();
    let one = MultiPvCount::MIN;
    let one_sec = GoLimits::Movetime {
        movetime_ms: NonZeroU64::new(1_000).expect("1s"),
    };
    let byoyomi_limits = GoLimits::Byoyomi {
        btime_ms: 50_000,
        wtime_ms: 50_000,
        byoyomi_ms: NonZeroU64::new(10_000).expect("10s"),
    };

    // 1. Active GameMove: bestmove resign triggers GameResign.
    let cmds = session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            limits: one_sec,
            multipv: one,
        })
        .expect("start game move");
    assert_eq!(cmds, vec!["position startpos", "go movetime 1000"]);
    let (_, events) = session
        .on_engine_line("bestmove resign")
        .expect("game resign");
    assert_eq!(events, vec![UsiEvent::GameResign { generation: 1 }]);
    session.mark_game_finished();

    // 2. Post-game rewind Analysis: sends gameover first, drains stop before next position, and consumes bestmove resign without resigning.
    let cmds = session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            multipv: MultiPvCount::new(3).expect("multipv 3"),
        })
        .expect("start post-game analysis");
    assert_eq!(
        cmds,
        vec![
            "gameover",
            "setoption name MultiPV value 3",
            "position startpos moves 7i7h",
            "go infinite",
        ]
    );
    assert!(session.is_searching());

    // Queueing a new analysis position while searching sends ONLY `stop` until old bestmove arrives.
    let stop_cmds = session
        .request_search(SearchRequest::Analysis {
            rules: Rules::LISHOGI,
            position: UsiPositionSpec::startpos(vec!["2i2h".into()]),
            multipv: one,
        })
        .expect("queue follow-up analysis with rule change");
    assert_eq!(stop_cmds, vec!["stop"]);
    assert!(session.is_stopping());

    // Duplicate-go error line during active stopping search emits warning without prematurely ending generation 2.
    let (warn_cmds, warn_events) = session
        .on_engine_line("info string error: go is already running")
        .expect("warning during active search");
    assert!(warn_cmds.is_empty());
    assert!(matches!(
        warn_events.as_slice(),
        [UsiEvent::ProtocolWarning { .. }]
    ));
    assert!(session.is_stopping());

    // Now old `bestmove resign` arrives: consumed as AnalysisStopped for gen 2, and launches queued Rules::LISHOGI search with usinewgame in exact order.
    let (next_cmds, events) = session
        .on_engine_line("bestmove resign")
        .expect("drain analysis bestmove resign");
    assert_eq!(
        events,
        vec![UsiEvent::AnalysisStopped {
            generation: 2,
            last_bestmove: "resign".into(),
        }]
    );
    assert_eq!(
        next_cmds,
        vec![
            format!("setoption name RuleSet value {}", Rules::LISHOGI),
            "usinewgame".to_owned(),
            "setoption name MultiPV value 1".to_owned(),
            "position startpos moves 2i2h".to_owned(),
            "go infinite".to_owned(),
        ]
    );

    // Stop analysis cleanly before testing Ponder.
    assert_eq!(session.stop_search().expect("stop analysis"), vec!["stop"]);
    session
        .on_engine_line("bestmove 7d7e")
        .expect("drain gen 3");

    // 3. Ponder miss (stop_search -> bestmove resign) produces SearchCancelled, NOT GameResign.
    let cmds = session
        .request_search(SearchRequest::Ponder {
            rules: Rules::LISHOGI,
            position: UsiPositionSpec::startpos(vec!["2i2h".into(), "7d7e".into()]),
            limits: byoyomi_limits,
            multipv: one,
        })
        .expect("start ponder");
    assert_eq!(
        cmds.last().map(String::as_str),
        Some("go ponder btime 50000 wtime 50000 byoyomi 10000")
    );
    assert_eq!(session.stop_search().expect("ponder miss"), vec!["stop"]);
    let (_, events) = session
        .on_engine_line("bestmove resign")
        .expect("cancelled ponder resign");
    assert_eq!(events, vec![UsiEvent::SearchCancelled { generation: 4 }]);

    // 4. Ponder hit upgrades generation in-place to GameMove so bestmove resign triggers GameResign.
    session
        .request_search(SearchRequest::Ponder {
            rules: Rules::LISHOGI,
            position: UsiPositionSpec::startpos(vec!["2i2h".into(), "8d8e".into()]),
            limits: byoyomi_limits,
            multipv: one,
        })
        .expect("start second ponder");
    assert_eq!(session.ponder_hit().expect("ponder hit"), vec!["ponderhit"]);
    let (_, events) = session
        .on_engine_line("bestmove resign")
        .expect("resign after ponderhit");
    assert_eq!(events, vec![UsiEvent::GameResign { generation: 5 }]);
}

#[test]
fn usi_mate_search_handles_stop_checkmate_infinite_natural_finish_and_gameover_discard() {
    let mut session = make_ready_usi_session();
    assert!(!session.alpha_beta_tt_released());

    // 1. Timed mate search interrupted by `stop` terminates on `checkmate timeout`.
    let cmds = session
        .request_search(SearchRequest::Mate {
            rules: Rules::JCSA,
            position: UsiPositionSpec::sfen(SINGLE_KING_MATE_SFEN_5, vec![]),
            goal: minase_desktop::kifu::MateGoal::Examine,
            check: minase_desktop::kifu::MateCheck::AllRoyals,
            cook_extra_plies: 2,
            limit_ms: NonZeroU64::new(5_000),
        })
        .expect("request mate search");
    assert!(cmds.contains(&"setoption name MateGoal value examine".to_owned()));
    assert!(cmds.contains(&"setoption name MateCheck value all_royals".to_owned()));
    assert!(cmds.contains(&"setoption name MateCookExtraPlies value 2".to_owned()));
    assert_eq!(cmds.last().map(String::as_str), Some("go mate 5000"));
    assert!(session.alpha_beta_tt_released());
    assert_eq!(session.stop_search().expect("stop mate"), vec!["stop"]);
    let (_, _) = session
        .on_engine_line("info string mate-stats verified=unknown core=unknown verification=not_started reason=stopped visits=42 nodes=10 research_nodes=0 verifier_positions=0 store_failures=0 researches=0 contradictions=0 reuses=0 core_us=100 verify_us=0 research_us=0 total_us=100")
        .expect("mate stats");
    let (_, events) = session
        .on_engine_line("checkmate timeout")
        .expect("checkmate timeout");
    assert!(matches!(
        events.as_slice(),
        [UsiEvent::MateFinished {
            summary,
            ..
        }] if summary.outcome == MateCheckmateOutcome::Timeout
    ));
    assert!(!session.is_searching());

    // 2. `go mate infinite` finishes naturally on `checkmate <moves>` without `stop`, parsing mate-shortest and mate-note per usi-extensions.md.
    let cmds = session
        .request_search(SearchRequest::Mate {
            rules: Rules::JCSA,
            position: UsiPositionSpec::sfen(SINGLE_KING_MATE_SFEN_5, vec![]),
            goal: minase_desktop::kifu::MateGoal::Examine,
            check: minase_desktop::kifu::MateCheck::AllRoyals,
            cook_extra_plies: 2,
            limit_ms: None,
        })
        .expect("request infinite mate");
    assert_eq!(cmds.last().map(String::as_str), Some("go mate infinite"));
    session
        .on_engine_line("info string mate-stats verified=mate core=mate verification=passed reason=none visits=5 nodes=2 research_nodes=0 verifier_positions=2 store_failures=0 researches=0 contradictions=0 reuses=0 core_us=10 verify_us=5 research_us=0 total_us=15")
        .expect("mate-stats");
    session
        .on_engine_line("info string mate-shortest status=exact plies=1 line=restored")
        .expect("mate-shortest");
    session
        .on_engine_line(
            "info string mate-note kind=longer_cook ply=0 move=7g7e plies=2 moves 7d7c 7e7c",
        )
        .expect("mate-note");
    session
        .on_engine_line("info string mate-notes status=complete selection=selected selection_reason=none examined_from=0 examined_reason=none branches=complete longer=complete longer_from=0 longer_reason=none variation=0 final_reply_variation=0 cook=0 non_limiting=0 same_length_attack=0 final_move_cook=0 longer_cook=1 undecided=0 not_same_length=0 shorter_variation=0 final_unescaping=0")
        .expect("mate-notes");
    let (_, events) = session
        .on_engine_line("checkmate 7g7d")
        .expect("natural checkmate");
    assert!(matches!(
        events.as_slice(),
        [UsiEvent::MateFinished { summary, .. }]
            if summary.outcome == MateCheckmateOutcome::Solved(vec!["7g7d".into()])
                && summary.shortest
                    == MateShortest::Exact {
                        plies: NonZeroU32::new(1).expect("1"),
                    }
                && summary.shortest_line == Some(MateLineStatus::Restored)
                && summary.shortest_reason.is_none()
                && summary.notes_summary.as_ref().is_some_and(|n| {
                    n.status == MateNotesStatus::Complete
                        && n.selection == Some(MateSelectionKind::Selected)
                })
                && summary.notes.len() == 1
                && summary.notes[0].ply == 0
                && summary.notes[0].alternative == "7g7e"
                && summary.notes[0].continuation == vec!["7d7c".to_owned(), "7e7c".to_owned()]
    ));

    // 3. `gameover` during active search discards search immediately and establishes an `isready` drain barrier so stale responses cannot leak into later searches.
    session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: MultiPvCount::MIN,
        })
        .expect("start analysis");
    assert!(session.is_searching());
    assert_eq!(
        session.send_gameover().expect("gameover during search"),
        vec!["gameover", "isready"]
    );
    assert!(!session.is_searching());
    assert!(!session.is_stopping());
    session
        .on_engine_line(&format!("info string network_sha256 {SAMPLE_SHA256}"))
        .expect("drain network sha");
    let (_, drain_events) = session
        .on_engine_line("readyok")
        .expect("complete gameover drain barrier");
    assert!(drain_events.is_empty());

    // Idle `gameover` requires no drain barrier because no search response can be in flight.
    assert_eq!(
        session.send_gameover().expect("idle gameover"),
        vec!["gameover"]
    );

    // 4. Idle `info string error:` yields CommandRejected.
    let (_, events) = session
        .on_engine_line("info string error: game already finished")
        .expect("idle rejection");
    assert_eq!(
        events,
        vec![UsiEvent::CommandRejected {
            message: "game already finished".into(),
        }]
    );
}

#[test]
fn usi_gameover_after_stop_drains_in_flight_bestmove_before_next_search_and_stopped_game_cancels() {
    let mut session = make_ready_usi_session();
    let one = MultiPvCount::MIN;
    let depth1 = GoLimits::Depth {
        depth: NonZeroU32::MIN,
    };

    // Stopping an active GameMove search turns any resulting bestmove (including resign) into SearchCancelled without marking game_finished.
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            limits: depth1,
            multipv: one,
        })
        .expect("start game move");
    assert_eq!(
        session.stop_search().expect("abort game search"),
        vec!["stop"]
    );
    let (_, events) = session
        .on_engine_line("bestmove resign")
        .expect("aborted game search resign");
    assert_eq!(events, vec![UsiEvent::SearchCancelled { generation: 1 }]);

    // Next search must NOT emit `gameover` because aborted game was not finished.
    let cmds = session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: one,
        })
        .expect("start analysis");
    assert_eq!(cmds, vec!["position startpos", "go infinite"]);
    assert_eq!(
        session.stop_search().expect("stop before gameover"),
        vec!["stop"]
    );

    // Now send_gameover while Stopping: old `bestmove` was already requested by `stop` and is in flight!
    assert_eq!(
        session.send_gameover().expect("gameover while stopping"),
        vec!["gameover", "isready"]
    );
    assert!(!session.is_searching());
    assert!(!session.is_stopping());

    // Queueing a new GameMove before `readyok` holds it behind the barrier.
    let queued_cmds = session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            limits: depth1,
            multipv: one,
        })
        .expect("queue search behind gameover barrier");
    assert!(queued_cmds.is_empty());

    // Stale `info` and stale `bestmove resign` arriving before `readyok` are discarded completely!
    let (c1, e1) = session
        .on_engine_line("info depth 4 score cp -25000 pv 6d6e")
        .expect("stale info");
    assert!(c1.is_empty() && e1.is_empty());
    let (c2, e2) = session
        .on_engine_line("bestmove resign")
        .expect("stale bestmove before readyok");
    assert!(c2.is_empty() && e2.is_empty());
    let (c3, e3) = session
        .on_engine_line(&format!("info string network_sha256 {SAMPLE_SHA256}"))
        .expect("sync network sha");
    assert!(c3.is_empty() && e3.is_empty());

    // Once `readyok` arrives, the queued search launches cleanly as generation 3.
    let (launch_cmds, launch_events) = session.on_engine_line("readyok").expect("barrier readyok");
    assert!(launch_events.is_empty());
    assert_eq!(
        launch_cmds,
        vec!["position startpos moves 7i7h", "go depth 1"]
    );
    let (_, final_events) = session
        .on_engine_line("bestmove 6d6e")
        .expect("real bestmove for gen 3");
    assert_eq!(
        final_events,
        vec![UsiEvent::GameBestMove {
            generation: 3,
            bestmove: "6d6e".into(),
            ponder: None,
        }]
    );
}

#[test]
fn usi_rejected_go_closes_generation_and_malformed_or_closed_states_fail_fast() {
    let mut session = make_ready_usi_session();
    let one = MultiPvCount::MIN;
    let depth1 = GoLimits::Depth {
        depth: NonZeroU32::MIN,
    };

    // Rejected `go` (engine remained idle and will never send bestmove) closes generation 1 with CommandRejected.
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            limits: depth1,
            multipv: one,
        })
        .expect("start");
    let (cmds, events) = session
        .on_engine_line("info string error: go requires a synchronized position")
        .expect("rejected go");
    assert!(cmds.is_empty());
    assert_eq!(
        events,
        vec![UsiEvent::CommandRejected {
            message: "go requires a synchronized position".into(),
        }]
    );
    assert!(!session.is_searching());

    // Subsequent search immediately starts instead of sending `stop` and hanging.
    let next_cmds = session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: one,
        })
        .expect("start after rejection");
    assert_eq!(next_cmds, vec!["position startpos", "go infinite"]);

    // Duplicate-go error does NOT close the active search.
    let (_, dup_events) = session
        .on_engine_line("info string error: go is already running")
        .expect("duplicate go warning");
    assert!(matches!(
        dup_events.as_slice(),
        [UsiEvent::ProtocolWarning { .. }]
    ));
    assert!(session.is_searching());

    // Bare `bestmove` without a move argument is rejected as MalformedResponse.
    assert!(matches!(
        session.on_engine_line("bestmove"),
        Err(UsiProtocolError::MalformedResponse(_))
    ));
    session.stop_search().expect("stop");
    session.on_engine_line("bestmove 7i7h").expect("drain");

    // Partial mate examination (`line=upper_bound` and `mate-notes status=not_started` or `partial`) is preserved distinctly from complete 0-note examination.
    session
        .request_search(SearchRequest::Mate {
            rules: Rules::JCSA,
            position: UsiPositionSpec::sfen(SINGLE_KING_MATE_SFEN_5, vec![]),
            goal: minase_desktop::kifu::MateGoal::Examine,
            check: minase_desktop::kifu::MateCheck::AllRoyals,
            cook_extra_plies: 0,
            limit_ms: NonZeroU64::new(100),
        })
        .expect("start mate");
    assert!(matches!(
        session.on_engine_line("checkmate"),
        Err(UsiProtocolError::MalformedResponse(_))
    ));
    session
        .on_engine_line(
            "info string mate-shortest status=exact plies=1 line=upper_bound reason=stopped",
        )
        .expect("partial shortest");
    session
        .on_engine_line("info string mate-notes status=not_started reason=stopped")
        .expect("not started notes");
    let (_, mate_events) = session
        .on_engine_line("checkmate 7g7d")
        .expect("checkmate after partial");
    assert!(matches!(
        mate_events.as_slice(),
        [UsiEvent::MateFinished { summary, .. }]
            if summary.shortest
                == MateShortest::Exact {
                    plies: NonZeroU32::new(1).expect("1"),
                }
                && summary.shortest_line == Some(MateLineStatus::UpperBound)
                && summary.shortest_reason.as_deref() == Some("stopped")
                && summary.notes_summary.as_ref().is_some_and(|n| {
                    n.status == MateNotesStatus::NotStarted
                        && n.selection.is_none()
                        && n.reason.as_deref() == Some("stopped")
                })
    ));

    // `send_quit` closes the session permanently.
    assert_eq!(session.send_quit(), vec!["quit"]);
    assert!(matches!(
        session.request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: one,
        }),
        Err(UsiProtocolError::InvalidState(_))
    ));
}

// --- K1-K2: Canonical Kifu v1 Schema, Duplicate/Unknown Rejection, Replay, and Score Perspective ---

#[test]
fn canonical_kifu_round_trips_all_v1_metadata_domains_branches_evaluations_and_mate_notes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let kifu_path = dir.path().join("record.json");

    for (termination, time_control) in [
        ("checkmate", json!({"kind": "none"})),
        (
            "royal_capture",
            json!({"kind": "fixed_movetime", "movetime_ms": 5000}),
        ),
        (
            "exhaustion",
            json!({"kind": "byoyomi", "main_time_ms": 600_000, "byoyomi_ms": 10_000}),
        ),
        (
            "bare_king",
            json!({"kind": "sudden_death", "main_time_ms": 300_000}),
        ),
        (
            "repetition_draw",
            json!({"kind": "fischer", "main_time_ms": 180_000, "increment_ms": 5_000}),
        ),
        (
            "perpetual_attack_loss",
            json!({"kind": "fixed_depth", "depth": 12}),
        ),
        (
            "time_forfeit",
            json!({"kind": "fixed_nodes", "nodes": 100_000}),
        ),
        ("max_plies", json!({"kind": "none"})),
        ("aborted", json!({"kind": "none"})),
    ] {
        let mut doc = valid_kifu_json();
        doc["metadata"]["termination"] = json!(termination);
        doc["metadata"]["time_control"] = time_control.clone();
        doc["nodes"][1]["evaluations"] = json!([
            {
                "score": {"kind": "cp", "value": 45},
                "bound": "exact",
                "perspective": "black",
                "depth": 10,
                "nodes": 12345,
                "multipv": 1,
                "pv": ["6d6e", "6i6h"],
                "engine": "minase 4.0.0-alpha.1",
                "net_sha256": SAMPLE_SHA256
            },
            {
                "score": {"kind": "mate", "sign": "+", "plies": 0},
                "bound": "lowerbound",
                "perspective": "black",
                "depth": 4,
                "nodes": 99,
                "multipv": 2,
                "pv": [],
                "engine": "minase 4.0.0-alpha.1"
            },
            {
                "score": {"kind": "mate", "sign": "-", "plies": 0},
                "bound": "upperbound",
                "perspective": "white",
                "depth": 4,
                "nodes": 99,
                "multipv": 3,
                "pv": [],
                "engine": "minase 4.0.0-alpha.1"
            }
        ]);
        let mut mate = valid_mate_record_json(&CAPTURE_SFEN_5.replace("/K11", "/12"), &["7g7d"]);
        mate["mate_goal"] = json!("examine");
        mate["mate_cook_extra_plies"] = json!(2);
        mate["mate_notes"] = json!([
            {
                "ply": 0,
                "alternative": "7g7e",
                "continuation": ["7d7c", "7e7c"],
                "detail": {"kind": "longer_cook", "plies": 2}
            }
        ]);
        doc["mate_records"] = json!([mate]);

        let parsed = Kifu::from_json(&doc.to_string()).expect("valid v1 kifu");
        parsed.save_file(&kifu_path).expect("atomic save kifu");
        let reloaded = Kifu::load_file(&kifu_path).expect("reload kifu");
        assert_eq!(
            reloaded.to_json().expect("json"),
            parsed.to_json().expect("json")
        );

        let reparsed_val: Value =
            serde_json::from_str(&reloaded.to_json().expect("serialize")).expect("valid json");
        assert_eq!(reparsed_val["metadata"]["termination"], json!(termination));
        assert_eq!(reparsed_val["metadata"]["time_control"], time_control);
        assert_eq!(reparsed_val["bookmarks"], doc["bookmarks"]);
        assert_eq!(
            reparsed_val["nodes"][1]["evaluations"],
            doc["nodes"][1]["evaluations"]
        );
        assert_eq!(reparsed_val["mate_records"], doc["mate_records"]);
    }
}

#[test]
fn canonical_kifu_rejects_duplicate_keys_unknown_fields_in_mate_notes_and_invalid_mate_rules() {
    // Duplicate key at top level and nested level
    assert!(matches!(
        Kifu::from_json(
            r#"{"format":"minase-chu-kifu","format":"minase-chu-kifu","schema_version":1,"rules":"lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard","start_sfen":"lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -","nodes":[{"parent":null,"usi":null}]}"#
        ),
        Err(KifuError::Json(_))
    ));

    // Unknown field inside MateNote and inside MateNote.detail (preventing #[serde(flatten)] bypass)
    for bad_note in [
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": [],
            "detail": {"kind": "final_move_cook"},
            "extra_outer": true
        }),
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": [],
            "detail": {"kind": "final_move_cook", "extra_inner": true}
        }),
    ] {
        let mut doc = valid_kifu_json();
        let mut mate = valid_mate_record_json(CAPTURE_SFEN_5, &["7g7d"]);
        mate["mate_notes"] = json!([bad_note]);
        doc["mate_records"] = json!([mate]);
        assert!(matches!(
            Kifu::from_json(&doc.to_string()),
            Err(KifuError::Json(_))
        ));
    }

    // Mate recurrence from diagram and Article 35 check rule (`all_royals` vs `any_royal`)
    let recurrence_diagram = "5k6/12/6R5/12/12/12/12/12/12/12/12/11K b - 1 -";
    let mut doc = valid_kifu_json();
    doc["mate_records"] = json!([valid_mate_record_json(
        recurrence_diagram,
        &["6c7c", "7a6a", "7c6c", "6a7a"]
    )]);
    assert!(matches!(
        Kifu::from_json(&doc.to_string()),
        Err(KifuError::MateRecurrence(4))
    ));

    let two_royals_diagram = "12/12/12/5k5+e/12/12/5R5R/12/12/12/12/K11 b - 1 -";
    let mut mate = valid_mate_record_json(
        two_royals_diagram,
        &["7g7e", "1d1c", "7e7d", "1c1b", "1g1b"],
    );
    doc["mate_records"] = json!([mate.clone()]);
    assert!(matches!(
        Kifu::from_json(&doc.to_string()),
        Err(KifuError::MateCheck)
    ));
    mate["mate_check"] = json!("any_royal");
    doc["mate_records"] = json!([mate]);
    assert!(Kifu::from_json(&doc.to_string()).is_ok());

    // Canonical Kifu ADR schema, tree, canonical-USI, and mate-note semantic rejections:
    let mut bad = valid_kifu_json();
    bad["format"] = json!("other-format");
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::Format)
    ));

    let mut bad = valid_kifu_json();
    bad["schema_version"] = json!(2);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::SchemaVersion(2))
    ));

    let mut bad = valid_kifu_json();
    bad["rules"] = json!("JCSA");
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::NonCanonicalRules)
    ));

    let mut bad = valid_kifu_json();
    bad["start_sfen"] = json!(INITIAL_SFEN_5.strip_suffix(" -").expect("4-field"));
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::NonCanonicalSfen)
    ));

    // Single-king diagram is rejected as standard game tree `start_sfen` in canonical `.json`.
    let mut bad = valid_kifu_json();
    bad["start_sfen"] = json!(SINGLE_KING_MATE_SFEN_5);
    bad["nodes"] = json!([{"parent": null, "usi": null}]);
    bad["bookmarks"] = json!([]);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::MissingSideRoyal(Color::Black))
    ));

    // Unknown fields at top level, node level, and metadata level.
    for mutated in [
        {
            let mut d = valid_kifu_json();
            d["unknown_top"] = json!(1);
            d
        },
        {
            let mut d = valid_kifu_json();
            d["nodes"][1]["unknown_node"] = json!(1);
            d
        },
        {
            let mut d = valid_kifu_json();
            d["metadata"]["unknown_meta"] = json!(1);
            d
        },
    ] {
        assert!(matches!(
            Kifu::from_json(&mutated.to_string()),
            Err(KifuError::Json(_))
        ));
    }

    // Root with move, parent >= index, duplicate sibling, noncanonical `7i7h=` in node.usi and evaluation.pv, illegal move, child after terminal royal capture, and out-of-range bookmark.
    let mut bad = valid_kifu_json();
    bad["nodes"][0]["usi"] = json!("7i7h");
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::Root)
    ));

    let mut bad = valid_kifu_json();
    bad["nodes"][1]["parent"] = json!(1);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::Node(1))
    ));

    let mut bad = valid_kifu_json();
    bad["nodes"][2]["usi"] = json!("7i7h");
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::DuplicateBranch(2))
    ));

    let mut bad = valid_kifu_json();
    bad["nodes"][1]["usi"] = json!("7i7h=");
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::NonCanonicalMove(_))
    ));

    let mut bad = valid_kifu_json();
    bad["nodes"][1]["evaluations"] = json!([{
        "score": {"kind": "cp", "value": 0},
        "bound": "exact",
        "perspective": "black",
        "depth": 1,
        "nodes": 1,
        "multipv": 1,
        "pv": ["7i7h="],
        "engine": "minase"
    }]);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::EvaluationPv(mv)) if mv == "7i7h="
    ));

    let mut bad = valid_kifu_json();
    bad["nodes"] = json!([
        {"parent": null, "usi": null},
        {"parent": 0, "usi": "7i7a"}
    ]);
    bad["bookmarks"] = json!([]);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::IllegalMove(_))
    ));

    let mut bad = valid_kifu_json();
    bad["start_sfen"] = json!(CAPTURE_SFEN_5);
    bad["nodes"] = json!([
        {"parent": null, "usi": null},
        {"parent": 0, "usi": "7g7d"},
        {"parent": 1, "usi": "12l11l"}
    ]);
    bad["bookmarks"] = json!([]);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::Terminal)
    ));

    let mut bad = valid_kifu_json();
    bad["bookmarks"] = json!([{"node": 99, "label": "oob"}]);
    assert!(matches!(
        Kifu::from_json(&bad.to_string()),
        Err(KifuError::Bookmark(99))
    ));

    // Mate-note semantic rejections per usi-extensions.md:
    // (a) `variation` on attacker's turn (ply 0) with empty continuation;
    // (b) `cook` with `merge != "none"` or at final ply;
    // (c) `non_limiting` with out-of-range `merge`;
    // (d) `longer_cook` with empty continuation.
    for invalid_note in [
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": [],
            "detail": {"kind": "variation", "merge": "none", "explored": true}
        }),
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": [],
            "detail": {"kind": "cook", "merge": "none", "explored": true}
        }),
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": ["7d7c", "7e7c"],
            "detail": {"kind": "longer_cook", "plies": 0}
        }),
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": [],
            "detail": {"kind": "longer_cook", "plies": 2}
        }),
    ] {
        let mut doc = valid_kifu_json();
        let mut mate = valid_mate_record_json(SINGLE_KING_MATE_SFEN_5, &["7g7d"]);
        mate["mate_goal"] = json!("examine");
        mate["mate_notes"] = json!([invalid_note]);
        doc["mate_records"] = json!([mate]);
        assert!(
            matches!(Kifu::from_json(&doc.to_string()), Err(KifuError::MateNote)),
            "expected MateNote rejection for {doc}"
        );
    }
}

#[test]
fn kifu_session_preserves_branches_replays_repetition_history_and_separates_single_king_diagrams() {
    // 4-field editor SFEN normalizes to 5-field canonical SFEN; single-king rejected for StandardGame, accepted for MateProblem.
    let four_field = INITIAL_SFEN_5.strip_suffix(" -").expect("strip 5th");
    assert_eq!(
        parse_editor_sfen(four_field, Rules::JCSA, DiagramKind::StandardGame)
            .expect("4-field standard"),
        INITIAL_SFEN_5
    );
    assert!(matches!(
        parse_editor_sfen(
            SINGLE_KING_MATE_SFEN_5,
            Rules::JCSA,
            DiagramKind::StandardGame
        ),
        Err(KifuError::MissingSideRoyal(Color::Black))
    ));
    assert_eq!(
        parse_editor_sfen(
            SINGLE_KING_MATE_SFEN_5,
            Rules::JCSA,
            DiagramKind::MateProblem
        )
        .expect("single-king mate diagram"),
        SINGLE_KING_MATE_SFEN_5
    );
    // Importing `position sfen <single-king> moves ...` in MateProblem mode must validate the RESULTING position after replaying moves.
    assert!(matches!(
        KifuSession::from_usi_or_sfen(
            &format!("position sfen {SINGLE_KING_MATE_SFEN_5} moves 7g7e"),
            Rules::JCSA,
            DiagramKind::MateProblem,
        ),
        Err(KifuError::MateRoyals)
    ));
    let mate_after_two_plies = KifuSession::from_usi_or_sfen(
        &format!("position sfen {SINGLE_KING_MATE_SFEN_5} moves 7g7e 7d7c"),
        Rules::JCSA,
        DiagramKind::MateProblem,
    )
    .expect("after two plies defender still has 1 royal");
    assert!(
        mate_after_two_plies
            .validate_for_mode(DiagramKind::MateProblem)
            .is_ok()
    );
    assert!(matches!(
        mate_after_two_plies.validate_for_mode(DiagramKind::StandardGame),
        Err(KifuError::MissingSideRoyal(Color::Black))
    ));

    // USI `position sfen ... moves ...` replays move history so `repetition:forbid-any` catches recurrence.
    let two_kings = "k11/12/12/12/12/12/12/12/12/12/12/11K b - 1";
    let mut session = KifuSession::from_usi_or_sfen(
        &format!("position sfen {two_kings} moves 1l2l 12a11a 2l1l"),
        Rules::HACHU,
        DiagramKind::StandardGame,
    )
    .expect("load USI position with moves");
    assert_eq!(
        session.kifu().start_sfen(),
        "k11/12/12/12/12/12/12/12/12/12/12/11K b - 1 -"
    );
    assert!(matches!(
        session.play_usi_move("11a12a", None),
        Err(KifuError::Game(GameError::IllegalMove {
            cause: IllegalMoveCause::Repetition,
            ..
        }))
    ));

    // Branch preservation: smallest child index is main line; playing existing sibling moves to it; playing new sibling appends without deleting!
    let kifu = Kifu::from_json(&valid_kifu_json().to_string()).expect("valid branching kifu");
    let mut session = KifuSession::from_kifu(kifu, None).expect("session from kifu");
    assert!(!session.is_dirty());
    assert_eq!(
        session.children_of(0).expect("root children"),
        vec![(1, "7i7h".into()), (2, "6i6h".into())]
    );
    assert_eq!(session.main_line_nodes(), vec![0, 1, 3]);

    // Playing existing move "6i6h" from root selects node 2 without adding a duplicate node.
    assert_eq!(
        session
            .play_usi_move("6i6h", None)
            .expect("existing branch"),
        2
    );
    assert_eq!(session.current_node(), 2);
    assert_eq!(session.kifu().node_count(), 4);
    assert!(!session.is_dirty());

    // Going back to root and playing a brand-new move "5i5h" appends node 4 while keeping nodes 1, 2, 3 intact!
    session.go_to_root();
    assert_eq!(
        session
            .play_usi_move("5i5h", Some(500))
            .expect("new branch"),
        4
    );
    assert_eq!(session.current_node(), 4);
    assert!(session.is_dirty());
    assert_eq!(
        session.children_of(0).expect("3 root children"),
        vec![(1, "7i7h".into()), (2, "6i6h".into()), (4, "5i5h".into())]
    );
    assert_eq!(
        session.to_usi_position_command(),
        format!("position sfen {INITIAL_SFEN_5} moves 5i5h")
    );

    // Metadata + evaluations remain preserved after saving to disk.
    let eval = Evaluation {
        score: Score::Cp {
            value: Centipawns::new(33).expect("cp"),
        },
        bound: Bound::Exact,
        perspective: Perspective::Black,
        depth: 8,
        nodes: 4000,
        multipv: MultiPvCount::MIN,
        pv: vec!["5d5e".into()],
        engine: "minase".into(),
        net_sha256: Some(NetSha256::try_from(SAMPLE_SHA256.to_owned()).expect("sha")),
    };
    session.record_evaluation(4, eval).expect("record eval");
    session.set_metadata(session.kifu().metadata().cloned().or_else(|| {
        Some(Metadata {
            title: Some("updated".into()),
            ..Metadata::default()
        })
    }));
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("branched.json");
    session.save_to(&out).expect("save session");
    assert!(!session.is_dirty());
    assert_eq!(session.path(), Some(out.as_path()));
    let reloaded = Kifu::load_file(&out).expect("reload");
    assert_eq!(reloaded.node_count(), 5);
    assert_eq!(reloaded.bookmarks().len(), 1);

    // Score perspective normalization: White scores flip sign (+0 <-> -0) and Lowerbound <-> Upperbound exactly once.
    assert_eq!(
        normalize_score_to_black(
            Score::Cp {
                value: Centipawns::new(-120).expect("cp"),
            },
            Bound::Lowerbound,
            Color::White
        ),
        (
            Score::Cp {
                value: Centipawns::new(120).expect("cp"),
            },
            Bound::Upperbound
        )
    );
    assert_eq!(
        normalize_score_to_black(
            Score::Mate {
                sign: MateSign::Positive,
                plies: 0
            },
            Bound::Exact,
            Color::White
        ),
        (
            Score::Mate {
                sign: MateSign::Negative,
                plies: 0
            },
            Bound::Exact
        )
    );
    assert_eq!(
        normalize_score_to_black(
            Score::Cp {
                value: Centipawns::new(-120).expect("cp"),
            },
            Bound::Lowerbound,
            Color::Black
        ),
        (
            Score::Cp {
                value: Centipawns::new(-120).expect("cp"),
            },
            Bound::Lowerbound
        )
    );
}

// --- P1 & CLI: Settings Persistence, Error Recovery Backup, and CLI Arguments ---

#[test]
fn settings_persistence_initializes_only_when_missing_rejects_corruption_and_backs_up_on_reset() {
    let app_dir = default_app_data_dir().expect(
        "default_app_data_dir must resolve OS user data directory for net.stepney141.minase",
    );
    assert_eq!(
        app_dir.file_name().and_then(|n| n.to_str()),
        Some("net.stepney141.minase")
    );
    let dir = tempfile::tempdir().expect("tempdir");
    // Use an uncreated nested app-data directory to verify first-run `save_settings` creates parent directories cleanly.
    let path = dir
        .path()
        .join("uncreated_data_root")
        .join("net.stepney141.minase")
        .join("settings.json");
    let cores = NonZeroUsize::new(8);

    // 1. Missing file initializes default settings in memory without error.
    let outcome = load_or_init_settings(&path, cores).expect("init missing settings");
    let mut settings = match outcome {
        SettingsLoadOutcome::InitializedDefault(defaults) => defaults,
        SettingsLoadOutcome::Loaded(_) => panic!("expected InitializedDefault when file missing"),
    };
    assert_eq!(settings.human_vs_ai.engine_threads.get(), 4);
    assert_eq!(settings.language, Language::Ja);

    // 2. Atomic save creates the missing app-data directory and reload preserves all edited fields.
    settings.language = Language::En;
    settings.sound_enabled = false;
    settings.rules = Rules::LISHOGI.into();
    save_settings(&path, &settings).expect("save settings into newly created app-data dir");
    assert_eq!(
        load_or_init_settings(&path, cores).expect("reload saved settings"),
        SettingsLoadOutcome::Loaded(settings.clone())
    );

    // Out-of-range engine limits (`threads > 256`, `usi_hash_mib > 65536`, `multipv > 35856`) are rejected at the settings boundary.
    let valid_raw = std::fs::read_to_string(&path).expect("read saved settings");
    for (needle, bad_replacement) in [
        ("\"engine_threads\": 4", "\"engine_threads\": 257"),
        ("\"usi_hash_mib\": 256", "\"usi_hash_mib\": 65537"),
        ("\"multipv\": 1", "\"multipv\": 35857"),
    ] {
        let out_of_range = valid_raw.replacen(needle, bad_replacement, 1);
        assert_ne!(out_of_range, valid_raw, "must replace {needle}");
        std::fs::write(&path, &out_of_range).expect("write out-of-range settings");
        assert!(
            matches!(
                load_or_init_settings(&path, cores),
                Err(PersistenceError::Json(_))
            ),
            "expected rejection for {bad_replacement}"
        );
    }

    // 3. Unknown schema_version, duplicate keys at any depth, unknown fields, and truncated JSON are strictly rejected without modifying the file!
    for (bad_content, expect_schema_err) in [
        (r#"{"schema_version": 2, "data": {}}"#, true),
        (
            r#"{"schema_version": 1, "schema_version": 1, "data": {}}"#,
            false,
        ),
        (
            r#"{"schema_version": 1, "data": {"unknown_key": true}}"#,
            false,
        ),
        ("{corrupted", false),
    ] {
        std::fs::write(&path, bad_content).expect("write bad settings");
        let err = load_or_init_settings(&path, cores).expect_err("must reject bad settings");
        if expect_schema_err {
            assert!(matches!(err, PersistenceError::SchemaVersion(2)));
        } else {
            assert!(matches!(err, PersistenceError::Json(_)));
        }
        assert_eq!(
            std::fs::read_to_string(&path).expect("read untouched file"),
            bad_content
        );
    }

    // 4. Nested duplicate key in generic versioned JSON is also rejected.
    let nested_path = dir.path().join("nested.json");
    save_versioned_json(&nested_path, &json!({"ok": [1, 2]})).expect("save generic");
    std::fs::write(
        &nested_path,
        r#"{"schema_version":1,"data":{"outer":{"dup":1,"dup":2}}}"#,
    )
    .expect("write nested dup");
    assert!(matches!(
        load_versioned_json::<Value>(&nested_path),
        Err(PersistenceError::Json(_))
    ));

    // 5. Explicit user-chosen backup_and_reset_settings preserves corrupted bytes in `<file>.<stamp>.bak`, refuses overwrite if backup already exists, and writes clean defaults.
    std::fs::write(&path, "{broken-user-file").expect("write broken");
    let parent_dir = path.parent().expect("settings parent");
    let (backup_path, reset_defaults) =
        backup_and_reset_settings(&path, "20270101-150000", cores).expect("backup and reset");
    assert_eq!(
        backup_path,
        parent_dir.join("settings.json.20270101-150000.bak")
    );
    assert_eq!(
        std::fs::read_to_string(&backup_path).expect("backup content"),
        "{broken-user-file"
    );
    assert_eq!(
        load_or_init_settings(&path, cores).expect("load reset settings"),
        SettingsLoadOutcome::Loaded(reset_defaults)
    );
    // Second reset with the exact same stamp must fail with BackupExists without overwriting `.bak`.
    std::fs::write(&path, "{broken-again").expect("write second broken");
    assert!(matches!(
        backup_and_reset_settings(&path, "20270101-150000", cores),
        Err(PersistenceError::BackupExists(_))
    ));
    assert_eq!(
        std::fs::read_to_string(&backup_path).expect("original backup preserved"),
        "{broken-user-file"
    );
}

#[test]
fn cli_parser_accepts_gui_and_self_test_and_rejects_incomplete_or_unknown_flags() {
    assert_eq!(parse_arguments::<_, &str>([]), Ok(LaunchMode::Gui));
    assert_eq!(
        parse_arguments([
            "--self-test",
            "--lang",
            "en",
            "--report-out",
            "report.json",
            "--test-net",
            "net.bin",
            "--engine-variant",
            "v2",
        ]),
        Ok(LaunchMode::SelfTest(SelfTestOptions {
            language: Language::En,
            report_out: "report.json".into(),
            test_net: Some("net.bin".into()),
            variant: Some(X86EngineVariant::V2),
        }))
    );
    for invalid in [
        &["--unknown"][..],
        &["--self-test"],
        &["--self-test", "--lang", "ja"],
        &["--lang", "fr"],
        &[
            "--self-test",
            "--lang",
            "ja",
            "--report-out",
            "out.json",
            "--engine-variant",
            "v9",
        ],
    ] {
        assert!(
            matches!(
                parse_arguments(invalid.iter().copied()),
                Err(ArgumentError::Unknown(_)
                    | ArgumentError::Value(_)
                    | ArgumentError::Combination)
            ),
            "expected CLI error for {invalid:?}"
        );
    }
}
