//! 投了の有効・無効、MNSDの内容、手数上限、および欠けた塊だけの再生成を検査する。
//! 学習済みのネットを使わず、本番のEvaluator境界から決定的な値を与える。

use super::*;
use std::fs::{self, File, FileTimes};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use minase::nn::test_util::UniformEvaluator;
use minase::nn::{Evaluator, NnError, Query};
use minase::training::records::{
    self, DecodedGame, Header, Outcome, Policy, Reader, TeacherKind, Value,
};
use minase_core::{
    Color, Game, Move, Position,
    notation::usi,
    rng::{XorShift64, derive_seed},
};
use output::{Config, RunReport, Summary};

pub(super) struct TemporaryDirectory(pub(super) PathBuf);

impl TemporaryDirectory {
    pub(super) fn new() -> Self {
        Self(minase::test_util::create_temp_dir("minase-zero-selfplay"))
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove the test directory");
    }
}

pub(super) const CHECKSUM: [u8; 32] = [23; 32];

pub(super) fn config() -> Config {
    Config {
        rules: RULES.to_string(),
        generation_commit: "0123456789abcdef0123456789abcdef01234567".into(),
        network_sha256: minase::datagen::hex(&CHECKSUM),
        nn_backend: "cpu".into(),
        seed: 7,
        start_position: cli::StartPosition::Initial,
        games: 6,
        chunk_games: 2,
        simulations: 4,
        resign_threshold: 0.01,
        max_ply: 20,
    }
}

fn nz(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).unwrap()
}

struct BiasedEvaluator;

impl Evaluator for BiasedEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        for query in queries {
            logits.resize(logits.len() + query.moves.len(), 0.0);
            values.push(if query.position.side_to_move() == Color::Black {
                0.001
            } else {
                0.999
            });
        }
        Ok(())
    }
}

// 手順、着手後の手番側から見た価値、着手前の手番側から見た教師値の組。
// 先手の最低値1/8は3手目、後手の最低値1/4は12手目に置く。
const CALIBRATION_SAMPLES: [(&str, f32, u16); 12] = [
    ("1i1h", 0.5, 32768),
    ("1d1e", 0.25, 49151),
    ("2i2h", 0.875, 8192),
    ("2d2e", 0.5, 32768),
    ("3i3h", 0.5, 32768),
    ("3d3e", 0.5, 32768),
    ("5i5h", 0.5, 32768),
    ("5d5e", 0.5, 32768),
    ("6i6h", 0.5, 32768),
    ("6d6e", 0.5, 32768),
    ("7i7h", 0.5, 32768),
    ("7d7e", 0.75, 16384),
];

struct CalibrationEvaluator(Vec<(Position, Option<Move>, f32)>);

impl CalibrationEvaluator {
    fn new() -> Self {
        let mut game = Game::new(RULES);
        let mut positions = Vec::with_capacity(CALIBRATION_SAMPLES.len() + 1);
        let mut value = 0.5;
        for (text, next_value, _) in CALIBRATION_SAMPLES {
            let mv = usi::parse(game.position(), text).unwrap();
            positions.push((game.position().clone(), Some(mv), value));
            game.play(mv).unwrap();
            value = next_value;
        }
        positions.push((game.position().clone(), None, value));
        Self(positions)
    }
}

impl Evaluator for CalibrationEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        for query in queries {
            let (_, preferred, value) = self
                .0
                .iter()
                .find(|(position, _, _)| position == query.position)
                .expect("expected an evaluation of a position in the scripted game");
            logits.extend(
                query
                    .moves
                    .iter()
                    .map(|&mv| if *preferred == Some(mv) { 1000.0 } else { 0.0 }),
            );
            values.push(*value);
        }
        Ok(())
    }
}

fn generate(path: &Path, config: &Config, threads: usize, batch: usize) -> RunReport {
    output::generate(
        path,
        config,
        u64::MAX,
        &CHECKSUM,
        nz(threads),
        nz(batch),
        |_| Ok(Box::new(BiasedEvaluator)),
    )
    .unwrap()
}

