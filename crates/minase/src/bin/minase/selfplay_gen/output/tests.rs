//! 塊の確定、再開、組み直し、および出力先の拒否条件を検査する。

use super::*;
use crate::selfplay_gen::{
    opening::read_openings,
    test_support::{TemporaryDirectory, fixed_network, royal_capture_position},
};
use fs2::FileExt;
use minase::search::SearchError;
use minase::training::records::{Entry, GameRecord, Origin, Outcome, Policy, TeacherKind};
use minase_core::{Position, to_sfen};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs::{FileTimes, OpenOptions},
    io::Cursor,
    time::{Duration, UNIX_EPOCH},
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const NETWORK_DIGEST: [u8; 32] = [0x3d; 32];

/// 段1で得た失敗を使い、出力とコマンドの境界で失敗の文脈と原因が保たれることを確かめる。
pub(in crate::selfplay_gen) fn assert_play_error_conversion(error: PlayError) {
    let error = data_error(OutputError::from(error));
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    let message = error.to_string();
    assert!(message.contains("game 37"), "{message}");
    assert!(message.contains("opening candidate search"), "{message}");

    let output_error = error
        .get_ref()
        .unwrap()
        .downcast_ref::<OutputError>()
        .unwrap();
    assert!(matches!(output_error, OutputError::Play(_)));
    let play_error = output_error
        .source()
        .expect("output error should retain the play error")
        .downcast_ref::<PlayError>()
        .unwrap();
    assert_eq!(
        play_error.source().unwrap().downcast_ref::<SearchError>(),
        Some(&SearchError::ZeroNodeLimit)
    );
}

fn nz_u16(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap()
}

fn nz_u32(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}

fn nz_usize(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).unwrap()
}

fn conditions(games: u32, chunk_games: u32, max_ply: u16, hash_mb: usize) -> GenerationConditions {
    GenerationConditions::new(
        Rules::LISHOGI,
        COMMIT.to_owned(),
        NETWORK_DIGEST,
        7,
        nz_u32(games),
        nz_u32(chunk_games),
        nz_u32(100),
        None,
        0,
        nz_u16(max_ply),
        nz_usize(hash_mb),
        None,
        false,
    )
    .unwrap()
}

fn opening_fixture(plies: &[u32]) -> (Vec<Opening>, String) {
    let text = plies
        .iter()
        .enumerate()
        .map(|(index, ply)| {
            let start = royal_capture_position(5 + u8::try_from(index).unwrap());
            format!("opening-{index} {ply} {} - {}\n", to_sfen(&start), ply + 1)
        })
        .collect::<String>();
    (
        read_openings(text.as_bytes()).unwrap(),
        hex(&Sha256::digest(text.as_bytes())),
    )
}

fn run(
    directory: &Path,
    conditions: &GenerationConditions,
    nnue: &Network,
    openings: Option<&[Opening]>,
    concurrency: usize,
) -> RunReport {
    generate_to_directory(directory, conditions, nnue, openings, nz_usize(concurrency)).unwrap()
}

