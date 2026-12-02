//! 探索方式の起動契約を、ONNX Runtimeを読み込まずにプロセス境界で検査する。

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn session(input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args(["--protocol", "usi", "--search", "mcts"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn cecp_rejects_mcts_at_startup() {
    let output = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args(["--protocol", "cecp", "--search", "mcts"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "error: --search mcts requires --protocol usi; CECP is not supported\n"
    );
}

#[test]
fn missing_mcts_model_ends_the_process_without_readyok() {
    let output = session("setoption name RuleSet value JCSA\nisready\nusi\n");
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
