//! debugging-tools.md「入出力のログの形式」を実行ファイルの境界で検査する。

#[path = "common/engine.rs"]
pub mod engine;

use engine::{FIXED_NETWORK, Preparation, Session, start_session};
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// テスト専用のディレクトリに置くログ。終了時にディレクトリごと削除する。
struct TemporaryLog(PathBuf);

impl TemporaryLog {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "minase-io-log-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory.join("session.log"))
    }
}

impl Drop for TemporaryLog {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
    }
}

fn logged_session(protocol: &str, log: Option<&Path>, preparation: Preparation) -> Session {
    let args = ["--protocol", protocol].map(OsStr::new);
    start_session(
        args.into_iter().chain(
            log.into_iter()
                .flat_map(|path| [OsStr::new("--io-log"), path.as_os_str()]),
        ),
        preparation,
    )
}

/// 有限の入力列を渡し、標準出力をバイト列として回収する。
fn run(protocol: &str, log: Option<&Path>, input: &str) -> Output {
    let mut session = logged_session(protocol, log, Preparation::None);
    session.send(input);
    let output = session.finish();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    output
}

/// 全行の形式と時刻順を検査し、受信行と送信行を分けて返す。
fn records(path: &Path) -> (Vec<String>, Vec<String>) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.ends_with('\n'));
    let mut previous = 0;
    let mut received = Vec::new();
    let mut sent = Vec::new();
    for record in text.strip_suffix('\n').unwrap().split('\n') {
        let (time, rest) = record.split_once(' ').unwrap();
        assert!(!time.is_empty() && time.bytes().all(|byte| byte.is_ascii_digit()));
        let millis: u128 = time.parse().unwrap();
        assert!(millis >= previous, "{text}");
        previous = millis;
        let (direction, line) = rest.split_once(' ').unwrap();
        match direction {
            ">" => received.push(line.to_owned()),
            "<" => sent.push(line.to_owned()),
            _ => panic!("invalid direction: {record}"),
        }
    }
    (received, sent)
}

fn read_through(
    receiver: &mpsc::Receiver<std::io::Result<String>>,
    stdout: &mut Vec<String>,
    last: impl Fn(&str) -> bool,
) {
    loop {
        let line = receiver
            .recv_timeout(Duration::from_secs(30))
            .expect("engine must respond within 30 seconds")
            .unwrap();
        let done = last(&line);
        stdout.push(line);
        if done {
            return;
        }
    }
}

/// debugging-tools.md「入出力のログの形式」: 握手からbestmoveまで全送受信を時刻順に記録する。
#[test]
fn usi_session_records_handshake_search_and_exact_stdout() {
    let log = TemporaryLog::new();
    let mut session = logged_session("usi", Some(&log.0), Preparation::FixedNetwork);
    let stdout = session.take_stdout();
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let eval_file = format!("setoption name EvalFile value {FIXED_NETWORK}");
    let mut stdout = Vec::new();
    session.send("usi\r\n");
    read_through(&receiver, &mut stdout, |line| line == "usiok");

    session.send("setoption name RuleSet value JCSA\nisready\n");
    let ready_start = stdout.len();
    read_through(&receiver, &mut stdout, |line| line == "readyok");
    use sha2::{Digest, Sha256};
    let checksum = format!(
        "info string network_sha256 {:x}",
        Sha256::digest(fs::read(FIXED_NETWORK).unwrap())
    );
    assert_eq!(&stdout[ready_start..], [checksum.as_str(), "readyok"]);

    session.send("position startpos\ngo depth 1\n");
    read_through(&receiver, &mut stdout, |line| line.starts_with("bestmove "));
    // プロセス終了前にも記録が見えることを、quitに先立つ入力行で検査する。
    let live_log = fs::read_to_string(&log.0).unwrap();
    assert!(live_log.contains(" > go depth 1\n"));
    session.send("quit\n");
    loop {
        match receiver.recv_timeout(Duration::from_secs(30)) {
            Ok(line) => stdout.push(line.unwrap()),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => panic!("engine did not close stdout: {error}"),
        }
    }
    assert!(session.finish().status.success());
    reader.join().unwrap();
    let (received, sent) = records(&log.0);
    assert_eq!(
        received,
        [
            "usi",
            "setoption name RuleSet value JCSA",
            "setoption name USI_Hash value 1",
            &eval_file,
            "isready",
            "position startpos",
            "go depth 1",
            "quit",
        ]
    );
    assert_eq!(sent, stdout);
}

/// CECPでも実ファイルに受信と送信の両方向を記録する。
#[test]
fn cecp_session_records_both_directions() {
    let log = TemporaryLog::new();
    let output = run("cecp", Some(&log.0), "ping 17\nquit\n");
    let (received, sent) = records(&log.0);
    assert_eq!(received, ["ping 17", "quit"]);
    assert_eq!(sent, ["pong 17"]);
    assert_eq!(output.stdout, b"pong 17\n");
}

/// debugging-tools.md「入出力のログの形式」: 既存ファイルを上書きせず終了コード1で拒否する。
#[test]
fn existing_log_is_preserved_and_startup_fails() {
    let log = TemporaryLog::new();
    let original = b"previous session\n\x00\xff";
    fs::write(&log.0, original).unwrap();
    let output = logged_session("usi", Some(&log.0), Preparation::None).finish();
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read(&log.0).unwrap(), original);
}

/// debugging-tools.md「入出力のログの形式」: ログの有無は決定的なセッションの標準出力を変えない。
#[test]
fn logging_preserves_stdout_byte_for_byte() {
    let log = TemporaryLog::new();
    let input = "setoption name RuleSet value JCSA\nusi\nposition startpos\nmoves\nstate\nquit\n";
    let plain = run("usi", None, input);
    let logged = run("usi", Some(&log.0), input);
    assert_eq!(logged.stdout, plain.stdout);
    let (_, sent) = records(&log.0);
    assert_eq!(format!("{}\n", sent.join("\n")).as_bytes(), logged.stdout);
}
