//! Child engine process ownership and USI transport.
//!
//! Bundled sidecars are launched by absolute path with `--protocol usi`, piped
//! standard streams, and `Command::current_dir` set to `resource_dir` so the
//! engine can load the evaluation network by filename. Windows launches use
//! `CREATE_NO_WINDOW`. Dedicated threads read stdout and drain stderr.
//!
//! Session replacement and window or application exit reclaim the engine process,
//! with `Drop` providing the same reclamation path. Shutdown sends `quit` with a
//! 500 ms graceful exit deadline and forcibly kills a child still running at the
//! deadline. It reaps the child (`try_wait` or `wait` after killing) and joins all
//! stdout and stderr reader threads as well as the quit writer before reclamation
//! is complete. The quit write runs in a separate thread so a blocked stdin cannot
//! prevent enforcement of the deadline.

use std::collections::VecDeque;
use std::io;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use minase_core::Rules;
use thiserror::Error;

use crate::bundle::{BundleError, BundledPaths, EngineManifest};
use crate::cpu::CpuSelectionError;
use crate::persistence::{EngineHashMib, EngineThreads};
use crate::usi::{SearchRequest, UsiEvent, UsiProtocolError};

pub const GRACEFUL_QUIT_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReclaimKind {
    None,
    GracefulExit,
    ForcedKill,
    ExitedBeforeKill,
}

#[derive(Clone)]
pub struct ReclamationReceipt {
    reclaimed: Arc<Mutex<ReclaimKind>>,
    protocol_errors: Arc<AtomicUsize>,
}

impl ReclamationReceipt {
    pub fn is_reclaimed(&self) -> bool {
        self.kind() != ReclaimKind::None
    }

    pub fn kind(&self) -> ReclaimKind {
        *self.reclaimed.lock().expect("reclamation mutex")
    }

    pub fn protocol_errors(&self) -> usize {
        self.protocol_errors.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConsoleProbeState {
    Absent = 0,
    Error = 1,
    Headless = 10,
    HiddenWindow = 20,
    VisibleWindow = 21,
}

impl ConsoleProbeState {
    pub fn is_hwnd_absent(self) -> bool {
        matches!(self, Self::Absent | Self::Headless)
    }

    pub fn has_hwnd(self) -> bool {
        matches!(self, Self::HiddenWindow | Self::VisibleWindow)
    }
}

pub fn classify_console_probe_code(code: i32) -> ConsoleProbeState {
    match code {
        0 => ConsoleProbeState::Absent,
        10 => ConsoleProbeState::Headless,
        20 => ConsoleProbeState::HiddenWindow,
        21 => ConsoleProbeState::VisibleWindow,
        _ => ConsoleProbeState::Error,
    }
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Inspect the console of a child process from an isolated probe process"
)]
pub fn probe_child_console_state(pid: u32) -> ConsoleProbeState {
    use windows_sys::Win32::Foundation::{ERROR_INVALID_HANDLE, GetLastError};
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return if GetLastError() == ERROR_INVALID_HANDLE {
                ConsoleProbeState::Absent
            } else {
                ConsoleProbeState::Error
            };
        }
        let hwnd = GetConsoleWindow();
        let state = if hwnd.is_null() {
            ConsoleProbeState::Headless
        } else if IsWindowVisible(hwnd) != 0 {
            ConsoleProbeState::VisibleWindow
        } else {
            ConsoleProbeState::HiddenWindow
        };
        FreeConsole();
        state
    }
}

#[cfg(not(windows))]
pub fn probe_child_console_state(_pid: u32) -> ConsoleProbeState {
    ConsoleProbeState::Error
}

