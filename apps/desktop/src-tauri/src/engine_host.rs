use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::cpu::{CpuSelectionError, X86EngineVariant};

#[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
pub const INTERNAL_ENGINE_ARGS: [&str; 3] = ["--internal-usi-engine", "--protocol", "usi"];

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("process I/O: {0}")]
    Io(#[from] io::Error),
    #[error("CPU selection: {0}")]
    Cpu(#[from] CpuSelectionError),
    #[error("explicit x86 variant is unsupported on this architecture")]
    Architecture,
    #[error("--engine-variant is supported only in sidecar mode")]
    EmbeddedVariant,
    #[error("engine binary is missing: {0}")]
    MissingBinary(PathBuf),
    #[error("child pipe missing")]
    Pipe,
    #[error("engine output timed out")]
    Timeout,
    #[error("self-test cancelled")]
    Cancelled,
    #[error("engine stdout closed unexpectedly")]
    Disconnected,
    #[error("engine reported {0} protocol errors")]
    ProtocolErrors(usize),
    #[error("engine exited with {0}")]
    Exit(ExitStatus),
    #[error("reader thread panicked")]
    ReaderPanic,
    #[error("console probe expected exit code {expected}, got {actual}")]
    ConsoleProbe { expected: i32, actual: ExitStatus },
    #[error("child process has {0} visible windows")]
    VisibleWindows(usize),
}

#[cfg(feature = "mode-sidecar")]
pub fn resolve_engine(requested: Option<X86EngineVariant>) -> Result<PathBuf, EngineError> {
    #[cfg(target_arch = "x86_64")]
    let name = match crate::cpu::select_x86_64_engine_variant(
        crate::cpu::detect_host_x86_features(),
        requested,
    )? {
        X86EngineVariant::V2 => "minase-v2",
        X86EngineVariant::V3 => "minase-v3",
    };
    #[cfg(target_arch = "aarch64")]
    let name = {
        if requested.is_some() {
            return Err(EngineError::Architecture);
        }
        "minase"
    };
    let path =
        std::env::current_exe()?.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if !path.is_file() {
        return Err(EngineError::MissingBinary(path));
    }
    Ok(path)
}

#[cfg(all(
    any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"),
    not(feature = "mode-sidecar")
))]
pub fn resolve_engine(requested: Option<X86EngineVariant>) -> Result<PathBuf, EngineError> {
    if requested.is_some() {
        return Err(EngineError::EmbeddedVariant);
    }
    Ok(std::env::current_exe()?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReclaimKind {
    None,
    GracefulExit,
    ForcedKill,
    ExitedBeforeKill,
}

/// Read-only observation of successful process and reader reclamation.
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

pub struct EngineProcess {
    child: Child,
    input: Option<ChildStdin>,
    output: mpsc::Receiver<String>,
    stdout: Option<JoinHandle<io::Result<()>>>,
    stderr: Option<JoinHandle<io::Result<()>>>,
    protocol_errors: Arc<AtomicUsize>,
    reclaimed: Arc<Mutex<ReclaimKind>>,
}

impl EngineProcess {
    pub fn spawn(path: &Path) -> Result<Self, EngineError> {
        let mut command = Command::new(path);
        #[cfg(feature = "mode-sidecar")]
        command.args(["--protocol", "usi"]);
        #[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
        command.args(INTERNAL_ENGINE_ARGS);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let child = command.spawn()?;
        let (sender, output) = mpsc::channel();
        let mut engine = Self {
            child,
            input: None,
            output,
            stdout: None,
            stderr: None,
            protocol_errors: Arc::new(AtomicUsize::new(0)),
            reclaimed: Arc::new(Mutex::new(ReclaimKind::None)),
        };
        engine.input = Some(engine.child.stdin.take().ok_or(EngineError::Pipe)?);
        let stdout = engine.child.stdout.take().ok_or(EngineError::Pipe)?;
        let errors = Arc::clone(&engine.protocol_errors);
        engine.stdout = Some(thread::Builder::new().name("engine-stdout".into()).spawn(
            move || {
                for line in BufReader::new(stdout).lines() {
                    let line = line?;
                    count_error(&errors, &line);
                    // Keep draining the pipe even if the consumer has gone away.
                    let _ = sender.send(line);
                }
                Ok(())
            },
        )?);
        let stderr = engine.child.stderr.take().ok_or(EngineError::Pipe)?;
        let errors = Arc::clone(&engine.protocol_errors);
        engine.stderr = Some(thread::Builder::new().name("engine-stderr".into()).spawn(
            move || {
                for line in BufReader::new(stderr).lines() {
                    let line = line?;
                    count_error(&errors, &line);
                    eprintln!("engine stderr: {line}");
                }
                Ok(())
            },
        )?);
        Ok(engine)
    }

    pub fn send(&mut self, command: &str) -> Result<(), EngineError> {
        let input = self.input.as_mut().ok_or(EngineError::Pipe)?;
        writeln!(input, "{command}")?;
        input.flush()?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "USI responses use a wall-clock timeout and cancellation polling"
    )]
    pub fn receive_until(
        &self,
        timeout: Duration,
        cancelled: &AtomicBool,
        done: impl Fn(&str) -> bool,
    ) -> Result<Vec<String>, EngineError> {
        let deadline = Instant::now() + timeout;
        let mut lines = Vec::new();
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err(EngineError::Cancelled);
            }
            self.check_protocol_errors()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(EngineError::Timeout);
            }
            match self
                .output
                .recv_timeout(remaining.min(Duration::from_millis(100)))
            {
                Ok(line) => {
                    let finished = done(&line);
                    lines.push(line);
                    self.check_protocol_errors()?;
                    if finished {
                        return Ok(lines);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(EngineError::Disconnected),
            }
        }
    }

    fn check_protocol_errors(&self) -> Result<(), EngineError> {
        let errors = self.protocol_errors.load(Ordering::Acquire);
        if errors != 0 {
            return Err(EngineError::ProtocolErrors(errors));
        }
        Ok(())
    }

    pub fn verify_no_visible_windows(&self) -> Result<usize, EngineError> {
        #[cfg(windows)]
        {
            let count = win32_console::visible_windows(self.child.id())?;
            if count != 0 {
                return Err(EngineError::VisibleWindows(count));
            }
            Ok(count)
        }
        #[cfg(not(windows))]
        Ok(0)
    }

    #[cfg(windows)]
    pub fn verify_no_console(&self) -> Result<(), EngineError> {
        check_console(self.child.id(), 0)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "graceful child exit and reader reclamation share a wall-clock deadline"
    )]
    pub fn quit_and_wait(
        mut self,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<(), EngineError> {
        self.send("quit")?;
        self.input.take();
        let deadline = Instant::now() + timeout;
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if cancelled.load(Ordering::Acquire) {
                return Err(EngineError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(EngineError::Timeout);
            }
            thread::sleep(Duration::from_millis(10));
        };
        self.join_readers(deadline.min(Instant::now() + Duration::from_secs(4)))?;
        *self.reclaimed.lock().expect("reclamation mutex") = ReclaimKind::GracefulExit;
        self.check_protocol_errors()?;
        if !status.success() {
            return Err(EngineError::Exit(status));
        }
        Ok(())
    }

    pub fn reclamation_receipt(&self) -> ReclamationReceipt {
        ReclamationReceipt {
            reclaimed: Arc::clone(&self.reclaimed),
            protocol_errors: Arc::clone(&self.protocol_errors),
        }
    }

    fn join_readers(&mut self, deadline: Instant) -> Result<(), EngineError> {
        let stdout = join_reader(&mut self.stdout, deadline);
        let stderr = join_reader(&mut self.stderr, deadline);
        stdout?;
        stderr
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "forced child and reader cleanup must finish within a wall-clock deadline"
    )]
    fn force_reclaim(&mut self) -> Result<(), EngineError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let kind = terminate_child(&mut self.child, deadline)?;
        self.input.take();
        self.join_readers(deadline)?;
        *self.reclaimed.lock().expect("reclamation mutex") = kind;
        self.check_protocol_errors()
    }
}

