//! 外部ネットの準備、識別子、再設定、およびプロトコルの失敗契約。
use minase::eval::nnue::{FormatError, NetworkFileError};
use minase::protocol::{CecpProtocol, Protocol, UsiProtocol};
use minase::search::{PrepareError, SearchOptionValue, Searcher};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Cursor},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-network-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn run(protocol: &mut dyn Protocol, input: &str) -> (io::Result<()>, String) {
    let mut output = Vec::new();
    let result = protocol.run(&mut Cursor::new(input), &mut output);
    (result, String::from_utf8(output).unwrap())
}
fn ready(bytes: &[u8]) -> String {
    format!(
        "info string network_sha256 {:x}\nreadyok\n",
        Sha256::digest(bytes)
    )
}

fn preparation_error(error: &io::Error) -> &PrepareError {
    error.get_ref().unwrap().downcast_ref().unwrap()
}

fn assert_missing_file(error: &PrepareError, expected: &std::path::Path) {
    let PrepareError::Nnue(NetworkFileError::Read { path, source }) = error else {
        panic!("expected a file read failure: {error:?}");
    };
    assert_eq!(path, expected);
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
}

#[test]
fn preparation_rejects_missing_unreadable_and_invalid_networks_with_typed_causes() {
    let dir = Directory::new();
    let absent = dir.0.join("absent.bin");
    let empty = dir.0.join("empty.bin");
    let truncated = dir.0.join("truncated.bin");
    fs::write(&empty, []).unwrap();
    fs::write(&truncated, &fs::read(NETWORK).unwrap()[..192]).unwrap();
    assert!(matches!(
        Searcher::alpha_beta().prepare().unwrap_err(),
        PrepareError::MissingEvalFile
    ));
    for path in [&absent, &empty, &truncated] {
        let mut searcher = Searcher::alpha_beta();
        searcher
            .set_option(
                "EvalFile",
                SearchOptionValue::String(path.to_str().unwrap().to_owned()),
            )
            .unwrap();
        let error = searcher.prepare().unwrap_err();
        if path == &absent {
            assert_missing_file(&error, path);
        } else {
            let PrepareError::Nnue(NetworkFileError::Decode {
                path: actual,
                source,
            }) = error
            else {
                panic!("expected a decode error for {path:?}: {error:?}");
            };
            assert_eq!(&actual, path);
            assert!(
                matches!(source, FormatError::Truncated { .. }),
                "{source:?}"
            );
            if path == &empty {
                assert!(matches!(
                    source,
                    FormatError::Truncated { section: "version" }
                ));
            }
        }
    }

    let (result, output) = run(
        &mut UsiProtocol::new(),
        "setoption name RuleSet value JCSA\nisready\nusi\n",
    );
    assert!(matches!(
        preparation_error(&result.unwrap_err()),
        PrepareError::MissingEvalFile
    ));
    assert_eq!(
        output,
        "info string error: required option EvalFile is not set\n"
    );

    let (result, output) = run(
        &mut CecpProtocol::new(),
        &format!(
            "option RuleSet=JCSA\nmemory 1\noption EvalFile={}\nnew\nping 1\n",
            empty.display()
        ),
    );
    let error = result.unwrap_err();
    let PrepareError::Nnue(NetworkFileError::Decode { path, source }) = preparation_error(&error)
    else {
        panic!("expected a decode error: {error}");
    };
    assert_eq!(path, &empty);
    assert_eq!(
        output,
        format!(
            "tellusererror invalid NNUE network file '{}': {source}\n",
            empty.display()
        )
    );
}