fn read_games(path: &Path) -> (Header, Vec<DecodedGame>) {
    let mut reader = Reader::new(File::open(path).unwrap()).unwrap();
    let header = reader.header().clone();
    let mut games = Vec::new();
    while let Some(game) = reader.read_game().unwrap() {
        games.push(game);
    }
    (header, games)
}

fn all_records(path: &Path, config: &Config) -> Vec<DecodedGame> {
    (0..config.games.div_ceil(config.chunk_games))
        .flat_map(|chunk| read_games(&path.join(format!("chunk-{chunk:05}.mnsd"))).1)
        .collect()
}

fn assert_searched_entry(entry: &records::Entry, ply: usize, expected: u16) {
    assert!(entry.played_move().is_some(), "ply {ply}");
    assert_eq!(entry.value(), Value::Mcts(expected), "ply {ply}");
    let Policy::Candidates(candidates) = entry.policy() else {
        panic!("every search has a policy, ply {ply}");
    };
    assert_eq!(
        candidates.iter().map(|(_, p)| u32::from(*p)).sum::<u32>(),
        65535
    );
    assert_eq!(entry.visits(), Some(1));
}

fn assert_unsearched_entry(entry: &records::Entry) {
    assert_eq!(
        (
            entry.played_move(),
            entry.value(),
            entry.policy(),
            entry.visits()
        ),
        (None, Value::None, &Policy::None, Some(0))
    );
}

#[test]
fn generated_calibration_continues_then_records_a_terminal_entry() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 1,
        chunk_games: 1,
        simulations: 1,
        max_ply: 12,
        // 10手目以後もこの閾値を下回るが、校正局なので投了しない。
        resign_threshold: 0.8,
        ..config()
    };
    let report = output::generate(
        &directory.0,
        &config,
        u64::MAX,
        &CHECKSUM,
        nz(1),
        nz(1),
        |_| Ok(Box::new(CalibrationEvaluator::new())),
    )
    .unwrap();
    let (header, games) = read_games(&directory.0.join("chunk-00000.mnsd"));
    let [decoded] = games.as_slice() else {
        panic!("expected one calibration game");
    };
    let record = decoded.record();
    assert_eq!(record.game_number(), 1);
    assert_eq!(record.start_ply(), 0);
    assert_eq!(record.start_position(), &Position::initial());
    assert_eq!(record.origin(), records::Origin::RandomSelfplay);
    assert_eq!(record.outcome(), Outcome::MaxPlyDraw);
    assert_eq!(record.entries().len(), 13);
    for (ply, (entry, (text, _, expected))) in record.entries()[..12]
        .iter()
        .zip(CALIBRATION_SAMPLES)
        .enumerate()
    {
        assert_searched_entry(entry, ply, expected);
        assert_eq!(
            entry.played_move(),
            Some(usi::parse(&decoded.positions()[ply], text).unwrap()),
            "ply {ply}"
        );
    }
    assert_unsearched_entry(&record.entries()[12]);

    let counts = &report.summary.counts;
    assert_eq!(
        (
            counts.games,
            counts.no_resign_games,
            counts.win_reason_resignation
        ),
        (1, 1, 0)
    );
    assert_eq!(
        (
            counts.positions,
            counts.searches,
            counts.draw_reason_max_ply
        ),
        (12, 12, 1)
    );
    assert_eq!(
        counts.resign_calibration_games,
        [game::ResignCalibrationGame {
            game: 1,
            result: game::CalibrationResult::Draw,
            min_value_black: 0.125,
            min_value_white: 0.25,
        }]
    );
    assert_eq!(report.summary.training_positions, 12);
    assert_eq!(report.summary.training_files, ["chunk-00000.mnsd"]);

    // 規則書第33条第6項のLishogiのコードが実際の塊のヘッダにも届く。
    assert_eq!(header.rules(), minase_core::Rules::LISHOGI);
    assert_eq!(header.teacher_kind(), TeacherKind::Mcts);
    assert_eq!(header.teacher_search_budget(), 1);
    assert_eq!(header.seed(), config.seed);
    assert_eq!(header.generation_commit(), config.generation_commit);
    assert_eq!(header.network_checksum(), &CHECKSUM);
    let saved_config: serde_json::Value =
        serde_json::from_reader(File::open(directory.0.join("config.json")).unwrap()).unwrap();
    assert_eq!(
        saved_config["rules"],
        "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only"
    );
    let saved: Summary =
        serde_json::from_reader(File::open(directory.0.join("summary.json")).unwrap()).unwrap();
    assert_eq!(saved, report.summary);
}

