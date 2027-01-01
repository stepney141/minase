use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use thiserror::Error;

use crate::bundle::{BundleError, BundledPaths, EngineManifest};
use crate::controller::{
    ControllerError, ControllerTransitionDto, DesktopController, EngineDirective, SeatSlot,
    SessionSnapshotDto,
};
use crate::engine_host::{EngineHostError, ManagedEngineSession};
use crate::persistence::{EngineHashMib, EngineThreads};
use crate::usi::{UsiEvent, UsiProtocolError};

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("{0}")]
    Controller(#[from] ControllerError),
    #[error("{0}")]
    Engine(#[from] EngineHostError),
    #[error("{0}")]
    Bundle(#[from] BundleError),
    #[error("{0}")]
    Message(String),
    #[error("missing engine session {0:?}")]
    MissingSession(SeatSlot),
}

pub struct DesktopEngineCoordinator {
    controller: DesktopController,
    paths: BundledPaths,
    manifest: EngineManifest,
    io_timeout: Duration,
    sessions: HashMap<SeatSlot, (EngineThreads, EngineHashMib, ManagedEngineSession)>,
    stop: Arc<AtomicBool>,
    clock: Arc<Monotonic>,
}

impl DesktopEngineCoordinator {
    pub fn new(
        settings_path: PathBuf,
        logical_cores: Option<NonZeroUsize>,
        paths: BundledPaths,
        manifest: EngineManifest,
        io_timeout: Duration,
    ) -> Self {
        Self {
            controller: DesktopController::open(settings_path, logical_cores),
            paths,
            manifest,
            io_timeout,
            sessions: HashMap::new(),
            stop: Arc::new(AtomicBool::new(false)),
            clock: Arc::new(monotonic_now()),
        }
    }
    pub fn controller(&self) -> &DesktopController {
        &self.controller
    }
    pub fn controller_mut(&mut self) -> &mut DesktopController {
        &mut self.controller
    }
    pub fn session_receipt(
        &self,
        slot: SeatSlot,
    ) -> Option<crate::engine_host::ReclamationReceipt> {
        self.sessions
            .get(&slot)
            .map(|(_, _, engine)| engine.reclamation_receipt())
    }
    fn session(&mut self, slot: SeatSlot) -> Result<&mut ManagedEngineSession, RuntimeError> {
        self.sessions
            .get_mut(&slot)
            .map(|(_, _, engine)| engine)
            .ok_or(RuntimeError::MissingSession(slot))
    }
    pub fn execute(&mut self, directives: Vec<EngineDirective>) -> Result<(), RuntimeError> {
        let result = self.execute_inner(directives, None);
        if result.is_err() {
            self.cleanup_failed_match();
        }
        result
    }
    fn cleanup_failed_match(&mut self) {
        let shutdown = self.shutdown_all();
        let abort = self.controller.abort_match();
        self.controller.sessions_shutdown();
        if let Err(error) = shutdown {
            eprintln!("{error}");
        }
        if let Err(error) = abort {
            eprintln!("{error}");
        }
    }
    fn remaining_io_time(&self, start: Option<&Monotonic>) -> Result<Duration, RuntimeError> {
        match start {
            Some(start) => self
                .io_timeout
                .checked_sub(start.elapsed_since())
                .filter(|remaining| !remaining.is_zero())
                .ok_or(EngineHostError::Timeout.into()),
            None => Ok(self.io_timeout),
        }
    }
    fn execute_inner(
        &mut self,
        directives: Vec<EngineDirective>,
        start: Option<&Monotonic>,
    ) -> Result<(), RuntimeError> {
        for directive in directives {
            match directive {
                EngineDirective::EnsureSession {
                    slot,
                    threads,
                    hash_mib,
                    rules,
                } => {
                    if self
                        .sessions
                        .get(&slot)
                        .is_some_and(|(t, h, _)| (*t, *h) == (threads, hash_mib))
                    {
                        continue;
                    }
                    if let Some((_, _, old)) = self.sessions.remove(&slot) {
                        old.shutdown()?;
                    }
                    let (engine, _) = ManagedEngineSession::spawn_and_prepare(
                        &self.paths,
                        self.manifest.clone(),
                        threads,
                        hash_mib,
                        rules,
                        self.remaining_io_time(start)?,
                        &self.stop,
                    )?;
                    self.sessions.insert(slot, (threads, hash_mib, engine));
                    self.controller
                        .reset_active_turn_start(self.clock.now_ms())?;
                }
                EngineDirective::Search { slot, request } => {
                    self.session(slot)?.request_search(request)?
                }
                EngineDirective::PonderHit { slot } => self.session(slot)?.ponder_hit()?,
                EngineDirective::Stop { slot } => self.session(slot)?.stop_search()?,
                EngineDirective::Gameover { slot } => self.session(slot)?.send_gameover()?,
                EngineDirective::ShutdownSlot { slot } => {
                    if let Some((_, _, engine)) = self.sessions.remove(&slot) {
                        engine.shutdown()?;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn poll(
        &mut self,
        now_ms: u64,
        timeout: Duration,
    ) -> Result<Vec<ControllerTransitionDto>, RuntimeError> {
        self.poll_inner(now_ms, timeout, None)
    }
    fn poll_inner(
        &mut self,
        now_ms: u64,
        timeout: Duration,
        run: Option<(&Monotonic, usize)>,
    ) -> Result<Vec<ControllerTransitionDto>, RuntimeError> {
        let mut transitions = Vec::new();
        let slots: Vec<_> = self.sessions.keys().copied().collect();
        let mut info_pending = false;
        for slot in slots {
            let mut wait = timeout;
            loop {
                let wait_limit = self.remaining_io_time(run.map(|(start, _)| start))?;
                let Some((_, _, engine)) = self.sessions.get_mut(&slot) else {
                    break;
                };
                // The host checks its deadline before reading the channel.
                // A short positive timeout is required even for queued lines.
                let event = match engine.next_event(
                    wait.max(Duration::from_millis(1)).min(wait_limit),
                    &self.stop,
                ) {
                    Ok(event) => event,
                    Err(EngineHostError::Timeout) => break,
                    Err(e) => return Err(e.into()),
                };
                wait = Duration::ZERO;
                match event {
                    UsiEvent::CommandRejected { message } => {
                        return Err(EngineHostError::Usi(UsiProtocolError::CommandRejected(
                            message,
                        ))
                        .into());
                    }
                    UsiEvent::ProtocolWarning { message } => {
                        eprintln!("{message}");
                        continue;
                    }
                    _ => {}
                }
                info_pending |= matches!(event, UsiEvent::SearchInfo { .. });
                let (snapshot, sound, directives) = self
                    .controller
                    .process_engine_event(slot, event, now_ms, false)?;
                self.execute(directives)?;
                if let Some(snapshot) = snapshot {
                    let limit_reached = run.is_some_and(|(_, max)| snapshot.displayed_ply >= max);
                    transitions.push(ControllerTransitionDto { snapshot, sound });
                    if limit_reached {
                        return Ok(transitions);
                    }
                    info_pending = false;
                }
            }
        }
        if let Some((snapshot, sound, directives)) = self.controller.on_clock_tick(now_ms)? {
            self.execute(directives)?;
            transitions.push(ControllerTransitionDto {
                snapshot,
                sound: Some(sound),
            });
            info_pending = false;
        }
        if info_pending {
            transitions.push(ControllerTransitionDto {
                snapshot: self.controller.snapshot_at(now_ms)?,
                sound: None,
            });
        }
        Ok(transitions)
    }
    pub fn run_ai_vs_ai_plies(
        &mut self,
        max_plies: usize,
        now_ms: u64,
    ) -> Result<SessionSnapshotDto, RuntimeError> {
        let start = monotonic_now();
        let (mut snapshot, directives) = self.controller.start_ai_vs_ai(false, now_ms)?;
        let result = (|| {
            self.execute_inner(directives, Some(&start))?;
            self.remaining_io_time(Some(&start))?;
            while snapshot.match_summary.active && snapshot.displayed_ply < max_plies {
                if start.elapsed_since() >= self.io_timeout {
                    return Err(EngineHostError::Timeout.into());
                }
                for transition in self.poll_inner(
                    self.clock.now_ms(),
                    Duration::from_millis(20),
                    Some((&start, max_plies)),
                )? {
                    snapshot = transition.snapshot;
                }
            }
            Ok(snapshot)
        })();
        if result.is_err() {
            self.cleanup_failed_match();
        }
        result
    }
    pub fn shutdown_all(&mut self) -> Result<(), RuntimeError> {
        self.controller.sessions_shutdown();
        let mut result = Ok(());
        for (_, (_, _, engine)) in self.sessions.drain() {
            if let Err(error) = engine.shutdown() {
                result = Err(error.into());
            }
        }
        result
    }
}
impl Drop for DesktopEngineCoordinator {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown_all() {
            eprintln!("{error}");
        }
    }
}

pub struct Monotonic(Instant);
#[expect(
    clippy::disallowed_methods,
    reason = "Runtime supplies monotonic time to deterministic controller"
)]
pub fn monotonic_now() -> Monotonic {
    Monotonic(Instant::now())
}
impl Monotonic {
    #[expect(
        clippy::disallowed_methods,
        reason = "Runtime supplies elapsed milliseconds to controller"
    )]
    pub fn elapsed_since(&self) -> Duration {
        self.0.elapsed()
    }
    pub fn now_ms(&self) -> u64 {
        millis(self.elapsed_since())
    }
}
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
#[expect(
    clippy::disallowed_methods,
    reason = "Recovery backup needs a wall-clock unique stamp"
)]
pub fn backup_stamp() -> Result<String, RuntimeError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| RuntimeError::Message(e.to_string()))?;
    let seconds = duration.as_secs();
    // Gregorian civil date from days since the Unix epoch (400-year cycles).
    let days = seconds / 86400 + 719468;
    let era = days / 146097;
    let day_of_era = days % 146097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let hour = seconds / 3600 % 24;
    let minute = seconds / 60 % 60;
    let second = seconds % 60;
    Ok(format!(
        "{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}-{:03}",
        duration.subsec_millis()
    ))
}

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use tauri::{AppHandle, Emitter};