fn direct_reference(conditions: &GenerationConditions, records: &[GameRecord]) -> Vec<u8> {
    let mut writer = Writer::new(Cursor::new(Vec::new()), conditions.header.clone()).unwrap();
    for record in records {
        writer.write_game(record).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn write_config(directory: &Path, conditions: &GenerationConditions) {
    fs::create_dir(directory).unwrap();
    atomic_json(directory, "config.json", &conditions.config).unwrap();
}

fn synthetic_record(number: u32, value: Value, exclusion: Exclusion) -> GameRecord {
    synthetic_record_at(number, Position::initial(), value, exclusion)
}

fn synthetic_record_at(
    number: u32,
    position: Position,
    value: Value,
    exclusion: Exclusion,
) -> GameRecord {
    GameRecord::new(
        number,
        Origin::Synthetic,
        Outcome::NotFromGame,
        0,
        position,
        vec![Entry::new(None, value, exclusion, Policy::None, None).unwrap()],
    )
    .unwrap()
}

fn write_chunk_with_header(
    directory: &Path,
    conditions: &GenerationConditions,
    header: Header,
    chunk: u32,
    records: &[GameRecord],
    statistics: Statistics,
) {
    let path = directory.join(chunk_mnsd_name(chunk));
    let mut writer = Writer::new(File::create(path).unwrap(), header).unwrap();
    for record in records {
        writer.write_game(record).unwrap();
    }
    writer.finish().unwrap().sync_all().unwrap();
    let first_game = u32::try_from(conditions.config.game_range(chunk).start).unwrap();
    let summary = ChunkSummary {
        chunk,
        first_game,
        statistics,
    };
    atomic_json(directory, &chunk_summary_name(chunk), &summary).unwrap();
}

fn write_chunk(
    directory: &Path,
    conditions: &GenerationConditions,
    chunk: u32,
    records: &[GameRecord],
    statistics: Statistics,
) {
    write_chunk_with_header(
        directory,
        conditions,
        conditions.header.clone(),
        chunk,
        records,
        statistics,
    );
}

fn output_error(result: io::Result<RunReport>) -> io::Error {
    match result {
        Ok(_) => panic!("the output must be rejected"),
        Err(error) => error,
    }
}

fn assert_report_data_eq(first: &RunReport, second: &RunReport) {
    assert_eq!(first.statistics, second.statistics);
    assert_eq!(first.recorded, second.recorded);
}

fn assert_finalized_output(directory: &Path, chunk_count: u32) {
    let mut expected = vec![
        "config.json".to_owned(),
        "teacher.mnsd".to_owned(),
        LOCK_NAME.to_owned(),
    ];
    for chunk in 0..chunk_count {
        expected.extend([chunk_mnsd_name(chunk), chunk_summary_name(chunk)]);
    }
    let mut actual: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

/// 完成済みの塊は、空の中間塊と短い末尾があっても対局番号順に連結する。
#[test]
fn fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks() {
    let temporary = TemporaryDirectory::new();
    let output = temporary.0.join("output");
    let conditions = conditions(5, 2, 61, 1);
    write_config(&output, &conditions);
    let records = [
        synthetic_record_at(
            1,
            royal_capture_position(5),
            Value::AlphaBeta(-9),
            Exclusion::None,
        ),
        synthetic_record_at(
            2,
            royal_capture_position(6),
            Value::AlphaBeta(4),
            Exclusion::None,
        ),
        synthetic_record_at(
            5,
            royal_capture_position(7),
            Value::AlphaBeta(31),
            Exclusion::None,
        ),
    ];
    write_chunk(
        &output,
        &conditions,
        0,
        &records[..2],
        Statistics {
            black_wins: 2,
            recorded_positions: 2,
            ..Statistics::default()
        },
    );
    write_chunk(
        &output,
        &conditions,
        1,
        &[],
        Statistics {
            discarded_games: 2,
            ..Statistics::default()
        },
    );
    write_chunk(
        &output,
        &conditions,
        2,
        &records[2..],
        Statistics {
            white_wins: 1,
            recorded_positions: 1,
            ..Statistics::default()
        },
    );

    let (_lock, chunks) = open_output(&output, &conditions).unwrap();
    let (statistics, _) =
        assemble_committed_chunks(&output, &conditions, &chunks, nz_usize(2)).unwrap();

    assert_eq!(
        (
            statistics.black_wins,
            statistics.white_wins,
            statistics.discarded_games
        ),
        (2, 1, 2)
    );
    assert_eq!(
        fs::read(output.join("teacher.mnsd")).unwrap(),
        direct_reference(&conditions, &records)
    );
}

/// 復号で求める分布、除外数、重複数は既知の入力と一致する。
#[test]
fn reassembly_statistics_match_hand_counted_records() {
    let temporary = TemporaryDirectory::new();
    let mut conditions = conditions(5, 3, 64, 1);
    conditions.config.record_one_in = NonZeroU64::new(4);
    conditions.config.cheap_nodes = NonZeroU32::new(8);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    let first = [
        synthetic_record(1, Value::AlphaBeta(-2), Exclusion::None),
        synthetic_record(2, Value::AlphaBeta(0), Exclusion::Tactical),
        synthetic_record(3, Value::None, Exclusion::Repetition),
    ];
    write_chunk(
        &output,
        &conditions,
        0,
        &first,
        Statistics {
            black_wins: 3,
            searched_positions: 5,
            searched_positions_full: 3,
            searched_positions_cheap: 1,
            searched_positions_opening: 1,
            recordable_positions: 3,
            recorded_positions: 1,
            excluded_tactical: 1,
            excluded_repetition: 1,
            total_plies: 3,
            searched_plies: 3,
            searched_nodes: 316,
            searched_nodes_full: 240,
            searched_nodes_cheap: 6,
            searched_nodes_opening: 70,
            ..Statistics::default()
        },
    );
    let second = [synthetic_record(4, Value::AlphaBeta(2), Exclusion::None)];
    write_chunk(
        &output,
        &conditions,
        1,
        &second,
        Statistics {
            discarded_games: 1,
            white_wins: 1,
            searched_positions: 4,
            searched_positions_full: 1,
            searched_positions_cheap: 2,
            searched_positions_opening: 1,
            recordable_positions: 1,
            recorded_positions: 1,
            total_plies: 1,
            searched_plies: 1,
            searched_nodes: 163,
            searched_nodes_full: 90,
            searched_nodes_cheap: 13,
            searched_nodes_opening: 60,
            ..Statistics::default()
        },
    );

    let (_lock, chunks) = open_output(&output, &conditions).unwrap();
    let (statistics, recorded) =
        assemble_committed_chunks(&output, &conditions, &chunks, nz_usize(2)).unwrap();

    assert_eq!(statistics.black_wins, 3);
    assert_eq!(statistics.white_wins, 1);
    assert_eq!(statistics.discarded_games, 1);
    assert_eq!(
        [
            statistics.searched_positions,
            statistics.searched_positions_full,
            statistics.searched_positions_cheap,
            statistics.searched_positions_opening,
        ],
        [9, 4, 3, 2]
    );
    assert_eq!(
        [
            statistics.searched_nodes,
            statistics.searched_nodes_full,
            statistics.searched_nodes_cheap,
            statistics.searched_nodes_opening,
        ],
        [479, 330, 19, 130]
    );
    assert_eq!(recorded.exclusions, [0, 0, 1, 1, 0]);
    assert_eq!(recorded.score_frequencies[score_index(-2)], 1);
    assert_eq!(recorded.score_frequencies[score_index(2)], 1);
    assert_eq!(recorded.score_frequencies.iter().sum::<u64>(), 2);
    assert_eq!(recorded.duplicate_positions, 1);
    let mut reader = Reader::new(File::open(output.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 4);
    assert_eq!(reader.header().entry_count(), 4);
    let mut numbers = Vec::new();
    while let Some(game) = reader.read_game().unwrap() {
        numbers.push(game.record().game_number());
    }
    assert_eq!(numbers, [1, 2, 3, 4]);
}

/// 欠けた塊だけを作り直し、残した塊を変更しない。
#[test]
fn resume_regenerates_only_the_missing_chunk() {
    let temporary = TemporaryDirectory::new();
    let nnue = fixed_network();
    let (openings, checksum) = opening_fixture(&[60; 3]);
    let mut conditions = conditions(3, 1, 61, 1);
    conditions.config.openings_sha256 = Some(checksum);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    let first = synthetic_record(1, Value::AlphaBeta(-8), Exclusion::None);
    let last = synthetic_record(3, Value::AlphaBeta(12), Exclusion::None);
    let old_time = UNIX_EPOCH + Duration::from_secs(1_000_000);
    let mut original = Vec::new();
    for (chunk, record) in [(0, &first), (2, &last)] {
        write_chunk(
            &output,
            &conditions,
            chunk,
            std::slice::from_ref(record),
            Statistics {
                black_wins: 1,
                recorded_positions: 1,
                ..Statistics::default()
            },
        );
        for name in [chunk_mnsd_name(chunk), chunk_summary_name(chunk)] {
            let path = output.join(name);
            let file = OpenOptions::new().write(true).open(&path).unwrap();
            file.set_times(FileTimes::new().set_modified(old_time))
                .unwrap();
            original.push((fs::read(&path).unwrap(), path));
        }
    }
    fs::write(
        output.join(format!("{}.tmp", chunk_mnsd_name(1))),
        b"incomplete",
    )
    .unwrap();

    let report = run(&output, &conditions, &nnue, Some(&openings), 1);

    assert_eq!(report.chunks_reused, 2);
    assert_finalized_output(&output, 3);
    let regenerated_chunk: ChunkSummary =
        serde_json::from_reader(File::open(output.join(chunk_summary_name(1))).unwrap()).unwrap();
    assert_eq!(report.generated_statistics, regenerated_chunk.statistics);
    for (bytes, path) in original {
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), old_time);
    }
    let mut reader = Reader::new(File::open(output.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 3);
    assert_eq!(reader.read_game().unwrap().unwrap().record(), &first);
    let generated = reader.read_game().unwrap().unwrap();
    assert_eq!(generated.record().game_number(), 2);
    assert_eq!(
        generated.record().start_position(),
        &royal_capture_position(6)
    );
    assert_eq!(reader.read_game().unwrap().unwrap().record(), &last);
    assert!(reader.read_game().unwrap().is_none());
}

/// 全塊が確定済みなら、置換表を作らず組み直す。
#[test]
fn completed_chunks_skip_transposition_table_construction() {
    let temporary = TemporaryDirectory::new();
    let nnue = fixed_network();
    let conditions = conditions(1, 1, 1, usize::MAX);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    write_chunk(
        &output,
        &conditions,
        0,
        &[],
        Statistics {
            discarded_games: 1,
            ..Statistics::default()
        },
    );

    let report = run(&output, &conditions, &nnue, None, 8);

    assert_eq!(report.chunks_reused, 1);
    assert_eq!(report.statistics.discarded_games, 1);
    assert_eq!(report.generated_statistics, Statistics::default());
    assert_finalized_output(&output, 1);
    let mut reader = Reader::new(File::open(output.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 0);
    assert!(reader.read_game().unwrap().is_none());
}

/// 実戦開始局面の添字は欠番を詰めず、別の並列度・出力先でも同じ記録を書く。
#[test]
fn real_workers_reproduce_missing_chunk_across_parallelism() {
    let temporary = TemporaryDirectory::new();
    let nnue = fixed_network();
    // 最初の塊では1局目だけ保存され、2局目は開始時に手数上限に達している。
    let (openings, checksum) = opening_fixture(&[60, 61, 60]);
    let mut conditions = conditions(3, 2, 61, 1);
    conditions.config.openings_sha256 = Some(checksum);
    let output = temporary.0.join("output");
    let first = run(&output, &conditions, &nnue, Some(&openings), 1);
    assert_eq!(first.chunks_reused, 0);
    assert_finalized_output(&output, 2);
    assert_eq!(first.statistics.discarded_games, 1);
    let mut first_chunk =
        Reader::new(File::open(output.join(chunk_mnsd_name(0))).unwrap()).unwrap();
    let kept = first_chunk.read_game().unwrap().unwrap();
    assert_eq!(kept.record().game_number(), 1);
    assert_eq!(kept.record().start_position(), &royal_capture_position(5));
    assert!(first_chunk.read_game().unwrap().is_none());
    let saved: serde_json::Value =
        serde_json::from_reader(File::open(output.join("config.json")).unwrap()).unwrap();
    assert_eq!(
        saved,
        serde_json::json!({
            "rules": "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
            "generation_commit": COMMIT,
            "network_checksum": hex(&NETWORK_DIGEST),
            "seed": 7,
            "games": 3,
            "chunk_games": 2,
            "nodes": 100,
            "policy": { "opening_score_limit": 1700, "adjudication_score": 4250, "adjudication_plies": 5 },
            "random_moves": 0,
            "max_ply": 61,
            "hash_mb": 1,
            "openings_sha256": conditions.config.openings_sha256,
            "dirty": false,
        })
    );

    let relocated = temporary.0.join("relocated");
    fs::create_dir(&relocated).unwrap();
    for name in [
        "config.json".to_owned(),
        chunk_mnsd_name(0),
        chunk_summary_name(0),
    ] {
        fs::copy(output.join(&name), relocated.join(&name)).unwrap();
    }
    let resumed = run(&relocated, &conditions, &nnue, Some(&openings), 2);

    assert_eq!(resumed.chunks_reused, 1);
    assert_finalized_output(&relocated, 2);
    assert_report_data_eq(&first, &resumed);
    for name in [
        chunk_mnsd_name(0),
        chunk_summary_name(0),
        chunk_mnsd_name(1),
        chunk_summary_name(1),
        "teacher.mnsd".into(),
    ] {
        assert_eq!(
            fs::read(relocated.join(&name)).unwrap(),
            fs::read(output.join(&name)).unwrap(),
            "{name}"
        );
    }
    let mut reader = Reader::new(File::open(relocated.join(chunk_mnsd_name(1))).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 1);
    let missing = reader.read_game().unwrap().unwrap();
    assert_eq!(missing.record().game_number(), 3);
    assert_eq!(
        missing.record().start_position(),
        &royal_capture_position(7)
    );
    assert!(reader.read_game().unwrap().is_none());

    let mut reader = Reader::new(File::open(relocated.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 2);
    assert_eq!(reader.read_game().unwrap().unwrap().record(), kept.record());
    assert_eq!(
        reader.read_game().unwrap().unwrap().record(),
        missing.record()
    );
    assert!(reader.read_game().unwrap().is_none());
}

/// 確定した塊を残して再開しても、本と探索の統計は並列度によらず一致する。
#[test]
fn sparse_teacher_and_search_statistics_survive_resume_and_parallelism() {
    let temporary = TemporaryDirectory::new();
    let nnue = fixed_network();
    let conditions = GenerationConditions::new(
        Rules::LISHOGI,
        COMMIT.to_owned(),
        NETWORK_DIGEST,
        7,
        nz_u32(3),
        nz_u32(1),
        nz_u32(32),
        Some(SparseSearch {
            record_one_in: NonZeroU64::new(4).unwrap(),
            cheap_nodes: nz_u32(8),
        }),
        0,
        nz_u16(650),
        nz_usize(1),
        None,
        false,
    )
    .unwrap();
    let original = temporary.0.join("original");
    let parallel = temporary.0.join("parallel");
    let interrupted = temporary.0.join("interrupted");
    let first = run(&original, &conditions, &nnue, None, 1);
    let second = run(&parallel, &conditions, &nnue, None, 2);
    fs::create_dir(&interrupted).unwrap();
    for name in [
        "config.json".to_owned(),
        chunk_mnsd_name(0),
        chunk_summary_name(0),
    ] {
        fs::copy(original.join(&name), interrupted.join(name)).unwrap();
    }

    let resumed = run(&interrupted, &conditions, &nnue, None, 2);
    assert_eq!(resumed.chunks_reused, 1);
    let teacher = fs::read(original.join("teacher.mnsd")).unwrap();
    let mut reader = Reader::new(teacher.as_slice()).unwrap();
    let game_count = reader.header().game_count();
    assert!(game_count > 0);
    let mut previous = 0;
    while let Some(game) = reader.read_game().unwrap() {
        let number = game.record().game_number();
        assert!(previous < number && number <= 3);
        previous = number;
    }
    assert!(first.statistics.searched_nodes_full > 0);
    assert!(first.statistics.searched_nodes_cheap > 0);
    assert!(first.statistics.searched_nodes_opening > 0);
    for (path, report) in [(parallel, second), (interrupted, resumed)] {
        assert_finalized_output(&path, 3);
        assert_eq!(fs::read(path.join("teacher.mnsd")).unwrap(), teacher);
        assert_report_data_eq(&report, &first);
        for chunk in 0..3 {
            for name in [chunk_mnsd_name(chunk), chunk_summary_name(chunk)] {
                assert_eq!(
                    fs::read(original.join(&name)).unwrap(),
                    fs::read(path.join(&name)).unwrap(),
                    "{name}"
                );
            }
        }
    }
}

/// 保存する条件の差分は、変更した欄の名前だけを返す。
#[test]
fn config_differences_report_every_changed_field() {
    let original = conditions(2, 1, 64, 1).config;
    assert!(original.differences(&original).is_empty());

    macro_rules! mismatch {
        ($($field:ident).+, $value:expr, $name:literal) => {{
            let mut changed = original.clone();
            changed.$($field).+ = $value;
            assert_eq!(changed.differences(&original), [$name]);
        }};
    }
    mismatch!(rules, "different".to_owned(), "rules");
    mismatch!(generation_commit, "f".repeat(40), "generation_commit");
    mismatch!(network_checksum, hex(&[0x51; 32]), "network_checksum");
    mismatch!(seed, 8, "seed");
    mismatch!(games, nz_u32(3), "games");
    mismatch!(chunk_games, nz_u32(2), "chunk_games");
    mismatch!(nodes, nz_u32(101), "nodes");
    mismatch!(record_one_in, NonZeroU64::new(4), "record_one_in");
    mismatch!(cheap_nodes, NonZeroU32::new(8), "cheap_nodes");
    mismatch!(random_moves, 1, "random_moves");
    mismatch!(max_ply, nz_u16(65), "max_ply");
    mismatch!(policy.opening_score_limit, 1701, "policy");
    mismatch!(policy.adjudication_score, 4251, "policy");
    mismatch!(policy.adjudication_plies, 6, "policy");
    mismatch!(hash_mb, nz_usize(2), "hash_mb");

    mismatch!(openings_sha256, Some(hex(&[0x27; 32])), "openings_sha256");

    let mut saved = original;
    saved.openings_sha256 = Some(hex(&[0x27; 32]));
    for (digest, expected) in [
        ([0x27; 32], &[][..]),
        ([0x51; 32], &["openings_sha256"][..]),
    ] {
        let mut resumed = saved.clone();
        resumed.openings_sha256 = Some(hex(&digest));
        assert_eq!(resumed.differences(&saved), expected);
    }
}

/// 未コミットの変更を含む生成は塊をまたいで再開しない。
#[test]
fn resume_rejects_dirty_committed_chunks_and_rewrites_empty_output() {
    let temporary = TemporaryDirectory::new();
    for (saved_dirty, current_dirty) in [(true, false), (false, true)] {
        let mut saved = conditions(1, 1, 61, 1);
        saved.config.dirty = saved_dirty;
        let mut current = saved.clone();
        current.config.dirty = current_dirty;

        let committed = temporary.0.join(format!("committed-{saved_dirty}"));
        write_config(&committed, &saved);
        write_chunk(
            &committed,
            &saved,
            0,
            &[],
            Statistics {
                discarded_games: 1,
                ..Statistics::default()
            },
        );
        let config_path = committed.join("config.json");
        let before = fs::read(&config_path).unwrap();
        assert!(matches!(
            open_output(&committed, &current),
            Err(OutputError::DirtyResume)
        ));
        assert_eq!(fs::read(config_path).unwrap(), before);

        let empty = temporary.0.join(format!("empty-{saved_dirty}"));
        write_config(&empty, &saved);
        let (_lock, chunks) = open_output(&empty, &current).unwrap();
        assert!(chunks.is_empty());
        let rewritten: Config =
            serde_json::from_reader(File::open(empty.join("config.json")).unwrap()).unwrap();
        assert_eq!(rewritten, current.config);
    }
}

/// 集計JSONに対応するMNSDがなければ置換表を構築する前に拒否する。
#[test]
fn missing_committed_mnsd_fails_before_table_construction() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(2, 2, 1, usize::MAX);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    atomic_json(
        &output,
        &chunk_summary_name(0),
        &ChunkSummary {
            chunk: 0,
            first_game: 1,
            statistics: Statistics {
                discarded_games: 2,
                ..Statistics::default()
            },
        },
    )
    .unwrap();

    let error = output_error(generate_to_directory(
        &output,
        &conditions,
        &fixed_network(),
        None,
        nz_usize(1),
    ));
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    let cause = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<OutputError>());
    assert!(
        matches!(cause, Some(OutputError::MissingChunkFile { chunk: 0, path })
            if path == &output.join(chunk_mnsd_name(0))),
        "{error:?}"
    );
    assert!(!output.join("teacher.mnsd").exists());
}

/// 集計JSONの塊番号がファイル名と異なれば拒否する。
#[test]
fn chunk_summary_number_must_match_its_file_name() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(2, 2, 1, 1);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    fs::write(output.join(chunk_mnsd_name(0)), b"").unwrap();
    atomic_json(
        &output,
        &chunk_summary_name(0),
        &ChunkSummary {
            chunk: 1,
            first_game: 1,
            statistics: Statistics::default(),
        },
    )
    .unwrap();

    let error = open_output(&output, &conditions).err();
    assert!(
        matches!(
            error,
            Some(OutputError::ChunkSummaryNumberMismatch {
                file_chunk: 0,
                saved_chunk: 1,
            })
        ),
        "{error:?}"
    );
}

/// 集計JSONの先頭対局番号が担当範囲と異なれば拒否する。
#[test]
fn chunk_summary_first_game_must_match_its_range() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(4, 2, 1, 1);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    fs::write(output.join(chunk_mnsd_name(1)), b"").unwrap();
    atomic_json(
        &output,
        &chunk_summary_name(1),
        &ChunkSummary {
            chunk: 1,
            first_game: 2,
            statistics: Statistics::default(),
        },
    )
    .unwrap();

    let error = open_output(&output, &conditions).err();
    assert!(
        matches!(
            error,
            Some(OutputError::ChunkSummaryFirstGameMismatch {
                chunk: 1,
                saved: 2,
                expected: 3,
            })
        ),
        "{error:?}"
    );
}

/// 完成教師は全塊が揃ってから公開する。
#[test]
fn assembly_does_not_publish_a_teacher_when_a_chunk_is_missing() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(1, 1, 1, 1);
    let output = temporary.0.join("output");
    write_config(&output, &conditions);
    let (_lock, chunks) = open_output(&output, &conditions).unwrap();

    let error = assemble_committed_chunks(&output, &conditions, &chunks, nz_usize(1)).err();

    assert!(
        matches!(error, Some(OutputError::IncompleteChunks)),
        "{error:?}"
    );
    assert!(!output.join("teacher.mnsd").exists());
}

