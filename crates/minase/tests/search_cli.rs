//! 探索方式の起動契約を、ONNX Runtimeを読み込まずにプロセス境界で検査する。

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn session(protocol: &str, search: &str, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args(["--protocol", protocol, "--search", search])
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
    let impossible_log = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .join("engine.log");
    let output = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args(["--protocol", "cecp", "--search", "mcts"])
        .arg("--io-log")
        .arg(impossible_log)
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
fn cecp_alpha_beta_responds_to_protover() {
    let output = session("cecp", "alphabeta", "xboard\nprotover 2\nping 17\nquit\n");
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
    let output = session(
        "usi",
        "mcts",
        "setoption name RuleSet value JCSA\nisready\nusi\n",
    );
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
