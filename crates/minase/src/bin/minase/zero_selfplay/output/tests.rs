//! 出力先の占有、生成条件の照合、および集計の範囲と順序。

use super::*;
use crate::zero_selfplay::game::CalibrationResult;
use crate::zero_selfplay::tests::{CHECKSUM, TemporaryDirectory, config};
use minase::training::records::{Entry, Exclusion, GameRecord, Origin, Policy, Reader, Value};
use minase_core::{
    Position,
    notation::usi,
    rng::{XorShift64, derive_seed},
};

#[test]
fn positions_per_second_is_zero_without_elapsed_time() {
    let mut report = RunReport {
        summary: summarize(&[], 100, StartPosition::Initial).unwrap(),
        generated_games: 1,
        generated_positions: 15,
        elapsed: Duration::ZERO,
    };
    assert_eq!(report.positions_per_second(), 0.0);
    report.elapsed = Duration::from_millis(2_500);
    assert!((report.positions_per_second() - 6.0).abs() < f64::EPSILON);
}

fn two_ply_calibration_record(config: &Config) -> CompletedGame {
    let start = match config.start_position {
        StartPosition::Initial => Position::initial(),
        StartPosition::ShuffledSetup => {
            let seed = derive_seed(config.seed, 1);
            Position::shuffled_initial(&mut XorShift64::new(derive_seed(seed.get(), 0)))
        }
    };
    // 歩兵の配置は開始種別で変わらないので、同じ2手を記録できる。
    let entries = ["1i1h", "1d1e"]
        .into_iter()
        .map(|text| {
            let mv = usi::parse(&start, text).unwrap();
            Entry::new(
                Some(mv),
                Value::Mcts(32768),
                Exclusion::None,
                Policy::Candidates(vec![(mv, 65535)]),
                Some(1),
            )
            .unwrap()
        })
        .chain([Entry::new(None, Value::None, Exclusion::None, Policy::None, Some(0)).unwrap()])
        .collect();
    CompletedGame {
        number: 1,
        record: GameRecord::new(
            1,
            Origin::RandomSelfplay,
            Outcome::MaxPlyDraw,
            0,
            start,
            entries,
        )
        .unwrap(),
        calibration: Some(ResignCalibrationGame {
            game: 1,
            result: CalibrationResult::Draw,
            min_value_black: 0.5,
            min_value_white: 0.5,
        }),
        searches: 2,
        plies: 2,
    }
}

fn write_completed_chunk(
    directory: &Path,
    config: &Config,
    chunk: u32,
    game: CompletedGame,
) -> ChunkSummary {
    let header = Header::new(
        crate::zero_selfplay::RULES,
        config.generation_commit.clone(),
        CHECKSUM,
        TeacherKind::Mcts,
        u64::from(config.simulations),
        config.seed,
    )
    .unwrap();
    let mut writer = ChunkWriter::new(directory, config, &header, chunk).unwrap();
    assert!(writer.push(game).unwrap());
    writer.commit(directory).unwrap()
}

fn one_game_chunk_config() -> Config {
    Config {
        games: 1,
        chunk_games: 1,
        max_ply: 2,
        simulations: 1,
        ..config()
    }
}

#[test]
fn included_chunks_rejects_overflowing_positions() {
    let completed = [(0, u64::MAX - 1), (1, 2)]
        .map(|(chunk, positions)| {
            (
                chunk,
                ChunkSummary {
                    chunk,
                    first_game: chunk + 1,
                    counts: Counts {
                        positions,
                        ..Counts::default()
                    },
                },
            )
        })
        .into_iter()
        .collect();

    let result = included_chunks(&completed, 2, u64::MAX);
    assert!(
        matches!(result, Err(Error::CountOverflow("positions"))),
        "expected positions overflow, got {result:?}"
    );
}

