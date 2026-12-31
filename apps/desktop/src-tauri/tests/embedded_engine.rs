#![cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use minase_desktop::cpu::X86EngineVariant;
use minase_desktop::engine_host::{EngineError, EngineProcess, resolve_engine};

const EXE: &str = env!("CARGO_BIN_EXE_minase-desktop");

#[test]
fn embedded_engine_uses_current_executable_and_rejects_variants() {
    assert_eq!(
        resolve_engine(None).unwrap(),
        std::env::current_exe().unwrap()
    );
    for variant in [X86EngineVariant::V2, X86EngineVariant::V3] {
        assert!(matches!(
            resolve_engine(Some(variant)),
            Err(EngineError::EmbeddedVariant)
        ));
    }
}

#[test]
fn embedded_child_responds_to_usi_and_is_reclaimed() {
    let mut engine = EngineProcess::spawn(Path::new(EXE)).unwrap();
    let cancelled = AtomicBool::new(false);
    let timeout = Duration::from_secs(10);
    engine.send("usi").unwrap();
    let lines = engine
        .receive_until(timeout, &cancelled, |line| line == "usiok")
        .unwrap();
    assert!(lines.iter().any(|line| line.starts_with("id name minase ")));
    assert_eq!(
        lines
            .iter()
            .any(|line| line == "option name RulesFile type string default <empty>"),
        cfg!(feature = "mode-embedded-native")
    );
    #[cfg(feature = "mode-embedded-native")]
    let directory = tempfile::tempdir().unwrap();
    #[cfg(feature = "mode-embedded-native")]
    {
        let rules_file = directory.path().join("custom rules.txt");
        std::fs::write(&rules_file, "lishogi\nexhaustion:none\n").unwrap();
        engine
            .send(&format!(
                "setoption name RulesFile value {}",
                rules_file.display()
            ))
            .unwrap();
    }
    #[cfg(feature = "mode-embedded-minimal")]
    engine
        .send("setoption name RuleSet value lishogi+exhaustion:none")
        .unwrap();
    engine.send("position startpos").unwrap();
    engine.send("state").unwrap();
    let lines = engine
        .receive_until(timeout, &cancelled, |line| line.starts_with("state "))
        .unwrap();
    // Canonical order and the lishogi preset are defined in chu-shogi.md, article 33.
    assert!(lines.last().unwrap().starts_with(concat!(
        "state rules lion-counter:unconditional-non-lion+kirin-promotion-recapture",
        "+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw",
        "+exhaustion:none+royal-capture-only board "
    )));
    let receipt = engine.reclamation_receipt();
    engine.quit_and_wait(timeout, &cancelled).unwrap();
    assert!(receipt.is_reclaimed());
    assert_eq!(receipt.protocol_errors(), 0);
}

#[test]
fn embedded_child_reports_protocol_failure() {
    let mut child = Command::new(EXE)
        .args(["--internal-usi-engine", "--protocol", "usi"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // isready without a ruleset is a fatal USI protocol error.
    writeln!(child.stdin.take().unwrap(), "isready").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("error: ")
    );
}

#[test]
fn embedded_binary_rejects_invalid_engine_arguments() {
    let output = Command::new(EXE)
        .arg("--internal-usi-engine")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("expected --internal-usi-engine --protocol usi")
    );
}
