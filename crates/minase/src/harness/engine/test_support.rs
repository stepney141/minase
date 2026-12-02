//! 送受信を進めたときだけ時刻を進める台本のエンジン。

use super::{EngineResourceUsage, Link};
use crate::harness::failure::EngineFailure;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub(in crate::harness) struct ScriptStep {
    expected: String,
    send_time: Duration,
    replies: Vec<(Duration, String)>,
}

impl ScriptStep {
    pub(in crate::harness) fn new(expected: impl Into<String>) -> Self {
        Self {
            expected: expected.into(),
            send_time: Duration::ZERO,
            replies: Vec::new(),
        }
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
            epoch: Instant::now(),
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
