//! 探索方式の起動契約を、ONNX Runtimeを読み込まずにプロセス境界で検査する。

#[path = "common/engine.rs"]
pub mod engine;

use engine::{Preparation, start_session};
use std::ffi::OsStr;

#[test]
fn cecp_rejects_mcts_at_startup() {
    let impossible_log = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .join("engine.log");
    let output = start_session(
        ["--protocol", "cecp", "--search", "mcts", "--io-log"]
            .map(OsStr::new)
            .into_iter()
            .chain([impossible_log.as_os_str()]),
        Preparation::None,
    )
    .finish();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "error: --search mcts requires --protocol usi; CECP is not supported\n"
    );
}

#[test]
fn cecp_alpha_beta_responds_to_protover() {
    let mut session = start_session(
        ["--protocol", "cecp", "--search", "alphabeta"],
        Preparation::None,
    );
    session.send("xboard\nprotover 2\nping 17\nquit\n");
    let output = session.finish();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    assert!(
        stdout
            .lines()
            .any(|line| line == "feature variants=\"chu\""),
        "{stdout}"
    );
    assert!(stdout.ends_with("feature done=1\npong 17\n"), "{stdout}");
}

#[test]
fn missing_mcts_model_ends_the_process_without_readyok() {
    let mut session = start_session(
        ["--protocol", "usi", "--search", "mcts"],
        Preparation::ExpectFailure,
    );
    session.send("setoption name RuleSet value JCSA\nisready\nusi\n");
    let output = session.finish();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        output.stdout,
        b"info string error: required option NnModel is not set\n"
    );
    assert_eq!(
        output.stderr,
        b"error: required option NnModel is not set\n"
    );
}