#[test]
fn saved_counts_overflow_does_not_commit_summary() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 2,
        ..one_game_chunk_config()
    };
    drop(open_directory(&directory.0, &config).unwrap());
    for (chunk, plies) in [(0, u64::MAX), (1, 1)] {
        atomic_json(
            &directory.0,
            &format!("chunk-{chunk:05}.json"),
            &ChunkSummary {
                chunk,
                first_game: chunk + 1,
                counts: Counts {
                    positions: 1,
                    plies,
                    ..Counts::default()
                },
            },
        )
        .unwrap();
    }
    let one = NonZeroUsize::new(1).unwrap();
    let result = generate(&directory.0, &config, 2, &CHECKSUM, one, one, |_| {
        panic!("completed chunks must not require inference")
    });
    assert!(
        matches!(result, Err(Error::CountOverflow("plies"))),
        "expected plies overflow, got {:?}",
        result.err()
    );
    assert!(!directory.0.join("summary.json").exists());
}

#[test]
fn saved_start_position_matches_cli_spelling_in_config_and_summary() {
    for (start_position, spelling) in [
        (StartPosition::ShuffledSetup, "shuffled-setup"),
        (StartPosition::Initial, "initial"),
    ] {
        let directory = TemporaryDirectory::new();
        let config = Config {
            start_position,
            ..one_game_chunk_config()
        };
        drop(open_directory(&directory.0, &config).unwrap());
        write_completed_chunk(
            &directory.0,
            &config,
            0,
            two_ply_calibration_record(&config),
        );

        let one = NonZeroUsize::new(1).unwrap();
        let report = generate(&directory.0, &config, 2, &CHECKSUM, one, one, |_| {
            panic!("a completed chunk must not require inference")
        })
        .unwrap();

        assert_eq!(report.generated_games, 0);
        assert_eq!(report.summary.training_files, ["chunk-00000.mnsd"]);
        let header =
            Reader::new(File::open(directory.0.join("chunk-00000.mnsd")).unwrap()).unwrap();
        assert_eq!(header.header().rules(), minase_core::Rules::LISHOGI);
        for name in ["config.json", "summary.json"] {
            let saved: serde_json::Value =
                serde_json::from_reader(File::open(directory.0.join(name)).unwrap()).unwrap();
            assert_eq!(saved["start_position"], spelling);
        }
        assert_eq!(start_position.to_string(), spelling);
    }
}

#[test]
fn resume_rejects_changed_or_missing_start_position_without_writes() {
    let directory = TemporaryDirectory::new();
    let original = one_game_chunk_config();
    drop(open_directory(&directory.0, &original).unwrap());
    let completed = write_completed_chunk(
        &directory.0,
        &original,
        0,
        two_ply_calibration_record(&original),
    );
    atomic_json(
        &directory.0,
        "summary.json",
        &summarize(&[completed], 2, original.start_position).unwrap(),
    )
    .unwrap();
    let changed = Config {
        start_position: StartPosition::ShuffledSetup,
        ..original
    };
    let config_path = directory.0.join("config.json");

    for missing in [false, true] {
        if missing {
            let mut saved: serde_json::Value =
                serde_json::from_reader(File::open(&config_path).unwrap()).unwrap();
            saved.as_object_mut().unwrap().remove("start_position");
            atomic_json(&directory.0, "config.json", &saved).unwrap();
        }
        let before = [
            "config.json",
            "summary.json",
            "chunk-00000.json",
            "chunk-00000.mnsd",
        ]
        .map(|name| {
            let path = directory.0.join(name);
            (fs::read(&path).unwrap(), path)
        });

        let error = if missing {
            open_directory(&directory.0, &changed)
                .err()
                .expect("missing start position")
        } else {
            let one = NonZeroUsize::new(1).unwrap();
            generate(&directory.0, &changed, 2, &CHECKSUM, one, one, |_| {
                panic!("a mismatched config must be refused before inference")
            })
            .err()
            .expect("mismatched start position")
        };

        if missing {
            assert!(matches!(&error, Error::Json(_)));
            assert!(error.to_string().contains("start_position"));
        } else {
            assert!(matches!(error, Error::ConfigMismatch(fields) if fields == ["start_position"]));
        }
        for (bytes, path) in before {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }
}

#[test]
fn calibration_and_regular_chunk_counts_are_combined() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 2,
        ..one_game_chunk_config()
    };
    let calibration = write_completed_chunk(
        &directory.0,
        &config,
        0,
        two_ply_calibration_record(&config),
    );
    let start = Position::initial();
    let resignation = CompletedGame {
        number: 2,
        record: GameRecord::new(
            2,
            Origin::RandomSelfplay,
            Outcome::Game(GameResult::Win {
                winner: Color::White,
                reason: WinReason::Resignation,
            }),
            0,
            start,
            vec![Entry::new(None, Value::Mcts(1), Exclusion::None, Policy::None, Some(1)).unwrap()],
        )
        .unwrap(),
        calibration: None,
        searches: 1,
        plies: 0,
    };
    let regular = write_completed_chunk(&directory.0, &config, 1, resignation);

    let summary = summarize(&[regular, calibration], 3, config.start_position).unwrap();

    assert_eq!(
        summary.counts,
        Counts {
            games: 2,
            no_resign_games: 1,
            searches: 3,
            positions: 3,
            plies: 2,
            white_wins: 1,
            win_reason_resignation: 1,
            draws: 1,
            draw_reason_max_ply: 1,
            resign_calibration_games: vec![ResignCalibrationGame {
                game: 1,
                result: CalibrationResult::Draw,
                min_value_black: 0.5,
                min_value_white: 0.5,
            }],
            ..Counts::default()
        }
    );
    assert_eq!(summary.training_positions, 3);
    assert_eq!(
        summary.training_files,
        ["chunk-00000.mnsd", "chunk-00001.mnsd"]
    );
}

