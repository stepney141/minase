//! 生成器と検査コマンドを通して、教師の内容と生成条件の契約を検証する。
#![cfg(feature = "native")]

#[path = "common/engine.rs"]
pub mod engine;

use engine::{FIXED_NETWORK as NETWORK, run_cli};
use minase::training::records::{Exclusion, Policy, Reader, Value};
use sha2::{Digest, Sha256};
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

fn generate(directory: &Path, random_moves: &str, options: &[&str]) -> Output {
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
                "7",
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
fn omitting_sparse_search_preserves_teacher_bytes() {
    let directory = Directory::new();
    // 変更前の8f1bb0a75dca6ad01021ce41cc066a3b580340eをcargo build -p minase --bin minaseで
    // ビルドし、上のgenerateと同じ引数・固定ネットで実行した。版3の生成コミット（40..80バイト）
    // だけを取り除き、残りの全バイトをPythonのhashlib.sha256でハッシュした。
    for (random_moves, expected) in [
        (
            "0",
            "7905bb461d0f54233ab1c03f5e44f5fca049338c5a829baf89397fb0c4962e8b",
        ),
        (
            "4",
            "2cb3c11ad219729f6d9acefe481712fd2009e084129c6976451872236a1e7557",
        ),
    ] {
        let book = directory.0.join(random_moves);
        let log = successful_stdout(generate(&book, random_moves, &[]));
        let bytes = fs::read(book.join("teacher.mnsd")).unwrap();
        let mut hash = Sha256::new();
        hash.update(&bytes[..40]);
        hash.update(&bytes[80..]);
        assert_eq!(format!("{:x}", hash.finalize()), expected);
        let saved = config(&book);
        for field in ["record_one_in", "cheap_nodes"] {
            assert!(log_value(&log, field).is_none());
            assert!(saved.get(field).is_none());
        }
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
        let result = generate(&book, "0", options);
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
