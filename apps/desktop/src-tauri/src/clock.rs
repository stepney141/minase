use std::num::{NonZeroU32, NonZeroU64};

use minase_core::Color;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoLimits {
    Movetime {
        movetime_ms: NonZeroU64,
    },
    Byoyomi {
        btime_ms: u64,
        wtime_ms: u64,
        byoyomi_ms: NonZeroU64,
    },
    Depth {
        depth: NonZeroU32,
    },
}

impl GoLimits {
    pub fn usi_go_command(self, ponder: bool) -> String {
        let prefix = if ponder { "go ponder" } else { "go" };
        match self {
            Self::Movetime { movetime_ms } => format!("{prefix} movetime {movetime_ms}"),
            Self::Byoyomi {
                btime_ms,
                wtime_ms,
                byoyomi_ms,
            } => {
                format!("{prefix} btime {btime_ms} wtime {wtime_ms} byoyomi {byoyomi_ms}")
            }
            Self::Depth { depth } => format!("{prefix} depth {depth}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockSetting {
    FixedMovetime {
        movetime_ms: NonZeroU64,
    },
    Byoyomi {
        main_time_ms: u64,
        byoyomi_seconds: NonZeroU32,
    },
}

impl ClockSetting {
    pub fn byoyomi_ms(self) -> Option<u64> {
        match self {
            Self::FixedMovetime { .. } => None,
            Self::Byoyomi {
                byoyomi_seconds, ..
            } => Some(u64::from(byoyomi_seconds.get()) * 1_000),
        }
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ClockError {
    #[error("clock is already active")]
    AlreadyActive,
    #[error("clock turn is not running")]
    NotRunning,
    #[error("clock is not pondering")]
    NotPondering,
    #[error("monotonic timestamp went backward from {started_at_ms} to {now_ms}")]
    TimeWentBackward { started_at_ms: u64, now_ms: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnClockOutcome {
    Completed {
        side: Color,
        elapsed_ms: u64,
        remaining_ms: u64,
    },
    TimeForfeit {
        loser: Color,
        elapsed_ms: u64,
    },
}

#[derive(Clone, Copy, Debug)]
enum Activity {
    Idle,
    Running { side: Color, started_at_ms: u64 },
    Pondering { side: Color },
}

#[derive(Clone, Debug)]
pub struct GameClock {
    setting: ClockSetting,
    remaining: [u64; 2],
    activity: Activity,
}

impl GameClock {
    pub fn new(setting: ClockSetting) -> Self {
        let main = match setting {
            ClockSetting::FixedMovetime { .. } => 0,
            ClockSetting::Byoyomi { main_time_ms, .. } => main_time_ms,
        };
        Self {
            setting,
            remaining: [main; 2],
            activity: Activity::Idle,
        }
    }

    pub fn setting(&self) -> ClockSetting {
        self.setting
    }
    pub fn remaining_ms(&self, side: Color) -> u64 {
        self.remaining[side.index()]
    }
    pub fn active_side(&self) -> Option<Color> {
        match self.activity {
            Activity::Idle => None,
            Activity::Running { side, .. } | Activity::Pondering { side } => Some(side),
        }
    }
    pub fn is_pondering(&self) -> bool {
        matches!(self.activity, Activity::Pondering { .. })
    }
    pub fn start_turn(&mut self, side: Color, now_ms: u64) -> Result<(), ClockError> {
        if self.active_side().is_some() {
            return Err(ClockError::AlreadyActive);
        }
        self.activity = Activity::Running {
            side,
            started_at_ms: now_ms,
        };
        Ok(())
    }
    pub fn start_ponder(&mut self, side: Color) -> Result<(), ClockError> {
        if self.active_side().is_some() {
            return Err(ClockError::AlreadyActive);
        }
        self.activity = Activity::Pondering { side };
        Ok(())
    }
    pub fn ponder_hit(&mut self, now_ms: u64) -> Result<(), ClockError> {
        let Activity::Pondering { side } = self.activity else {
            return Err(ClockError::NotPondering);
        };
        self.activity = Activity::Running {
            side,
            started_at_ms: now_ms,
        };
        Ok(())
    }
    pub fn cancel_ponder(&mut self) -> Result<(), ClockError> {
        if !self.is_pondering() {
            return Err(ClockError::NotPondering);
        }
        self.activity = Activity::Idle;
        Ok(())
    }
    fn elapsed(&self, now_ms: u64) -> Result<(Color, u64), ClockError> {
        let Activity::Running {
            side,
            started_at_ms,
        } = self.activity
        else {
            return Err(ClockError::NotRunning);
        };
        let elapsed = now_ms
            .checked_sub(started_at_ms)
            .ok_or(ClockError::TimeWentBackward {
                started_at_ms,
                now_ms,
            })?;
        Ok((side, elapsed))
    }
    fn timed_out(&self, side: Color, elapsed: u64) -> bool {
        self.setting
            .byoyomi_ms()
            .is_some_and(|byoyomi| elapsed > self.remaining_ms(side).saturating_add(byoyomi))
    }
    pub fn check_timeout(&self, now_ms: u64) -> Result<Option<Color>, ClockError> {
        let (side, elapsed) = self.elapsed(now_ms)?;
        Ok(self.timed_out(side, elapsed).then_some(side))
    }
    pub fn complete_turn(&mut self, now_ms: u64) -> Result<TurnClockOutcome, ClockError> {
        let (side, elapsed_ms) = self.elapsed(now_ms)?;
        self.activity = Activity::Idle;
        if self.timed_out(side, elapsed_ms) {
            return Ok(TurnClockOutcome::TimeForfeit {
                loser: side,
                elapsed_ms,
            });
        }
        let remaining_ms = self.remaining_ms(side).saturating_sub(elapsed_ms);
        self.remaining[side.index()] = remaining_ms;
        Ok(TurnClockOutcome::Completed {
            side,
            elapsed_ms,
            remaining_ms,
        })
    }
    pub fn go_limits(&self) -> GoLimits {
        match self.setting {
            ClockSetting::FixedMovetime { movetime_ms } => GoLimits::Movetime { movetime_ms },
            ClockSetting::Byoyomi {
                byoyomi_seconds, ..
            } => GoLimits::Byoyomi {
                btime_ms: self.remaining_ms(Color::Black),
                wtime_ms: self.remaining_ms(Color::White),
                byoyomi_ms: NonZeroU64::new(u64::from(byoyomi_seconds.get()) * 1000)
                    .expect("positive byoyomi seconds"),
            },
        }
    }

    pub fn usi_go_command(&self, ponder: bool) -> String {
        self.go_limits().usi_go_command(ponder)
    }
}