fn chunk(chunk: u32, positions: u64) -> ChunkSummary {
    ChunkSummary {
        chunk,
        first_game: chunk * 10 + 1,
        counts: Counts {
            games: 10,
            positions,
            searches: positions,
            no_resign_games: 1,
            resign_calibration_games: vec![ResignCalibrationGame {
                game: chunk * 10 + 1,
                result: CalibrationResult::Draw,
                min_value_black: f64::from(0.01_f32),
                min_value_white: f64::from(0.23_f32),
            }],
            ..Counts::default()
        },
    }
}

#[test]
fn calibration_and_training_files_are_sorted_across_chunks() {
    let summary = summarize(
        &[chunk(2, 100), chunk(0, 23), chunk(1, 37)],
        1000,
        StartPosition::Initial,
    )
    .unwrap();
    assert_eq!(
        summary
            .counts
            .resign_calibration_games
            .iter()
            .map(|g| g.game)
            .collect::<Vec<_>>(),
        [1, 11, 21]
    );
    assert_eq!(summary.counts.no_resign_games, 3);
    assert_eq!(summary.counts.searches, 160);
    assert_eq!(summary.training_positions, 160);
    assert_eq!(
        summary.training_files,
        ["chunk-00000.mnsd", "chunk-00001.mnsd", "chunk-00002.mnsd"]
    );
}