#[test]
fn resume_regenerates_only_missing_chunk_deterministically_across_parallelism() {
    for start_position in [
        cli::StartPosition::Initial,
        cli::StartPosition::ShuffledSetup,
    ] {
        let directory = TemporaryDirectory::new();
        let config = Config {
            start_position,
            ..config()
        };
        let first = generate(&directory.0, &config, 2, 2);
        assert!(first.summary.counts.win_reason_resignation > 0);
        let repeated_directory = TemporaryDirectory::new();
        let repeated = generate(&repeated_directory.0, &config, 1, 3);
        assert_eq!(repeated.summary, first.summary);
        let mut before = Vec::new();
        let old_time = UNIX_EPOCH + Duration::from_secs(1_000_000);
        for chunk in 0..3 {
            assert!(
                !directory
                    .0
                    .join(format!("chunk-{chunk:05}.resigned.mnsd"))
                    .exists()
            );
            for suffix in [".mnsd", ".json"] {
                let path = directory.0.join(format!("chunk-{chunk:05}{suffix}"));
                assert_eq!(
                    fs::read(&path).unwrap(),
                    fs::read(repeated_directory.0.join(path.file_name().unwrap())).unwrap()
                );
                File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_times(FileTimes::new().set_modified(old_time))
                    .unwrap();
                before.push((
                    chunk,
                    path.clone(),
                    fs::read(&path).unwrap(),
                    fs::metadata(&path).unwrap().modified().unwrap(),
                ));
            }
        }
        let summary_path = directory.0.join("summary.json");
        let mut stale = serde_json::to_value(&first.summary).unwrap();
        stale["target_positions"] = serde_json::json!(1);
        for (case, summary_bytes) in [
            ("malformed summary", b"stale summary".to_vec()),
            ("outdated target", serde_json::to_vec(&stale).unwrap()),
        ] {
            fs::remove_file(directory.0.join("chunk-00001.json")).unwrap();
            fs::write(
                directory.0.join("chunk-00001.mnsd.tmp"),
                vec![0xff; 100_000],
            )
            .unwrap();
            fs::write(&summary_path, summary_bytes).unwrap();
            let resumed = output::generate(
                &directory.0,
                &config,
                u64::MAX,
                &CHECKSUM,
                nz(1),
                nz(3),
                |_| Ok(Box::new(BiasedEvaluator)),
            );
            assert!(resumed.is_ok(), "{case}: {:?}", resumed.as_ref().err());
            let resumed = resumed.unwrap();
            assert_eq!(resumed.generated_games, 2, "{case}");
            assert_eq!(resumed.summary, first.summary, "{case}");
            let saved: Summary =
                serde_json::from_reader(File::open(&summary_path).unwrap()).unwrap();
            assert_eq!(saved, first.summary, "{case}");
            for (chunk, path, bytes, modified) in &before {
                assert_eq!(
                    &fs::read(path).unwrap(),
                    bytes,
                    "{case}: {}",
                    path.display()
                );
                let file_time = fs::metadata(path).unwrap().modified().unwrap();
                if *chunk == 1 {
                    assert_ne!(file_time, *modified, "{case}: {}", path.display());
                    File::options()
                        .write(true)
                        .open(path)
                        .unwrap()
                        .set_times(FileTimes::new().set_modified(*modified))
                        .unwrap();
                } else {
                    assert_eq!(file_time, *modified, "{case}: {}", path.display());
                }
            }
        }
        let complete = output::generate(
            &directory.0,
            &config,
            u64::MAX,
            &CHECKSUM,
            nz(3),
            nz(4),
            |_| panic!("completed cycles must not construct an evaluator"),
        )
        .unwrap();
        assert_eq!(complete.generated_games, 0);
        assert_eq!(complete.generated_positions, 0);
        assert_eq!(complete.summary, first.summary);
    }
}

