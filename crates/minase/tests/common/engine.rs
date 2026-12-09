//! 統合テストから実行ファイルを起動し、対話で使う探索資源を揃える。

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::process::{Child, ChildStdout, Command, Output, Stdio};

const MINASE: &str = env!("CARGO_BIN_EXE_minase");

/// 子プロセスで使う固定ネット。
pub const FIXED_NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");

/// 対話セッションが準備で使う資源。
#[derive(Clone, Copy)]
pub enum Preparation {
    /// 探索の準備をしない。
    None,
    /// 置換表1 MiBと固定ネットで準備する。
    FixedNetwork,
    /// 準備の失敗を検査するため、設定を補わずに準備コマンドを送る。
    ExpectFailure,
}

/// 入力を検査し、テスト失敗時にも子プロセスを終了させる。
pub struct Session {
    child: Option<Child>,
    preparation: Preparation,
}

/// USIまたはCECPの対話セッションを起動する。
pub fn start_session(
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    preparation: Preparation,
) -> Session {
    let child = Command::new(MINASE)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start minase session");
    Session {
        child: Some(child),
        preparation,
    }
}

impl Session {
    /// 準備の設定を補い、改行で完結した入力をまとめて送る。
    pub fn send(&mut self, input: &str) {
        assert!(input.ends_with('\n'), "send complete protocol lines");
        let mut prepared = String::new();
        let mut offset = 0;
        let mut copied = 0;
        for line in input.split_inclusive('\n') {
            if let Some(command @ ("isready" | "new")) = line.split_whitespace().next() {
                match self.preparation {
                    Preparation::None => panic!("cannot send {command} without preparation"),
                    Preparation::FixedNetwork => {
                        prepared.push_str(&input[copied..offset]);
                        if command == "isready" {
                            writeln!(prepared, "setoption name USI_Hash value 1").unwrap();
                            writeln!(prepared, "setoption name EvalFile value {FIXED_NETWORK}")
                                .unwrap();
                        } else {
                            writeln!(prepared, "memory 1").unwrap();
                            writeln!(prepared, "option EvalFile={FIXED_NETWORK}").unwrap();
                        }
                        copied = offset;
                    }
                    Preparation::ExpectFailure => {}
                }
            }
            offset += line.len();
        }
        let input = if prepared.is_empty() {
            input
        } else {
            prepared.push_str(&input[copied..]);
            &prepared
        };
        let stdin = self.child.as_mut().unwrap().stdin.as_mut().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
    }

    /// 対話中に応答を読むためのパイプを取り出す。
    pub fn take_stdout(&mut self) -> ChildStdout {
        self.child.as_mut().unwrap().stdout.take().unwrap()
    }

    /// 入力を閉じて、終了状態と回収していない出力を得る。
    pub fn finish(mut self) -> Output {
        self.child.take().unwrap().wait_with_output().unwrap()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// CLIのサブコマンドを実行して、その出力を回収する。
pub fn run_cli(
    subcommand: &str,
    configure: impl FnOnce(&mut Command) -> &mut Command,
) -> io::Result<Output> {
    assert!(!subcommand.is_empty() && !subcommand.starts_with('-'));
    let mut command = Command::new(MINASE);
    configure(command.arg(subcommand)).output()
}

/// `match run`へ渡す同じバイナリのCECPとUSIの候補指定を返す。
pub fn match_candidate_specs() -> (String, String) {
    (
        format!("cecp:{MINASE} --protocol cecp"),
        format!("{MINASE} --protocol usi"),
    )
}