fn count_error(errors: &AtomicUsize, line: &str) {
    if line.starts_with("info string error:") {
        errors.fetch_add(1, Ordering::Release);
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a descendant may keep the child's pipes open indefinitely"
)]
fn join_reader(
    reader: &mut Option<JoinHandle<io::Result<()>>>,
    deadline: Instant,
) -> Result<(), EngineError> {
    if let Some(handle) = reader.as_ref() {
        while !handle.is_finished() {
            if Instant::now() >= deadline {
                return Err(EngineError::Timeout);
            }
            thread::sleep(Duration::from_millis(10));
        }
        reader
            .take()
            .expect("finished reader")
            .join()
            .map_err(|_| EngineError::ReaderPanic)??;
    }
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "process reclamation must be bounded even after kill"
)]
fn terminate_child(child: &mut Child, deadline: Instant) -> Result<ReclaimKind, EngineError> {
    if child.try_wait()?.is_some() {
        return Ok(ReclaimKind::ExitedBeforeKill);
    }
    if let Err(error) = child.kill() {
        return if child.try_wait()?.is_some() {
            Ok(ReclaimKind::ExitedBeforeKill)
        } else {
            Err(error.into())
        };
    }
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            return Err(EngineError::Timeout);
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(ReclaimKind::ForcedKill)
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "console APIs operate on the current process and the supplied process ID"
)]
pub fn probe_child_console(pid: u32) -> i32 {
    use windows_sys::Win32::Foundation::{ERROR_INVALID_HANDLE, GetLastError};
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    // SAFETY: These APIs take no pointers or borrowed memory.
    unsafe {
        if AttachConsole(pid) != 0 {
            let hwnd = GetConsoleWindow();
            let visible = !hwnd.is_null() && IsWindowVisible(hwnd) != 0;
            FreeConsole();
            if visible { 2 } else { 0 }
        } else if GetLastError() == ERROR_INVALID_HANDLE {
            0
        } else {
            1
        }
    }
}

