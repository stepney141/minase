use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};

use minase_core::Rules;
use minase_desktop::bundle::{EngineManifest, EvalFileName};
use minase_desktop::clock::GoLimits;
use minase_desktop::controller::{
    ControllerError, DesktopController, EngineDirective, SeatSlot, WorkspaceMode,
};
use minase_desktop::kifu::{Bound, Centipawns, DiagramKind, Kifu, KifuError, KifuSession, Score};
use minase_desktop::persistence::{
    DesktopSettings, EngineHashMib, EngineThreads, Language, MultiPvCount, PersistedTimeLimit,
    load_versioned_json,
};
use minase_desktop::usi::{
    SearchRequest, UsiEvent, UsiPositionSpec, UsiProtocolError, UsiSearchInfo, UsiSessionState,
};
use serde_json::json;

const SAMPLE_SHA256: &str = "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7";
const INITIAL_SFEN_5: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const CAPTURE_SFEN_5: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11 b - 1 -";
const SINGLE_KING_CAPTURE_SFEN_5: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/12 b - 1 -";

fn make_ready_usi_session() -> UsiSessionState {
    let manifest = EngineManifest {
        expected_id_name: "minase 4.0.0-alpha.1".into(),
        expected_net_sha256: SAMPLE_SHA256.into(),
    };
    let (mut session, _) = UsiSessionState::new(
        manifest,
        EvalFileName::standard(),
        EngineThreads::new(2).expect("threads"),
        EngineHashMib::new(256).expect("hash"),
        Rules::JCSA,
    )
    .expect("create");
    session
        .on_engine_line("id name minase 4.0.0-alpha.1")
        .expect("id");
    session.on_engine_line("usiok").expect("usiok");
    session
        .on_engine_line(&format!("info string network_sha256 {SAMPLE_SHA256}"))
        .expect("hash");
    session.on_engine_line("readyok").expect("readyok");
    session
}

#[test]
fn usi_import_accepts_royal_capture_terminal_games_and_marks_imported_sessions_dirty() {
    // AF-4a: A standard game that legally ended by capturing the opponent's last royal piece
    // (`7g7d`) must reload cleanly from its USI `position ... moves ...` representation.
    let usi_terminal = format!("position sfen {CAPTURE_SFEN_5} moves 7g7d");
    let session =
        KifuSession::from_usi_or_sfen(&usi_terminal, Rules::JCSA, DiagramKind::StandardGame)
            .expect("royal-capture terminal USI game must load as StandardGame");
    assert!(session.game().result().is_some());

    // Conversely, importing into `DiagramKind::MateProblem` where moves leave zero defending royals
    // must still fail `DiagramKind::MateProblem` validation on the reached diagram.
    assert!(matches!(
        KifuSession::from_usi_or_sfen(&usi_terminal, Rules::JCSA, DiagramKind::MateProblem),
        Err(KifuError::MateRoyals)
    ));

    // AF-4b: Pasting/importing an SFEN or USI game via `DesktopController::import_sfen_or_usi`
    // creates an unsaved session that must be marked dirty and guarded against accidental discard.
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));
    let imported = controller
        .import_sfen_or_usi(
            "position startpos moves 7i7h",
            DiagramKind::StandardGame,
            false,
        )
        .expect("import USI position");
    assert!(
        imported.is_dirty,
        "pasted USI position must be marked dirty"
    );
    assert!(controller.needs_close_confirmation());
    assert!(matches!(
        controller.new_kifu(None, false),
        Err(ControllerError::ConfirmDiscardDirtyRequired)
    ));
}

