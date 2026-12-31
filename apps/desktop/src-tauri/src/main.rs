#![cfg_attr(windows, windows_subsystem = "windows")]

mod self_test;

#[cfg(feature = "alloc-mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

use minase_desktop::cli::{Language, LaunchMode, SelfTestOptions};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, RunEvent, State};

use self_test::EngineReport;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootConfig {
    self_test: bool,
    build_probe_marker: &'static str,
    language: Language,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WebviewProbe {
    initial_pieces: usize,
    moved_pieces: usize,
    board_changed: bool,
    canvas_width: u32,
    canvas_height: u32,
    nontransparent_pixels: usize,
    pixels_changed: bool,
    language_matches: bool,
    errors: Vec<String>,
}

impl WebviewProbe {
    fn passed(&self) -> bool {
        self.initial_pieces == 92
            && self.moved_pieces == 92
            && self.board_changed
            && self.canvas_width > 0
            && self.canvas_height > 0
            && self.nontransparent_pixels > 0
            && self.pixels_changed
            && self.language_matches
            && self.errors.is_empty()
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    passed: bool,
    webview: Option<WebviewProbe>,
    engine: Option<EngineReport>,
    errors: Vec<String>,
}

struct RunState {
    options: SelfTestOptions,
    report: Mutex<Report>,
    finished: AtomicBool,
    completion: Condvar,
    cancelled: AtomicBool,
}

impl RunState {
    fn finish(&self, report: &mut Report) -> i32 {
        report.passed = report.webview.as_ref().is_some_and(WebviewProbe::passed)
            && report.engine.is_some()
            && report.errors.is_empty();
        let code = i32::from(!report.passed);
        let path = &self.options.report_out;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let data = serde_json::to_vec_pretty(report)?;
            std::fs::write(path, data)?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("cannot write self-test report: {error}");
            report.passed = false;
            self.finished.store(true, Ordering::Release);
            self.completion.notify_all();
            return 1;
        }
        self.finished.store(true, Ordering::Release);
        self.completion.notify_all();
        code
    }

    fn maybe_finish(&self, app: &AppHandle, report: &mut Report) {
        if !self.finished.load(Ordering::Acquire)
            && !self.cancelled.load(Ordering::Acquire)
            && report.webview.is_some()
            && (report.engine.is_some() || !report.errors.is_empty())
        {
            app.exit(self.finish(report));
        }
    }
}

#[tauri::command]
fn get_boot_config(config: State<'_, BootConfig>) -> BootConfig {
    *config
}

#[tauri::command]
fn report_webview_probe(
    app: AppHandle,
    state: State<'_, Option<Arc<RunState>>>,
    report: WebviewProbe,
) -> Result<(), String> {
    let state = state.as_ref().ok_or("not in self-test mode")?;
    let mut stored = state.report.lock().map_err(|error| error.to_string())?;
    if stored.webview.is_some() {
        return Err("duplicate WebView probe".into());
    }
    stored.webview = Some(report);
    state.maybe_finish(&app, &mut stored);
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "self-test watchdog enforces a wall-clock deadline"
)]
fn watchdog(state: Arc<RunState>, worker: mpsc::Receiver<std::thread::JoinHandle<()>>) {
    let report = state.report.lock().expect("report mutex");
    let (report, _) = state
        .completion
        .wait_timeout_while(report, Duration::from_secs(360), |_| {
            !state.finished.load(Ordering::Acquire)
        })
        .expect("report mutex");
    let expired = !state.finished.load(Ordering::Acquire);
    if expired {
        state.cancelled.store(true, Ordering::Release);
    }
    drop(report);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let worker_reclaimed = if let Ok(worker) =
        worker.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
    {
        while !worker.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.is_finished() && worker.join().is_ok()
    } else {
        false
    };
    let mut report = state.report.lock().expect("report mutex");
    if expired && !state.finished.load(Ordering::Acquire) {
        report.errors.push("self-test watchdog expired".into());
        state.finish(&mut report);
        std::process::exit(1);
    }
    if report.passed && !worker_reclaimed {
        report
            .errors
            .push("engine probe thread reclamation failed".into());
        state.finish(&mut report);
    }
}

struct Watchdog {
    state: Arc<RunState>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        {
            let mut report = self.state.report.lock().expect("report mutex");
            if !self.state.finished.load(Ordering::Acquire) {
                self.state.cancelled.store(true, Ordering::Release);
                report
                    .errors
                    .push("application exited before self-test completed".into());
                self.state.finish(&mut report);
            }
        }
        if let Some(handle) = self.handle.take() {
            handle.join().expect("watchdog thread");
        }
    }
}

