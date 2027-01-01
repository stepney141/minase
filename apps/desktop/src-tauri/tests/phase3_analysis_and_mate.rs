use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::Duration;

use minase_core::Color;
use minase_desktop::bundle::{BundledPaths, EngineManifest, EvalFileName};
use minase_desktop::controller::{
    AnalysisStatusDto, ControllerError, DesktopController, EngineDirective, MateSearchOptionsDto,
    MateStatusDto, NavigationAction, SeatSlot, WorkspaceMode,
};
use minase_desktop::engine_host::ReclaimKind;
use minase_desktop::kifu::{
    Bound, Centipawns, DiagramKind, KifuError, MateCheck, MateGoal, MateMerge, MateMergeStatus,
    MateNote, MateNoteDetail, MateQueryScope, MateShortest, MateUndecidedReason, Score,
};
use minase_desktop::persistence::{EngineHashMib, EngineThreads, MultiPvCount};
use minase_desktop::runtime::DesktopEngineCoordinator;
use minase_desktop::usi::{
    MateCheckmateOutcome, MateLineStatus, MateNotesStatus, MateNotesSummary, MateSearchSummary,
    MateSelectionKind, SearchRequest, UsiEvent, UsiSearchInfo,
};

const CAPTURE_SFEN_5: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11 b - 1 -";
const SINGLE_KING_MATE_SFEN_5: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -";
const TWO_KING_MATE_SFEN_5: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/K11 b - 1 -";
const TWO_ROYAL_3PLY_9999_SFEN_5: &str = "11k/9+R2/12/8+R3/10R1/12/12/12/12/12/12/K11 b - 9999 -";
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
fn realtime_analysis_follows_navigation_board_moves_multipv_postgame_gameover_terminal_and_resign_consumption()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));

    // Finish a game via royal capture (`7g7d`), then rewind to root and switch to Analysis:
    // must emit `Gameover` before `SearchRequest::Analysis`!
    controller
        .import_sfen_or_usi(CAPTURE_SFEN_5, DiagramKind::StandardGame, false)
        .expect("import capture diagram");
    controller
        .switch_mode(WorkspaceMode::FreePlay, false)
        .expect("free play");
    controller
        .play_move("7g7d", 100)
        .expect("play terminal royal capture");

    // Switching directly into Analysis AT the terminal position must NOT emit any `go` search and must report `AnalysisStatusDto::Terminal` AND displayed winner/termination!
    let (terminal_snap, terminal_directives) = controller
        .switch_mode(WorkspaceMode::Analysis, false)
        .expect("enter analysis at terminal ply");
    assert_eq!(terminal_snap.mode, WorkspaceMode::Analysis);
    assert_eq!(
        terminal_snap.match_summary.winner.as_deref(),
        Some("black"),
        "terminal analysis position must expose displayed position winner"
    );
    assert_eq!(
        terminal_snap.match_summary.termination.as_deref(),
        Some("royal_capture")
    );
    assert!(matches!(
        terminal_snap.analysis,
        AnalysisStatusDto::Terminal { .. }
    ));
    assert!(
        !terminal_directives
            .iter()
            .any(|d| matches!(d, EngineDirective::Search { .. })),
        "terminal position must never issue `go`: {terminal_directives:?}"
    );

    // Rewinding 1 ply from terminal position while in Analysis must clear displayed terminal summary, send `Gameover`, and start `SearchRequest::Analysis` (`go infinite`).
    let (rewound_snap, rewind_directives) = controller
        .navigate_with_directives(NavigationAction::StepBack)
        .expect("rewind from terminal ply in analysis");
    assert!(
        rewound_snap.match_summary.termination.is_none(),
        "rewinding out of terminal position in Analysis must clear displayed termination"
    );
    assert!(matches!(
        rewound_snap.analysis,
        AnalysisStatusDto::Running { target_ply: 0, .. }
    ));
    assert!(rewind_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Gameover {
            slot: SeatSlot::Primary
        }
    )));
    assert!(rewind_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::Analysis { .. }
        }
    )));

    // No-op navigation (StepBack when already at Root) must NOT restart or emit directives!
    let (_, noop_directives) = controller
        .navigate_with_directives(NavigationAction::StepBack)
        .expect("no-op step back at root");
    assert!(
        noop_directives.is_empty(),
        "no-op navigation must preserve active search without restarting: {noop_directives:?}"
    );

    // Changing MultiPV in Analysis re-issues `SearchRequest::Analysis` with the updated MultiPV.
    let mpv3 = MultiPvCount::new(3).expect("multipv 3");
    let (mpv_snap, mpv_directives) = controller
        .set_analysis_multipv(mpv3)
        .expect("set analysis multipv 3");
    assert!(matches!(
        mpv_snap.analysis,
        AnalysisStatusDto::Running { multipv: 3, .. }
    ));
    assert!(mpv_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::Analysis { multipv, .. }
        } if *multipv == mpv3
    )));

    // Stale `SearchInfo` from generation 1 (before MultiPV change) must be ignored; `SearchInfo` for generation 2 updates variations; `AnalysisStopped { last_bestmove: "resign" }` is consumed without altering board/outcome!
    let (stale_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::SearchInfo {
                generation: 1,
                info: UsiSearchInfo {
                    depth: Some(2),
                    seldepth: Some(2),
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(-500).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(50),
                    nps: Some(5000),
                    time_ms: Some(10),
                    pv: vec!["1l1k".into()],
                },
            },
            180,
        )
        .expect("stale analysis search info");
    assert!(
        stale_snap.is_none(),
        "stale generation SearchInfo must not update active analysis snapshot"
    );

    let (info_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::SearchInfo {
                generation: 2,
                info: UsiSearchInfo {
                    depth: Some(5),
                    seldepth: Some(7),
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(900).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(1200),
                    nps: Some(24000),
                    time_ms: Some(50),
                    pv: vec!["7g7e".into()],
                },
            },
            200,
        )
        .expect("analysis search info");
    let info_snap = info_snap.expect("snapshot on analysis info");
    assert!(matches!(
        &info_snap.analysis,
        AnalysisStatusDto::Running { search, .. } if search.variations.len() == 1
    ));

    let (resign_snap, resign_sound, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::AnalysisStopped {
                generation: 2,
                last_bestmove: "resign".into(),
            },
            250,
        )
        .expect("consume analysis bestmove resign");
    assert!(resign_sound.is_none());
    let current = resign_snap.unwrap_or_else(|| controller.snapshot().expect("snapshot"));
    assert!(current.match_summary.termination.is_none());

    // Playing a non-terminal board move during Analysis appends a branch and immediately follows with a new `SearchRequest::Analysis` (generation 3)!
    let (after_move, _, move_directives) = controller
        .play_move("7g7e", 300)
        .expect("play branch move during analysis");
    assert_eq!(after_move.displayed_ply, 1);
    assert!(move_directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::Analysis { .. }
        }
    )));

    // Rank-1 `SearchInfo` at ply 1 (White to move reports -120 cp -> Black mover perspective +120 cp) populates transient `eval_for_graph`!
    let (graph_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::SearchInfo {
                generation: 3,
                info: UsiSearchInfo {
                    depth: Some(6),
                    seldepth: Some(8),
                    multipv: Some(MultiPvCount::MIN),
                    score: Some(Score::Cp {
                        value: Centipawns::new(-120).expect("cp"),
                    }),
                    bound: Bound::Exact,
                    nodes: Some(2500),
                    nps: Some(50000),
                    time_ms: Some(50),
                    pv: vec!["7d6d".into()],
                },
            },
            320,
        )
        .expect("analysis info at ply 1");
    let graph_snap = graph_snap.expect("snapshot with transient eval_for_graph");
    assert_eq!(
        graph_snap.entries[0].eval_for_graph.as_deref(),
        Some("cp 120"),
        "live rank-1 analysis score must populate transient eval_for_graph in mover perspective"
    );

    // Starting AI vs AI from Analysis must reclaim unused `SeatSlot::Primary` before preparing `Black` and `White`!
    let (_, ai_directives) = controller
        .start_ai_vs_ai(true, 400)
        .expect("start ai vs ai from analysis");
    assert!(
        ai_directives.iter().any(|d| matches!(
            d,
            EngineDirective::ShutdownSlot {
                slot: SeatSlot::Primary
            }
        )),
        "starting AI vs AI must shut down unused Primary session: {ai_directives:?}"
    );
}

