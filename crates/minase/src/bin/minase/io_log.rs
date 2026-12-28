//! `--io-log <パス>`でエンジンの入出力を時刻つきの行として記録する。
//!
//! ファイルは起動時に`create_new`で新規作成し、既存ならエラーで終了する。
//! 同じパスでの再起動によって調査中の記録を消さないためである。
//! 各行は`<起動からの経過ミリ秒> <向き> <入出力の1行>`の空白区切りとする。
//! 向きは受信が`>`、送信が`<`である。
//!
//! 受信は入力スレッドが1行を読み終えた後に記録する。記録とチャネルには、末尾の`\n`とその直前の`\r`だけを除いた同じ行を渡す。
//! 送信は標準出力が書き込みを受理した後に、改行まで揃った行だけを記録する。
//! 未完の行は次の書き込みまで持ち越す。
//! 時刻はログのロック取得後に測り、記録とフラッシュまで直列化して、記録順と時刻順を一致させる。
//! したがって時刻は入出力の直後の記録時刻であり、ロック待ちの時間も含み得る。
//!
//! 毎行フラッシュし、書き込みかフラッシュの失敗は入力側ならチャネルのエラー、出力側なら`Write`のエラーで伝える。
//! エンジンは終了コード1で終え、調査資料として不完全なログのまま続けない。
//! `--io-log`を指定しなければ入出力のバイト列は変えない。
//! 理由は`docs/adr/record-protocol-io-with-a-launch-argument.md`にある。
//!
//! 経過ミリ秒は非負整数の10進表記で、区切りはそれぞれASCII空白1個、行末はLFとする。
//! 本文はエスケープせず保存し、入力はUTF-8、出力は受理したバイト列をそのまま記録する。
//! 出力のLF直前のCRは残り、入力のCRLFからCRを除く処理とは異なる。
//! マジック、版欄、見出しはない。

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;

/// 入力スレッドと出力処理が共有するログ。
pub(super) struct IoLog<W> {
    /// エンジンを起動した時刻。
    started: Instant,
    /// 時刻の取得からフラッシュまでを直列化する書き込み先。
    writer: Mutex<W>,
}

impl<W: Write> IoLog<W> {
    /// 起動時刻と書き込み先からログを作る。
    pub(super) fn new(started: Instant, writer: W) -> Self {
        Self {
            started,
            writer: Mutex::new(writer),
        }
    }

    /// 完成した1行を記録し、フラッシュする。
    fn record(&self, direction: char, line: &[u8]) -> io::Result<()> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| io::Error::other("I/O log lock poisoned"))?;
        // 時刻の取得もロック内で行い、記録順と時刻の順を一致させる。
        #[expect(clippy::disallowed_methods, reason = "実際の入出力の時刻を記録する")]
        let elapsed = self.started.elapsed();
        write!(writer, "{} {direction} ", elapsed.as_millis())?;
        writer.write_all(line)?;
        writer.write_all(b"\n")?;
        writer.flush()
    }
}

/// 行終端のLFまたはCRLFだけを除き、受信行を記録してチャネルへ送る。
pub(super) fn read_input<W: Write>(
    mut input: impl BufRead,
    sender: mpsc::Sender<io::Result<String>>,
    log: Option<&IoLog<W>>,
) {
    let mut line = String::new();
    loop {
        line.clear();
        let result = match input.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let received = match line.strip_suffix('\n') {
                    Some(body) => body.strip_suffix('\r').unwrap_or(body),
                    None => &line,
                };
                let record = log.map_or(Ok(()), |log| log.record('>', received.as_bytes()));
                record.map(|()| received.to_owned())
            }
            Err(error) => Err(error),
        };
        let failed = result.is_err();
        if sender.send(result).is_err() || failed {
            break;
        }
    }
}

/// 標準出力が受理したバイト列を改行で区切り、完成した行だけを記録する。
pub(super) struct LoggedOutput<W, L> {
    /// プロトコルの出力先。
    output: W,
    /// 入力スレッドと共有するログ。
    log: Arc<IoLog<L>>,
    /// 書き込み呼び出しをまたいで残る未完の行。
    pending: Vec<u8>,
}

impl<W: Write, L: Write> LoggedOutput<W, L> {
    /// 従来の出力先へログの記録を追加する。
    pub(super) fn new(output: W, log: Arc<IoLog<L>>) -> Self {
        Self {
            output,
            log,
            pending: Vec::new(),
        }
    }
}