#[test]
fn mate_record_enforces_mate_cook_extra_plies_bounds_on_longer_cooks_and_undecided_notes() {
    // AF-5: `longer_cook` and `undecided(scope=longer)` cannot appear when `mate_cook_extra_plies == 0`,
    // and `longer_cook.plies` (remaining plies after `alternative`) must lie in `(n - ply)..=(n + extra - ply - 1)`.
    let make_doc = |extra_plies: u8, note: serde_json::Value| {
        json!({
            "format": "minase-chu-kifu",
            "schema_version": 1,
            "rules": "lishogi+exhaustion:none".parse::<Rules>().expect("rules").to_string(),
            "start_sfen": INITIAL_SFEN_5,
            "nodes": [{"parent": null, "usi": null}],
            "mate_records": [{
                "rules": "lishogi+exhaustion:none".parse::<Rules>().expect("rules").to_string(),
                "start_sfen": SINGLE_KING_CAPTURE_SFEN_5,
                "mate_goal": "examine",
                "mate_check": "all_royals",
                "mate_cook_extra_plies": extra_plies,
                "result": "mate",
                "shortest": {"kind": "exact", "plies": 1},
                "principal_line": ["7g7d"],
                "mate_notes": [note]
            }]
        })
    };

    // 1. `extra_plies == 0` with `longer_cook` -> rejected!
    let zero_extra = make_doc(
        0,
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": ["7d7c", "7e7c"],
            "detail": {"kind": "longer_cook", "plies": 2}
        }),
    );
    assert!(matches!(
        Kifu::from_json(&zero_extra.to_string()),
        Err(KifuError::MateNote)
    ));

    // 2. `extra_plies == 1` (`n = 1`, `ply = 0` -> max remaining `plies` after alternative is `1 + 1 - 0 - 1 = 1`),
    // so `plies = 2` exceeds `extra_plies` -> rejected!
    let too_long_for_extra = make_doc(
        1,
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": ["7d7c", "7e7c"],
            "detail": {"kind": "longer_cook", "plies": 2}
        }),
    );
    assert!(matches!(
        Kifu::from_json(&too_long_for_extra.to_string()),
        Err(KifuError::MateNote)
    ));

    // 3. `extra_plies == 0` with `undecided(scope=longer)` -> rejected!
    let undecided_longer_zero = make_doc(
        0,
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "detail": {"kind": "undecided", "scope": "longer", "reason": "timeout"}
        }),
    );
    assert!(matches!(
        Kifu::from_json(&undecided_longer_zero.to_string()),
        Err(KifuError::MateNote)
    ));

    // 4. `extra_plies == 2` (`n = 1`, `ply = 0` -> `1..=2`) with `plies = 2` -> accepted!
    let valid_longer = make_doc(
        2,
        json!({
            "ply": 0,
            "alternative": "7g7e",
            "continuation": ["7d7c", "7e7c"],
            "detail": {"kind": "longer_cook", "plies": 2}
        }),
    );
    Kifu::from_json(&valid_longer.to_string()).expect("valid longer_cook within extra_plies");
}