#[test]
fn mate_search_controller_handles_goals_check_rules_single_king_and_8_kind_note_board_tracks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));

    // Apply single-king mate diagram (`EditorMate`) -> must transition directly into `WorkspaceMode::Mate`!
    let applied_snap = controller
        .apply_editor_position(SINGLE_KING_MATE_SFEN_5, DiagramKind::MateProblem, false)
        .expect("apply single-king diagram");
    assert_eq!(
        applied_snap.mode,
        WorkspaceMode::Mate,
        "applying a MateProblem diagram must enter WorkspaceMode::Mate directly"
    );
    assert!(matches!(
        controller.play_move("7g7d", 50),
        Err(ControllerError::MateModeMoveUnsupported)
    ));

    // Start `go mate infinite` with `Examine`, `AnyRoyal`, `cook_extra_plies = 2`.
    let opts = MateSearchOptionsDto {
        goal: MateGoal::Examine,
        check: MateCheck::AnyRoyal,
        cook_extra_plies: 2,
        limit_ms: None,
    };
    let (running_snap, directives) = controller
        .start_mate_search(opts)
        .expect("start mate search");
    assert!(matches!(
        running_snap.mate,
        MateStatusDto::Running {
            tt_released: true,
            ..
        }
    ));
    // Verify `SearchRequest::Mate` uses the diagram's current 5-field SFEN directly with EMPTY prior moves so earlier history never pollutes recurrence!
    assert!(directives.iter().any(|d| matches!(
        d,
        EngineDirective::Search {
            slot: SeatSlot::Primary,
            request: SearchRequest::Mate {
                position,
                goal: MateGoal::Examine,
                check: MateCheck::AnyRoyal,
                cook_extra_plies: 2,
                limit_ms: None,
                ..
            }
        } if position.moves.is_empty() && position.start_sfen.as_deref() == Some(SINGLE_KING_MATE_SFEN_5)
    )));

    // Simulate `MateFinished` with principal line `["7g7d"]` and a `longer_cook` note `["7g7e", "7d7c", "7e7c"]`.
    let summary = MateSearchSummary {
        outcome: MateCheckmateOutcome::Solved(vec!["7g7d".into()]),
        shortest: MateShortest::Exact {
            plies: NonZeroU32::new(1).expect("1"),
        },
        shortest_line: Some(MateLineStatus::Restored),
        shortest_reason: None,
        notes_summary: Some(MateNotesSummary {
            status: MateNotesStatus::Complete,
            selection: Some(MateSelectionKind::Selected),
            reason: None,
            selection_reason: None,
            examined_from: Some(0),
            examined_reason: None,
            branches_complete: Some(true),
            longer_status: Some("complete".into()),
            longer_from: Some(0),
            longer_reason: None,
            counts: None,
        }),
        notes: vec![MateNote {
            ply: 0,
            alternative: "7g7e".into(),
            continuation: vec!["7d7c".into(), "7e7c".into()],
            detail: MateNoteDetail::LongerCook { plies: 2 },
        }],
        stats_line: Some("info string mate-stats verified=mate".into()),
    };
    let (finished_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::MateFinished {
                generation: 1,
                summary,
            },
            500,
        )
        .expect("mate finished");
    let finished_snap = finished_snap.expect("snapshot after mate finish");
    // Underlying kifu must NOT be mutated in v0.1 (Track 3 owns write-back).
    assert_eq!(finished_snap.entries.len(), 0);
    match &finished_snap.mate {
        MateStatusDto::Finished(finished) => {
            assert_eq!(finished.outcome, "solved");
            assert_eq!(finished.principal_moves, vec!["7g7d".to_owned()]);
            // principal_boards has start diagram + 1 move = 2 SFENs (start + after each move = moves.len() + 1).
            assert_eq!(finished.principal_boards.len(), 2);
            assert_eq!(finished.notes.len(), 1);
            assert_eq!(finished.notes[0].kind, "longer_cook");
            assert_eq!(
                finished.notes[0].moves,
                vec!["7g7e".to_owned(), "7d7c".to_owned(), "7e7c".to_owned()]
            );
            assert_eq!(finished.notes[0].boards.len(), 4);
            assert!(finished.tt_released);
        }
        other => panic!("expected Finished mate status, got {other:?}"),
    }

    // Unrelated settings updates (e.g. AI vs AI seat threads) must NOT discard a Finished mate result!
    let mut settings = controller.settings().expect("settings").clone();
    settings.ai_vs_ai.black.threads = EngineThreads::new(2).expect("2 threads");
    controller
        .update_settings(settings)
        .expect("update unrelated settings");
    let (after_settings_snap, settings_directives) = controller
        .refresh_after_settings_change()
        .expect("refresh after unrelated settings change");
    assert!(settings_directives.is_empty());
    assert!(
        matches!(after_settings_snap.mate, MateStatusDto::Finished(_)),
        "unrelated settings update must preserve finished mate result"
    );

    // Single-king diagram still blocks direct transition to Analysis or HumanVsAi with MissingSideRoyal.
    assert!(matches!(
        controller.switch_mode(WorkspaceMode::Analysis, false),
        Err(ControllerError::Kifu(KifuError::MissingSideRoyal(
            Color::Black
        )))
    ));
}

