use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use minase_core::{Game, Rules, notation::usi};
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

use minase_desktop::cpu::X86EngineVariant;
use minase_desktop::engine_host::{EngineError, EngineProcess, ReclaimKind, resolve_engine};

const TIMEOUT: Duration = Duration::from_secs(60);
const NETWORK_SHA: &str = "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";
// An already promoted rook gives the examination a unique one-ply capture.
const MATE_SFEN: &str = "12/12/12/5k6/12/12/5+R6/12/12/12/12/K11 b - 1";

#[derive(Debug, Error)]
pub enum SmokeError {
    #[error("engine: {0}")]
    Engine(#[from] EngineError),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    #[error("test net SHA-256 mismatch")]
    NetworkHash,
    #[error("net path must be valid UTF-8 without line breaks")]
    NetworkPath,
    #[cfg(any(feature = "mode-sidecar", feature = "mode-embedded-native"))]
    #[error("rules file path must be valid UTF-8 without line breaks")]
    RulesPath,
    #[error("missing or invalid handshake: {0}")]
    Handshake(&'static str),
    #[error("bestmove is not legal: {0}")]
    Bestmove(String),
    #[error("unexpected rule state: {0}")]
    RuleState(String),
    #[error("rule parser: {0:?}")]
    Rules(minase_core::RuleSetParseError),
    #[error("unexpected mate response: {0}")]
    Mate(String),
    #[error("child or reader reclamation failed")]
    Reclamation,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineReport {
    binary: String,
    id: String,
    network_sha256: String,
    bestmove: String,
    rules: String,
    checkmate: String,
    graceful_reclaimed: bool,
    forced_reclaimed: bool,
    protocol_errors: usize,
    #[cfg(windows)]
    visible_child_windows: usize,
    #[cfg(windows)]
    child_console_absent: bool,
    #[cfg(windows)]
    console_positive_control: bool,
}

fn ready(engine: &mut EngineProcess, path: &str, cancelled: &AtomicBool) -> Result<(), SmokeError> {
    for command in [
        "setoption name RuleSet value JCSA".to_owned(),
        format!("setoption name EvalFile value {path}"),
        "setoption name USI_Hash value 1".to_owned(),
        "setoption name Threads value 2".to_owned(),
        "isready".to_owned(),
    ] {
        engine.send(&command)?;
    }
    let lines = engine.receive_until(TIMEOUT, cancelled, |line| line == "readyok")?;
    let hashes: Vec<_> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("info string network_sha256 "))
        .collect();
    if hashes != [NETWORK_SHA] {
        return Err(SmokeError::Handshake("network_sha256"));
    }
    engine.verify_no_visible_windows()?;
    Ok(())
}

fn response(
    engine: &mut EngineProcess,
    command: &str,
    prefix: &str,
    cancelled: &AtomicBool,
) -> Result<String, SmokeError> {
    engine.send(command)?;
    let lines = engine.receive_until(TIMEOUT, cancelled, |line| line.starts_with(prefix))?;
    lines
        .into_iter()
        .last()
        .ok_or(SmokeError::Handshake("empty response"))
}

fn set_rules_and_check(
    engine: &mut EngineProcess,
    specification: &str,
    rules: Rules,
    cancelled: &AtomicBool,
) -> Result<(), SmokeError> {
    engine.send(&format!("setoption name RuleSet value {specification}"))?;
    engine.send("usinewgame")?;
    engine.send("position startpos")?;
    let state = response(engine, "state", "state ", cancelled)?;
    if !state.starts_with(&format!("state rules {rules} board ")) {
        return Err(SmokeError::RuleState(state));
    }
    Ok(())
}

pub fn run_engine_probe(
    requested: Option<X86EngineVariant>,
    source_net: &Path,
    cancelled: &AtomicBool,
) -> Result<EngineReport, SmokeError> {
    let binary = resolve_engine(requested)?;
    let temp = tempfile::tempdir()?;
    let directory = temp.path().join("minase space net");
    std::fs::create_dir(&directory)?;
    let net = directory.join("test-layer-stack.bin");
    std::fs::copy(source_net, &net)?;
    let mut file = std::fs::File::open(&net)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if format!("{:x}", hasher.finalize()) != NETWORK_SHA {
        return Err(SmokeError::NetworkHash);
    }
    let path = net
        .to_str()
        .filter(|s| !s.contains(['\n', '\r']))
        .ok_or(SmokeError::NetworkPath)?;

    let mut engine = EngineProcess::spawn(&binary)?;
    engine.verify_no_visible_windows()?;
    #[cfg(windows)]
    engine.verify_no_console()?;

    engine.send("usi")?;
    let lines = engine.receive_until(TIMEOUT, cancelled, |line| line == "usiok")?;
    let declares_rules_file = lines
        .iter()
        .any(|line| line == "option name RulesFile type string default <empty>");
    if declares_rules_file == cfg!(feature = "mode-embedded-minimal") {
        return Err(SmokeError::Handshake("RulesFile"));
    }
    for (name, prefix) in [
        ("MateGoal", "option name MateGoal "),
        ("MateCheck", "option name MateCheck "),
        ("MateCookExtraPlies", "option name MateCookExtraPlies "),
    ] {
        if !lines.iter().any(|line| line.starts_with(prefix)) {
            return Err(SmokeError::Handshake(name));
        }
    }
    let id = lines
        .into_iter()
        .find(|line| line.starts_with("id name "))
        .ok_or(SmokeError::Handshake("id name minase"))?;
    if id != format!("id name minase {}", env!("MINASE_ENGINE_VERSION")) {
        return Err(SmokeError::Handshake("engine version"));
    }
    engine.verify_no_visible_windows()?;
    ready(&mut engine, path, cancelled)?;
    engine.send("usinewgame")?;
    engine.send("position startpos")?;
    let state = response(&mut engine, "state", "state ", cancelled)?;
    if !state.starts_with(&format!("state rules {} board ", Rules::JCSA)) {
        return Err(SmokeError::RuleState(state));
    }
    let bestmove = response(&mut engine, "go depth 1", "bestmove ", cancelled)?;
    let game = Game::new(Rules::JCSA);
    let text = bestmove
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| SmokeError::Bestmove(bestmove.clone()))?;
    let mv =
        usi::parse(game.position(), text).map_err(|_| SmokeError::Bestmove(bestmove.clone()))?;
    if !game.legal_moves().contains(&mv) {
        return Err(SmokeError::Bestmove(bestmove));
    }
    let bestmove = text.to_owned();

    let specification = "lishogi+exhaustion:none";
    let rules: Rules = specification.parse().map_err(SmokeError::Rules)?;
    for (specification, expected) in [
        (specification.to_owned(), rules),
        ("JCSA".to_owned(), Rules::JCSA),
        (rules.to_string(), rules),
    ] {
        set_rules_and_check(&mut engine, &specification, expected, cancelled)?;
    }
    #[cfg(any(feature = "mode-sidecar", feature = "mode-embedded-native"))]
    {
        set_rules_and_check(&mut engine, "JCSA", Rules::JCSA, cancelled)?;
        let file = directory.join("custom rules.txt");
        std::fs::write(&file, "lishogi\nexhaustion:none\n")?;
        let path = file
            .to_str()
            .filter(|s| !s.contains(['\n', '\r']))
            .ok_or(SmokeError::RulesPath)?;
        engine.send(&format!("setoption name RulesFile value {path}"))?;
        engine.send("usinewgame")?;
        engine.send("position startpos")?;
        let state = response(&mut engine, "state", "state ", cancelled)?;
        if !state.starts_with(&format!("state rules {rules} board ")) {
            return Err(SmokeError::RuleState(state));
        }
    }
    for command in [
        "setoption name MateGoal value examine",
        "setoption name MateCheck value all_royals",
        "setoption name MateCookExtraPlies value 0",
        "isready",
    ] {
        engine.send(command)?;
    }
    engine.receive_until(TIMEOUT, cancelled, |line| line == "readyok")?;
    engine.send(&format!("position sfen {MATE_SFEN}"))?;
    let checkmate = response(&mut engine, "go mate 5000", "checkmate ", cancelled)?;
    if checkmate != "checkmate 7g7d" {
        return Err(SmokeError::Mate(checkmate));
    }
    engine.verify_no_visible_windows()?;
    #[cfg(windows)]
    engine.verify_no_console()?;
    let graceful = engine.reclamation_receipt();
    engine.quit_and_wait(TIMEOUT, cancelled)?;
    if graceful.kind() != ReclaimKind::GracefulExit {
        return Err(SmokeError::Reclamation);
    }

    let mut engine = EngineProcess::spawn(&binary)?;
    engine.verify_no_visible_windows()?;
    #[cfg(windows)]
    engine.verify_no_console()?;

    ready(&mut engine, path, cancelled)?;
    engine.send("usinewgame")?;
    engine.send("position startpos")?;
    engine.send("go infinite")?;
    // Wait for an actual search response before testing the abnormal exit path.
    engine.receive_until(TIMEOUT, cancelled, |line| line.starts_with("info depth "))?;
    #[cfg(windows)]
    let visible_child_windows = engine.verify_no_visible_windows()?;
    #[cfg(not(windows))]
    engine.verify_no_visible_windows()?;
    #[cfg(windows)]
    engine.verify_no_console()?;
    let forced = engine.reclamation_receipt();
    drop(engine);
    verify_forced_reclamation(forced.kind())?;
    let protocol_errors = graceful.protocol_errors() + forced.protocol_errors();
    if protocol_errors != 0 {
        return Err(EngineError::ProtocolErrors(protocol_errors).into());
    }
    #[cfg(windows)]
    minase_desktop::engine_host::verify_console_positive_control()?;
    Ok(EngineReport {
        binary: binary.display().to_string(),
        id,
        network_sha256: NETWORK_SHA.to_owned(),
        bestmove,
        rules: rules.to_string(),
        checkmate,
        graceful_reclaimed: true,
        forced_reclaimed: true,
        protocol_errors,
        #[cfg(windows)]
        visible_child_windows,
        #[cfg(windows)]
        child_console_absent: true,
        #[cfg(windows)]
        console_positive_control: true,
    })
}

fn verify_forced_reclamation(kind: ReclaimKind) -> Result<(), SmokeError> {
    if kind == ReclaimKind::ForcedKill {
        Ok(())
    } else {
        Err(SmokeError::Reclamation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abnormal_exit_requires_a_forced_kill() {
        assert!(verify_forced_reclamation(ReclaimKind::ForcedKill).is_ok());
        for kind in [
            ReclaimKind::None,
            ReclaimKind::GracefulExit,
            ReclaimKind::ExitedBeforeKill,
        ] {
            assert!(matches!(
                verify_forced_reclamation(kind),
                Err(SmokeError::Reclamation)
            ));
        }
    }
}
