//! 固定USIオプションの引数検証は、エンジンを起動する前にclapの終了コード2で拒否する。
use std::process::Command;

#[test]
fn invalid_fixed_options_exit_with_code_two_before_starting_the_engine() {
    let result = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args([
            "spsa",
            "--run-dir",
            "unused",
            "--seed",
            "1",
            "--engine",
            "nonexistent-engine",
            "--params",
            "unused.txt",
            "--rules",
            "JCSA",
            "--each",
            "nodes=1",
            "--concurrency",
            "1",
            "--iterations",
            "1",
            "--pairs-per-iteration",
            "1",
            "--option",
            "EvalFile=a",
            "--option",
            "evalfile=b",
        ])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("duplicate fixed option 'evalfile'"));
}