impl<W: Write, L: Write> Write for LoggedOutput<W, L> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.output.write(bytes)?;
        for part in bytes[..written].split_inclusive(|byte| *byte == b'\n') {
            if let Some(line) = part.strip_suffix(b"\n") {
                self.pending.extend_from_slice(line);
                self.log.record('<', &self.pending)?;
                self.pending.clear();
            } else {
                self.pending.extend_from_slice(part);
            }
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase::test_util::instant_anchor;

    #[test]
    fn input_preserves_spaces_and_removes_only_crlf_or_lf() {
        let log = IoLog::new(instant_anchor(), Vec::new());
        let (sender, receiver) = mpsc::channel();
        read_input(
            "usi  \t\r\nisready\r\n\r\n  未知の入力 \t\nquit\r".as_bytes(),
            sender,
            Some(&log),
        );
        let commands: Vec<_> = receiver.into_iter().map(Result::unwrap).collect();
        assert_eq!(
            commands,
            ["usi  \t", "isready", "", "  未知の入力 \t", "quit\r"]
        );
        let text = String::from_utf8(log.writer.into_inner().unwrap()).unwrap();
        let records: Vec<_> = text
            .split_terminator('\n')
            .map(|line| line.split_once(" > ").unwrap().1)
            .collect();
        assert_eq!(
            records,
            ["usi  \t", "isready", "", "  未知の入力 \t", "quit\r"]
        );
    }

    #[test]
    fn cecp_rejects_rules_with_trailing_space_from_the_input_channel() {
        let (sender, receiver) = mpsc::channel();
        read_input(
            "option RuleSet=JCSA \r\nping 7 \t\nquit\n".as_bytes(),
            sender,
            None::<&IoLog<Vec<u8>>>,
        );
        let mut output = Vec::new();
        minase::protocol::CecpProtocol::new()
            .run_channel(&receiver, &mut output)
            .unwrap();
        assert_eq!(
            output,
            b"Error (invalid option value): option RuleSet=JCSA \npong 7\n"
        );
    }

    /// 書き込みまたはフラッシュの失敗を再現するログの書き込み先。
    struct FailingLog {
        /// trueならフラッシュまで書き込みを受理する。
        fail_on_flush: bool,
    }

    impl Write for FailingLog {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.fail_on_flush {
                Ok(bytes.len())
            } else {
                Err(io::Error::other("log write failed"))
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("log flush failed"))
        }
    }

    /// モジュールdocの記録形式: 入力側の記録失敗はチャネルのエラーとして伝える。
    #[test]
    fn input_propagates_log_write_and_flush_errors() {
        for fail_on_flush in [false, true] {
            let log = IoLog::new(instant_anchor(), FailingLog { fail_on_flush });
            let (sender, receiver) = mpsc::channel();
            read_input(&b"usi\nisready\n"[..], sender, Some(&log));
            assert!(receiver.recv().unwrap().is_err());
            assert!(receiver.recv().is_err());
        }
    }

    /// モジュールdocの記録形式: 出力側の記録失敗はWriteのエラーとして伝える。
    #[test]
    fn output_propagates_log_write_and_flush_errors() {
        for fail_on_flush in [false, true] {
            let log = Arc::new(IoLog::new(instant_anchor(), FailingLog { fail_on_flush }));
            let mut output = LoggedOutput::new(Vec::new(), log);
            assert!(output.write_all(b"usiok\n").is_err());
            assert_eq!(output.output, b"usiok\n");
        }
    }

    /// モジュールdocの記録形式: 分割書き込みと複数行を扱い、未完の行は記録しない。
    #[test]
    fn output_records_only_complete_lines_and_flushes_each() {
        /// フラッシュ時点のバイト列を保持する書き込み先。
        #[derive(Default)]
        struct Snapshots {
            bytes: Vec<u8>,
            flushed: Vec<Vec<u8>>,
        }
        impl Write for Snapshots {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.bytes.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                self.flushed.push(self.bytes.clone());
                Ok(())
            }
        }
        let log = Arc::new(IoLog::new(instant_anchor(), Snapshots::default()));
        let mut output = LoggedOutput::new(Vec::new(), Arc::clone(&log));
        output.write_all(b"usi").unwrap();
        output.flush().unwrap();
        assert!(log.writer.lock().unwrap().bytes.is_empty());
        output.write_all(b"ok\nreadyok\nunfinished").unwrap();
        let writer = log.writer.lock().unwrap();
        assert_eq!(writer.flushed.len(), 2);
        assert!(writer.flushed[0].ends_with(b" < usiok\n"));
        assert!(writer.flushed[1].ends_with(b" < readyok\n"));
        assert_eq!(output.output, b"usiok\nreadyok\nunfinished");
    }

    /// モジュールdocの記録形式: 出力先が受理した行だけを記録する。
    #[test]
    fn output_does_not_record_unwritten_bytes() {
        let log = Arc::new(IoLog::new(instant_anchor(), Vec::new()));
        let mut storage = [0_u8; 6];
        let mut output = LoggedOutput::new(&mut storage[..], Arc::clone(&log));
        assert!(output.write_all(b"usiok\nreadyok\n").is_err());
        let writer = log.writer.lock().unwrap();
        let text = std::str::from_utf8(&writer).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.ends_with(" < usiok\n"));
    }
}
