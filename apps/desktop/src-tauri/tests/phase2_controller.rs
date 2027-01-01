use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::Duration;

use minase_core::{Color, Rules};
use minase_desktop::bundle::{BundledPaths, EngineManifest, EvalFileName};
use minase_desktop::clock::GoLimits;
use minase_desktop::controller::{
    ControllerError, DesktopController, EngineDirective, MoveSoundKind, NavigationAction, SeatSlot,
    SettingsStatusDto, WorkspaceMode, format_evaluation_for_mover_series,
};
use minase_desktop::kifu::{
    Bound, Centipawns, DiagramKind, Evaluation, Kifu, KifuError, MateSign, NetSha256, Perspective,
    Score,
};
use minase_desktop::persistence::{
    EngineHashMib, EngineThreads, Language, MultiPvCount, PersistedTimeLimit, PlayerSideSelection,
};
use minase_desktop::runtime::DesktopEngineCoordinator;
use minase_desktop::usi::{SearchRequest, UsiEvent, UsiSearchInfo};
use serde_json::json;

const INITIAL_SFEN_5: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const SINGLE_KING_MATE_SFEN_5: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -";
const SAMPLE_SHA256: &str = "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";

fn required_engine_binary() -> PathBuf {
    let raw = std::env::var_os("MINASE_DESKTOP_TEST_ENGINE").unwrap_or_else(|| {
        panic!("MINASE_DESKTOP_TEST_ENGINE must point to a built minase executable")
    });
    let path = PathBuf::from(raw);
    assert!(path.is_absolute() && path.is_file());
    path
}

fn repo_test_network() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/minase/nets/test-layer-stack.bin")
        .canonicalize()
        .expect("canonicalize test-layer-stack.bin")
}

#[test]
fn corrupted_settings_block_startup_without_overwriting_and_recover_via_backup_reset() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings_path = dir.path().join("settings.json");
    std::fs::write(&settings_path, r#"{"schema_version": 99, "data": {}}"#).expect("write broken");

    let mut controller = DesktopController::open(settings_path.clone(), NonZeroUsize::new(8));
    let boot = controller.bootstrap();
    assert!(matches!(
        boot.settings_status,
        SettingsStatusDto::Corrupted { .. }
    ));
    assert!(boot.snapshot.is_none());
    // Corrupted file bytes must remain completely untouched prior to explicit user reset.
    assert_eq!(
        std::fs::read_to_string(&settings_path).expect("read untouched"),
        r#"{"schema_version": 99, "data": {}}"#
    );
    assert!(matches!(
        controller.snapshot(),
        Err(ControllerError::SettingsCorrupted)
    ));

    let recovered = controller
        .recover_corrupted_settings("20270101-160000")
        .expect("explicit backup and reset");
    assert!(matches!(
        recovered.settings_status,
        SettingsStatusDto::Ready { .. }
    ));
    assert!(recovered.snapshot.is_some());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("settings.json.20270101-160000.bak"))
            .expect("backup preserved"),
        r#"{"schema_version": 99, "data": {}}"#
    );
}