/// ヘッダ、担当範囲、および塊の局数を組み直し前に検査する。
#[test]
fn reassembly_rejects_header_range_and_count_errors() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(2, 2, 64, 1);

    let header_path = temporary.0.join("header");
    write_config(&header_path, &conditions);
    let wrong_header = Header::new(
        Rules::LISHOGI,
        COMMIT.to_owned(),
        NETWORK_DIGEST,
        TeacherKind::AlphaBeta,
        100,
        8,
    )
    .unwrap();
    write_chunk_with_header(
        &header_path,
        &conditions,
        wrong_header,
        0,
        &[],
        Statistics {
            discarded_games: 2,
            ..Statistics::default()
        },
    );
    let (_lock, chunks) = open_output(&header_path, &conditions).unwrap();
    let error = assemble_committed_chunks(&header_path, &conditions, &chunks, nz_usize(1)).err();
    assert!(
        matches!(error, Some(OutputError::HeaderMismatch { chunk: 0 })),
        "{error:?}"
    );

    let range_path = temporary.0.join("range");
    write_config(&range_path, &conditions);
    write_chunk(
        &range_path,
        &conditions,
        0,
        &[synthetic_record(3, Value::AlphaBeta(0), Exclusion::None)],
        Statistics {
            discarded_games: 1,
            recorded_positions: 1,
            ..Statistics::default()
        },
    );
    let (_lock, chunks) = open_output(&range_path, &conditions).unwrap();
    let error = assemble_committed_chunks(&range_path, &conditions, &chunks, nz_usize(1)).err();
    assert!(
        matches!(
            error,
            Some(OutputError::GameOutOfRange {
                chunk: 0,
                game: 3,
                first: 1,
                end: 3
            })
        ),
        "{error:?}"
    );

    let count_path = temporary.0.join("count");
    write_config(&count_path, &conditions);
    write_chunk(
        &count_path,
        &conditions,
        0,
        &[synthetic_record(1, Value::AlphaBeta(0), Exclusion::None)],
        Statistics {
            recorded_positions: 1,
            ..Statistics::default()
        },
    );
    let (_lock, chunks) = open_output(&count_path, &conditions).unwrap();
    let error = assemble_committed_chunks(&count_path, &conditions, &chunks, nz_usize(1)).err();
    assert!(
        matches!(
            error,
            Some(OutputError::ChunkGameCountMismatch {
                chunk: 0,
                saved: 1,
                discarded: 0,
                expected: 2,
            })
        ),
        "{error:?}"
    );
}

