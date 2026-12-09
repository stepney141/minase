//! 応答期限を設けた行の受信。

use crate::harness::engine::Link;
use crate::harness::failure::EngineFailure;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// OSの読み取り結果をハーネスの異常分類に変換する。
pub(super) fn receive_line(
    lines: &Receiver<io::Result<String>>,
    timeout: Duration,
) -> Result<String, EngineFailure> {
    #[expect(
        clippy::disallowed_methods,
        reason = "対局相手が応答期限を超えたら裁定する"
    )]
    let received = lines.recv_timeout(timeout);
    match received {
        Ok(Ok(line)) => Ok(line),
        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Err(EngineFailure::Crash),
        Err(RecvTimeoutError::Timeout) => Err(EngineFailure::Timeout),
    }
}

/// 条件を満たす行、切断、または期限切れまで受信する。
///
/// ハーネスが着手を待つときは`bestmove`の行まで読み、`info`など他の行は読み飛ばす。
/// `predicate`は読み飛ばす行の評価値なども観測できる。期限は受信処理全体に適用する。
pub(super) fn receive_until(
    link: &impl Link,
    timeout: Duration,
    predicate: impl FnMut(&str) -> bool,
) -> Result<String, EngineFailure> {
    receive_until_deadline(link, link.now(), timeout, predicate)
}

/// 複数の応答を読む場合も、同じ起点から期限を測る。
pub(super) fn receive_until_deadline(
    link: &impl Link,
    start: Instant,
    timeout: Duration,
    mut predicate: impl FnMut(&str) -> bool,
) -> Result<String, EngineFailure> {
    loop {
        let remaining = timeout
            .checked_sub(link.now().duration_since(start))
            .ok_or(EngineFailure::Timeout)?;
        let line = link.receive(remaining)?;
        if predicate(&line) {
            return Ok(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::engine::EngineResourceUsage;
    use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
    use std::sync::mpsc;

    // docs/guides/sprt.md異常時の裁定節に従い、プロセス終了・パイプ切断は
    // クラッシュ、応答期限超過は応答タイムアウトとして分類する。
    #[test]
    fn response_channel_classifies_disconnect_and_timeout() {
        // 台本の標準出力: 1行を送った後に閉じるか、そのまま何も送らない。
        for (close_stdout, expected) in [
            (true, EngineFailure::Crash),
            (false, EngineFailure::Timeout),
        ] {
            let (stdout, lines) = mpsc::channel();
            stdout.send(Ok("feature done=1".to_owned())).unwrap();
            let stdout = if close_stdout {
                drop(stdout);
                None
            } else {
                Some(stdout)
            };

            assert_eq!(
                receive_line(&lines, Duration::ZERO).unwrap(),
                "feature done=1"
            );
            assert_eq!(receive_line(&lines, Duration::ZERO), Err(expected));
            drop(stdout);
        }
    }

    // [`receive_until`]はbestmoveまで他の行を読み飛ばす。
    #[test]
    fn response_channel_waits_for_bestmove_ignoring_other_lines() {
        let mut link = ScriptedLink::new(
            [ScriptStep::new("go")
                .reply(Duration::ZERO, "info depth 1 score cp 0")
                .reply(Duration::ZERO, "bestmove 1a1b")
                .reply(Duration::ZERO, "# next response")],
            EngineResourceUsage::default(),
        );
        link.send("go").unwrap();
        assert_eq!(
            receive_until(&link, Duration::from_secs(1), |line| {
                line.split_whitespace().next() == Some("bestmove")
            }),
            Ok("bestmove 1a1b".to_owned())
        );
        assert_eq!(link.receive(Duration::ZERO).unwrap(), "# next response");
    }
}