#[test]
fn mate_referee_validates_all_8_note_kinds_ply_offsets_move_9999_and_rejects_noncheck_or_recurrence()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut controller =
        DesktopController::open(dir.path().join("settings.json"), NonZeroUsize::new(4));
    controller
        .set_rules("lishogi+exhaustion:none", false)
        .expect("set lishogi+exhaustion:none for bare-king mate problem");

    // Two-royal 3-ply mate diagram at SFEN move number 9999 (`11k/9+R2/12/8+R3/10R1/.../K11 b - 9999 -`).
    controller
        .import_sfen_or_usi(TWO_ROYAL_3PLY_9999_SFEN_5, DiagramKind::MateProblem, true)
        .expect("import move-9999 two-royal mate diagram");
    controller
        .switch_mode(WorkspaceMode::Mate, false)
        .expect("enter mate");

    let opts = MateSearchOptionsDto {
        goal: MateGoal::Examine,
        check: MateCheck::AllRoyals,
        cook_extra_plies: 2,
        limit_ms: None,
    };

    // 1. Dedicated mate referee MUST reject a non-checking attacker move in a Solved response!
    controller.start_mate_search(opts).expect("start mate 1");
    let bad_noncheck = MateSearchSummary {
        outcome: MateCheckmateOutcome::Solved(vec!["2e2d".into(), "1a2a".into(), "3b2a".into()]),
        shortest: MateShortest::Exact {
            plies: NonZeroU32::new(3).expect("3"),
        },
        shortest_line: Some(MateLineStatus::Restored),
        shortest_reason: None,
        notes_summary: None,
        notes: vec![],
        stats_line: None,
    };
    assert!(matches!(
        controller.on_engine_event(
            SeatSlot::Primary,
            UsiEvent::MateFinished {
                generation: 1,
                summary: bad_noncheck
            },
            100
        ),
        Err(ControllerError::Kifu(KifuError::MateCheck))
    ));

    // 2. Solve 3-ply principal line `["4d1d", "1a2a", "3b2a"]` at move 9999 with 7 note kinds (`final_reply_variation` at ply 1, `cook`, `non_limiting`, `same_length_attack`, `final_move_cook` at ply 2, `longer_cook`, `undecided` at ply 1)!
    controller.start_mate_search(opts).expect("start mate 2");
    let seven_notes_summary = MateSearchSummary {
        outcome: MateCheckmateOutcome::Solved(vec!["4d1d".into(), "1a2a".into(), "3b2a".into()]),
        shortest: MateShortest::Exact {
            plies: NonZeroU32::new(3).expect("3"),
        },
        shortest_line: Some(MateLineStatus::Restored),
        shortest_reason: None,
        notes_summary: None,
        notes: vec![
            MateNote {
                ply: 1,
                alternative: "1a1b".into(),
                continuation: vec!["3b1b".into()],
                detail: MateNoteDetail::FinalReplyVariation {
                    merge: MateMerge::Status(MateMergeStatus::None),
                    explored: true,
                    escaping: false,
                },
            },
            MateNote {
                ply: 0,
                alternative: "3b2b".into(),
                continuation: vec!["1a2a".into(), "2b2a".into()],
                detail: MateNoteDetail::Cook {
                    merge: MateMerge::Status(MateMergeStatus::None),
                    explored: true,
                },
            },
            MateNote {
                ply: 0,
                alternative: "3b1b".into(),
                continuation: vec!["1a2a".into(), "1b2a".into()],
                detail: MateNoteDetail::NonLimiting {
                    merge: 3,
                    explored: true,
                },
            },
            MateNote {
                ply: 0,
                alternative: "2e1e".into(),
                continuation: vec!["1a2a".into(), "3b2a".into()],
                detail: MateNoteDetail::SameLengthAttack {
                    merge: MateMerge::Status(MateMergeStatus::Unknown),
                    explored: false,
                },
            },
            MateNote {
                ply: 2,
                alternative: "2e2a".into(),
                continuation: vec![],
                detail: MateNoteDetail::FinalMoveCook,
            },
            MateNote {
                ply: 0,
                alternative: "2e1e".into(),
                continuation: vec!["1a1b".into(), "4d1d".into(), "1b2a".into(), "3b2a".into()],
                detail: MateNoteDetail::LongerCook { plies: 4 },
            },
            MateNote {
                ply: 1,
                alternative: "1a2b".into(),
                continuation: vec![],
                detail: MateNoteDetail::Undecided {
                    scope: MateQueryScope::SameLength,
                    reason: MateUndecidedReason::Timeout,
                },
            },
        ],
        stats_line: None,
    };
    let (solved3_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::MateFinished {
                generation: 2,
                summary: seven_notes_summary,
            },
            200,
        )
        .expect("3-ply mate at move 9999 with 7 note kinds");
    let solved3_snap = solved3_snap.expect("snapshot");
    match &solved3_snap.mate {
        MateStatusDto::Finished(f) => {
            assert_eq!(f.principal_boards.len(), 4);
            assert_eq!(f.notes.len(), 7);
            assert_eq!(f.notes[0].kind, "final_reply_variation");
            assert_eq!(f.notes[0].boards.len(), 3);
            assert_eq!(f.notes[4].kind, "final_move_cook");
            assert_eq!(f.notes[4].boards.len(), 2);
            assert_eq!(f.notes[6].kind, "undecided");
            assert_eq!(f.notes[6].boards.len(), 2);
        }
        other => panic!("expected Finished, got {other:?}"),
    }

    // 3. Also verify the 8th note kind (`variation` on a non-final defender reply, `remaining > 2`) on the 5-ply line!
    controller.start_mate_search(opts).expect("start mate 3");
    let variation_summary = MateSearchSummary {
        outcome: MateCheckmateOutcome::Solved(vec![
            "2e1e".into(),
            "1a1b".into(),
            "4d1d".into(),
            "1b2a".into(),
            "3b2a".into(),
        ]),
        shortest: MateShortest::Exact {
            plies: NonZeroU32::new(5).expect("5"),
        },
        shortest_line: Some(MateLineStatus::Restored),
        shortest_reason: None,
        notes_summary: None,
        notes: vec![MateNote {
            ply: 1,
            alternative: "1a2a".into(),
            continuation: vec![],
            detail: MateNoteDetail::Variation {
                merge: MateMerge::Status(MateMergeStatus::Unknown),
                explored: false,
            },
        }],
        stats_line: None,
    };
    let (var_snap, _, _) = controller
        .on_engine_event(
            SeatSlot::Primary,
            UsiEvent::MateFinished {
                generation: 3,
                summary: variation_summary,
            },
            300,
        )
        .expect("5-ply mate with non-final variation note");
    match &var_snap.expect("snapshot").mate {
        MateStatusDto::Finished(f) => {
            assert_eq!(f.notes.len(), 1);
            assert_eq!(f.notes[0].kind, "variation");
            assert_eq!(f.notes[0].boards.len(), 2);
        }
        other => panic!("expected Finished, got {other:?}"),
    }

    // Because `TWO_ROYAL_3PLY_9999_SFEN_5` has BOTH royals, transitioning back to `Analysis` or `FreePlay` succeeds!
    let (back_free, _) = controller
        .switch_mode(WorkspaceMode::FreePlay, false)
        .expect("two-royal mate diagram transitions cleanly back to FreePlay");
    assert_eq!(back_free.mode, WorkspaceMode::FreePlay);
}