/// 条件のない非空出力先と、別記述子が保持するロックを拒否する。
#[test]
fn nonempty_and_locked_directories_are_rejected() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(1, 1, 1, 1);
    let nonempty = temporary.0.join("nonempty");
    fs::create_dir(&nonempty).unwrap();
    fs::write(nonempty.join("unrelated"), b"keep").unwrap();
    let error = open_output(&nonempty, &conditions).err();
    assert!(
        matches!(&error, Some(OutputError::NonemptyDirectory(path)) if path == &nonempty),
        "{error:?}"
    );
    assert_eq!(fs::read(nonempty.join("unrelated")).unwrap(), b"keep");
    assert!(!nonempty.join("config.json").exists());
    assert!(!nonempty.join("teacher.mnsd").exists());

    let locked = temporary.0.join("locked");
    fs::create_dir(&locked).unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(locked.join(LOCK_NAME))
        .unwrap();
    lock.try_lock_exclusive().unwrap();
    let error = open_output(&locked, &conditions).err();
    assert!(
        matches!(&error, Some(OutputError::Locked { path, .. }) if path == &locked),
        "{error:?}"
    );
    FileExt::unlock(&lock).unwrap();
}

/// 壊れた生成条件と塊の集計はJSONのエラーとして拒否する。
#[test]
fn corrupt_config_and_chunk_summary_return_json_errors() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(1, 1, 1, 1);

    let config_path = temporary.0.join("bad-config");
    fs::create_dir(&config_path).unwrap();
    fs::write(config_path.join("config.json"), b"{").unwrap();
    let error = open_output(&config_path, &conditions).err();
    assert!(matches!(error, Some(OutputError::Json(_))), "{error:?}");

    let summary_path = temporary.0.join("bad-summary");
    write_config(&summary_path, &conditions);
    fs::write(summary_path.join(chunk_summary_name(0)), b"{").unwrap();
    fs::write(summary_path.join(chunk_mnsd_name(0)), b"").unwrap();
    let error = open_output(&summary_path, &conditions).err();
    assert!(matches!(error, Some(OutputError::Json(_))), "{error:?}");
}

