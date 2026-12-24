//! 送受信を進めたときだけ時刻を進める台本のエンジン。

use super::{EngineResourceUsage, Link};
use crate::harness::failure::EngineFailure;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// エンジンが受け取るはずの1行と、その行に対して返す応答の列。
/// 送信にかかる仮想時間は`taking`で、各応答が受信可能になる時刻は`reply`で指定する。
pub(in crate::harness) struct ScriptStep {
    expected: String,
    fails: bool,
    send_time: Duration,
    replies: Vec<(Duration, String)>,
}

impl ScriptStep {
    pub(in crate::harness) fn new(expected: impl Into<String>) -> Self {
        Self {
            expected: expected.into(),
            fails: false,
            send_time: Duration::ZERO,
            replies: Vec::new(),
        }
    }

    /// この行の送信を接続切断として拒否する。
    pub(in crate::harness) fn failing(mut self) -> Self {
        self.fails = true;
        self
    }

    pub(in crate::harness) fn taking(mut self, duration: Duration) -> Self {
        self.send_time = duration;
        self
    }

    /// `at`は台本の開始からの時刻。応答は記述した順に届く。
    pub(in crate::harness) fn reply(mut self, at: Duration, line: impl Into<String>) -> Self {
        self.replies.push((at, line.into()));
        self
    }
}

/// 期待する行を送信順に並べた台本を実行する。送信を受けるたびに、対応する応答を待ち行列の末尾に加える。
///
/// 期限つきの受信では、先頭の行がすでに受信可能なら時刻を進めずに返す。
/// 先頭の行が期限までに受信可能になるなら、その時刻まで進めて返す。
/// 先頭の行が期限より後にしか届かないか待ち行列が空なら、行を消費せずに時刻を期限まで進め、`Timeout`を返す。
/// 資源使用量は台本を組むときに指定した固定値を返す。
pub(in crate::harness) struct ScriptedLink {
    epoch: Instant,
    elapsed: Cell<Duration>,
    steps: VecDeque<ScriptStep>,
    pending: RefCell<VecDeque<(Duration, String)>>,
    sent: Vec<String>,
    resources: EngineResourceUsage,
}

impl ScriptedLink {
    pub(in crate::harness) fn new(
        steps: impl IntoIterator<Item = ScriptStep>,
        resources: EngineResourceUsage,
    ) -> Self {
        Self {
            epoch: crate::test_util::instant_anchor(),
            elapsed: Cell::new(Duration::ZERO),
            steps: steps.into_iter().collect(),
            pending: RefCell::default(),
            sent: Vec::new(),
            resources,
        }
    }

    pub(in crate::harness) fn elapsed(&self) -> Duration {
        self.elapsed.get()
    }

    pub(in crate::harness) fn advance(&self, duration: Duration) {
        self.elapsed.set(self.elapsed() + duration);
    }

    pub(in crate::harness) fn sent(&self) -> &[String] {
        &self.sent
    }
}

impl Link for ScriptedLink {
    fn send(&mut self, line: &str) -> Result<(), EngineFailure> {
        let step = self
            .steps
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected command: {line}"));
        assert_eq!(line, step.expected);
        if step.fails {
            return Err(EngineFailure::Crash);
        }
        self.sent.push(line.to_owned());
        self.advance(step.send_time);
        self.pending.get_mut().extend(step.replies);
        Ok(())
    }

    fn receive(&self, timeout: Duration) -> Result<String, EngineFailure> {
        let deadline = self.elapsed() + timeout;
        let mut pending = self.pending.borrow_mut();
        if let Some(&(at, _)) = pending.front()
            && at <= deadline
        {
            self.elapsed.set(self.elapsed().max(at));
            return Ok(pending.pop_front().unwrap().1);
        }
        self.elapsed.set(deadline);
        Err(EngineFailure::Timeout)
    }

    fn now(&self) -> Instant {
        self.epoch + self.elapsed()
    }

    fn resource_usage(&self) -> EngineResourceUsage {
        self.resources
    }
}

pub(super) fn cecp_initialization_steps<'a>(
    features: &str,
    options: impl IntoIterator<Item = &'a str>,
    ping: ScriptStep,
) -> impl Iterator<Item = ScriptStep> {
    let mut protover = ScriptStep::new("protover 2");
    for line in features.lines() {
        protover = protover.reply(Duration::ZERO, line);
    }
    [ScriptStep::new("xboard"), protover]
        .into_iter()
        .chain(
            options
                .into_iter()
                .chain([
                    "memory 256",
                    "new",
                    "variant chu",
                    "easy",
                    "nopost",
                    "force",
                    "sd 1",
                ])
                .map(ScriptStep::new),
        )
        .chain([ping])
}