#[test]
fn resume_uses_only_the_target_prefix_without_inference_or_rewriting_files() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 40,
        simulations: 1,
        max_ply: 2,
        chunk_games: 10,
        ..config()
    };
    drop(open_directory(&directory.0, &config).unwrap());
    for (number, positions) in [(2, 1000), (0, 23), (1, 37)] {
        fs::write(directory.0.join(games_filename(number)), b"retained bytes").unwrap();
        atomic_json(
            &directory.0,
            &format!("chunk-{number:05}.json"),
            &chunk(number, positions),
        )
        .unwrap();
    }
    let old_time = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let before: Vec<_> = fs::read_dir(&directory.0)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(old_time))
                .unwrap();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    let one = NonZeroUsize::new(1).unwrap();
    for (target, chunks, positions) in [(23, 1, 23), (60, 2, 60), (61, 3, 1060)] {
        let report = generate(&directory.0, &config, target, &[23; 32], one, one, |_| {
            panic!("no inference for a completed prefix")
        })
        .unwrap();
        assert_eq!(report.generated_games, 0);
        assert_eq!(report.generated_positions, 0);
        assert_eq!(report.summary.chunks, chunks);
        assert_eq!(report.summary.training_positions, positions);
        let files = ["chunk-00000.mnsd", "chunk-00001.mnsd", "chunk-00002.mnsd"];
        assert_eq!(report.summary.training_files, files[..chunks as usize]);
        let saved: Summary =
            serde_json::from_reader(File::open(directory.0.join("summary.json")).unwrap()).unwrap();
        assert_eq!(saved.target_positions, target);
        assert_eq!(saved, report.summary);
        assert_eq!(
            report
                .summary
                .counts
                .resign_calibration_games
                .iter()
                .map(|g| g.game)
                .collect::<Vec<_>>(),
            (0..chunks).map(|chunk| 1 + chunk * 10).collect::<Vec<_>>()
        );
    }
    for (path, bytes) in before {
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), old_time);
    }
    assert!(!directory.0.join("chunk-00003.json").exists());
    fs::write(directory.0.join(games_filename(3)), b"retained bytes").unwrap();
    atomic_json(&directory.0, "chunk-00003.json", &chunk(3, 1)).unwrap();
    let full = generate(&directory.0, &config, 2000, &[23; 32], one, one, |_| {
        panic!("all chunks already complete")
    })
    .unwrap();
    assert_eq!(full.summary.chunks, 4);
    assert_eq!(full.summary.training_positions, 1061);
    assert_eq!(full.generated_games, 0);
    let saved: Summary =
        serde_json::from_reader(File::open(directory.0.join("summary.json")).unwrap()).unwrap();
    assert_eq!(saved.target_positions, 2000);
    assert_eq!(saved, full.summary);

    // A suffix with ample positions cannot stand in for a missing chunk 0 or 1.
    for (missing, target, chunks, training_positions) in [(0, 23, 2, 57), (1, 60, 3, 1043)] {
        let hole = TemporaryDirectory::new();
        let config = Config {
            games: 30,
            ..config.clone()
        };
        drop(open_directory(&hole.0, &config).unwrap());
        for (number, positions) in [(0, 23), (1, 37), (2, 1000)] {
            if number != missing {
                fs::write(hole.0.join(games_filename(number)), b"retained bytes").unwrap();
                atomic_json(
                    &hole.0,
                    &format!("chunk-{number:05}.json"),
                    &chunk(number, positions),
                )
                .unwrap();
            }
        }
        let report = generate(&hole.0, &config, target, &[23; 32], one, one, |_| {
            Ok(Box::new(minase::nn::test_util::UniformEvaluator))
        })
        .unwrap();
        assert_eq!(report.generated_games, 10);
        assert_eq!(report.generated_positions, 20);
        assert_eq!(report.summary.chunks, chunks);
        assert_eq!(report.summary.training_positions, training_positions);
        let saved: Summary =
            serde_json::from_reader(File::open(hole.0.join("summary.json")).unwrap()).unwrap();
        assert_eq!(saved.target_positions, target);
        assert_eq!(saved, report.summary);
        let mut reader = minase::training::records::Reader::new(
            File::open(hole.0.join(games_filename(missing))).unwrap(),
        )
        .unwrap();
        for number in 1 + missing * 10..=10 + missing * 10 {
            assert_eq!(
                reader.read_game().unwrap().unwrap().record().game_number(),
                number
            );
        }
        assert!(reader.read_game().unwrap().is_none());
    }
}