#[cfg(windows)]
#[expect(
    clippy::disallowed_methods,
    reason = "the console probe process must exit within a wall-clock deadline"
)]
fn check_console(pid: u32, expected: i32) -> Result<(), EngineError> {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--probe-child-console", &pid.to_string()])
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                break if status.code() == Some(expected) {
                    Ok(())
                } else {
                    Err(EngineError::ConsoleProbe {
                        expected,
                        actual: status,
                    })
                };
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => break Err(EngineError::Timeout),
            Err(error) => break Err(error.into()),
        }
    };
    terminate_child(&mut child, Instant::now() + Duration::from_secs(2))?;
    result
}

#[cfg(windows)]
#[expect(
    clippy::disallowed_methods,
    reason = "the positive control process must be reaped within a wall-clock deadline"
)]
pub fn verify_console_positive_control() -> Result<(), EngineError> {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new("ping.exe")
        .args(["-n", "30", "127.0.0.1"])
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE)
        .spawn()?;
    let result = check_console(child.id(), 2);
    terminate_child(&mut child, Instant::now() + Duration::from_secs(2))?;
    result
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        let unreclaimed = *self.reclaimed.lock().expect("reclamation mutex") == ReclaimKind::None;
        if unreclaimed && let Err(error) = self.force_reclaim() {
            eprintln!("engine reclamation: {error}");
        }
    }
}

#[cfg(windows)]
mod win32_console {
    use std::io;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows_sys::core::BOOL;

    #[expect(
        unsafe_code,
        reason = "EnumWindows synchronously invokes the callback with a pointer to its stack-owned counter"
    )]
    pub(super) fn visible_windows(pid: u32) -> io::Result<usize> {
        struct Counter {
            pid: u32,
            count: usize,
        }
        unsafe extern "system" fn visit(hwnd: HWND, parameter: LPARAM) -> BOOL {
            // SAFETY: EnumWindows calls this synchronously with the same live Counter pointer.
            let counter = unsafe { &mut *(parameter as *mut Counter) };
            let mut owner = 0;
            // SAFETY: hwnd originates from EnumWindows; owner is a valid output pointer.
            unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
            if owner == counter.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
                counter.count += 1;
            }
            1
        }
        let mut counter = Counter { pid, count: 0 };
        // SAFETY: the callback never retains the pointer and the counter lives through the call.
        if unsafe { EnumWindows(Some(visit), &mut counter as *mut Counter as LPARAM) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(counter.count)
    }
}