#[test]
fn assembly_preserves_which_section_of_a_committed_chunk_was_truncated() {
    let temporary = TemporaryDirectory::new();
    let conditions = conditions(1, 1, 1, 1);
    let record = synthetic_record(1, Value::None, Exclusion::None);
    for (len, expected) in [
        (HEADER_LEN - 1, records::Section::Header),
        (
            HEADER_LEN + records::GAME_HEADER_LEN - 1,
            records::Section::GameHeader,
        ),
        (
            HEADER_LEN + records::GAME_HEADER_LEN + 1,
            records::Section::Entry,
        ),
    ] {
        let output = temporary.0.join(len.to_string());
        write_config(&output, &conditions);
        write_chunk(
            &output,
            &conditions,
            0,
            std::slice::from_ref(&record),
            Statistics::default(),
        );
        File::options()
            .write(true)
            .open(output.join(chunk_mnsd_name(0)))
            .unwrap()
            .set_len(u64::try_from(len).unwrap())
            .unwrap();

        let (_lock, chunks) = open_output(&output, &conditions).unwrap();
        let error = assemble_committed_chunks(&output, &conditions, &chunks, nz_usize(1)).err();
        assert!(
            matches!(error, Some(OutputError::Records(records::Error::Truncated(section))) if section == expected),
            "expected truncated {expected:?}, got {error:?}"
        );
        assert!(!output.join("teacher.mnsd").exists());
    }
}