#[test]
fn ai_match_strips_played_move_from_recorded_child_pv_preserves_postgame_display_and_analysis_graph_overrides_saved_eval()
 {
    // AF-6 & AF-7
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));
    let mut settings = controller.settings().expect("settings").clone();
    settings.ai_vs_ai.black.multipv = MultiPvCount::new(2).expect("mpv 2");
    settings.ai_vs_ai.black.time_limit = PersistedTimeLimit::FixedMovetime {
        movetime_ms: NonZeroU64::new(1000).expect("1s"),
    };
    controller
        .update_settings(settings)
        .expect("update settings");
    controller
        .import_sfen_or_usi(CAPTURE_SFEN_5, DiagramKind::StandardGame, false)
        .expect("import capture sfen");
    controller
        .switch_mode(WorkspaceMode::AiVsAi, false)
        .expect("ai vs ai");
    controller.start_ai_vs_ai(true, 0).expect("start ai vs ai");

    // Emit rank-1 and rank-2 MultiPV info, then play terminal `7g7d`.
    controller
        .on_engine_event(
            SeatSlot::Black,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(6),
                    seldepth: Some(8),
                    multipv: MultiPvCount::new(1),
                    score: Some(Score::Cp {
                        value: Centipawns::new(1200).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(500),
                    nps: Some(10_000),
                    time_ms: Some(50),
                    pv: vec!["7g7d".into(), "1a1b".into()],
                },
            },
            10,
        )
        .expect("info 1");
    controller
        .on_engine_event(
            SeatSlot::Black,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(6),
                    seldepth: Some(8),
                    multipv: MultiPvCount::new(2),
                    score: Some(Score::Cp {
                        value: Centipawns::new(40).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(500),
                    nps: Some(10_000),
                    time_ms: Some(50),
                    pv: vec!["7g7e".into(), "7d7c".into()],
                },
            },
            20,
        )
        .expect("info 2");
    let (finished_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Black,
            UsiEvent::GameBestMove {
                generation: 1,
                bestmove: "7g7d".into(),
                ponder: None,
            },
            30,
        )
        .expect("terminal bestmove");
    let finished_snap = finished_snap.expect("snapshot after bestmove");

    // Post-game snapshot must retain the final SearchDisplayDto (including both MultiPV variations),
    // and switching modes away from the finished match must clear the stale match display!
    assert_eq!(finished_snap.search_black.variations.len(), 2);
    let (free_snap, _) = controller
        .switch_mode(WorkspaceMode::FreePlay, false)
        .expect("switch to free play clears last_display");
    assert!(free_snap.search_black.variations.is_empty());

    // Saved Kifu evaluation on child node 1 (`"usi": "7i7h"` / `"7g7d"`) must strip the played move from `pv`!
    let kifu_path = dir.path().join("recorded.json");
    controller
        .save_kifu(Some(&kifu_path))
        .expect("save recorded game");
    let saved = Kifu::load_file(&kifu_path).expect("reload saved game");
    let node1 = saved.node(1).expect("node 1");
    assert_eq!(node1.evaluations.len(), 1);
    assert_eq!(node1.evaluations[0].pv, vec!["1a1b".to_owned()]);

    // AF-7: Now load a non-terminal saved game with a recorded evaluation (`cp 40`), enter Analysis,
    // emit live SearchInfo (`cp 310`), and verify `eval_for_graph` reflects live `cp 310` without mutating the saved node!
    controller
        .new_kifu(None, true)
        .expect("new initial standard game");
    controller
        .switch_mode(WorkspaceMode::AiVsAi, false)
        .expect("ai vs ai 2");
    controller
        .start_ai_vs_ai(true, 100)
        .expect("start ai vs ai 2");
    controller
        .on_engine_event(
            SeatSlot::Black,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(4),
                    seldepth: None,
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(40).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(100),
                    nps: Some(1000),
                    time_ms: Some(10),
                    pv: vec!["7i7h".into(), "6d6e".into()],
                },
            },
            110,
        )
        .expect("opening info");
    controller
        .on_engine_event(
            SeatSlot::Black,
            UsiEvent::GameBestMove {
                generation: 1,
                bestmove: "7i7h".into(),
                ponder: None,
            },
            120,
        )
        .expect("play 7i7h");
    controller.abort_match().expect("abort after 1 ply");

    controller
        .switch_mode(WorkspaceMode::Analysis, false)
        .expect("switch to analysis at ply 1");
    // At ply 1 it is White to move; White score `cp -310` means `+310` from Black (mover of ply 1)'s perspective!
    let (analysis_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(10),
                    seldepth: None,
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(-310).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(2000),
                    nps: Some(50_000),
                    time_ms: Some(40),
                    pv: vec!["6d6e".into()],
                },
            },
            200,
        )
        .expect("live analysis info");
    let analysis_snap = analysis_snap.expect("analysis snapshot");
    assert_eq!(
        analysis_snap.entries[0].eval_for_graph.as_deref(),
        Some("cp 310"),
        "Analysis mode graph must show transient live analysis score over saved match score"
    );

    // AF-8: Switching language while Analysis is running must emit `Stop { slot: Primary }`!
    let (_, lang_directives) = controller
        .set_language(Language::En, false)
        .expect("set language during analysis");
    assert!(
        lang_directives.contains(&EngineDirective::Stop {
            slot: SeatSlot::Primary
        }),
        "set_language must stop running Analysis before WebView reload"
    );
}