#[test]
fn reaching_target_stops_generation_at_the_first_complete_chunk() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        seed: 1,
        ..config()
    };
    let report = output::generate(&directory.0, &config, 1, &CHECKSUM, nz(1), nz(1), |_| {
        Ok(Box::new(BiasedEvaluator))
    })
    .unwrap();
    let saved: Summary =
        serde_json::from_reader(File::open(directory.0.join("summary.json")).unwrap()).unwrap();
    let first: output::ChunkSummary =
        serde_json::from_reader(File::open(directory.0.join("chunk-00000.json")).unwrap()).unwrap();
    assert_eq!(saved, report.summary);
    assert_eq!(saved.target_positions, 1);
    assert_eq!(saved.chunks, 1);
    assert_eq!(saved.counts, first.counts);
    assert_eq!(saved.counts.games, 2);
    assert!(saved.counts.positions >= 1);
    let mut committed_games = 0;
    for entry in fs::read_dir(&directory.0).unwrap() {
        let path = entry.unwrap().path();
        assert_ne!(
            path.extension().and_then(|suffix| suffix.to_str()),
            Some("tmp")
        );
        if path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("chunk-")
            && path.extension().and_then(|suffix| suffix.to_str()) == Some("json")
        {
            let chunk: output::ChunkSummary =
                serde_json::from_reader(File::open(path).unwrap()).unwrap();
            committed_games += chunk.counts.games;
        }
    }
    assert_eq!(report.generated_games, committed_games);
    assert_eq!(committed_games, saved.counts.games);
    assert!(report.generated_games < u64::from(config.games));
    assert_eq!(saved.training_files, ["chunk-00000.mnsd"]);
}

type EvaluationBatch = Vec<(u64, usize)>;

struct BatchRecorder {
    batches: Arc<Mutex<Vec<EvaluationBatch>>>,
    openings: [(u64, Move); 4],
}

impl Evaluator for BatchRecorder {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.batches.lock().unwrap().push(
            queries
                .iter()
                .map(|query| (query.position.zobrist(), query.moves.len()))
                .collect(),
        );
        logits.clear();
        values.clear();
        for query in queries {
            let key = query.position.zobrist();
            let preferred = self.openings.iter().find(|&&(start, _)| start == key);
            logits.extend(query.moves.iter().map(|mv| {
                if preferred.is_some_and(|(_, best)| mv == best) {
                    1000.0
                } else {
                    0.0
                }
            }));
            values.push((1 + key % 61) as f32 / 64.0);
        }
        Ok(())
    }
}