fn run(boot: BootConfig, state: Option<Arc<RunState>>) -> tauri::Result<()> {
    let mut watchdog_guard = None;
    let setup_state = state.as_ref().map(|state| {
        let (sender, receiver) = mpsc::channel();
        let watchdog_state = Arc::clone(state);
        watchdog_guard = Some(Watchdog {
            state: Arc::clone(state),
            handle: Some(std::thread::spawn(move || {
                watchdog(watchdog_state, receiver)
            })),
        });
        (Arc::clone(state), sender)
    });
    let built = tauri::Builder::default()
        .manage(boot)
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            get_boot_config,
            report_webview_probe
        ])
        .setup(move |app| {
            if let Some((state, sender)) = setup_state {
                let app_handle = app.handle().clone();
                let source_net = match &state.options.test_net {
                    Some(path) => Ok(path.clone()),
                    None => app.path().resolve(
                        "resources/test-layer-stack.bin",
                        tauri::path::BaseDirectory::Resource,
                    ),
                };
                let worker_state = Arc::clone(&state);
                let worker = std::thread::Builder::new()
                    .name("engine-probe".into())
                    .spawn(move || {
                        let state = worker_state;
                        let result = match source_net {
                            Ok(path) => self_test::run_engine_probe(
                                state.options.variant,
                                &path,
                                &state.cancelled,
                            )
                            .map_err(|e| e.to_string()),
                            Err(error) => Err(error.to_string()),
                        };
                        let mut report = state.report.lock().expect("report mutex");
                        match result {
                            Ok(engine) => report.engine = Some(engine),
                            Err(error) => report.errors.push(error),
                        }
                        state.maybe_finish(&app_handle, &mut report);
                    });
                match worker {
                    Ok(worker) => {
                        // The watchdog owns the worker until it is reclaimed.
                        sender.send(worker)?;
                    }
                    Err(error) => {
                        let mut report = state.report.lock().expect("report mutex");
                        report.errors.push(error.to_string());
                        app.handle().exit(state.finish(&mut report));
                    }
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(error) => {
            if let Some(state) = &state {
                let mut report = state.report.lock().expect("report mutex");
                report.errors.push(error.to_string());
                state.finish(&mut report);
            }
            drop(watchdog_guard);
            return Err(error);
        }
    };
    app.run(move |_, event| {
        if matches!(event, RunEvent::Exit) {
            drop(watchdog_guard.take());
            if let Some(state) = &state
                && !state.report.lock().expect("report mutex").passed
            {
                std::process::exit(1);
            }
        }
    });
    Ok(())
}

#[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
fn run_internal_engine() -> std::io::Result<()> {
    use std::io::{self, BufRead};
    use std::sync::mpsc;

    let (sender, receiver) = mpsc::channel();
    // The reader lives for the child process lifetime. A blocking stdin read cannot
    // be joined on quit while the parent still holds the pipe open.
    std::thread::Builder::new()
        .name("usi-stdin".into())
        .spawn(move || {
            for line in io::stdin().lock().lines() {
                let failed = line.is_err();
                if sender.send(line).is_err() || failed {
                    break;
                }
            }
        })?;
    let mut stdout = io::stdout().lock();
    minase::protocol::UsiProtocol::new().run_channel(&receiver, &mut stdout)
}

fn main() {
    let mode = match LaunchMode::parse(std::env::args_os().skip(1)) {
        Ok(mode) => mode,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let (boot, state) = match mode {
        LaunchMode::Gui => (
            BootConfig {
                self_test: false,
                build_probe_marker: minase_desktop::BUILD_PROBE_MARKER,
                language: Language::Ja,
            },
            None,
        ),
        LaunchMode::SelfTest(options) => (
            BootConfig {
                self_test: true,
                build_probe_marker: minase_desktop::BUILD_PROBE_MARKER,
                language: options.language,
            },
            Some(Arc::new(RunState {
                options,
                report: Mutex::new(Report::default()),
                finished: AtomicBool::new(false),
                completion: Condvar::new(),
                cancelled: AtomicBool::new(false),
            })),
        ),
        #[cfg(any(feature = "mode-embedded-native", feature = "mode-embedded-minimal"))]
        LaunchMode::InternalUsiEngine => {
            if let Err(error) = run_internal_engine() {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        #[cfg(windows)]
        LaunchMode::ProbeChildConsole { pid } => {
            std::process::exit(minase_desktop::engine_host::probe_child_console(pid));
        }
    };
    #[cfg(windows)]
    if let Err(error) = minase_desktop::webview2::detect_webview2() {
        eprintln!("{error}");
        if let Some(state) = &state {
            let mut report = state.report.lock().expect("report mutex");
            report.errors.push(error.to_string());
            state.finish(&mut report);
        } else {
            minase_desktop::webview2::show_install_message();
        }
        std::process::exit(1);
    }
    if let Err(error) = run(boot, state.clone()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    if let Some(state) = &state
        && !state.report.lock().expect("report mutex").passed
    {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_watchdog_before_completion_writes_failure_report() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.json");
        let state = Arc::new(RunState {
            options: SelfTestOptions {
                language: Language::Ja,
                report_out: path.clone(),
                test_net: None,
                variant: None,
            },
            report: Mutex::new(Report::default()),
            finished: AtomicBool::new(false),
            completion: Condvar::new(),
            cancelled: AtomicBool::new(false),
        });
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let watchdog_state = Arc::clone(&state);
        let guard = Watchdog {
            state: Arc::clone(&state),
            handle: Some(std::thread::spawn(move || {
                watchdog(watchdog_state, receiver)
            })),
        };
        drop(guard);
        assert!(state.cancelled.load(Ordering::Acquire));
        assert!(state.finished.load(Ordering::Acquire));
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(report["passed"], false);
        assert_eq!(
            report["errors"],
            serde_json::json!(["application exited before self-test completed"])
        );
    }
}