#[test]
fn generation_boundary_retains_committed_chunk_decode_error() {
    let temporary = TemporaryDirectory::new();
    let output = temporary.0.join("output");
    let conditions = conditions(1, 1, 1, 1);
    write_config(&output, &conditions);
    write_chunk(
        &output,
        &conditions,
        0,
        &[],
        Statistics {
            discarded_games: 1,
            ..Statistics::default()
        },
    );
    fs::write(output.join(chunk_mnsd_name(0)), b"MNSD").unwrap();

    let error = output_error(generate_to_directory(
        &output,
        &conditions,
        &fixed_network(),
        None,
        nz_usize(1),
    ));

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    let cause = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<OutputError>());
    assert!(
        matches!(
            cause,
            Some(OutputError::Records(records::Error::Truncated(
                records::Section::Header
            )))
        ),
        "{error:?}"
    );
    assert!(!output.join("teacher.mnsd").exists());
}

#[test]
fn summary_displays_cumulative_positions_and_rates_for_only_this_run() {
    let conditions = conditions(2, 1, 1, 1);
    let mut report = RunReport {
        statistics: Statistics {
            searched_positions: 60,
            recorded_positions: 30,
            ..Statistics::default()
        },
        recorded: RecordedStatistics::default(),
        chunks_reused: 1,
        generated_statistics: Statistics {
            searched_positions: 15,
            recorded_positions: 5,
            ..Statistics::default()
        },
        elapsed: Duration::from_millis(2500),
    };
    for (elapsed, elapsed_field, searched_rate, recorded_rate) in [
        (
            Duration::from_millis(2500),
            "2.500000",
            "6.000000",
            "2.000000",
        ),
        (Duration::ZERO, "0.000000", "0.000000", "0.000000"),
    ] {
        report.elapsed = elapsed;
        let mut output = Vec::new();
        report
            .write_summary(&mut output, &conditions, nz_usize(1))
            .unwrap();
        let summary = String::from_utf8(output).unwrap();
        for (key, value) in [
            ("searched_positions", "60"),
            ("recorded_positions", "30"),
            ("elapsed_seconds", elapsed_field),
            ("searched_positions_per_second", searched_rate),
            ("recorded_positions_per_second", recorded_rate),
        ] {
            let values: Vec<_> = summary
                .lines()
                .filter_map(|line| line.split_once(": "))
                .filter_map(|(field, value)| (field == key).then_some(value))
                .collect();
            assert_eq!(values, [value], "{key} with elapsed={elapsed:?}");
        }
    }
}