#[test]
fn inference_batches_contain_multiple_games_and_max_ply_draws_keep_records() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 4,
        chunk_games: 4,
        start_position: cli::StartPosition::ShuffledSetup,
        simulations: 1,
        resign_threshold: 0.0,
        max_ply: 3,
        ..config()
    };
    let openings = std::array::from_fn(|index| {
        let seed = derive_seed(config.seed, index as u64 + 1);
        let start = Position::shuffled_initial(&mut XorShift64::new(derive_seed(seed.get(), 0)));
        let game = Game::from_position(RULES, start);
        (game.position().zobrist(), game.legal_moves()[index])
    });
    let starts = openings.map(|(key, _)| key);
    let distinct: std::collections::BTreeSet<_> = starts.into_iter().collect();
    assert_eq!(
        distinct.len(),
        4,
        "this fixture needs distinct starting positions"
    );
    let distinct_moves: std::collections::HashSet<_> = openings.iter().map(|&(_, mv)| mv).collect();
    assert_eq!(
        distinct_moves.len(),
        4,
        "the four roots need different preferred moves"
    );
    let run = |width| {
        let batches = Arc::new(Mutex::new(Vec::new()));
        let output = directory.0.join(format!("batch-{width}"));
        let report = output::generate(
            &output,
            &config,
            u64::MAX,
            &CHECKSUM,
            nz(1),
            nz(width),
            |_| {
                Ok(Box::new(BatchRecorder {
                    batches: Arc::clone(&batches),
                    openings,
                }))
            },
        )
        .unwrap();
        let counts = &report.summary.counts;
        assert_eq!(counts.draw_reason_max_ply, 4);
        assert_eq!(counts.plies, 12);
        assert_eq!(counts.positions, 12);
        assert_eq!(counts.win_reason_resignation, 0);
        let records = all_records(&output, &config);
        assert_eq!(records.len(), 4);
        let actual_batches = std::mem::take(&mut *batches.lock().unwrap());
        assert!(
            actual_batches
                .iter()
                .all(|batch| (1..=width).contains(&batch.len()))
        );
        (records, actual_batches)
    };
    let (serial, _) = run(1);
    let (batched, batches) = run(3);
    let distinct_starts = batches
        .iter()
        .map(|batch| {
            starts
                .iter()
                .filter(|&start| batch.iter().any(|(key, _)| key == start))
                .count()
        })
        .max();
    assert_eq!(
        distinct_starts,
        Some(3),
        "expected three distinct opening positions in one inference batch"
    );
    assert!(
        batches
            .iter()
            .any(|batch| batch.windows(2).any(|pair| pair[0].1 != pair[1].1)),
        "expected differing logits slice lengths within a batch"
    );
    for (number, (decoded, &(start, preferred))) in batched.iter().zip(&openings).enumerate() {
        assert_eq!(decoded.record().game_number(), number as u32 + 1);
        assert_eq!(decoded.record().start_position().zobrist(), start);
        assert_eq!(
            decoded.record().entries()[0].played_move(),
            Some(preferred),
            "game {number}"
        );
    }
    for (a, b) in serial.iter().zip(&batched) {
        assert_eq!(a.record(), b.record());
    }
}

#[derive(Clone, Copy)]
enum Failure {
    Values,
    Logits,
    Nan,
    Inference,
    Panic,
}

struct FailingEvaluator {
    failure: Failure,
    dropped: Arc<AtomicUsize>,
}

impl Drop for FailingEvaluator {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

impl Evaluator for FailingEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        UniformEvaluator.evaluate(queries, logits, values)?;
        match self.failure {
            Failure::Values => {
                values.pop();
            }
            Failure::Logits => {
                logits.pop();
            }
            Failure::Nan => values[0] = f32::NAN,
            Failure::Inference => return Err(NnError::MissingOutput { name: "value" }),
            Failure::Panic => panic!("inference panic fixture"),
        }
        Ok(())
    }
}

