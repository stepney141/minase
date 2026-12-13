//! 生成器と検査コマンドを通して、教師の内容と生成条件の契約を検証する。
#![cfg(feature = "native")]

#[path = "common/engine.rs"]
pub mod engine;

use engine::{FIXED_NETWORK as NETWORK, run_cli};
use minase::training::records::{Exclusion, Policy, Reader, Value};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Output,
    sync::atomic::{AtomicU64, Ordering},
};

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-selfplay-generation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove the generation test directory");
    }
}

fn generate(directory: &Path, seed: &str, random_moves: &str, options: &[&str]) -> Output {
    run_cli("data", |command| {
        command
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "selfplay",
                "generate",
                "--eval-file",
                NETWORK,
                "--output-dir",
            ])
            .arg(directory)
            .args([
                "--chunk-games",
                "1",
                "--games",
                "3",
                "--seed",
                seed,
                "--nodes",
                "32",
                "--random-moves",
                random_moves,
                "--max-ply",
                "650",
                "--hash-mb",
                "1",
                "--allow-dirty",
            ])
            .args(options)
    })
    .unwrap()
}

fn successful_stdout(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn config(directory: &Path) -> serde_json::Value {
    serde_json::from_reader(File::open(directory.join("config.json")).unwrap()).unwrap()
}

fn log_value<'a>(log: &'a str, field: &str) -> Option<&'a str> {
    log.lines()
        .filter_map(|line| line.split_once(": "))
        .find_map(|(key, value)| (key == field).then_some(value))
}

fn count(log: &str, field: &str) -> u64 {
    log_value(log, field)
        .unwrap_or_else(|| panic!("missing {field}"))
        .parse()
        .unwrap()
}

#[test]
fn omitting_sparse_search_records_every_score_after_the_last_planned_injection() {
    let directory = Directory::new();
    for (random_moves, inject) in [("0", false), ("4", true)] {
        let book = directory.0.join(random_moves);
        let log = successful_stdout(generate(&book, "3", random_moves, &[]));
        let saved = config(&book);
        for field in ["record_one_in", "cheap_nodes"] {
            assert!(log_value(&log, field).is_none());
            assert!(saved.get(field).is_none());
        }
        assert_eq!(count(&log, "rejected_openings"), 0);
        assert_eq!(count(&log, "injections_performed"), u64::from(inject));
        assert_eq!(count(&log, "searched_positions_cheap"), 0);
        assert_eq!(count(&log, "searched_nodes_cheap"), 0);
        let opening_searches = count(&log, "searched_positions_opening");
        let full_searches = count(&log, "searched_positions_full");
        let searches = count(&log, "searched_positions");
        assert_eq!(opening_searches, 3);
        assert_eq!(searches, opening_searches + full_searches);
        // 時間制限がなく、深さの上限に達する前に各探索が指定の32ノードで止まる。
        assert_eq!(count(&log, "searched_nodes_opening"), 32 * opening_searches);
        assert_eq!(count(&log, "searched_nodes_full"), 32 * full_searches);
        assert_eq!(count(&log, "searched_nodes_total"), 32 * searches);

        let mut teacher = Reader::new(File::open(book.join("teacher.mnsd")).unwrap()).unwrap();
        assert_eq!(teacher.header().teacher_search_budget(), 32);
        let mut played = 0;
        let mut scored = 0;
        let mut eligible = 0;
        // シード3なら最初の3局で注入の前後を検査できる。初期局面は0手と数える。
        // 序盤長は順に10、10、15手。plan_injections(derive_seed(3, 2), 10, 4) で
        // 第2局の27手後に1回だけ注入する予定を再現できる。
        for (number, opening) in [(1, 10), (2, 10), (3, 15)] {
            let game = teacher.read_game().unwrap().unwrap();
            assert_eq!(game.record().game_number(), number);
            let (end, moves) = game.record().entries().split_last().unwrap();
            assert!(end.played_move().is_none());
            assert_eq!(end.value(), Value::None);
            assert_eq!(end.exclusion(), Exclusion::None);
            let injection = inject && number == 2;
            let record_from = if injection { 28 } else { opening };
            assert!(moves.len() > record_from);
            for (ply, entry) in moves.iter().enumerate() {
                let searched = ply >= opening && !(injection && ply == 27);
                assert_eq!(
                    entry.policy(),
                    if searched {
                        &Policy::PlayedMove
                    } else {
                        &Policy::None
                    }
                );
                played += u64::from(searched);
                if ply < record_from {
                    assert_eq!(entry.value(), Value::None);
                    assert_eq!(entry.exclusion(), Exclusion::None);
                } else {
                    assert!(matches!(entry.value(), Value::AlphaBeta(_)));
                    scored += 1;
                    eligible += u64::from(entry.exclusion() == Exclusion::None);
                }
            }
        }
        assert!(teacher.read_game().unwrap().is_none());
        // 3局とも序盤直後に注入がなく、選別の探索をそのまま使う。評価値による裁定のときだけ最後の探索に着手がない。
        assert_eq!(
            searches,
            played + count(&log, "win_reason_evaluation_adjudication")
        );
        assert!(0 < eligible && eligible < scored);
        assert_eq!(count(&log, "recordable_positions"), scored);
        assert_eq!(count(&log, "recorded_positions"), eligible);
        assert_eq!(
            scored - eligible,
            count(&log, "excluded_mate_band")
                + count(&log, "excluded_check")
                + count(&log, "excluded_tactical")
                + count(&log, "excluded_repetition")
        );
    }
}

