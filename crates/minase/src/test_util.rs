//! テストで使う基準時刻、スレッド間の同期、および一時領域。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvError, RecvTimeoutError};
use std::time::{Duration, Instant};

/// 既知の経過時間を与えるための、不透明な `Instant` の起点を得る。
#[expect(
    clippy::disallowed_methods,
    reason = "Instant型のテスト入力と同期失敗の診断の起点が必要"
)]
pub fn instant_anchor() -> Instant {
    Instant::now()
}

/// 通知の値または切断を返す。通知を待つ期限が切れたらテストを失敗させる。
#[track_caller]
pub fn receive<T>(receiver: &Receiver<T>, timeout: Duration) -> Result<T, RecvError> {
    #[expect(
        clippy::disallowed_methods,
        reason = "同期の失敗でテストを停止させるためにだけ期限を使う"
    )]
    let received = receiver.recv_timeout(timeout);
    match received {
        Ok(value) => Ok(value),
        Err(RecvTimeoutError::Disconnected) => Err(RecvError),
        Err(RecvTimeoutError::Timeout) => panic!("test channel timed out after {timeout:?}"),
    }
}

/// 通知チャネルを持たない状態を観測できるまで待つ。期限切れは失敗にする。
#[track_caller]
pub fn wait_until(timeout: Duration, message: &str, mut ready: impl FnMut() -> bool) {
    let deadline = instant_anchor() + timeout;
    while !ready() {
        assert!(instant_anchor() < deadline, "{message}");
        std::thread::yield_now();
    }
}

/// 呼び出し元が所有して削除する一時ディレクトリを作る。
pub fn create_temp_dir(prefix: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&path).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn receive_returns_queued_value_before_disconnection() {
        let (sender, receiver) = mpsc::channel();
        sender.send(42).unwrap();
        drop(sender);
        assert_eq!(receive(&receiver, Duration::ZERO), Ok(42));
        assert_eq!(receive(&receiver, Duration::ZERO), Err(RecvError));
    }

    #[test]
    fn receive_panics_at_deadline_with_sender_still_connected() {
        let (sender, receiver) = mpsc::channel::<()>();
        let result = std::panic::catch_unwind(|| receive(&receiver, Duration::ZERO));
        drop(sender);
        assert!(
            result.is_err(),
            "expected a panic at the receive deadline, got {:?}",
            result.ok()
        );
    }
}