/// 候補を捨てても、塊からの再開と同時対局数は本と集計を変えない。
#[test]
fn rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics() {
    let temporary = TemporaryDirectory::new();
    let nnue = fixed_network();
    let mut conditions = conditions(4, 2, 200, 1);
    conditions.config.policy.opening_score_limit = 0;
    conditions.config.policy.adjudication_score = 1;
    conditions.config.policy.adjudication_plies = 5;
    let whole = temporary.0.join("whole");
    let parallel = temporary.0.join("parallel");
    let resumed = temporary.0.join("resumed");
    let reference = run(&whole, &conditions, &nnue, None, 1);
    assert!(reference.statistics.rejected_openings > 0);
    assert_eq!(
        reference.statistics.searched_positions,
        reference.statistics.rejected_openings
            + reference.statistics.searched_plies
            + reference.statistics.evaluation_adjudication_wins
    );
    assert!(reference.statistics.black_wins + reference.statistics.white_wins > 0);
    let other = run(&parallel, &conditions, &nnue, None, 3);
    assert_report_data_eq(&reference, &other);
    fs::create_dir(&resumed).unwrap();
    for name in [
        "config.json".to_owned(),
        chunk_mnsd_name(0),
        chunk_summary_name(0),
    ] {
        fs::copy(whole.join(&name), resumed.join(name)).unwrap();
    }
    let resumed_report = run(&resumed, &conditions, &nnue, None, 2);
    assert_eq!(resumed_report.chunks_reused, 1);
    assert_report_data_eq(&reference, &resumed_report);
    for path in [&parallel, &resumed] {
        assert_eq!(
            fs::read(whole.join("teacher.mnsd")).unwrap(),
            fs::read(path.join("teacher.mnsd")).unwrap()
        );
        for chunk in 0..2 {
            for name in [chunk_mnsd_name(chunk), chunk_summary_name(chunk)] {
                assert_eq!(
                    fs::read(whole.join(&name)).unwrap(),
                    fs::read(path.join(name)).unwrap()
                );
            }
        }
    }
    let reader = Reader::new(File::open(whole.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().rules(), minase_core::Rules::LISHOGI);
    assert_eq!(
        reader.header().game_count() + reference.statistics.discarded_games,
        4
    );
}

/// ネットの検査和や間引き条件が違えば、確定済みの出力を変更せず再開を拒む。
#[test]
fn resume_rejects_changed_network_digest_or_sparse_settings_without_writing() {
    let temporary = TemporaryDirectory::new();
    let output = temporary.0.join("output");
    let mut original = conditions(1, 1, 61, 1);
    original.config.record_one_in = NonZeroU64::new(4);
    original.config.cheap_nodes = NonZeroU32::new(8);
    write_config(&output, &original);
    write_chunk(
        &output,
        &original,
        0,
        &[synthetic_record(1, Value::AlphaBeta(9), Exclusion::None)],
        Statistics {
            black_wins: 1,
            recorded_positions: 1,
            ..Statistics::default()
        },
    );
    fs::copy(output.join(chunk_mnsd_name(0)), output.join("teacher.mnsd")).unwrap();
    let files = [
        "config.json".to_owned(),
        "teacher.mnsd".to_owned(),
        chunk_mnsd_name(0),
        chunk_summary_name(0),
    ]
    .map(|name| {
        let path = output.join(name);
        (fs::read(&path).unwrap(), path)
    });
    {
        let (_lock, chunks) = open_output(&output, &original).unwrap();
        assert_eq!(chunks.keys().copied().collect::<Vec<_>>(), [0]);
    }

    let mut changed = original.clone();
    changed.config.network_checksum = hex(&[0x51; 32]);
    assert!(matches!(
        open_output(&output, &changed),
        Err(OutputError::ConfigMismatch(fields)) if fields == ["network_checksum"]
    ));
    for (k, cheap_nodes, expected) in [
        (Some(5), Some(8), &["record_one_in"][..]),
        (Some(4), Some(9), &["cheap_nodes"][..]),
        (None, None, &["record_one_in", "cheap_nodes"][..]),
    ] {
        let mut changed = original.clone();
        changed.config.record_one_in = k.and_then(NonZeroU64::new);
        changed.config.cheap_nodes = cheap_nodes.and_then(NonZeroU32::new);
        assert!(matches!(
            open_output(&output, &changed),
            Err(OutputError::ConfigMismatch(fields)) if fields == expected
        ));
    }
    for (bytes, path) in files {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