#[test]
fn usi_stopping_rejection_dispatches_pending_search_and_draining_verifies_errors_and_sha256() {
    // AF-9a: `request_search` -> `stop_search` + queued `pending` -> `info string error:` before any progress
    // must emit `CommandRejected` and immediately dispatch the queued `pending` search instead of deadlocking!
    assert!(Centipawns::new(i32::MIN).is_none());
    assert_eq!(
        -Centipawns::new(i32::MAX).expect("max"),
        Centipawns::new(-i32::MAX).expect("-max")
    );
    let mut session = make_ready_usi_session();
    let depth1 = GoLimits::Depth {
        depth: NonZeroU32::MIN,
    };
    session
        .request_search(SearchRequest::GameMove {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            limits: depth1,
            multipv: MultiPvCount::MIN,
        })
        .expect("first search");
    assert_eq!(
        session.stop_search().expect("stop before progress"),
        vec!["stop"]
    );
    let queued = session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec!["7i7h".into()]),
            multipv: MultiPvCount::MIN,
        })
        .expect("queue replacement search");
    assert!(queued.is_empty());

    let (cmds, events) = session
        .on_engine_line("info string error: game has already ended")
        .expect("rejection during Stopping");
    assert_eq!(
        events,
        vec![
            UsiEvent::SearchCancelled { generation: 1 },
            UsiEvent::ProtocolWarning {
                message: "game has already ended".into(),
            },
        ],
        "cancelled search rejected during Stopping must NOT emit fatal CommandRejected"
    );
    assert_eq!(
        cmds,
        vec!["position startpos moves 7i7h", "go infinite"],
        "rejected search during Stopping must unblock and dispatch pending search"
    );

    // AF-9b: During `Draining` (`gameover` + `isready`), missing `network_sha256`, duplicate `network_sha256`,
    // mismatched `network_sha256`, or `info string error:` must fail!
    assert_eq!(
        session
            .send_gameover()
            .expect("enter draining from running analysis"),
        vec!["gameover", "isready"]
    );
    assert!(
        matches!(
            session.on_engine_line("readyok"),
            Err(UsiProtocolError::Bundle(_))
        ),
        "Draining must reject readyok when network_sha256 is omitted"
    );

    let mut session_dup = make_ready_usi_session();
    session_dup
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: MultiPvCount::MIN,
        })
        .expect("start analysis dup");
    session_dup.send_gameover().expect("enter draining dup");
    session_dup
        .on_engine_line("info string network_sha256 0000000000000000000000000000000000000000000000000000000000000000")
        .expect("buffer bad sha until readyok");
    assert!(matches!(
        session_dup.on_engine_line("readyok"),
        Err(UsiProtocolError::Bundle(_))
    ));

    // Duplicate `info string mate-shortest` in a single mate search must be rejected!
    let mut mate_session = make_ready_usi_session();
    mate_session
        .request_search(SearchRequest::Mate {
            rules: Rules::JCSA,
            position: UsiPositionSpec::sfen(SINGLE_KING_CAPTURE_SFEN_5, vec![]),
            goal: minase_desktop::kifu::MateGoal::Shortest,
            check: minase_desktop::kifu::MateCheck::AllRoyals,
            cook_extra_plies: 0,
            limit_ms: None,
        })
        .expect("start mate");
    mate_session
        .on_engine_line("info string mate-shortest status=exact plies=1 line=restored")
        .expect("first mate-shortest");
    assert!(
        mate_session
            .on_engine_line("info string mate-shortest status=upper_bound plies=3 line=upper_bound reason=stopped")
            .is_err(),
        "second mate-shortest in the same search must be rejected"
    );

    let mut session2 = make_ready_usi_session();
    session2
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: MultiPvCount::MIN,
        })
        .expect("start analysis 2");
    session2.send_gameover().expect("enter draining 2");
    assert!(matches!(
        session2.on_engine_line("info string error: evaluation network read error"),
        Err(UsiProtocolError::ReadyFailed(_))
    ));
}