#[test]
fn free_play_preserves_branches_exposes_readonly_switcher_and_survives_language_reload() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings_path = dir.path().join("net.stepney141.minase/settings.json");
    let mut controller = DesktopController::open(settings_path.clone(), NonZeroUsize::new(8));
    let boot = controller.bootstrap();
    assert!(matches!(
        boot.settings_status,
        SettingsStatusDto::Ready { .. }
    ));

    let (snap, directives) = controller
        .switch_mode(WorkspaceMode::FreePlay, false)
        .expect("enter free play");
    assert!(directives.is_empty(), "free play must not spawn an engine");
    assert_eq!(snap.mode, WorkspaceMode::FreePlay);
    assert!(!snap.is_dirty);

    // Play 7i7h -> 6d6e, step back to root, and play 2i2h to create a second root branch.
    let (_, sound1, d1) = controller.play_move("7i7h", 100).expect("play 7i7h");
    assert_eq!(sound1, MoveSoundKind::Move);
    assert!(d1.is_empty());
    let (_, _, _) = controller.play_move("6d6e", 200).expect("play 6d6e");

    let at_root = controller
        .navigate(NavigationAction::Root)
        .expect("rewind to root");
    assert_eq!(at_root.displayed_ply, 0);
    assert_eq!(at_root.entries.len(), 2);

    let (branched, _, _) = controller.play_move("2i2h", 300).expect("play 2i2h branch");
    assert!(branched.is_dirty);
    assert_eq!(branched.displayed_ply, 1);

    // Rewinding to root now exposes 2 read-only branch choices (`7i7h` main line, `2i2h` sibling).
    let root_with_branches = controller
        .navigate(NavigationAction::Root)
        .expect("root with 2 children");
    assert_eq!(root_with_branches.branches_at_current.len(), 2);
    assert_eq!(root_with_branches.branches_at_current[0].usi, "7i7h");
    assert!(root_with_branches.branches_at_current[0].is_main_line);
    assert_eq!(root_with_branches.branches_at_current[1].usi, "2i2h");
    assert!(!root_with_branches.branches_at_current[1].is_main_line);

    // Switching to sibling branch node via SelectNode follows that branch; playing existing move `2i2h` from root does not duplicate nodes.
    let second_node = root_with_branches.branches_at_current[1].node;
    let selected = controller
        .navigate(NavigationAction::SelectNode(second_node))
        .expect("select second branch");
    assert_eq!(selected.current_node, second_node);
    assert_eq!(
        selected.entries.last().map(|e| e.usi.as_str()),
        Some("2i2h")
    );

    // H1 & M5: Changing rules on a non-empty kifu requires confirmation; once confirmed, subsequent update_settings (e.g. Threads) must NOT revert rules or wipe branches!
    assert!(matches!(
        controller.set_rules("lishogi", false),
        Err(ControllerError::ConfirmDiscardDirtyRequired)
    ));
    let after_rule_change = controller
        .set_rules("lishogi", true)
        .expect("confirmed rule change to lishogi");
    assert_eq!(after_rule_change.rules, Rules::LISHOGI.to_string());

    controller
        .play_move("7i7h", 400)
        .expect("7i7h under lishogi");
    controller.navigate(NavigationAction::Root).expect("root");
    controller
        .play_move("2i2h", 500)
        .expect("2i2h under lishogi");
    let second_node = controller.snapshot().expect("snap").current_node;
    let mut stale_settings = controller.settings().expect("settings").clone();
    stale_settings.rules = Rules::JCSA.into();
    stale_settings.human_vs_ai.engine_threads = EngineThreads::new(3).expect("3 threads");
    let after_settings_edit = controller
        .update_settings(stale_settings)
        .expect("update non-rule settings");
    assert_eq!(after_settings_edit.rules, Rules::LISHOGI.to_string());
    assert_eq!(
        controller
            .navigate(NavigationAction::Root)
            .expect("root")
            .branches_at_current
            .len(),
        2,
        "update_settings must never destroy kifu branches"
    );
    controller
        .navigate(NavigationAction::SelectNode(second_node))
        .expect("re-select second branch");

    // Language switch to English persists `en` to disk while keeping the unsaved branched kifu intact across WebView reload (`bootstrap()`).
    let (after_lang, lang_directives) = controller
        .set_language(Language::En, false)
        .expect("switch language to English");
    assert!(lang_directives.is_empty());
    assert!(after_lang.is_dirty);
    let reloaded_boot = controller.bootstrap();
    match reloaded_boot.settings_status {
        SettingsStatusDto::Ready { settings } => assert_eq!(settings.language, Language::En),
        other => panic!("expected Ready settings after language switch, got {other:?}"),
    }
    let reloaded_snap = reloaded_boot.snapshot.expect("snapshot preserved");
    assert!(reloaded_snap.is_dirty);
    assert_eq!(reloaded_snap.current_node, second_node);
}

