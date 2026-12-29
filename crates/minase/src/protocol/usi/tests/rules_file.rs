use super::{INITIAL_BOARD, run, test_protocol};
use crate::diagnostics::test_support::TempDir;
use std::{fs, path::Path};

// chu-shogi.md第33条のJCSAと、その駒枯れ規則だけを置き換えた構成。
const JCSA: &str =
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const NO_EXHAUSTION: &str =
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";

fn set_rules_file(path: &Path) -> String {
    format!("setoption name RulesFile value {}\n", path.display())
}

fn initial_state(rules: &str) -> String {
    format!("state rules {rules} board {INITIAL_BOARD} status ongoing\n")
}

#[test]
fn rules_file_joins_path_words_and_sets_canonical_rules_at_the_first_position() {
    let directory = TempDir::new();
    fs::write(
        directory.path().join("custom rules.txt"),
        "# 規則\nJCSA\nexhaustion:none\n",
    )
    .unwrap();
    let mut protocol = test_protocol();

    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "setoption name RulesFile value {}/custom\t  rules.txt\nposition startpos\nstate\n",
                directory.path().display()
            )
        ),
        initial_state(NO_EXHAUSTION)
    );
}

#[test]
fn rules_file_option_keywords_ignore_ascii_case() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    fs::write(&path, "JCSA\n").unwrap();

    assert_eq!(
        run(
            &mut test_protocol(),
            &format!(
                "setoption NAME rulesfile VALUE {}\nposition startpos\nstate\n",
                path.display()
            )
        ),
        initial_state(JCSA)
    );
}

#[test]
fn rules_file_received_during_a_game_applies_only_to_the_next_game() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    fs::write(&path, "JCSA\nexhaustion:none\n").unwrap();
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nposition startpos\n"
        ),
        ""
    );

    assert_eq!(run(&mut protocol, &set_rules_file(&path)), "");
    assert_eq!(
        run(&mut protocol, "position startpos\nstate\n"),
        initial_state(JCSA)
    );
    assert_eq!(
        run(&mut protocol, "gameover win\nposition startpos\nstate\n"),
        initial_state(NO_EXHAUSTION)
    );
}

#[test]
fn rules_file_rejections_report_the_cause_without_changing_pending_rules() {
    let directory = TempDir::new();
    let valid = directory.path().join("valid.txt");
    let missing = directory.path().join("missing.txt");
    let invalid = directory.path().join("invalid.txt");
    fs::write(&valid, "JCSA\nexhaustion:none\n").unwrap();
    fs::write(&invalid, "JCSA\nmade-up\n").unwrap();
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nposition startpos\nstate\n"
        ),
        initial_state(JCSA)
    );
    assert_eq!(run(&mut protocol, &set_rules_file(&valid)), "");

    let output = run(&mut protocol, &set_rules_file(&missing));
    assert_eq!(output.lines().count(), 1, "{output}");
    assert!(
        output.starts_with(&format!(
            "info string error: could not read rules file {missing:?}: "
        )),
        "{output}"
    );
    assert_eq!(
        run(&mut protocol, &set_rules_file(&invalid)),
        format!(
            "info string error: invalid rules file {invalid:?}: unknown rule option: \"made-up\"\n"
        )
    );
    assert_eq!(
        run(&mut protocol, "gameover win\nposition startpos\nstate\n"),
        initial_state(NO_EXHAUSTION)
    );
}

#[test]
fn rejected_first_rules_file_leaves_rules_unset() {
    let directory = TempDir::new();
    let path = directory.path().join("invalid.txt");
    fs::write(&path, "made-up\n").unwrap();
    assert_eq!(
        run(
            &mut test_protocol(),
            &format!("{}position startpos\n", set_rules_file(&path))
        ),
        format!(
            "info string error: invalid rules file {path:?}: unknown rule option: \"made-up\"\n\
             info string error: required option RuleSet is not set\n"
        )
    );
}

#[test]
fn rules_file_rejects_empty_values_and_misordered_words() {
    let mut protocol = test_protocol();
    for line in [
        "setoption name RulesFile",
        "setoption name RulesFile value",
        "setoption name RulesFile value <empty>",
    ] {
        assert_eq!(
            run(&mut protocol, line),
            "info string error: RulesFile requires a value\n",
            "{line}"
        );
    }
    for line in [
        "setoption value rules.txt name RulesFile",
        "setoption name RulesFile extra value rules.txt",
    ] {
        assert_eq!(
            run(&mut protocol, line),
            "info string error: expected 'name RulesFile value <path>'\n",
            "{line}"
        );
    }
}

#[test]
fn rules_file_and_ruleset_use_the_last_accepted_value_in_either_order() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    fs::write(&path, "JCSA\nexhaustion:none\n").unwrap();
    let file = set_rules_file(&path);
    let inline = "setoption name RuleSet value JCSA\n";

    for (commands, expected) in [
        (format!("{inline}{file}"), NO_EXHAUSTION),
        (format!("{file}{inline}"), JCSA),
    ] {
        let mut protocol = test_protocol();
        assert_eq!(
            run(
                &mut protocol,
                &format!("{commands}position startpos\nstate\n")
            ),
            initial_state(expected)
        );
    }
}

#[test]
fn rules_file_is_not_read_again_when_the_next_game_starts() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    fs::write(&path, "JCSA\nexhaustion:none\n").unwrap();
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            "setoption name RuleSet value JCSA\nposition startpos\n"
        ),
        ""
    );
    assert_eq!(run(&mut protocol, &set_rules_file(&path)), "");

    fs::write(&path, "JCSA\n").unwrap();
    assert_eq!(
        run(&mut protocol, "gameover win\nposition startpos\nstate\n"),
        initial_state(NO_EXHAUSTION)
    );
}