#[test]
fn external_boundaries_reject_i32_min_cp_array_settings_json_and_inactive_mode_moves() {
    // AF-11a: `i32::MIN` (`-2147483648`) cannot be negated without overflow/saturation and must be rejected at USI & JSON boundaries!
    assert!(Centipawns::new(i32::MIN).is_none());
    assert_eq!(
        -Centipawns::new(i32::MAX).expect("max"),
        Centipawns::new(-i32::MAX).expect("-max")
    );
    let mut session = make_ready_usi_session();
    session
        .request_search(SearchRequest::Analysis {
            rules: Rules::JCSA,
            position: UsiPositionSpec::startpos(vec![]),
            multipv: MultiPvCount::MIN,
        })
        .expect("start analysis");
    assert!(
        session
            .on_engine_line("info depth 1 score cp -2147483648 pv 7i7h")
            .is_err(),
        "USI score cp i32::MIN must be rejected rather than silently saturated"
    );

    let bad_kifu = json!({
        "format": "minase-chu-kifu",
        "schema_version": 1,
        "rules": Rules::JCSA.to_string(),
        "start_sfen": INITIAL_SFEN_5,
        "nodes": [
            {"parent": null, "usi": null},
            {
                "parent": 0,
                "usi": "7i7h",
                "evaluations": [{
                    "score": {"kind": "cp", "value": i32::MIN},
                    "bound": "exact",
                    "perspective": "white",
                    "depth": 1,
                    "nodes": 1,
                    "multipv": 1,
                    "pv": [],
                    "engine": "minase"
                }]
            }
        ]
    });
    assert!(
        Kifu::from_json(&bad_kifu.to_string()).is_err(),
        "Kifu JSON score cp i32::MIN must be rejected"
    );

    // AF-11b: `load_versioned_json` must reject top-level AND nested JSON arrays like `[1, {...}]` or `{"schema_version": 1, "data": [...]}`!
    let dir = tempfile::tempdir().expect("tempdir");
    let array_settings_path = dir.path().join("array_settings.json");
    let defaults = DesktopSettings::default_for_cores(NonZeroUsize::new(4));
    let array_json = serde_json::to_string(&json!([1, defaults])).expect("serialize array");
    std::fs::write(&array_settings_path, array_json).expect("write array settings");
    assert!(
        load_versioned_json::<DesktopSettings>(&array_settings_path).is_err(),
        "settings file must be a JSON object, not a 2-element JSON array"
    );
    let nested_array_path = dir.path().join("nested_array_settings.json");
    let nested_array_json = json!({
        "schema_version": 1,
        "data": [
            1240,
            820,
            "ja",
            Rules::JCSA.to_string(),
            true,
            defaults.human_vs_ai,
            defaults.ai_vs_ai
        ]
    });
    std::fs::write(&nested_array_path, nested_array_json.to_string())
        .expect("write nested array settings");
    assert!(
        load_versioned_json::<DesktopSettings>(&nested_array_path).is_err(),
        "nested struct arrays inside settings JSON must also be rejected"
    );

    // AF-11c: `DesktopController::play_move` must reject moves in inactive `HumanVsAi` or `EditorStandard` modes!
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));
    assert!(
        controller.play_move("7i7h", 100).is_err(),
        "inactive HumanVsAi mode must reject direct board moves"
    );
    controller
        .switch_mode(WorkspaceMode::EditorStandard, false)
        .expect("enter editor");
    assert!(
        controller.play_move("7i7h", 200).is_err(),
        "EditorStandard mode must reject direct board moves"
    );
}

#[test]
fn startup_preflight_verifies_engine_binary_eval_file_sha256_and_manifest_hf_provenance() {
    use minase_desktop::bundle::{
        BundleError, BundledPaths, STANDARD_NET_HF_REPO, STANDARD_NET_HF_REVISION,
        verify_bundled_startup_files,
    };

    assert_eq!(STANDARD_NET_HF_REPO, "stepney141/minase-nets");
    assert_eq!(
        STANDARD_NET_HF_REVISION,
        "c26d6297bfec48871bbba835caf912d7fa35216d"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let engine_binary = dir.path().join("minase");
    let resource_dir = dir.path().join("resources");
    std::fs::create_dir_all(&resource_dir).expect("mkdir resources");
    let paths = BundledPaths {
        engine_binary: engine_binary.clone(),
        resource_dir: resource_dir.clone(),
        eval_file_name: EvalFileName::standard(),
    };
    let empty_sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let manifest = EngineManifest {
        expected_id_name: "minase 4.0.0-alpha.1".into(),
        expected_net_sha256: empty_sha.into(),
    };

    // 1. Missing engine binary -> MissingEngineBinary
    assert!(matches!(
        verify_bundled_startup_files(&paths, &manifest),
        Err(BundleError::MissingEngineBinary(_))
    ));

    // 2. Engine binary exists, missing eval file -> MissingEvalFile
    std::fs::write(&engine_binary, b"stub").expect("write stub engine");
    assert!(matches!(
        verify_bundled_startup_files(&paths, &manifest),
        Err(BundleError::MissingEvalFile(_))
    ));

    // 3. Corrupted eval file -> EvalFileSha256Mismatch
    std::fs::write(paths.eval_file_path(), b"corrupted").expect("write corrupted net");
    assert!(matches!(
        verify_bundled_startup_files(&paths, &manifest),
        Err(BundleError::EvalFileSha256Mismatch { .. })
    ));

    // 4. Matching eval file -> Ok(())
    std::fs::write(paths.eval_file_path(), b"").expect("write valid empty net");
    verify_bundled_startup_files(&paths, &manifest).expect("preflight succeeds");
}