#[test]
fn human_vs_ai_handles_ponder_hit_miss_byoyomi_forfeit_abort_confirmation_and_single_king_guard() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(8));

    // Configure Human = Black, Ponder = true, Byoyomi = 60s + 10s.
    let mut settings = controller.settings().expect("settings").clone();
    settings.human_vs_ai.human_side = PlayerSideSelection::Black;
    settings.human_vs_ai.ponder = true;
    settings.human_vs_ai.time_limit = PersistedTimeLimit::Byoyomi {
        main_time_ms: 60_000,
        byoyomi_seconds: NonZeroU32::new(10).expect("10s"),
    };
    controller
        .update_settings(settings)
        .expect("update settings");

    let (started, start_directives) = controller
        .start_human_vs_ai(false, 1_000)
        .expect("start human vs ai");
    assert!(started.match_summary.active);
    // Human is Black, so engine session is prepared without launching a search yet.
    assert!(start_directives.iter().any(|d| matches!(
        d,
        EngineDirective::EnsureSession {
            slot: SeatSlot::Primary,
            ..
        }
    )));
    assert!(
        !start_directives
            .iter()
            .any(|d| matches!(d, EngineDirective::Search { .. }))
    );

    // Switching mode during an active match WITHOUT confirmation must fail with ConfirmAbortRequired.
    assert!(matches!(
        controller.switch_mode(WorkspaceMode::FreePlay, false),
        Err(ControllerError::ConfirmAbortRequired)
    ));

    // Human plays 7i7h at t=5_000 -> starts White AI turn and emits Search(GameMove).
    let (after_human, _, human_directives) = controller
        .play_move("7i7h", 5_000)
        .expect("human plays 7i7h");
    assert_eq!(after_human.displayed_ply, 1);
    assert!(human_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::GameMove { .. }
        }
    )));

    // White AI emits SearchInfo (cp 80 from White's side-to-move viewpoint -> -80 from Black's viewpoint) and bestmove 6d6e ponder 2i2h.
    let (_, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(6),
                    seldepth: Some(8),
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(80).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(5000),
                    nps: Some(50000),
                    time_ms: Some(100),
                    pv: vec!["6d6e".into(), "2i2h".into()],
                },
            },
            7_000,
        )
        .expect("engine info");
    let (after_ai, ai_sound, ponder_directives) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::GameBestMove {
                generation: 1,
                bestmove: "6d6e".into(),
                ponder: Some("2i2h".into()),
            },
            8_000,
        )
        .expect("engine bestmove with ponder");
    let after_ai = after_ai.expect("snapshot after ai move");
    assert_eq!(ai_sound, Some(MoveSoundKind::Move));
    assert_eq!(after_ai.displayed_ply, 2);
    // For White's ply 2, eval_for_graph must be in mover (White) perspective `"cp 80"` so `eval-series.ts` flips it once to `-80`!
    assert_eq!(after_ai.entries[1].eval_for_graph.as_deref(), Some("cp 80"));
    assert!(ponder_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::Ponder { .. }
        }
    )));

    // 1. Ponder HIT: Human plays the exact predicted move `2i2h` at t=12_000 -> emits PonderHit!
    let (_, _, hit_directives) = controller
        .play_move("2i2h", 12_000)
        .expect("human plays predicted 2i2h");
    assert_eq!(
        hit_directives,
        vec![EngineDirective::PonderHit {
            slot: SeatSlot::Primary
        }]
    );

    // White AI replies `3d3e` with ponder `11i11h`.
    let (_, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::GameBestMove {
                generation: 2,
                bestmove: "3d3e".into(),
                ponder: Some("11i11h".into()),
            },
            14_000,
        )
        .expect("second ai reply");

    // 2. Ponder MISS: Human plays `5i5h` instead of `11i11h` at t=16_000 (Black has spent 4_000 + 4_000 + 2_000 = 10_000 ms -> btime_ms = 50_000; White has spent 3_000 + 2_000 = 5_000 ms -> wtime_ms = 55_000).
    let (_, _, miss_directives) = controller
        .play_move("5i5h", 16_000)
        .expect("human plays unpredicted 5i5h");
    assert!(miss_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::GameMove {
                limits: GoLimits::Byoyomi {
                    btime_ms: 50_000,
                    wtime_ms: 55_000,
                    ..
                },
                ..
            }
        }
    )));

    // 3. Clock timeout adjudication on tick: White AI has 55_000 ms remaining + 10_000 ms byoyomi = 65_000 ms budget from t=16_000 -> t=81_001 forfeits!
    assert!(
        controller
            .on_clock_tick(81_000)
            .expect("at boundary")
            .is_none()
    );
    let (forfeit_snap, forfeit_sound, forfeit_directives) = controller
        .on_clock_tick(81_001)
        .expect("past boundary")
        .expect("timeout transition");
    assert!(!forfeit_snap.match_summary.active);
    assert_eq!(
        forfeit_snap.match_summary.termination.as_deref(),
        Some("time_forfeit")
    );
    assert_eq!(forfeit_snap.match_summary.winner.as_deref(), Some("black"));
    assert_eq!(forfeit_sound, MoveSoundKind::GameEnd);
    assert!(forfeit_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Stop { .. } | EngineDirective::Gameover { .. }
    )));

    // After game end, switching to Mate Position Editor succeeds without abort confirmation; applying a single-king diagram marks dirty, blocks saving as a top-level standard `.json` kifu, and blocks direct transition to FreePlay or HumanVsAi!
    let mate_applied = controller
        .apply_editor_position(SINGLE_KING_MATE_SFEN_5, DiagramKind::MateProblem, true)
        .expect("apply single-king mate diagram");
    assert!(
        mate_applied.is_dirty,
        "applied editor position must be marked dirty"
    );
    assert!(matches!(
        controller.save_kifu(Some(&dir.path().join("invalid_single_king.json"))),
        Err(ControllerError::Kifu(KifuError::MissingSideRoyal(
            Color::Black
        )))
    ));
    assert!(matches!(
        controller.switch_mode(WorkspaceMode::FreePlay, false),
        Err(ControllerError::Kifu(KifuError::MissingSideRoyal(
            Color::Black
        )))
    ));
    assert!(matches!(
        controller.start_human_vs_ai(true, 90_000),
        Err(ControllerError::Kifu(KifuError::MissingSideRoyal(
            Color::Black
        )))
    ));
}