#[test]
fn same_path_reset_discards_network_and_hashes_the_entire_replacement() {
    let dir = Directory::new();
    let path = dir.0.join("network with spaces.bin");
    let mut bytes = fs::read(NETWORK).unwrap();
    fs::write(&path, &bytes).unwrap();
    let mut protocol = UsiProtocol::new();
    const NOT_READY_COMMANDS: &str = "position startpos\nbench depth 1\neval\ngo nodes 1\n";
    const ERRORS: &str = concat!(
        "info string error: bench requires isready\n",
        "info string error: eval requires isready\n",
        "info string error: go requires isready\n"
    );
    let set_file = format!("setoption name EvalFile value {}\n", path.display());
    let setup = format!(
        "setoption name RuleSet value JCSA\nsetoption name USI_Hash value 1\n{set_file}{NOT_READY_COMMANDS}isready\n"
    );
    let (result, before) = run(&mut protocol, &setup);
    result.unwrap();
    assert_eq!(before, format!("{ERRORS}{}", ready(&bytes)));
    // 除数だけを変えた有効なネットでもファイル全体の識別子は変わる。
    let mut parameters = minase::eval::nnue::test_util::layer_stack_parameters();
    parameters.fv_scale *= 2;
    bytes = minase::eval::nnue::LayerStackNetwork::new(parameters)
        .unwrap()
        .encode();
    fs::write(&path, &bytes).unwrap();
    let (result, after) = run(
        &mut protocol,
        &format!("{set_file}{NOT_READY_COMMANDS}isready\n"),
    );
    result.unwrap();
    assert_eq!(after, format!("{ERRORS}{}", ready(&bytes)));
    assert_ne!(
        before.strip_prefix(ERRORS).unwrap().lines().next(),
        after.strip_prefix(ERRORS).unwrap().lines().next()
    );
}

#[test]
fn cecp_new_with_valid_network_keeps_the_session_running() {
    let mut protocol = CecpProtocol::new();
    let (result, output) = run(
        &mut protocol,
        &format!("option EvalFile={NETWORK}\noption RuleSet=JCSA\nmemory 1\nnew\nping 1\n"),
    );
    result.unwrap();
    assert_eq!(output, "pong 1\n");
}

#[test]
fn cecp_prepares_at_setboard_go_and_after_changing_network_before_usermove() {
    let dir = Directory::new();
    let missing = dir.0.join("missing.bin");
    let board = minase_core::notation::sfen::to_sfen(&minase_core::Position::initial());
    let board = board.split_whitespace().next().unwrap();
    for (setup, command) in [
        (
            format!(
                "option RuleSet=JCSA\noption EvalFile={}\nsd 1\nsetboard {board} w\n",
                missing.display()
            ),
            "go\n",
        ),
        (
            format!(
                "option RuleSet=JCSA\noption EvalFile={NETWORK}\nmemory 1\nsd 1\nnew\noption EvalFile={}\n",
                missing.display()
            ),
            "usermove g4g5\n",
        ),
    ] {
        let mut protocol = CecpProtocol::new();
        let (result, output) = run(&mut protocol, &setup);
        result.unwrap();
        assert!(output.is_empty(), "{setup}: {output}");
        let (result, output) = run(&mut protocol, &format!("{command}ping 8\n"));
        let error = result.unwrap_err();
        let cause = preparation_error(&error);
        assert_missing_file(cause, &missing);
        assert_eq!(output, format!("tellusererror {cause}\n"), "{command}");
    }
}

#[test]
fn usi_reports_invalid_mcts_scale_and_stops() {
    let dir = Directory::new();
    let path = dir.0.join("missing.onnx");
    let mut protocol = UsiProtocol::with_searcher(Searcher::mcts());
    let (result, output) = run(
        &mut protocol,
        &format!(
            "setoption name RuleSet value JCSA\nsetoption name NnModel value {}\nsetoption name NnCpPerLogit value abc\nisready\nusi\n",
            path.display()
        ),
    );
    assert!(matches!(
        preparation_error(&result.unwrap_err()),
        PrepareError::InvalidScale(value) if value == "abc"
    ));
    assert_eq!(
        output,
        "info string error: NnCpPerLogit must be a positive finite number: 'abc'\n"
    );
}