#[derive(Clone, serde::Serialize)]
pub struct CommandError {
    pub kind: String,
    pub message: String,
}
impl From<RuntimeError> for CommandError {
    fn from(error: RuntimeError) -> Self {
        let kind = match &error {
            RuntimeError::Controller(error) => match error {
                ControllerError::SettingsCorrupted => "settings_corrupted",
                ControllerError::ConfirmAbortRequired => "confirm_abort_required",
                ControllerError::ConfirmDiscardDirtyRequired => "confirm_discard_dirty_required",
                ControllerError::InvalidRules(_) => "invalid_rules",
                ControllerError::Kifu(crate::kifu::KifuError::MissingSideRoyal(_)) => {
                    "missing_side_royal"
                }
                ControllerError::Kifu(_) => "kifu",
                ControllerError::Persistence(_) => "persistence",
                ControllerError::Clock(_) => "clock",
                ControllerError::NotInActiveMatch => "not_in_active_match",
                ControllerError::WrongTurn => "wrong_turn",
                ControllerError::MissingFilePath => "missing_file_path",
                ControllerError::GenerationExhausted => "generation_exhausted",
                ControllerError::InvalidSquare(_) => "invalid_square",
                ControllerError::MatchActive => "match_active",
                ControllerError::SettingsReady => "settings_ready",
                ControllerError::MateModeMoveUnsupported => "mate_mode_move_unsupported",
                ControllerError::ModeMoveUnsupported => "mode_move_unsupported",
            },
            RuntimeError::Engine(_) => "engine",
            RuntimeError::Bundle(_) => "bundle",
            RuntimeError::MissingSession(_) => "missing_session",
            RuntimeError::Message(_) => "runtime",
        };
        Self {
            kind: kind.into(),
            message: error.to_string(),
        }
    }
}
impl From<ControllerError> for CommandError {
    fn from(error: ControllerError) -> Self {
        RuntimeError::from(error).into()
    }
}