#[derive(Debug, Error)]
pub enum EngineHostError {
    #[error("process I/O: {0}")]
    Io(#[from] io::Error),
    #[error("bundle check: {0}")]
    Bundle(#[from] BundleError),
    #[error("CPU selection: {0}")]
    Cpu(#[from] CpuSelectionError),
    #[error("USI protocol: {0}")]
    Usi(#[from] UsiProtocolError),
    #[error("engine path and working directory must be absolute: {0}")]
    RelativePath(PathBuf),
    #[error("child pipe missing")]
    Pipe,
    #[error("engine output timed out")]
    Timeout,
    #[error("operation cancelled")]
    Cancelled,
    #[error("engine stdout closed unexpectedly")]
    Disconnected,
    #[error("engine exited with {0}")]
    Exit(ExitStatus),
    #[error("reader thread panicked")]
    ReaderPanic,
}

pub struct EngineProcess {
    child: Mutex<Child>,
    stdin: Option<ChildStdin>,
    lines: Mutex<Receiver<io::Result<String>>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    reclaimed: Arc<Mutex<ReclaimKind>>,
    protocol_errors: Arc<AtomicUsize>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "Process host owns real monotonic I/O deadlines"
)]
fn now() -> Instant {
    Instant::now()
}

#[expect(
    clippy::disallowed_methods,
    reason = "Process polling must yield CPU until the shutdown deadline"
)]
fn poll_pause() {
    thread::sleep(Duration::from_millis(5));
}

#[expect(
    clippy::disallowed_methods,
    reason = "Receive engine output with a bounded cancellable wait"
)]
fn receive_until(
    lines: &Receiver<io::Result<String>>,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> Result<String, EngineHostError> {
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(EngineHostError::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(now());
        if remaining.is_zero() {
            return Err(EngineHostError::Timeout);
        }
        match lines.recv_timeout(remaining.min(Duration::from_millis(25))) {
            Ok(line) => return Ok(line?),
            Err(RecvTimeoutError::Disconnected) => return Err(EngineHostError::Disconnected),
            Err(RecvTimeoutError::Timeout) if now() >= deadline => {
                return Err(EngineHostError::Timeout);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn deadline(timeout: Duration) -> Result<Instant, EngineHostError> {
    now().checked_add(timeout).ok_or(EngineHostError::Timeout)
}

impl EngineProcess {
    pub fn spawn(absolute_binary: &Path, working_dir: &Path) -> Result<Self, EngineHostError> {
        for path in [absolute_binary, working_dir] {
            if !path.is_absolute() {
                return Err(EngineHostError::RelativePath(path.into()));
            }
        }
        let mut command = Command::new(absolute_binary);
        command
            .current_dir(working_dir)
            .args(["--protocol", "usi"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        let (tx, lines) = mpsc::channel();
        let mut process = Self {
            child: Mutex::new(child),
            stdin,
            lines: Mutex::new(lines),
            workers: Mutex::new(Vec::new()),
            reclaimed: Arc::new(Mutex::new(ReclaimKind::None)),
            protocol_errors: Arc::new(AtomicUsize::new(0)),
        };
        if process.stdin.is_none() {
            return Err(EngineHostError::Pipe);
        }
        let stdout = process
            .child
            .get_mut()
            .expect("child mutex")
            .stdout
            .take()
            .ok_or(EngineHostError::Pipe)?;
        let stderr = process
            .child
            .get_mut()
            .expect("child mutex")
            .stderr
            .take()
            .ok_or(EngineHostError::Pipe)?;
        process.workers.get_mut().expect("workers mutex").push(
            thread::Builder::new()
                .name("engine-stdout".into())
                .spawn(move || {
                    for line in BufReader::new(stdout).lines() {
                        let failed = line.is_err();
                        if tx.send(line).is_err() || failed {
                            break;
                        }
                    }
                })?,
        );
        process.workers.get_mut().expect("workers mutex").push(
            thread::Builder::new()
                .name("engine-stderr".into())
                .spawn(move || {
                    let mut stderr = BufReader::new(stderr);
                    let _ = io::copy(&mut stderr, &mut io::sink());
                })?,
        );
        Ok(process)
    }

    pub fn send_line(&mut self, line: &str) -> Result<(), EngineHostError> {
        if line.contains(['\r', '\n']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "USI command contains newline",
            )
            .into());
        }
        let stdin = self.stdin.as_mut().ok_or(EngineHostError::Pipe)?;
        writeln!(stdin, "{line}")?;
        stdin.flush()?;
        Ok(())
    }
    pub fn recv_line(
        &self,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<String, EngineHostError> {
        self.receive_until(deadline(timeout)?, cancelled)
    }
    pub fn reclamation_receipt(&self) -> ReclamationReceipt {
        ReclamationReceipt {
            reclaimed: Arc::clone(&self.reclaimed),
            protocol_errors: Arc::clone(&self.protocol_errors),
        }
    }
    fn receive_until(
        &self,
        deadline: Instant,
        cancelled: &AtomicBool,
    ) -> Result<String, EngineHostError> {
        let result = {
            let lines = self.lines.lock().expect("lines mutex");
            receive_until(&lines, deadline, cancelled)
        };
        match result {
            Err(EngineHostError::Disconnected) => {
                // EOF on stdout can arrive just before the OS reports process exit.
                let mut child = self.child.lock().expect("child mutex");
                loop {
                    if let Some(status) = child.try_wait()? {
                        self.finish_reclamation(ReclaimKind::GracefulExit, status)?;
                        return Err(EngineHostError::Disconnected);
                    }
                    if cancelled.load(Ordering::Acquire) {
                        return Err(EngineHostError::Cancelled);
                    }
                    if now() >= deadline {
                        return Err(EngineHostError::Disconnected);
                    }
                    poll_pause();
                }
            }
            result => result,
        }
    }

    pub fn shutdown_and_reclaim(
        mut self,
        graceful_timeout: Duration,
    ) -> Result<ReclaimKind, EngineHostError> {
        self.reclaim(graceful_timeout)
    }
    fn reclaim(&mut self, graceful_timeout: Duration) -> Result<ReclaimKind, EngineHostError> {
        let already = self.reclamation_receipt().kind();
        if already != ReclaimKind::None {
            return Ok(already);
        }
        let quit_deadline = deadline(graceful_timeout)?;
        // The child may have stopped reading stdin. Killing it must not depend
        // on completing the write of quit.
        let writer = self
            .stdin
            .take()
            .map(|mut stdin| {
                thread::Builder::new()
                    .name("engine-quit".into())
                    .spawn(move || {
                        let _ = writeln!(stdin, "quit").and_then(|()| stdin.flush());
                    })
            })
            .transpose();
        let writer_error = match writer {
            Ok(Some(worker)) => {
                self.workers.get_mut().expect("workers mutex").push(worker);
                None
            }
            Ok(None) => None,
            Err(error) => Some(error),
        };
        let child = self.child.get_mut().expect("child mutex");
        let (kind, status) = loop {
            if let Some(status) = child.try_wait()? {
                break (ReclaimKind::GracefulExit, status);
            }
            if now() >= quit_deadline {
                if let Some(status) = child.try_wait()? {
                    break (ReclaimKind::ExitedBeforeKill, status);
                }
                match child.kill() {
                    Ok(()) => break (ReclaimKind::ForcedKill, child.wait()?),
                    Err(error) => {
                        if let Some(status) = child.try_wait()? {
                            break (ReclaimKind::ExitedBeforeKill, status);
                        }
                        return Err(error.into());
                    }
                }
            }
            poll_pause();
        };
        self.finish_reclamation(kind, status)?;
        if let Some(error) = writer_error {
            return Err(error.into());
        }
        Ok(kind)
    }

    fn finish_reclamation(
        &self,
        kind: ReclaimKind,
        status: ExitStatus,
    ) -> Result<(), EngineHostError> {
        let mut workers = self.workers.lock().expect("workers mutex");
        let mut panicked = false;
        for worker in workers.drain(..) {
            panicked |= worker.join().is_err();
        }
        if panicked {
            return Err(EngineHostError::ReaderPanic);
        }
        *self.reclaimed.lock().expect("reclamation mutex") = kind;
        if kind != ReclaimKind::ForcedKill && !status.success() {
            return Err(EngineHostError::Exit(status));
        }
        Ok(())
    }
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        if let Err(error) = self.reclaim(GRACEFUL_QUIT_TIMEOUT) {
            eprintln!("engine reclamation failed: {error}");
        }
    }
}

pub struct ManagedEngineSession {
    process: EngineProcess,
    state: crate::usi::UsiSessionState,
    events: VecDeque<UsiEvent>,
}

impl ManagedEngineSession {
    pub fn spawn_and_prepare(
        paths: &BundledPaths,
        manifest: EngineManifest,
        threads: EngineThreads,
        hash_mib: EngineHashMib,
        initial_rules: Rules,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<(Self, UsiEvent), EngineHostError> {
        crate::bundle::compute_and_verify_sha256(
            &paths.eval_file_path(),
            &manifest.expected_net_sha256,
        )?;
        let (state, commands) = crate::usi::UsiSessionState::new(
            manifest,
            paths.eval_file_name.clone(),
            threads,
            hash_mib,
            initial_rules,
        )?;
        let process = EngineProcess::spawn(&paths.engine_binary, &paths.resource_dir)?;
        let mut session = Self {
            process,
            state,
            events: VecDeque::new(),
        };
        session.send(commands)?;
        let event = session.next_event(timeout, cancelled)?;
        if !matches!(event, UsiEvent::HandshakeReady { .. }) {
            return Err(UsiProtocolError::InvalidState("expected handshake ready").into());
        }
        Ok((session, event))
    }
    fn send(&mut self, commands: Vec<String>) -> Result<(), EngineHostError> {
        for command in commands {
            self.process.send_line(&command)?;
        }
        Ok(())
    }
    fn process_line(&mut self, line: &str) -> Result<(), EngineHostError> {
        let result = self.state.on_engine_line(line);
        let (commands, events) = match result {
            Ok(value) => value,
            Err(error) => {
                self.process.protocol_errors.fetch_add(1, Ordering::AcqRel);
                return Err(error.into());
            }
        };
        for event in &events {
            if matches!(
                event,
                UsiEvent::ProtocolWarning { .. } | UsiEvent::CommandRejected { .. }
            ) {
                self.process.protocol_errors.fetch_add(1, Ordering::AcqRel);
            }
        }
        self.send(commands)?;
        self.events.extend(events);
        Ok(())
    }
    pub fn request_search(&mut self, request: SearchRequest) -> Result<(), EngineHostError> {
        let commands = self.state.request_search(request)?;
        self.send(commands)
    }
    pub fn ponder_hit(&mut self) -> Result<(), EngineHostError> {
        let commands = self.state.ponder_hit()?;
        self.send(commands)
    }
    pub fn stop_search(&mut self) -> Result<(), EngineHostError> {
        let commands = self.state.stop_search()?;
        self.send(commands)
    }
    pub fn send_gameover(&mut self) -> Result<(), EngineHostError> {
        let commands = self.state.send_gameover()?;
        self.send(commands)
    }
    pub fn next_event(
        &mut self,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<UsiEvent, EngineHostError> {
        let deadline = deadline(timeout)?;
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(event);
            }
            let line = self.process.receive_until(deadline, cancelled)?;
            self.process_line(&line)?;
        }
    }
    pub fn query_state_line(
        &mut self,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<String, EngineHostError> {
        self.process.send_line("state")?;
        let deadline = deadline(timeout)?;
        loop {
            let line = self.process.receive_until(deadline, cancelled)?;
            if line.starts_with("state ") {
                return Ok(line);
            }
            let previous_events = self.events.len();
            self.process_line(&line)?;
            if let Some(index) = self
                .events
                .iter()
                .enumerate()
                .skip(previous_events)
                .find_map(|(index, event)| {
                    matches!(event, UsiEvent::CommandRejected { .. }).then_some(index)
                })
                && let Some(UsiEvent::CommandRejected { message }) = self.events.remove(index)
            {
                return Err(UsiProtocolError::CommandRejected(message).into());
            }
        }
    }
    pub fn child_pid(&self) -> Result<u32, EngineHostError> {
        let mut child = self
            .process
            .child
            .lock()
            .map_err(|_| io::Error::other("child mutex poisoned"))?;
        if let Some(status) = child.try_wait()? {
            return Err(EngineHostError::Exit(status));
        }
        Ok(child.id())
    }

    #[cfg(windows)]
    #[expect(
        unsafe_code,
        reason = "EnumWindows synchronously enumerates windows using a live stack probe"
    )]
    pub fn child_has_visible_window(&self) -> Result<bool, EngineHostError> {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
        };

        struct Probe {
            pid: u32,
            visible: bool,
        }
        unsafe extern "system" fn inspect(window: HWND, parameter: LPARAM) -> i32 {
            let probe = unsafe { &mut *(parameter as *mut Probe) };
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(window, &mut pid);
            }
            if pid == probe.pid && unsafe { IsWindowVisible(window) } != 0 {
                probe.visible = true;
            }
            1
        }
        let mut probe = Probe {
            pid: self.child_pid()?,
            visible: false,
        };
        if unsafe { EnumWindows(Some(inspect), &mut probe as *mut Probe as LPARAM) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(probe.visible)
    }
    pub fn alpha_beta_tt_released(&self) -> bool {
        self.state.alpha_beta_tt_released()
    }
    pub fn reclamation_receipt(&self) -> ReclamationReceipt {
        self.process.reclamation_receipt()
    }
    pub fn shutdown(self) -> Result<ReclaimKind, EngineHostError> {
        self.process.shutdown_and_reclaim(GRACEFUL_QUIT_TIMEOUT)
    }
}