#[test]
fn editor_clipboard_dirty_guard_lossless_kifu_io_and_eval_series_perspective_work_cleanly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));

    // Preview 4-field SFEN + moves for PositionEditor, then import USI position and verify canonical 5-field SFEN export.
    let four_field = INITIAL_SFEN_5.strip_suffix(" -").expect("4-field");
    let preview = controller
        .preview_position(four_field, &["7i7h".into(), "6d6e".into()], "lishogi")
        .expect("preview position");
    assert_eq!(preview.boards.len(), 2);
    assert_eq!(preview.canonical_moves, vec!["7i7h", "6d6e"]);

    controller
        .import_sfen_or_usi(
            "position startpos moves 7i7h 6d6e",
            DiagramKind::StandardGame,
            false,
        )
        .expect("import USI position");
    let exported_sfen = controller
        .export_current_sfen()
        .expect("export 5-field sfen");
    assert_eq!(exported_sfen.split_whitespace().count(), 5);
    assert_eq!(
        controller.export_usi_position().expect("export usi"),
        format!("position sfen {INITIAL_SFEN_5} moves 7i7h 6d6e")
    );

    // Dirty guard: playing a move in FreePlay marks dirty, so new_kifu / open_kifu without confirm_discard_dirty=true fails with ConfirmDiscardDirtyRequired.
    controller
        .switch_mode(WorkspaceMode::FreePlay, false)
        .expect("free play");
    controller.play_move("2i2h", 100).expect("dirty move");
    assert!(matches!(
        controller.new_kifu(None, false),
        Err(ControllerError::ConfirmDiscardDirtyRequired)
    ));

    // Open a rich canonical `.json` kifu with branches, comments, bookmarks, metadata, and mate_records, add a move, save, and verify all unedited fields survive intact!
    let rich_doc = json!({
        "format": "minase-chu-kifu",
        "schema_version": 1,
        "rules": Rules::JCSA.to_string(),
        "start_sfen": INITIAL_SFEN_5,
        "nodes": [
            {"parent": null, "usi": null},
            {"parent": 0, "usi": "7i7h", "comment": "keep-comment"},
            {"parent": 0, "usi": "6i6h"}
        ],
        "metadata": {"title": "保存テスト", "black": "A", "white": "B"},
        "bookmarks": [{"node": 2, "label": "しおり保持"}],
        "mate_records": [{
            "rules": "lishogi+exhaustion:none".parse::<Rules>().expect("rules").to_string(),
            "start_sfen": SINGLE_KING_MATE_SFEN_5,
            "mate_goal": "shortest",
            "mate_check": "all_royals",
            "mate_cook_extra_plies": 0,
            "result": "mate",
            "shortest": {"kind": "exact", "plies": 1},
            "principal_line": ["7g7d"],
            "mate_notes": []
        }]
    });
    let kifu_file = dir.path().join("rich.json");
    std::fs::write(&kifu_file, rich_doc.to_string()).expect("write rich kifu");

    let opened = controller
        .open_kifu(&kifu_file, true)
        .expect("confirm discard and open rich kifu");
    assert!(!opened.is_dirty);
    assert_eq!(opened.branches_at_current.len(), 2);

    controller.play_move("5i5h", 500).expect("add third branch");
    let saved = controller.save_kifu(None).expect("save to existing path");
    assert!(!saved.is_dirty);

    let reloaded = Kifu::load_file(&kifu_file).expect("reload saved rich kifu");
    assert_eq!(reloaded.node_count(), 4);
    assert_eq!(
        reloaded.node(1).expect("node 1").comment.as_deref(),
        Some("keep-comment")
    );
    assert_eq!(reloaded.bookmarks().len(), 1);
    assert_eq!(reloaded.mate_records().len(), 1);
    assert_eq!(
        reloaded.metadata().and_then(|m| m.title.as_deref()),
        Some("保存テスト")
    );

    // Evaluation conversion contract for `eval-series.ts` (mover viewpoint, no leading `+` on cp, signed `+0`/`-0` on mate):
    let mk_eval = |score, perspective| Evaluation {
        score,
        bound: Bound::Exact,
        perspective,
        depth: 4,
        nodes: 100,
        multipv: MultiPvCount::MIN,
        pv: vec![],
        engine: "minase".into(),
        net_sha256: Some(NetSha256::try_from(SAMPLE_SHA256.to_owned()).expect("sha")),
    };
    assert_eq!(
        format_evaluation_for_mover_series(
            &mk_eval(
                Score::Cp {
                    value: Centipawns::new(45).expect("cp"),
                },
                Perspective::Black
            ),
            Color::Black
        ),
        "cp 45"
    );
    assert_eq!(
        format_evaluation_for_mover_series(
            &mk_eval(
                Score::Cp {
                    value: Centipawns::new(45).expect("cp"),
                },
                Perspective::Black
            ),
            Color::White
        ),
        "cp -45"
    );
    assert_eq!(
        format_evaluation_for_mover_series(
            &mk_eval(
                Score::Mate {
                    sign: MateSign::Positive,
                    plies: 0
                },
                Perspective::Black
            ),
            Color::White
        ),
        "mate -0"
    );
    assert_eq!(
        format_evaluation_for_mover_series(
            &mk_eval(
                Score::Cp {
                    value: Centipawns::new(-60).expect("cp"),
                },
                Perspective::SideToMove
            ),
            Color::Black
        ),
        "cp 60"
    );
}