#[test]
fn inference_failures_keep_typed_causes_join_all_workers_and_allow_resume() {
    for failure in [
        Failure::Values,
        Failure::Logits,
        Failure::Nan,
        Failure::Inference,
        Failure::Panic,
    ] {
        let directory = TemporaryDirectory::new();
        let config = config();
        let dropped = Arc::new(AtomicUsize::new(0));
        let error = output::generate(
            &directory.0,
            &config,
            u64::MAX,
            &CHECKSUM,
            nz(2),
            nz(2),
            |_| {
                Ok(Box::new(FailingEvaluator {
                    failure,
                    dropped: Arc::clone(&dropped),
                }))
            },
        )
        .err()
        .unwrap();
        assert_eq!(dropped.load(Ordering::Relaxed), 2);
        match failure {
            Failure::Values => assert!(matches!(
                error,
                Error::Inference(NnError::OutputShape { name: "values", .. })
            )),
            Failure::Logits => assert!(matches!(
                error,
                Error::Inference(NnError::OutputShape { name: "logits", .. })
            )),
            Failure::Nan => assert!(matches!(
                error,
                Error::Mcts(minase::search::mcts::Error::Tree(
                    minase::search::mcts::tree::TreeError::InvalidEvaluation
                ))
            )),
            Failure::Inference => {
                use std::error::Error as _;
                assert!(error.source().unwrap().is::<NnError>());
                assert!(matches!(
                    error,
                    Error::Inference(NnError::MissingOutput { name: "value" })
                ));
            }
            Failure::Panic => assert!(
                matches!(error, Error::Panic(payload) if payload.downcast_ref::<&str>() == Some(&"inference panic fixture"))
            ),
        }
        assert!(!directory.0.join("summary.json").exists());
        let resumed = generate(&directory.0, &config, 1, 2);
        assert_eq!(resumed.generated_games, u64::from(config.games));
    }
}

#[test]
fn shuffled_records_start_at_seeded_setup_and_record_every_search() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        start_position: cli::StartPosition::ShuffledSetup,
        games: 2,
        max_ply: 12,
        simulations: 1,
        resign_threshold: 0.0,
        ..config()
    };
    generate(&directory.0, &config, 2, 2);
    let games = all_records(&directory.0, &config);
    assert_eq!(games.len(), 2);
    for (number, decoded) in (1..=2).zip(&games) {
        let record = decoded.record();
        assert_eq!(record.game_number(), number);
        let seed = derive_seed(config.seed, u64::from(number));
        let expected = Position::shuffled_initial(&mut XorShift64::new(derive_seed(seed.get(), 0)));
        assert_eq!(record.start_ply(), 0);
        assert_eq!(record.start_position(), &expected);
        assert_eq!(record.origin(), records::Origin::RandomSelfplay);
        assert_eq!(record.outcome(), Outcome::MaxPlyDraw);
        let (terminal, searched) = record.entries().split_last().unwrap();
        assert_eq!(searched.len(), 12);
        for (ply, entry) in searched.iter().enumerate() {
            let expected = if ply.is_multiple_of(2) { 66 } else { 65469 };
            assert_searched_entry(entry, ply, expected);
        }
        assert_unsearched_entry(terminal);
    }
    assert_ne!(
        games[0].record().start_position(),
        games[1].record().start_position()
    );
}