#[test]
fn real_process_recovers_from_mate_examine_to_realtime_analysis_reusing_same_engine_session() {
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
    settings.human_vs_ai.engine_threads = EngineThreads::MIN;
    settings.human_vs_ai.usi_hash_mib = EngineHashMib::MIN;
    coordinator
        .controller_mut()
        .update_settings(settings)
        .expect("set 1 thread / 1 MiB hash");

    // Load a two-royal 1-ply mate position so we can transition Analysis -> Mate -> Analysis on the SAME session!
    coordinator
        .controller_mut()
        .import_sfen_or_usi(TWO_KING_MATE_SFEN_5, DiagramKind::StandardGame, false)
        .expect("import two-king mate position");

    // 1. Enter Realtime Analysis (`go infinite`).
    let (_, analysis_directives) = coordinator
        .controller_mut()
        .switch_mode(WorkspaceMode::Analysis, false)
        .expect("switch to analysis");
    coordinator
        .execute(analysis_directives)
        .expect("execute analysis directives");

    let receipt = coordinator
        .session_receipt(SeatSlot::Primary)
        .expect("primary engine session receipt");
    assert!(!receipt.is_reclaimed());

    let mut saw_analysis_before_mate = false;
    for _ in 0..750 {
        for t in coordinator
            .poll(100, Duration::from_millis(20))
            .expect("poll analysis 1")
        {
            if matches!(
                t.snapshot.analysis,
                AnalysisStatusDto::Running { ref search, .. } if !search.variations.is_empty()
            ) {
                saw_analysis_before_mate = true;
                break;
            }
        }
        if saw_analysis_before_mate {
            break;
        }
    }
    assert!(
        saw_analysis_before_mate,
        "expected live analysis variations before mate search"
    );

    // 2. Switch to Mate Search and run `go mate` (`Examine`), solving `7g7d` (which releases alpha-beta TT in `minase`).
    let (_, to_mate_directives) = coordinator
        .controller_mut()
        .switch_mode(WorkspaceMode::Mate, false)
        .expect("switch to mate");
    coordinator
        .execute(to_mate_directives)
        .expect("execute to-mate directives");
    let (_, mate_directives) = coordinator
        .controller_mut()
        .start_mate_search(MateSearchOptionsDto {
            goal: MateGoal::Examine,
            check: MateCheck::AllRoyals,
            cook_extra_plies: 0,
            limit_ms: NonZeroU64::new(5_000),
        })
        .expect("start mate examine");
    coordinator
        .execute(mate_directives)
        .expect("execute mate directives");
    assert!(
        !receipt.is_reclaimed(),
        "Mate search must reuse the existing Primary engine session without respawning"
    );

    let mut solved_mate = false;
    for _ in 0..750 {
        for t in coordinator
            .poll(200, Duration::from_millis(20))
            .expect("poll mate")
        {
            if let MateStatusDto::Finished(finished) = t.snapshot.mate {
                assert_eq!(finished.outcome, "solved");
                assert_eq!(finished.principal_moves, vec!["7g7d".to_owned()]);
                solved_mate = true;
                break;
            }
        }
        if solved_mate {
            break;
        }
    }
    assert!(solved_mate, "expected mate search to solve 7g7d");

    // 3. Switch BACK from Mate Search to Realtime Analysis on the SAME engine process: alpha-beta TT reallocates cleanly and streams MultiPV variations!
    let (_, back_to_analysis) = coordinator
        .controller_mut()
        .switch_mode(WorkspaceMode::Analysis, false)
        .expect("return from mate to analysis");
    coordinator
        .execute(back_to_analysis)
        .expect("execute post-mate analysis directives");
    assert!(
        !receipt.is_reclaimed(),
        "Post-mate Analysis must reuse the exact same Primary engine session to exercise in-process TT reallocation"
    );

    let mut saw_analysis_after_mate = false;
    for _ in 0..750 {
        for t in coordinator
            .poll(300, Duration::from_millis(20))
            .expect("poll analysis 2")
        {
            if matches!(
                t.snapshot.analysis,
                AnalysisStatusDto::Running { ref search, .. } if !search.variations.is_empty()
            ) {
                saw_analysis_after_mate = true;
                break;
            }
        }
        if saw_analysis_after_mate {
            break;
        }
    }
    assert!(
        saw_analysis_after_mate,
        "expected realtime analysis to recover cleanly after go mate TT release"
    );

    coordinator.shutdown_all().expect("clean engine shutdown");
    assert_eq!(receipt.kind(), ReclaimKind::GracefulExit);
    assert_eq!(receipt.protocol_errors(), 0);
}