#[test]
fn invalid_sparse_search_options_never_start_generation() {
    let directory = Directory::new();
    let book = directory.0.join("book");
    for (options, flag) in [
        (&["--record-one-in", "4"][..], "--record-one-in"),
        (&["--cheap-nodes", "8"][..], "--cheap-nodes"),
        (
            &["--record-one-in", "1", "--cheap-nodes", "8"][..],
            "--record-one-in",
        ),
        (
            &["--record-one-in", "0", "--cheap-nodes", "8"][..],
            "--record-one-in",
        ),
        (
            &[
                "--record-one-in",
                "18446744073709551616",
                "--cheap-nodes",
                "8",
            ][..],
            "--record-one-in",
        ),
        (
            &["--record-one-in", "4", "--cheap-nodes", "0"][..],
            "--cheap-nodes",
        ),
        (
            &["--record-one-in", "4", "--cheap-nodes", "32"][..],
            "--cheap-nodes",
        ),
        (
            &["--record-one-in", "4", "--cheap-nodes", "33"][..],
            "--cheap-nodes",
        ),
        (
            &["--record-one-in", "4", "--cheap-nodes", "4294967296"][..],
            "--cheap-nodes",
        ),
    ] {
        let result = generate(&book, "7", "0", options);
        assert!(matches!(result.status.code(), Some(1 | 2)), "{options:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(flag),
            "{result:?}"
        );
        assert!(!book.exists(), "{options:?}");
    }
}

#[test]
fn sparse_book_has_scored_and_valueless_moves_and_inspect_agrees_with_log() {
    let directory = Directory::new();
    let book = directory.0.join("book");
    let log = successful_stdout(generate(
        &book,
        "7",
        "0",
        &["--record-one-in", "4", "--cheap-nodes", "8"],
    ));
    let saved = config(&book);
    assert_eq!(saved["record_one_in"], 4);
    assert_eq!(saved["cheap_nodes"], 8);
    assert_eq!(count(&log, "record_one_in"), 4);
    assert_eq!(count(&log, "cheap_nodes"), 8);

    for (total, prefix) in [
        ("searched_positions", "searched_positions"),
        ("searched_nodes_total", "searched_nodes"),
    ] {
        let subtotals =
            ["full", "cheap", "opening"].map(|kind| count(&log, &format!("{prefix}_{kind}")));
        assert!(subtotals.into_iter().all(|subtotal| subtotal > 0));
        assert_eq!(subtotals.into_iter().sum::<u64>(), count(&log, total));
    }

    let path = book.join("teacher.mnsd");
    let mut teacher = Reader::new(File::open(&path).unwrap()).unwrap();
    assert_eq!(teacher.header().teacher_search_budget(), 32);
    let mut valueless_moves = 0;
    let mut eligible = 0;
    while let Some(game) = teacher.read_game().unwrap() {
        for entry in game.record().entries() {
            if entry.policy() == &Policy::PlayedMove && entry.value() == Value::None {
                assert!(entry.played_move().is_some());
                assert_eq!(entry.exclusion(), Exclusion::None);
                valueless_moves += 1;
            } else if entry.exclusion() == Exclusion::None
                && matches!(entry.value(), Value::AlphaBeta(_))
            {
                eligible += 1;
            }
        }
    }
    assert!(valueless_moves > 0);
    assert!(eligible > 0);
    assert_eq!(count(&log, "recorded_positions"), eligible);
    let inspect = successful_stdout(
        run_cli("data", |command| {
            command
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .args(["selfplay", "inspect"])
                .arg(path)
        })
        .unwrap(),
    );
    assert_eq!(count(&inspect, "eligible_positions"), eligible);
}