#[test]
fn real_engine_coordinator_plays_ai_vs_ai_plies_and_reclaims_both_processes() {
    let engine_binary = required_engine_binary();
    let source_net = repo_test_network();
    let dir = tempfile::tempdir().expect("tempdir");
    let net_name = "test-layer-stack.bin";
    std::fs::copy(&source_net, dir.path().join(net_name)).expect("copy test net");

    let paths = BundledPaths {
        engine_binary,
        resource_dir: dir.path().to_path_buf(),
        eval_file_name: EvalFileName::try_from(net_name).expect("net name"),
    };
    let manifest = EngineManifest {
        expected_id_name: format!("minase {}", minase_desktop::bundle::EXPECTED_ENGINE_VERSION),
        expected_net_sha256: SAMPLE_SHA256.to_owned(),
    };
    let mut coordinator = DesktopEngineCoordinator::new(
        dir.path().join("settings.json"),
        NonZeroUsize::new(2),
        paths,
        manifest,
        Duration::from_secs(30),
    );
    let mut settings = coordinator
        .controller()
        .settings()
        .expect("settings")
        .clone();
    let fast_limit = PersistedTimeLimit::FixedMovetime {
        movetime_ms: NonZeroU64::new(50).expect("50ms"),
    };
    settings.ai_vs_ai.black.time_limit = fast_limit;
    settings.ai_vs_ai.black.threads = EngineThreads::MIN;
    settings.ai_vs_ai.black.usi_hash_mib = EngineHashMib::MIN;
    settings.ai_vs_ai.white.time_limit = fast_limit;
    settings.ai_vs_ai.white.threads = EngineThreads::MIN;
    settings.ai_vs_ai.white.usi_hash_mib = EngineHashMib::MIN;
    coordinator
        .controller_mut()
        .update_settings(settings)
        .expect("apply fast ai vs ai settings");

    let snap = coordinator
        .run_ai_vs_ai_plies(2, 1_000)
        .expect("play 2 AI vs AI plies with real bundled minase");
    assert_eq!(snap.entries.len(), 2);
    assert!(snap.entries[0].eval_for_graph.is_some());
    assert!(snap.entries[1].eval_for_graph.is_some());
    // Demonstrate explicit Depth limit remains part of GoLimits public contract.
    assert_eq!(
        GoLimits::Depth {
            depth: NonZeroU32::MIN
        }
        .usi_go_command(false),
        "go depth 1"
    );
    coordinator.shutdown_all().expect("reclaim both AI engines");
}