#[test]
fn cli_requires_options_and_validates_values() {
    use clap::{Parser, error::ErrorKind};
    use cli::Backend::{Cpu, Cuda, TensorRt};
    use cli::StartPosition::{Initial, ShuffledSetup};

    let complete = [
        "minase",
        "data",
        "zero-selfplay",
        "--output-dir",
        "cycle",
        "--nn-model",
        "net.onnx",
        "--nn-backend",
        "cpu",
        "--generation-commit",
        "0123456789abcdef0123456789abcdef01234567",
        "--seed",
        "123",
        "--games",
        "3",
        "--target-positions",
        "300",
        "--chunk-games",
        "2",
        "--simulations",
        "8",
        "--resign-threshold",
        "0.25",
        "--threads",
        "1",
        "--devices",
        "1",
        "--games-per-thread",
        "2",
        "--start-position",
        "shuffled-setup",
    ];
    for index in (3..complete.len()).step_by(2) {
        let name = complete[index];
        // 開始種別の欠落は最上位CLIの診断用の代表例で検査する。
        if name == "--start-position" {
            continue;
        }
        let error = crate::Arguments::try_parse_from(
            complete[..index]
                .iter()
                .chain(&complete[index + 2..])
                .copied(),
        )
        .err()
        .unwrap_or_else(|| panic!("accepted missing {name}"));
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument, "{name}");
        assert!(error.to_string().contains(name), "{name}: {error}");
    }

    let parse_value = |name: &str, value: &str| -> Result<Arguments, clap::Error> {
        let index = complete.iter().position(|&arg| arg == name).unwrap();
        // `-`で始まる値も別のオプションと解釈させず、値パーサへ渡す。
        let argument = format!("{name}={value}");
        let input = complete[..index]
            .iter()
            .copied()
            .chain([argument.as_str()])
            .chain(complete[index + 2..].iter().copied());
        let Some(crate::Command::Data(crate::DataCommand::ZeroSelfplay(args))) =
            crate::Arguments::try_parse_from(input)?.command
        else {
            panic!("expected data zero-selfplay");
        };
        Ok(args)
    };
    for (name, invalid) in [
        ("--resign-threshold", "-0.01"),
        ("--resign-threshold", "1.01"),
        ("--resign-threshold", "NaN"),
        ("--resign-threshold", "inf"),
        ("--resign-threshold", "-inf"),
        ("--resign-threshold", "invalid"),
        ("--resign-threshold", ""),
        ("--games", "0"),
        ("--target-positions", "0"),
        ("--target-positions", "-1"),
        ("--target-positions", "18446744073709551616"),
        ("--chunk-games", "0"),
        ("--simulations", "0"),
        ("--simulations", "-1"),
        ("--simulations", "1.5"),
        ("--simulations", "4294967296"),
        ("--threads", "0"),
        ("--devices", "0"),
        ("--devices", "-1"),
        ("--devices", "18446744073709551616"),
        ("--games-per-thread", "0"),
        ("--generation-commit", "abc"),
        ("--generation-commit", "あ"),
        (
            "--generation-commit",
            "é23456789abcdef0123456789abcdef01234567",
        ),
        (
            "--generation-commit",
            "g123456789abcdef0123456789abcdef01234567",
        ),
        ("--nn-backend", "auto"),
        ("--start-position", "random-opening"),
        ("--start-position", "random"),
        ("--start-position", "unknown"),
        ("--start-position", ""),
    ] {
        assert!(parse_value(name, invalid).is_err(), "{name} {invalid:?}");
    }
    for (spelling, expected) in [("initial", Initial), ("shuffled-setup", ShuffledSetup)] {
        assert_eq!(
            parse_value("--start-position", spelling)
                .unwrap()
                .start_position,
            expected
        );
    }
    for (spelling, expected) in [("cpu", Cpu), ("cuda", Cuda), ("tensorrt", TensorRt)] {
        let parsed = parse_value("--nn-backend", spelling).unwrap();
        assert!(matches!(
            (parsed.nn_backend, expected),
            (Cpu, Cpu) | (Cuda, Cuda) | (TensorRt, TensorRt)
        ));
    }
    for (spelling, expected) in [("0", 0.0_f64), ("1", 1.0), ("0.01", 0.01)] {
        assert_eq!(
            parse_value("--resign-threshold", spelling)
                .unwrap()
                .resign_threshold
                .to_bits(),
            expected.to_bits()
        );
    }
    for (spelling, expected) in [
        ("1", 1),
        ("2", 2),
        ("3", 3),
        ("4", 4),
        ("5", 5),
        ("6", 6),
        ("32", 32),
        ("4294967295", u32::MAX),
    ] {
        assert_eq!(
            parse_value("--simulations", spelling).unwrap().simulations,
            expected
        );
    }
    for (spelling, expected) in [("1", 1), ("18446744073709551615", u64::MAX)] {
        assert_eq!(
            parse_value("--target-positions", spelling)
                .unwrap()
                .target_positions,
            expected
        );
    }
    let error = crate::Arguments::try_parse_from(
        complete.into_iter().chain(["--playthrough-percent", "100"]),
    )
    .err()
    .unwrap();
    assert_eq!(error.kind(), ErrorKind::UnknownArgument);
}

