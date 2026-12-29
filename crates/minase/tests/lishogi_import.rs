//! フェーズ5指示書の受理条件、再生境界、並列書き出しと開始局面の契約。

#[path = "common/engine.rs"]
pub mod engine;

use engine::{FIXED_NETWORK as TEST_NETWORK, run_cli};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicU64, Ordering};

use minase::training::records::{
    Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, Reader, TeacherKind,
    Value as TeacherValue, Writer,
};
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::{Color, Game, GameResult, Position, Rules, WinReason};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const CASES: &str = include_str!("fixtures/lishogi_import_cases.ndjson");
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "minase-phase5-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("temporary directory must be removable");
    }
}
fn json_file(path: &Path) -> Value {
    serde_json::from_reader(File::open(path).unwrap()).unwrap()
}
fn import(directory: &Directory, mode: &str, name: &str, concurrency: &str) -> Output {
    let input = directory.path("input.ndjson");
    run_cli("data", |command| {
        command
            .args(["lishogi", mode, "--eval-file", TEST_NETWORK, "--input"])
            .arg(input)
            .arg("--output")
            .arg(directory.path(name))
            .arg("--report")
            .arg(directory.path(&format!("{name}.report.json")))
            .args([
                "--nodes",
                "200",
                "--hash-mb",
                "1",
                "--concurrency",
                concurrency,
            ]);
        if mode == "games" {
            command.args(["--seed", "290501", "--allow-dirty"]);
        }
        command
    })
    .unwrap()
}
fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn games_filter_in_specified_order_and_preserve_details_and_records() {
    let dir = Directory::new();
    let mut cases: Vec<Value> = CASES
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let with_days_per_turn = cases
        .iter_mut()
        .find(|game| game["id"] == "gZ0HcfLK")
        .unwrap();
    let fields = with_days_per_turn.as_object_mut().unwrap();
    fields.remove("clock");
    fields.insert("daysPerTurn".to_owned(), json!(2));
    let input = ["SNjoPiHz", "Lqyj1bLC", "gZ0HcfLK", "variant", "illegal"]
        .into_iter()
        .map(|id| format!("{}\n", cases.iter().find(|game| game["id"] == id).unwrap()))
        .collect::<String>();
    fs::write(dir.path("input.ndjson"), input).unwrap();
    success(import(&dir, "games", "one.mnsd", "1"));
    success(import(&dir, "games", "two.mnsd", "2"));
    for suffix in ["", ".report.json"] {
        assert_eq!(
            fs::read(dir.path(&format!("one.mnsd{suffix}"))).unwrap(),
            fs::read(dir.path(&format!("two.mnsd{suffix}"))).unwrap()
        );
    }
    let report = json_file(&dir.path("one.mnsd.report.json"));
    assert_eq!(
        report["accepted_ids"],
        json!(["SNjoPiHz", "Lqyj1bLC", "gZ0HcfLK"])
    );
    assert_eq!(report["accepted"], 3);
    for (reason, ids) in [
        ("variant", vec!["variant"]),
        ("illegal_default_rules", vec!["illegal"]),
    ] {
        assert_eq!(report["excluded"][reason]["count"], ids.len(), "{reason}");
        assert_eq!(report["excluded"][reason]["ids"], json!(ids), "{reason}");
    }
    // 入力1、MNSD2、報告2の5ファイルだけを作る。
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 5);
    let mut reader = Reader::new(File::open(dir.path("one.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().rules(), minase_core::Rules::JCSA);
    assert_eq!(reader.header().teacher_kind(), TeacherKind::AlphaBeta);
    assert_eq!(reader.header().seed(), 290501);
    assert_eq!(reader.header().teacher_search_budget(), 200);
    assert_eq!(
        reader.header().network_checksum(),
        &<[u8; 32]>::from(Sha256::digest(fs::read(TEST_NETWORK).unwrap()))
    );
    let details = &report["games"];
    for (number, id, winning_color) in [
        (1, "SNjoPiHz", Color::White),
        (2, "Lqyj1bLC", Color::Black),
        (3, "gZ0HcfLK", Color::White),
    ] {
        let decoded = reader.read_game().unwrap().expect(id);
        let record = decoded.record();
        assert_eq!(record.origin(), Origin::HumanGame);
        assert_eq!(record.start_ply(), 0);
        assert_eq!(record.start_position(), &Position::initial());
        assert_eq!(record.game_number(), number, "{id}");
        let input = cases.iter().find(|input| input["id"] == id).unwrap();
        for (field, expected) in [
            ("game", json!(number)),
            ("sente_rating", input["players"]["sente"]["rating"].clone()),
            ("gote_rating", input["players"]["gote"]["rating"].clone()),
            ("speed", input["speed"].clone()),
            ("clock", input["clock"].clone()),
            ("days_per_turn", input["daysPerTurn"].clone()),
            ("status", input["status"].clone()),
            ("winner", input["winner"].clone()),
            (
                "plies",
                json!(input["moves"].as_str().unwrap().split_whitespace().count()),
            ),
        ] {
            assert_eq!(details[id].get(field), Some(&expected), "{id}: {field}");
        }
        let mut replay = Game::new(Rules::JCSA);
        let mut moves = Vec::new();
        for text in input["moves"].as_str().unwrap().split_whitespace() {
            if replay.result().is_some() {
                break;
            }
            let mv = usi::parse(replay.position(), text).unwrap();
            replay.play(mv).unwrap();
            moves.push(mv);
        }
        assert_eq!(record.entries().len(), moves.len() + 1);
        assert_eq!(
            record.outcome(),
            Outcome::Game(match replay.result() {
                Some(result) => result,
                None => GameResult::Win {
                    winner: winning_color,
                    reason: WinReason::Resignation
                },
            })
        );
        let terminal = replay.result().is_some();
        if id == "SNjoPiHz" {
            assert_eq!(
                record.outcome(),
                Outcome::Game(GameResult::Win {
                    winner: Color::White,
                    reason: WinReason::RoyalCapture,
                })
            );
        }
        let mut seen = HashSet::new();
        let mut counts = BTreeMap::from([("mate_band", 0), ("tactical", 0), ("repetition", 0)]);
        let mut recorded = 0;
        for (k, (entry, position)) in record.entries().iter().zip(decoded.positions()).enumerate() {
            assert_eq!(entry.played_move(), moves.get(k).copied(), "{id}, ply {k}");
            if terminal && k == moves.len() {
                assert_eq!(entry.value(), TeacherValue::None);
                assert_eq!(entry.policy(), &Policy::None);
                assert_eq!(entry.exclusion(), Exclusion::None);
                continue;
            }
            let TeacherValue::AlphaBeta(score) = entry.value() else {
                panic!("{id}, ply {k}: expected an alpha-beta label");
            };
            let best = match entry.policy() {
                Policy::PlayedMove => entry.played_move().unwrap(),
                Policy::Candidates(c) => {
                    let [(best, 65_535)] = c.as_slice() else {
                        panic!("{id}, ply {k}: expected exactly one best move");
                    };
                    assert_ne!(entry.played_move(), Some(*best));
                    *best
                }
                Policy::None => panic!("{id}, ply {k}: missing policy"),
            };
            let is_repeat = !seen.insert((position.zobrist(), position.rights_zobrist()));
            let (exclusion, reason) = if score.unsigned_abs() >= 29_000 {
                (Exclusion::MateBand, Some("mate_band"))
            } else if best.promote || position.captured_squares(best).iter().any(Option::is_some) {
                (Exclusion::Tactical, Some("tactical"))
            } else if is_repeat {
                (Exclusion::Repetition, Some("repetition"))
            } else {
                (Exclusion::None, None)
            };
            assert_eq!(entry.exclusion(), exclusion, "{id}, ply {k}");
            if let Some(reason) = reason {
                *counts.get_mut(reason).unwrap() += 1;
            } else {
                recorded += 1;
            }
        }
        assert_eq!(details[id]["excluded_positions"], json!(counts), "{id}");
        assert_eq!(details[id]["recorded_positions"], recorded, "{id}");
    }
    assert!(reader.read_game().unwrap().is_none());
}

#[test]
fn openings_keep_unrated_unfinished_games_and_stop_before_illegal_moves() {
    let dir = Directory::new();
    let mut game: Value = CASES
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|g| g["id"] == "opening-prefix-2u7dwJf9")
        .unwrap();
    game["rated"] = json!(false);
    game["winner"] = Value::Null;
    game["players"]["sente"]["provisional"] = json!(true);
    game["moves"] = json!(format!("{} 1あ", game["moves"].as_str().unwrap()));
    fs::write(dir.path("input.ndjson"), format!("{game}\n")).unwrap();
    success(import(&dir, "openings", "openings.txt", "2"));
    let report = json_file(&dir.path("openings.txt.report.json"));
    assert_eq!(report["accepted"], 1);
    assert!(report.get("games").is_none());
    assert_eq!(report["candidates"], 2);
    assert_eq!(report["truncated_illegal"]["opening-prefix-2u7dwJf9"], 61);
    let id = "opening-prefix-2u7dwJf9";
    let retained: Vec<usize> =
        serde_json::from_value(report["retained_plies"][id].clone()).unwrap();
    assert_eq!(report["retained"], retained.len());
    assert_eq!(
        retained,
        [40, 60]
            .into_iter()
            .filter(|ply| retained.contains(ply))
            .collect::<Vec<_>>()
    );
    assert_eq!(report["excluded_no_legal_moves"], 0);
    assert_eq!(
        retained.len() + report["excluded_score"].as_u64().unwrap() as usize,
        2
    );
    let mut replay = Game::new(Rules::JCSA);
    let mut expected = BTreeMap::new();
    for (index, text) in game["moves"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .take(60)
        .enumerate()
    {
        replay
            .play(usi::parse(replay.position(), text).unwrap())
            .unwrap();
        if index + 1 == 40 || index + 1 == 60 {
            expected.insert(index + 1, replay.position().clone());
        }
    }
    for ply in [40, 60] {
        let game = Game::from_position(Rules::JCSA, expected[&ply].clone());
        assert!(!game.legal_moves().is_empty(), "ply {ply}");
    }
    let actual: Vec<_> = fs::read_to_string(dir.path("openings.txt"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut fields = line.splitn(3, ' ');
            let id = fields.next().unwrap().to_owned();
            let ply: usize = fields.next().unwrap().parse().unwrap();
            let setup = parse_extended_sfen(fields.next().unwrap(), Rules::JCSA.moves).unwrap();
            (
                id,
                ply,
                setup.next_move_number() as usize,
                setup.restore_position().unwrap(),
            )
        })
        .collect();
    let expected: Vec<_> = retained
        .into_iter()
        .map(|ply| (id.to_owned(), ply, ply + 1, expected.remove(&ply).unwrap()))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn invalid_input_reports_line_and_does_not_leave_an_output() {
    let (name, invalid) = ("incomplete JSON", b"{".as_slice());
    let dir = Directory::new();
    let mut input = format!("{}\n", CASES.lines().next().unwrap()).into_bytes();
    input.extend_from_slice(invalid);
    input.push(b'\n');
    fs::write(dir.path("input.ndjson"), input).unwrap();
    let output = import(&dir, "games", "bad.mnsd", "1");
    assert_eq!(output.status.code(), Some(1), "{name}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("line 2"),
        "{name}"
    );
    assert!(!dir.path("bad.mnsd").exists(), "{name}");
    assert!(!dir.path("bad.mnsd.report.json").exists(), "{name}");
}

fn forced_capture_opening(id: &str, ply: u16) -> String {
    use minase_core::{
        Color::{Black, White},
        PieceKind::{King, Pawn, Rook},
        test_util::{position, sq},
    };
    let start = position(
        Black,
        &[
            (sq(0, 0), Black, King),
            (sq(5, 8), White, King),
            (sq(5, 5), Black, Rook),
            (sq(0, 1), Black, Rook),
            (sq(11, 9), White, Pawn),
        ],
    );
    format!(
        "{id} {ply} {} - {}\n",
        minase_core::to_sfen(&start),
        ply + 1
    )
}

#[test]
fn opening_generation_cli_requires_zero_random_moves_and_one_game_per_line() {
    let dir = Directory::new();
    fs::write(
        dir.path("openings.txt"),
        forced_capture_opening("first", 60) + &forced_capture_opening("second", 61),
    )
    .unwrap();
    let command = |random_moves: &str, name: &str| {
        run_cli("data", |command| {
            command
                .args([
                    "selfplay",
                    "generate",
                    "--eval-file",
                    TEST_NETWORK,
                    "--openings",
                ])
                .arg(dir.path("openings.txt"))
                .arg("--output-dir")
                .arg(dir.path(name))
                .args([
                    "--chunk-games",
                    "1",
                    "--random-moves",
                    random_moves,
                    "--seed",
                    "290502",
                    "--nodes",
                    "400",
                    "--hash-mb",
                    "1",
                    "--max-ply",
                    "62",
                    "--allow-dirty",
                ])
        })
        .unwrap()
    };
    let rejected = command("1", "bad.mnsd");
    assert_eq!(rejected.status.code(), Some(1));
    assert!(!dir.path("bad.mnsd").exists());
    let output = command("0", "selfplay.mnsd");
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let summary: BTreeMap<_, _> = stdout
        .lines()
        .filter_map(|line| line.split_once(": "))
        .collect();
    assert_eq!(summary["games"], "2");
    success(output);
    let mut reader =
        Reader::new(File::open(dir.path("selfplay.mnsd/teacher.mnsd")).unwrap()).unwrap();
    for (number, ply) in [(1, 60), (2, 61)] {
        let decoded = reader.read_game().unwrap().unwrap();
        assert_eq!(decoded.record().game_number(), number);
        assert_eq!(decoded.record().start_ply(), ply);
        assert_eq!(decoded.record().origin(), Origin::HumanOpeningSelfplay);
    }
    assert!(reader.read_game().unwrap().is_none());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn existing_outputs_are_preserved() {
    let dir = Directory::new();
    fs::write(dir.path("input.ndjson"), CASES).unwrap();
    fs::write(dir.path("existing.mnsd"), b"keep").unwrap();
    assert_eq!(
        import(&dir, "games", "existing.mnsd", "1").status.code(),
        Some(1)
    );
    assert_eq!(fs::read(dir.path("existing.mnsd")).unwrap(), b"keep");
}

/// 各欄の意味と、先頭N局というdumpの単位および全対局の集計を検査する。
#[test]
fn inspect_dump_reports_entry_fields_and_summarizes_all_games() {
    let dir = Directory::new();
    let path = dir.path("dump.mnsd");
    let kind = TeacherKind::AlphaBeta;
    let header = Header::new(
        minase_core::Rules::JCSA,
        "1".repeat(40),
        [0xab; 32],
        kind,
        42,
        7,
    )
    .unwrap();
    let mut writer = Writer::new(File::create(&path).unwrap(), header).unwrap();
    let mut game = Game::new(Rules::JCSA);
    let first = usi::parse(game.position(), "1i1h").unwrap();
    let initial = game.position().clone();
    game.play(first).unwrap();
    let last_position = game.position().clone();
    let best = game.legal_moves()[0];
    let value = TeacherValue::AlphaBeta(123);
    let visits = None;
    let record = GameRecord::new(
        9,
        Origin::HumanGame,
        Outcome::Game(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Resignation,
        }),
        4,
        initial.clone(),
        vec![
            Entry::new(
                Some(first),
                value,
                Exclusion::Tactical,
                Policy::PlayedMove,
                visits,
            )
            .unwrap(),
            Entry::new(
                None,
                value,
                Exclusion::None,
                Policy::Candidates(vec![(best, 65_535)]),
                visits,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    writer.write_game(&record).unwrap();
    writer
        .write_game(
            &GameRecord::new(
                12,
                Origin::Synthetic,
                Outcome::NotFromGame,
                0,
                initial.clone(),
                vec![
                    Entry::new(
                        None,
                        TeacherValue::None,
                        Exclusion::None,
                        Policy::None,
                        visits.map(|_| 0),
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        )
        .unwrap();
    writer.finish().unwrap();
    let output = run_cli("data", |command| {
        command
            .args(["selfplay", "inspect"])
            .arg(&path)
            .args(["--dump", "1"])
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let (header, rest) = text.split_once("entry: 9 0\n").unwrap();
    let (first_entry, rest) = rest.split_once("entry: 9 1\n").unwrap();
    let (last_entry, summary) = rest.split_once("summary:\n").unwrap();
    let fields = |section: &str| -> BTreeMap<String, String> {
        section
            .lines()
            .filter_map(|line| line.split_once(": "))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    };
    let header = fields(header);
    for (key, expected) in [
        ("magic", "MNSD".to_owned()),
        ("format_version", "4".to_owned()),
        ("rule_set", "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard".to_owned()),
        ("generation_commit", "1".repeat(40)),
        ("network_checksum", "ab".repeat(32)),
        ("teacher_kind", format!("{kind:?}")),
        ("teacher_search_budget", "42".to_owned()),
        ("seed", "7".to_owned()),
        ("game_count", "2".to_owned()),
        ("entry_count", "3".to_owned()),
    ] {
        assert_eq!(header[key], expected, "{kind:?}: header {key}");
    }
    for (section, position, side, exclusion, policy, played, outcome, ply) in [
        (
            first_entry,
            &initial,
            "Black",
            "tactical",
            "played".to_owned(),
            "1i1h",
            "Win",
            "4",
        ),
        (
            last_entry,
            &last_position,
            "White",
            "none",
            format!("1 {}:65535", usi::text_generated(&last_position, best)),
            "none",
            "Loss",
            "5",
        ),
    ] {
        let entry = fields(section);
        for (key, expected) in [
            ("sfen", minase_core::to_sfen(position)),
            ("side_to_move", side.to_owned()),
            ("lion_square", "none".to_owned()),
            ("lion_by_kirin_promotion", "false".to_owned()),
            ("value", "123".to_owned()),
            ("exclusion", exclusion.to_owned()),
            ("policy", policy),
            ("played_move", played.to_owned()),
            ("outcome", outcome.to_owned()),
            ("game_number", "9".to_owned()),
            ("ply", ply.to_owned()),
            ("origin", "HumanGame".to_owned()),
        ] {
            assert_eq!(entry[key], expected, "{kind:?}: ply={ply}, {key}");
        }
        assert_eq!(
            entry.get("root_visits").map(String::as_str),
            visits.map(|_| "456"),
            "{kind:?}: ply={ply}"
        );
        assert!(
            !entry.contains_key("entry"),
            "--dump 1 must omit the second game"
        );
    }
    let summary = fields(summary);
    for (key, expected) in [
        ("games", 2),
        ("entries", 3),
        ("games_origin_0", 0),
        ("games_origin_1", 0),
        ("games_origin_2", 1),
        ("games_origin_3", 1),
        ("exclusion_none", 2),
        ("exclusion_mate_band", 0),
        ("exclusion_tactical", 1),
        ("exclusion_repetition", 0),
        ("value_none", 1),
        ("policy_none", 1),
        ("policy_played", 1),
        ("policy_candidates", 1),
        ("policy_candidate_count_1", 1),
        ("eligible_positions", 1),
        ("origin_0", 0),
        ("origin_1", 0),
        ("origin_2", 1),
        ("origin_3", 0),
        ("outcome_loss", 1),
        ("outcome_draw", 0),
        ("outcome_win", 0),
        ("score_minimum", 123),
        ("score_maximum", 123),
        ("black_to_move", 0),
        ("white_to_move", 1),
    ] {
        assert_eq!(
            summary[key].parse::<u64>().unwrap(),
            expected,
            "{kind:?}: summary {key}"
        );
    }
    assert_eq!(summary["score_average"], "123.000000");
    // 2局目だけを途中で切り、失敗位置と非0終了を検査する。
    let mut bytes = fs::read(&path).unwrap();
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    let output = run_cli("data", |command| {
        command.args(["selfplay", "inspect"]).arg(&path)
    })
    .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("game at file index 2:"));
}

/// 保存対局だけの除外数と学習対象数はファイルから数え直して一致し、打ち切り対局は書かれない。
#[test]
fn selfplay_summary_counts_saved_entries_and_discards_capped_games() {
    let dir = Directory::new();
    let opening = dir.path("capture.txt");
    fs::write(&opening, forced_capture_opening("capture", 60)).unwrap();
    for (cap, expected_saved, expected_discarded) in [(61, 1, "0"), (60, 0, "1")] {
        let output_directory = dir.path(&format!("selfplay-{cap}"));
        let path = output_directory.join("teacher.mnsd");
        let output = run_cli("data", |command| {
            command
                .args([
                    "selfplay",
                    "generate",
                    "--eval-file",
                    TEST_NETWORK,
                    "--output-dir",
                ])
                .arg(&output_directory)
                .arg("--openings")
                .arg(&opening)
                .args([
                    "--chunk-games",
                    "1",
                    "--seed",
                    "7",
                    "--nodes",
                    "100",
                    "--random-moves",
                    "0",
                    "--hash-mb",
                    "1",
                    "--concurrency",
                    "1",
                    "--max-ply",
                    &cap.to_string(),
                    "--allow-dirty",
                ])
        })
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).unwrap();
        let summary: BTreeMap<_, _> = text.lines().filter_map(|l| l.split_once(": ")).collect();
        let mut reader = Reader::new(File::open(path).unwrap()).unwrap();
        let mut saved_games = 0;
        let mut eligible = 0;
        let mut exclusions = [0; 5];
        while let Some(decoded) = reader.read_game().unwrap() {
            saved_games += 1;
            assert_eq!(
                decoded.record().outcome(),
                Outcome::Game(GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::RoyalCapture,
                })
            );
            assert_eq!(decoded.record().entries().len(), 2);
            for entry in decoded.record().entries() {
                exclusions[entry.exclusion() as usize] += 1;
                if entry.exclusion() == Exclusion::None && entry.value() != TeacherValue::None {
                    eligible += 1;
                }
            }
        }
        assert_eq!(
            summary["recorded_positions"].parse::<u64>().unwrap(),
            eligible
        );
        for (index, reason) in ["mate_band", "tactical", "repetition", "check"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                summary[format!("excluded_{reason}_in_saved_games").as_str()]
                    .parse::<u64>()
                    .unwrap(),
                exclusions[index + 1]
            );
        }
        assert_eq!(saved_games, expected_saved, "cap {cap}");
        assert_eq!(summary["games_discarded_max_ply"], expected_discarded);
        if expected_saved == 0 {
            assert_eq!(reader.header().entry_count(), 0);
        }
        assert_eq!(reader.header().game_count(), saved_games);
        assert_eq!(
            reader.header().entry_count(),
            exclusions.iter().sum::<u64>()
        );
        assert_eq!(
            summary["games"].parse::<u64>().unwrap(),
            saved_games + summary["games_discarded_max_ply"].parse::<u64>().unwrap()
        );
    }
}

/// 引数解析に失敗したプロセスは終了コード2を返す。
#[test]
fn missing_eval_file_exits_with_usage_error() {
    let output = run_cli("data", |command| {
        command.args([
            "lishogi", "openings", "--input", "unused", "--output", "unused", "--report", "unused",
        ])
    })
    .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--eval-file <EVAL_FILE>"));
}
