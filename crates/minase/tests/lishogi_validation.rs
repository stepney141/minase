//! 固定の検証用データの入力契約、lishogi規則による照合とMNSDの保存を検証する。

#[path = "common/engine.rs"]
pub mod engine;

use engine::run_cli;
use minase::training::records::{
    Exclusion, Origin, Outcome, Policy, Reader, TeacherKind, Value as TeacherValue,
};
use minase_core::{Color, Game, GameResult, Rules, WinReason, notation::usi};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

const CASES: &str = include_str!("fixtures/lishogi_validation_cases.ndjson");
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "minase-lishogi-validation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn input(&self, games: &[Value]) {
        let bytes = games
            .iter()
            .map(|game| format!("{game}\n"))
            .collect::<String>();
        fs::write(self.path("input.ndjson"), bytes).unwrap();
    }

    fn run(&self) -> Output {
        run_cli("data", |command| {
            command
                .args(["lishogi", "validation", "--input"])
                .arg(self.path("input.ndjson"))
                .arg("--output")
                .arg(self.path("games.mnsd"))
                .arg("--report")
                .arg(self.path("report.json"))
                .args(["--seed", "20261113", "--allow-dirty"])
        })
        .unwrap()
    }

    fn report(&self) -> Value {
        serde_json::from_reader(File::open(self.path("report.json")).unwrap()).unwrap()
    }

    fn assert_no_output(&self) {
        assert!(!self.path("games.mnsd").exists());
        assert!(!self.path("report.json").exists());
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixtures() -> Vec<Value> {
    CASES
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn fixture(status: &str) -> Value {
    fixtures()
        .into_iter()
        .find(|game| game["status"] == status)
        .unwrap()
}

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn expected_result(game: &Value) -> GameResult {
    GameResult::Win {
        winner: match game["winner"].as_str().unwrap() {
            "sente" => Color::Black,
            "gote" => Color::White,
            other => panic!("unexpected fixture winner {other}"),
        },
        reason: match game["status"].as_str().unwrap() {
            "resign" => WinReason::Resignation,
            "royalsLost" => WinReason::RoyalCapture,
            "bareKing" => WinReason::BareKing,
            other => panic!("unexpected fixture status {other}"),
        },
    }
}

#[test]
fn real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries() {
    let dir = Directory::new();
    fs::write(dir.path("input.ndjson"), CASES).unwrap();
    let output = dir.run();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "accepted: 3\nillegal_move: 0\nfinished_early: 0\nresult_mismatch: 0\n"
    );
    success(output);
    let cases = fixtures();
    let expected_entries: usize = cases
        .iter()
        .map(|game| game["moves"].as_str().unwrap().split_whitespace().count() + 1)
        .sum();
    let mut reader = Reader::new(File::open(dir.path("games.mnsd")).unwrap()).unwrap();
    let header = reader.header();
    assert_eq!(header.rule_set(), Rules::LISHOGI.to_string());
    assert_eq!(header.rules(), Rules::LISHOGI);
    assert_eq!(header.teacher_kind(), TeacherKind::NoSearch);
    assert_eq!(header.network_checksum(), &[0; 32]);
    assert_eq!(header.teacher_search_budget(), 0);
    assert_eq!(header.seed(), 20261113);
    assert_eq!(header.game_count(), 3);
    assert_eq!(header.entry_count(), expected_entries as u64);
    let commit = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(commit.status.success());
    assert_eq!(
        header.generation_commit(),
        String::from_utf8(commit.stdout).unwrap().trim()
    );
    for (index, input) in cases.iter().enumerate() {
        let decoded = reader.read_game().unwrap().unwrap();
        let record = decoded.record();
        let mut game = Game::new(Rules::LISHOGI);
        assert_eq!(record.game_number(), index as u32 + 1);
        assert_eq!(record.origin(), Origin::HumanGame);
        assert_eq!(record.start_ply(), 0);
        assert_eq!(record.start_position(), game.position());
        assert_eq!(record.outcome(), Outcome::Game(expected_result(input)));
        let texts: Vec<_> = input["moves"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(record.entries().len(), texts.len() + 1);
        for (entry, text) in record.entries().iter().zip(texts) {
            let mv = usi::parse(game.position(), text).unwrap();
            assert_eq!(entry.played_move(), Some(mv));
            assert_eq!(entry.policy(), &Policy::PlayedMove);
            game.play(mv).unwrap();
        }
        let last = record.entries().last().unwrap();
        assert_eq!(last.played_move(), None);
        assert_eq!(last.policy(), &Policy::None);
        assert_eq!(decoded.positions().last(), Some(game.position()));
        for entry in record.entries() {
            assert_eq!(entry.value(), TeacherValue::None);
            assert_eq!(entry.visits(), None);
            assert_eq!(entry.exclusion(), Exclusion::None);
        }
        if input["status"] == "resign" {
            assert_eq!(game.result(), None);
        } else {
            assert_eq!(game.result(), Some(expected_result(input)));
        }
    }
    assert!(reader.read_game().unwrap().is_none());
    let ids: Vec<_> = cases.iter().map(|game| game["id"].clone()).collect();
    assert_eq!(
        dir.report(),
        json!({
            "input_games": 3, "accepted": 3, "accepted_ids": ids,
            "excluded": {
                "illegal_move": {"count": 0, "ids": []},
                "finished_early": {"count": 0, "ids": []},
                "result_mismatch": {"count": 0, "ids": []}
            }
        })
    );
}

#[test]
fn two_accepted_games_keep_order_and_have_no_gap_after_exclusion() {
    let dir = Directory::new();
    // ID順ではなく入力順で採番する。投了は着手なしでも受理する。
    let first = json!({"id": "z", "moves": "", "status": "resign", "winner": "gote"});
    let mismatch = json!({"id": "bad", "moves": "", "status": "royalsLost", "winner": "sente"});
    let last = json!({"id": "a", "moves": "", "status": "resign", "winner": "sente"});
    dir.input(&[first, mismatch, last]);
    success(dir.run());
    assert_eq!(
        dir.report(),
        json!({
            "input_games": 3, "accepted": 2, "accepted_ids": ["z", "a"],
            "excluded": {
                "illegal_move": {"count": 0, "ids": []},
                "finished_early": {"count": 0, "ids": []},
                "result_mismatch": {"count": 1, "ids": ["bad"]}
            }
        })
    );
    let mut reader = Reader::new(File::open(dir.path("games.mnsd")).unwrap()).unwrap();
    for (number, winner) in [(1, Color::White), (2, Color::Black)] {
        let decoded = reader.read_game().unwrap().unwrap();
        assert_eq!(decoded.record().game_number(), number);
        assert_eq!(
            decoded.record().outcome(),
            Outcome::Game(GameResult::Win {
                winner,
                reason: WinReason::Resignation
            })
        );
    }
    assert!(reader.read_game().unwrap().is_none());
}

#[test]
fn actual_replay_distinguishes_illegal_moves_from_moves_after_game_end() {
    let dir = Directory::new();
    let illegal = json!({"id": "illegal", "moves": "1あ", "status": "resign", "winner": "sente"});
    let illegal_play =
        json!({"id": "illegal-play", "moves": "1i1h 1i1h", "status": "resign", "winner": "sente"});
    let mut early = fixture("royalsLost");
    early["id"] = json!("early");
    early["moves"] = json!(format!("{} 1あ", early["moves"].as_str().unwrap()));
    dir.input(&[illegal, early, illegal_play]);

    success(dir.run());

    let report = dir.report();
    assert_eq!(report["accepted"], 0);
    assert_eq!(
        report["excluded"]["illegal_move"],
        json!({"count": 2, "ids": ["illegal", "illegal-play"]})
    );
    assert_eq!(
        report["excluded"]["finished_early"],
        json!({"count": 1, "ids": ["early"]})
    );
    let mut reader = Reader::new(File::open(dir.path("games.mnsd")).unwrap()).unwrap();
    assert_eq!(reader.header().game_count(), 0);
    assert_eq!(reader.header().entry_count(), 0);
    assert!(reader.read_game().unwrap().is_none());
}

#[test]
fn invalid_input_contract_reports_line_and_removes_output() {
    let dir = Directory::new();
    let valid = json!({"id": "valid", "moves": "", "status": "resign", "winner": "gote"});
    let mut invalid = valid.clone();
    invalid["id"] = json!("invalid");
    invalid["initialSfen"] = Value::Null;
    dir.input(&[valid, invalid]);
    let output = dir.run();
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("NDJSON line 2: initialSfen"), "{error}");
    dir.assert_no_output();
}

#[test]
fn existing_output_or_report_is_preserved_without_creating_the_other() {
    let dir = Directory::new();
    dir.input(&fixtures());
    for existing in [
        vec!["games.mnsd"],
        vec!["report.json"],
        vec!["games.mnsd", "report.json"],
    ] {
        for name in &existing {
            fs::write(dir.path(name), b"keep these bytes").unwrap();
        }
        let output = dir.run();
        assert_eq!(output.status.code(), Some(1));
        for name in ["games.mnsd", "report.json"] {
            if existing.contains(&name) {
                assert_eq!(fs::read(dir.path(name)).unwrap(), b"keep these bytes");
                fs::remove_file(dir.path(name)).unwrap();
            } else {
                assert!(!dir.path(name).exists());
            }
        }
    }
}