fn execution_arguments(
    directory: &Path,
    backend: cli::Backend,
    threads: usize,
    devices: usize,
) -> Arguments {
    Arguments {
        output_dir: directory.join("output"),
        nn_model: directory.join("missing.onnx"),
        nn_backend: backend,
        generation_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        seed: 1,
        start_position: cli::StartPosition::Initial,
        games: 2,
        target_positions: 100,
        chunk_games: 2,
        simulations: 4,
        resign_threshold: 0.0,
        threads: nz(threads),
        devices: nz(devices),
        games_per_thread: nz(1),
    }
}

// 複数GPU化の設計: 倍数の判定を先に行い、CPUではGPUを照会しない。
#[test]
fn startup_validates_thread_and_device_combinations_before_reading_network() {
    let directory = TemporaryDirectory::new();
    use cli::Backend::{Cpu, Cuda, TensorRt};
    for (backend, threads, devices) in [
        (TensorRt, 3, 2),
        (Cuda, 3, 2),
        (Cpu, 3, 2),
        (Cpu, 4, 2),
        (Cpu, 4, 1),
        (TensorRt, 1, 1),
        (TensorRt, 2, 2),
        (TensorRt, 8, 4),
        (Cuda, 1, 1),
        (Cuda, 2, 2),
        (Cuda, 8, 4),
    ] {
        let arguments = execution_arguments(&directory.0, backend, threads, devices);
        match (backend, threads, devices) {
            (_, 3, 2) => assert!(matches!(
                run(arguments),
                Err(Error::ThreadsNotMultipleOfDevices { threads, devices })
                    if threads.get() == 3 && devices.get() == 2
            )),
            (Cpu, 4, 2) => assert!(matches!(
                run(arguments), Err(Error::CpuDeviceCount { devices }) if devices.get() == 2
            )),
            (Cpu, 4, 1) => assert!(matches!(
                run(arguments), Err(Error::Inference(NnError::ReadNetwork { path, .. }))
                    if path == directory.0.join("missing.onnx")
            )),
            (Cuda | TensorRt, _, _) => arguments.validate_execution().unwrap(),
            _ => unreachable!(),
        }
    }
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
}

// 複数GPU化の設計: 使用するGPUの枚数は、照会した枚数と等しくなければならない。
#[test]
fn requested_gpu_count_must_match_inventory() {
    validate_gpu_count(nz(4), nz(4)).unwrap();
    assert!(matches!(
        validate_gpu_count(nz(2), nz(4)),
        Err(Error::DeviceCountMismatch { requested, available })
            if requested.get() == 2 && available.get() == 4
    ));
}

// 複数GPU化の設計: 8スレッドを4枚へ0,1,2,3の順で割り当て、1枚なら全スレッドを機器0へ置く。
#[test]
fn threads_cycle_through_cuda_devices() {
    let device_ids: Vec<_> = (0..8)
        .map(|thread| device_for_thread(thread, nz(4)))
        .collect();
    assert_eq!(device_ids, [0, 1, 2, 3, 0, 1, 2, 3]);
    for device_id in device_ids {
        assert!(matches!(
            cli::Backend::Cuda.provider(device_id).unwrap(),
            minase::nn::ExecutionProvider::Cuda { device_id: actual } if actual == device_id
        ));
    }
    for thread in 0..8 {
        assert_eq!(device_for_thread(thread, nz(1)), 0);
    }
}

// [`output::generate`]の契約: 推論器の生成関数にスレッド番号を0から順に1回ずつ渡す。
#[test]
fn evaluator_factory_receives_each_thread_index_in_order() {
    let directory = TemporaryDirectory::new();
    let config = Config {
        games: 2,
        resign_threshold: 0.0,
        max_ply: 18,
        ..config()
    };
    let mut created = Vec::new();
    let report = output::generate(
        &directory.0,
        &config,
        u64::MAX,
        &CHECKSUM,
        nz(8),
        nz(1),
        |thread| {
            created.push(thread);
            Ok(Box::new(UniformEvaluator))
        },
    )
    .unwrap();
    assert_eq!(created, [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(report.generated_games, 2);
}