pub struct DesktopRuntime {
    coordinator: Arc<Mutex<DesktopEngineCoordinator>>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
    clock: Arc<Monotonic>,
    app: AppHandle,
}
impl DesktopRuntime {
    pub fn new(coordinator: DesktopEngineCoordinator, app: AppHandle) -> Self {
        let stop = coordinator.stop.clone();
        let clock = coordinator.clock.clone();
        let coordinator = Arc::new(Mutex::new(coordinator));
        let worker = {
            let coordinator = coordinator.clone();
            let stop = stop.clone();
            let clock = clock.clone();
            let app = app.clone();
            thread::spawn(move || {
                let mut last_clock_update = 0;
                while !stop.load(std::sync::atomic::Ordering::Acquire) {
                    {
                        let Ok(mut coordinator) = coordinator.lock() else {
                            break;
                        };
                        if !coordinator.sessions.is_empty() {
                            let now = clock.now_ms();
                            let result = coordinator.poll(now, Duration::from_millis(1)).and_then(
                                |mut transitions| {
                                    if now.saturating_sub(last_clock_update) >= 225 {
                                        last_clock_update = now;
                                        if transitions.is_empty()
                                            && coordinator.controller.has_active_match()
                                        {
                                            transitions.push(ControllerTransitionDto {
                                                snapshot: coordinator
                                                    .controller
                                                    .snapshot_at(now)?,
                                                sound: None,
                                            });
                                        }
                                    }
                                    Ok(transitions)
                                },
                            );
                            match result {
                                Ok(transitions) => {
                                    for transition in transitions {
                                        if let Err(error) = app.emit("desktop://state", transition)
                                        {
                                            eprintln!("{error}");
                                        }
                                    }
                                }
                                Err(error) => {
                                    coordinator.cleanup_failed_match();
                                    if let Ok(snapshot) =
                                        coordinator.controller.snapshot_at(clock.now_ms())
                                        && let Err(error) = app.emit(
                                            "desktop://state",
                                            ControllerTransitionDto {
                                                snapshot,
                                                sound: None,
                                            },
                                        )
                                    {
                                        eprintln!("{error}");
                                    }
                                    if let Err(error) =
                                        app.emit("desktop://error", CommandError::from(error))
                                    {
                                        eprintln!("{error}");
                                    }
                                }
                            }
                        }
                    }
                    poll_interval();
                }
            })
        };
        Self {
            coordinator,
            stop,
            worker: Mutex::new(Some(worker)),
            clock,
            app,
        }
    }
    pub fn execute(
        &self,
        coordinator: &mut DesktopEngineCoordinator,
        directives: Vec<EngineDirective>,
    ) -> Result<(), CommandError> {
        if let Err(error) = coordinator.execute(directives) {
            if let Ok(snapshot) = coordinator.controller.snapshot_at(self.now_ms())
                && let Err(emit_error) = self.app.emit(
                    "desktop://state",
                    ControllerTransitionDto {
                        snapshot,
                        sound: None,
                    },
                )
            {
                eprintln!("{emit_error}");
            }
            return Err(error.into());
        }
        Ok(())
    }
    pub fn needs_close_confirmation(&self) -> bool {
        match self.coordinator.try_lock() {
            Ok(coordinator) => coordinator.controller.needs_close_confirmation(),
            // In-flight commands may be preparing a match.
            Err(_) => true,
        }
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, DesktopEngineCoordinator>, CommandError> {
        self.coordinator
            .lock()
            .map_err(|_| RuntimeError::Message("desktop state lock poisoned".into()).into())
    }
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }
    pub fn shutdown(&self) -> Result<(), CommandError> {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(worker) = self
            .worker
            .lock()
            .map_err(|_| CommandError::from(RuntimeError::Message("worker lock poisoned".into())))?
            .take()
        {
            worker.join().map_err(|_| {
                CommandError::from(RuntimeError::Message("desktop worker panicked".into()))
            })?;
        }
        self.lock()?.shutdown_all()?;
        Ok(())
    }
}
impl Drop for DesktopRuntime {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            eprintln!("{}", error.message);
        }
    }
}
#[expect(
    clippy::disallowed_methods,
    reason = "Throttle background USI and clock polling while UI remains responsive"
)]
fn poll_interval() {
    thread::sleep(Duration::from_millis(10));
}