#[test]
fn mate_and_max_ply_draws_count_results_and_all_training_positions() {
    use minase::training::records::{Entry, Exclusion, GameRecord, Origin, Policy, Value};
    use minase_core::{
        Game,
        PieceKind::{King, Pawn, Rook},
        Position, Rules,
        test_util::{position, reflect_ranks_and_swap_colors, sq},
    };
    let mut counts = Counts::default();
    let white_to_move = position(
        Color::White,
        &[
            (sq(2, 2), Color::Black, King),
            (sq(3, 1), Color::Black, Rook),
            (sq(2, 5), Color::Black, Rook),
            (sq(0, 0), Color::White, King),
            (sq(0, 1), Color::White, Pawn),
            (sq(1, 0), Color::White, Pawn),
            (sq(11, 5), Color::White, Pawn),
        ],
    );
    for (i, (outcome, searches, plies, totals, reasons)) in [
        (
            Outcome::MateInThree {
                winner: Color::Black,
            },
            1,
            1,
            (1, 0, 0, 1, 1),
            (1, 0, 0),
        ),
        (
            Outcome::MateInThree {
                winner: Color::White,
            },
            1,
            1,
            (1, 1, 0, 2, 2),
            (2, 0, 0),
        ),
        (Outcome::MaxPlyDraw, 2, 2, (1, 1, 1, 4, 4), (2, 1, 0)),
        (
            Outcome::Game(GameResult::Win {
                winner: Color::White,
                reason: WinReason::Resignation,
            }),
            11,
            10,
            (1, 2, 1, 15, 14),
            (2, 1, 1),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (start, forced) = match i {
            0 => (white_to_move.clone(), Some((sq(11, 5), sq(11, 4)))),
            1 => (
                reflect_ranks_and_swap_colors(&white_to_move),
                Some((sq(11, 6), sq(11, 7))),
            ),
            _ => (Position::initial(), None),
        };
        let mut game = Game::from_position(Rules::JCSA, start.clone());
        let mut entries = Vec::new();
        for ply in 0..searches {
            let mv = match forced {
                Some((from, to)) => game
                    .legal_moves()
                    .iter()
                    .copied()
                    .find(|mv| mv.from == from && mv.to == to)
                    .unwrap(),
                None => game.legal_moves()[0],
            };
            let played = (ply < plies).then_some(mv);
            entries.push(
                Entry::new(
                    played,
                    Value::Mcts(32_768),
                    Exclusion::None,
                    Policy::Candidates(vec![(mv, 65535)]),
                    Some(1),
                )
                .unwrap(),
            );
            if let Some(mv) = played {
                game.play(mv).unwrap();
            }
        }
        if plies == searches {
            entries.push(
                Entry::new(None, Value::None, Exclusion::None, Policy::None, Some(0)).unwrap(),
            );
        }
        let number = i as u32 + 2;
        let record =
            GameRecord::new(number, Origin::RandomSelfplay, outcome, 0, start, entries).unwrap();
        counts.add_game(&CompletedGame {
            number,
            record,
            calibration: None,
            searches: u64::from(searches),
            plies,
        });
        assert_eq!(
            (
                counts.black_wins,
                counts.white_wins,
                counts.draws,
                counts.positions,
                counts.plies
            ),
            totals
        );
        assert_eq!(counts.searches, totals.3);
        assert_eq!(
            (
                counts.mate_in_three_games,
                counts.draw_reason_max_ply,
                counts.win_reason_resignation
            ),
            reasons
        );
    }
}

#[test]
fn output_rejects_nonempty_directory_without_config_and_requires_existing_parent() {
    let directory = TemporaryDirectory::new();
    fs::write(directory.0.join("unrelated"), b"keep").unwrap();
    assert!(matches!(
        open_directory(&directory.0, &config()),
        Err(Error::NonemptyDirectory(_))
    ));
    assert_eq!(fs::read(directory.0.join("unrelated")).unwrap(), b"keep");
    assert!(!directory.0.join(".zero_selfplay.lock").exists());
    assert!(matches!(
        open_directory(&directory.0.join("absent/child"), &config()),
        Err(Error::Io(_))
    ));
}

#[test]
fn output_resumes_initialization_with_only_lock_and_temporary_config() {
    for temporary_config in [false, true] {
        let directory = TemporaryDirectory::new();
        fs::write(directory.0.join(".zero_selfplay.lock"), b"").unwrap();
        if temporary_config {
            fs::write(directory.0.join("config.json.tmp"), b"unfinished JSON").unwrap();
        }
        let config = config();
        let lock = open_directory(&directory.0, &config).unwrap();
        let saved: Config =
            serde_json::from_reader(File::open(directory.0.join("config.json")).unwrap()).unwrap();
        assert_eq!(saved, config);
        assert!(!directory.0.join("config.json.tmp").exists());
        drop(lock);
        drop(open_directory(&directory.0, &config).unwrap());
    }
}

#[test]
fn resuming_with_changed_conditions_reports_all_differences_without_writing() {
    let directory = TemporaryDirectory::new();
    let config = one_game_chunk_config();
    drop(open_directory(&directory.0, &config).unwrap());
    write_completed_chunk(
        &directory.0,
        &config,
        0,
        two_ply_calibration_record(&config),
    );
    let one = NonZeroUsize::new(1).unwrap();
    let resume = |candidate: &Config| {
        generate(&directory.0, candidate, 2, &CHECKSUM, one, one, |_| {
            panic!("a completed chunk must not require inference")
        })
    };
    let original = resume(&config).unwrap().summary;
    let saved_files = [
        "config.json",
        "summary.json",
        "chunk-00000.json",
        "chunk-00000.mnsd",
    ]
    .map(|name| {
        let path = directory.0.join(name);
        (fs::read(&path).unwrap(), path)
    });
    let assert_rejected = |changed: &Config, expected: &[&str]| {
        let error = resume(changed).err();
        assert!(
            matches!(&error, Some(Error::ConfigMismatch(_))),
            "{expected:?}: {error:?}"
        );
        let Error::ConfigMismatch(mut fields) = error.unwrap() else {
            unreachable!();
        };
        fields.sort_unstable();
        assert_eq!(fields, expected);
        for (bytes, path) in &saved_files {
            assert_eq!(&fs::read(path).unwrap(), bytes, "{}", path.display());
        }
        let resumed = resume(&config).unwrap();
        assert_eq!(resumed.generated_games, 0);
        assert_eq!(resumed.summary, original);
    };

    let changes: [(_, fn(&mut Config)); 11] = [
        ("rules", |c| c.rules = minase_core::Rules::JCSA.to_string()),
        ("generation_commit", |c| {
            c.generation_commit = "f".repeat(40)
        }),
        ("network_sha256", |c| c.network_sha256 = "f".repeat(64)),
        ("nn_backend", |c| c.nn_backend = "tensorrt".into()),
        ("seed", |c| c.seed += 1),
        ("start_position", |c| {
            c.start_position = StartPosition::ShuffledSetup
        }),
        ("games", |c| c.games += 1),
        ("chunk_games", |c| c.chunk_games += 1),
        ("simulations", |c| c.simulations += 1),
        // Adjacent f64 values would be identical if rounded to f32 first.
        ("resign_threshold", |c| {
            c.resign_threshold = f64::from_bits(c.resign_threshold.to_bits() + 1)
        }),
        ("max_ply", |c| c.max_ply += 1),
    ];
    let mut all_changed = config.clone();
    for (field, change) in changes {
        let mut one_changed = config.clone();
        change(&mut one_changed);
        assert_rejected(&one_changed, &[field]);
        change(&mut all_changed);
    }
    let mut expected = changes.map(|(field, _)| field);
    expected.sort_unstable();
    assert_rejected(&all_changed, &expected);
}

#[test]
fn opening_an_existing_output_requires_the_lock_and_matching_conditions() {
    let directory = TemporaryDirectory::new();
    let config = config();
    let lock = open_directory(&directory.0, &config).unwrap();
    assert!(matches!(
        open_directory(&directory.0, &config),
        Err(Error::Locked { .. })
    ));
    drop(lock);

    let path = directory.0.join("config.json");
    let initial_bytes = fs::read(&path).unwrap();
    let changed = Config {
        nn_backend: "tensorrt".into(),
        ..config.clone()
    };
    let Err(Error::ConfigMismatch(fields)) = open_directory(&directory.0, &changed) else {
        panic!("changed backend must be rejected");
    };
    assert_eq!(fields, ["nn_backend"]);
    assert_eq!(fs::read(&path).unwrap(), initial_bytes);
    drop(open_directory(&directory.0, &config).unwrap());
}

#[test]
fn discarding_an_unfinished_chunk_removes_its_only_temporary_file() {
    let directory = TemporaryDirectory::new();
    let config = config();
    let header = Header::new(
        crate::zero_selfplay::RULES,
        config.generation_commit.clone(),
        [23; 32],
        TeacherKind::Mcts,
        u64::from(config.simulations),
        config.seed,
    )
    .unwrap();
    let writer = ChunkWriter::new(&directory.0, &config, &header, 0).unwrap();
    assert!(directory.0.join("chunk-00000.mnsd.tmp").exists());
    writer.discard(&directory.0).unwrap();
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
}
