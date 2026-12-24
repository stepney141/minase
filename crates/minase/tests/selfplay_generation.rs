//! 生成器と検査コマンドを通して、教師の内容と生成条件の契約を検証する。
#![cfg(feature = "native")]

#[path = "common/engine.rs"]
pub mod engine;

use engine::{FIXED_NETWORK as NETWORK, run_cli};
use minase::training::records::{Exclusion, Policy, Reader, TeacherKind, Value};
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

fn generate(
    directory: &Path,
    seed: &str,
    games: &str,
    random_moves: &str,
    options: &[&str],
) -> Output {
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
                games,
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
fn positive_random_move_limit_reaches_generation_and_its_report() {
    let directory = Directory::new();
    let book = directory.0.join("book");
    // Seed 3 exercises an injection in the first three games.
    let log = successful_stdout(generate(&book, "3", "3", "4", &[]));
    assert_eq!(config(&book)["random_moves"], 4);
    assert_eq!(count(&log, "random_moves_max"), 4);

    let performed = [0, 1, 2].map(|index| {
        let chunk: serde_json::Value = serde_json::from_reader(
            File::open(book.join(format!("chunk-{index:05}.json"))).unwrap(),
        )
        .unwrap();
        chunk["performed_injections"].as_u64().unwrap()
    });
    assert!(
        performed.into_iter().all(|count| count <= 4),
        "{performed:?}"
    );
    let total = performed.into_iter().sum::<u64>();
    assert!(total > 0, "this fixture must exercise an injection");
    assert_eq!(count(&log, "injections_performed"), total);
}

#[test]
fn omitting_sparse_search_reports_only_full_and_opening_searches() {
    let directory = Directory::new();
    let book = directory.0.join("book");
    let log = successful_stdout(generate(&book, "3", "3", "0", &[]));
    let saved = config(&book);
    for field in ["record_one_in", "cheap_nodes"] {
        assert_eq!(log_value(&log, field), None, "{field}");
        assert_eq!(saved.get(field), None, "{field}");
    }
    assert_eq!(count(&log, "injections_performed"), 0);
    assert_eq!(count(&log, "searched_positions_cheap"), 0);
    assert_eq!(count(&log, "searched_nodes_cheap"), 0);
    let opening_searches = count(&log, "searched_positions_opening");
    let full_searches = count(&log, "searched_positions_full");
    let searches = count(&log, "searched_positions");
    assert!(searches > 0);
    assert_eq!(searches, opening_searches + full_searches);
    let opening_nodes = count(&log, "searched_nodes_opening");
    let full_nodes = count(&log, "searched_nodes_full");
    assert_eq!(
        count(&log, "searched_nodes_total"),
        opening_nodes + full_nodes
    );
    assert!(opening_nodes <= 32 * opening_searches);
    assert!(full_nodes <= 32 * full_searches);

    let mut teacher = Reader::new(File::open(book.join("teacher.mnsd")).unwrap()).unwrap();
    assert_eq!(teacher.header().teacher_kind(), TeacherKind::AlphaBeta);
    assert_eq!(teacher.header().teacher_search_budget(), 32);
    assert_eq!(teacher.header().game_count(), 3);
    assert_eq!(count(&log, "games_discarded_max_ply"), 0);
    let mut searched_moves = 0;
    let mut valueless_searched_moves = 0;
    let mut scored = 0;
    let mut exclusions = [0; 5];
    for number in [1, 2, 3] {
        let game = teacher.read_game().unwrap().expect("a saved game");
        assert_eq!(game.record().game_number(), number);
        let (end, moves) = game.record().entries().split_last().unwrap();
        assert_eq!(end.played_move(), None);
        assert_eq!(end.value(), Value::None);
        assert_eq!(end.exclusion(), Exclusion::None);
        assert_eq!(end.policy(), &Policy::None);
        for entry in moves {
            let searched = entry.policy() == &Policy::PlayedMove;
            searched_moves += u64::from(searched);
            valueless_searched_moves += u64::from(searched && entry.value() == Value::None);
            if matches!(entry.value(), Value::AlphaBeta(_)) {
                scored += 1;
                exclusions[entry.exclusion() as usize] += 1;
            }
        }
    }
    assert!(teacher.read_game().unwrap().is_none());
    assert_eq!(valueless_searched_moves, 0, "searched moves without scores");
    assert!(
        exclusions[Exclusion::None as usize] > 0,
        "this fixture must include usable positions"
    );
    assert!(
        exclusions[Exclusion::Tactical as usize] > 0,
        "this fixture must include tactical exclusions"
    );
    assert_eq!(count(&log, "recordable_positions"), scored);
    assert_eq!(
        count(&log, "recorded_positions"),
        exclusions[Exclusion::None as usize]
    );
    for (field, reason) in [
        ("excluded_mate_band", Exclusion::MateBand),
        ("excluded_check", Exclusion::Check),
        ("excluded_tactical", Exclusion::Tactical),
        ("excluded_repetition", Exclusion::Repetition),
    ] {
        assert_eq!(count(&log, field), exclusions[reason as usize], "{field}");
    }
    // Without injections, the accepted opening search supplies the first searched
    // move. Rejected openings and evaluation adjudications consume searches without moves.
    assert_eq!(
        searches,
        searched_moves
            + count(&log, "rejected_openings")
            + count(&log, "win_reason_evaluation_adjudication")
    );

    let chunks = [0, 1, 2].map(|index| {
        let path = book.join(format!("chunk-{index:05}.json"));
        serde_json::from_reader::<_, serde_json::Value>(File::open(path).unwrap()).unwrap()
    });
    assert_eq!(
        chunks
            .iter()
            .map(|chunk| chunk["recordable_positions"].as_u64().unwrap())
            .sum::<u64>(),
        scored
    );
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
            &["--record-one-in", "4", "--cheap-nodes", "32"][..],
            "--cheap-nodes",
        ),
        (
            &["--record-one-in", "4", "--cheap-nodes", "33"][..],
            "--cheap-nodes",
        ),
    ] {
        let result = generate(&book, "7", "1", "0", options);
        assert_eq!(result.status.code(), Some(1), "{options:?}");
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
        "3",
        "0",
        &["--record-one-in", "4", "--cheap-nodes", "8"],
    ));
    let saved = config(&book);
    assert_eq!(saved["record_one_in"], 4);
    assert_eq!(saved["cheap_nodes"], 8);
    assert_eq!(count(&log, "record_one_in"), 4);
    assert_eq!(count(&log, "cheap_nodes"), 8);

    let chunks = [0, 1, 2].map(|index| {
        serde_json::from_reader::<_, serde_json::Value>(
            File::open(book.join(format!("chunk-{index:05}.json"))).unwrap(),
        )
        .unwrap()
    });
    let saved_total = |field: &str| -> u64 {
        chunks
            .iter()
            .map(|chunk| chunk[field].as_u64().unwrap())
            .sum()
    };
    for (total, prefix) in [
        ("searched_positions", "searched_positions"),
        ("searched_nodes_total", "searched_nodes"),
    ] {
        let subtotals = ["full", "cheap", "opening"].map(|kind| {
            let field = format!("{prefix}_{kind}");
            let actual = count(&log, &field);
            assert_eq!(actual, saved_total(&field), "{field}");
            actual
        });
        assert!(
            subtotals.into_iter().all(|subtotal| subtotal > 0),
            "{prefix}: {subtotals:?}"
        );
        assert_eq!(subtotals.into_iter().sum::<u64>(), count(&log, total));
    }
    assert_eq!(
        count(&log, "recordable_positions"),
        saved_total("recordable_positions")
    );

    let path = book.join("teacher.mnsd");
    let mut teacher = Reader::new(File::open(&path).unwrap()).unwrap();
    assert_eq!(teacher.header().teacher_search_budget(), 32);
    let mut valueless_moves = 0;
    let mut invalid_valueless_moves = 0;
    let mut scored = 0;
    let mut eligible = 0;
    let mut terminal_entries = 0;
    while let Some(game) = teacher.read_game().unwrap() {
        let (end, moves) = game.record().entries().split_last().unwrap();
        terminal_entries += u64::from(
            end.played_move().is_none()
                && end.value() == Value::None
                && end.exclusion() == Exclusion::None
                && end.policy() == &Policy::None,
        );
        for entry in moves {
            match (entry.policy(), entry.value()) {
                (Policy::PlayedMove, Value::None) => {
                    valueless_moves += 1;
                    invalid_valueless_moves += u64::from(
                        entry.played_move().is_none() || entry.exclusion() != Exclusion::None,
                    );
                }
                (_, Value::AlphaBeta(_)) => {
                    scored += 1;
                    eligible += u64::from(entry.exclusion() == Exclusion::None);
                }
                _ => {}
            }
        }
    }
    assert_eq!(terminal_entries, teacher.header().game_count());
    assert!(valueless_moves > 0);
    assert_eq!(invalid_valueless_moves, 0);
    assert!(eligible > 0);
    assert!(scored <= saved_total("recordable_positions"));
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
