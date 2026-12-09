//! 規則未設定の通知と終了コードを実行ファイルの境界で検査する。

#[path = "common/engine.rs"]
pub mod engine;

use engine::{Preparation, start_session};

#[test]
fn missing_ruleset_flushes_the_protocol_error_and_exits_one() {
    for (args, input, error) in [
        (
            ["--protocol", "usi"],
            "isready\n",
            "info string error: required option RuleSet is not set",
        ),
        (
            ["--protocol", "cecp"],
            "xboard\nprotover 2\nnew\n",
            "Error (required option RuleSet is not set): new",
        ),
        (
            ["dev", "usi-random"],
            "isready\n",
            "info string error: required option RuleSet is not set",
        ),
    ] {
        let mut session = start_session(args, Preparation::ExpectFailure);
        session.send(input);
        let output = session.finish();
        assert_eq!(output.status.code(), Some(1));
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.lines().last(), Some(error));
        assert!(!stdout.contains("readyok"));
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("required option RuleSet is not set")
        );
    }
}
