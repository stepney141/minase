#![cfg_attr(windows, windows_subsystem = "windows")]

use minase_desktop::cli::{LaunchMode, parse_arguments};

fn main() -> std::process::ExitCode {
    let options = match parse_arguments(std::env::args_os().skip(1)) {
        Ok(LaunchMode::Gui) => None,
        Ok(LaunchMode::SelfTest(options)) => Some(options),
        Ok(LaunchMode::ProbeChildConsole(pid)) => {
            return std::process::ExitCode::from(
                minase_desktop::engine_host::probe_child_console_state(pid) as i32 as u8,
            );
        }
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };

    #[cfg(windows)]
    if let Err(error) = minase_desktop::webview2::detect_webview2() {
        eprintln!("{error}");
        if options.is_none() {
            minase_desktop::webview2::show_runtime_message(&error);
        }
        return std::process::ExitCode::FAILURE;
    }

    match run_app(options) {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::FAILURE,
        Err(error) => {
            match error.downcast_ref::<SelfTestError>() {
                #[cfg(target_arch = "x86_64")]
                Some(SelfTestError::Cpu(
                    minase_desktop::cpu::CpuSelectionError::RequestedVariantUnsupported,
                )) => eprintln!("CPU does not support the requested x86_64 engine variant"),
                _ => eprintln!("{error}"),
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn run_app(options: Option<SelfTestOptions>) -> Result<bool, Box<dyn std::error::Error>> {
    let self_test = options
        .map(|options| {
            let executable = std::env::current_exe()?;
            let environment = SelfTestEnvironment::prepare(&options, &executable)?;
            let report = run_backend_self_test_in(&environment, &options, &executable)?;
            Ok::<_, SelfTestError>((options, report, environment))
        })
        .transpose()?;
    let mut builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    let mut context = tauri::generate_context!();
    let completed = Arc::new(AtomicBool::new(false));
    let startup_failed = Arc::new(AtomicBool::new(false));
    let window_configs = context.config().app.windows.clone();
    for window in &mut context.config_mut().app.windows {
        window.create = false;
    }
    if let Some((options, report, environment)) = &self_test {
        builder = builder.append_invoke_initialization_script(webview_probe(&report.language));
        let webview_dir = environment.scratch_path().join("webview");
        let coordinator = DesktopEngineCoordinator::new(
            environment.settings_path.clone(),
            None,
            environment.paths.clone(),
            environment.manifest.clone(),
            Duration::from_secs(30),
        );
        builder = builder
            .manage(SelfTestRun {
                report: Mutex::new(Some(report.clone())),
                report_out: options.report_out.clone(),
                completed: completed.clone(),
            })
            .setup(move |app| {
                app.manage(DesktopRuntime::new(coordinator, app.handle().clone()));
                for window_config in window_configs {
                    let mut window =
                        tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)?
                            .enable_clipboard_access()
                            .incognito(true);
                    if !cfg!(target_os = "macos") {
                        window = window.data_directory(webview_dir.clone());
                    }
                    window.build()?;
                }
                Ok(())
            });
    } else {
        let startup_failed = startup_failed.clone();
        builder = builder.setup(move |app| {
            let result = (|| -> Result<(), Box<dyn std::error::Error>> {
                let data_dir = minase_desktop::persistence::default_app_data_dir()
                    .ok_or("app data directory unavailable")?;
                std::fs::create_dir_all(&data_dir)?;
                let paths = bundled_paths()?;
                let manifest = EngineManifest::standard();
                verify_bundled_startup_files(&paths, &manifest)?;
                let coordinator = DesktopEngineCoordinator::new(
                    data_dir.join("settings.json"),
                    std::thread::available_parallelism().ok(),
                    paths,
                    manifest,
                    Duration::from_secs(30),
                );
                let window_size =
                    coordinator.controller().settings().ok().map(|settings| {
                        (settings.window_width.get(), settings.window_height.get())
                    });
                app.manage(DesktopRuntime::new(coordinator, app.handle().clone()));
                for window_config in window_configs {
                    let mut window =
                        tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)?
                            .enable_clipboard_access();
                    if let Some((width, height)) = window_size {
                        window = window.inner_size(f64::from(width), f64::from(height));
                    }
                    window.build()?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                eprintln!("{error}");
                startup_failed.store(true, Ordering::Release);
                let app = app.handle().clone();
                let message = error.to_string();
                // Blocking dialogs must run outside the WebView event loop.
                tauri::async_runtime::spawn_blocking(move || {
                    app.dialog()
                        .message(message)
                        .title("Minase")
                        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                        .blocking_show();
                    app.exit(1);
                });
            }
            Ok(())
        });
    }
    let app = builder
        .invoke_handler(tauri::generate_handler![
            desktop_bootstrap,
            desktop_recover_corrupted_settings,
            desktop_exit_app,
            desktop_update_settings,
            desktop_set_language,
            desktop_set_sound_enabled,
            desktop_set_rules,
            desktop_query_destinations,
            desktop_preview_position,
            desktop_apply_editor_position,
            desktop_import_sfen_or_usi,
            desktop_new_kifu,
            desktop_open_kifu_dialog,
            desktop_save_kifu_dialog,
            desktop_switch_mode,
            desktop_navigate,
            desktop_set_analysis_multipv,
            desktop_start_mate_search,
            desktop_stop_mate_search,
            desktop_start_human_vs_ai,
            desktop_start_ai_vs_ai,
            desktop_abort_match,
            desktop_resign_human,
            desktop_play_move,
            desktop_complete_self_test
        ])
        .on_window_event(|window, event| {
            let Some(state) = window.try_state::<DesktopRuntime>() else {
                return;
            };
            match event {
                tauri::WindowEvent::Destroyed => {
                    if let Err(e) = state.shutdown() {
                        eprintln!("{}", e.message);
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if state.needs_close_confirmation() {
                        api.prevent_close();
                        if let Err(error) = window.emit("desktop://close-requested", ()) {
                            eprintln!("{error}");
                        }
                    }
                }
                tauri::WindowEvent::Resized(size) => {
                    if let Ok(scale) = window.scale_factor() {
                        let logical = size.to_logical::<u32>(scale);
                        if let (Some(width), Some(height)) = (
                            NonZeroU32::new(logical.width),
                            NonZeroU32::new(logical.height),
                        ) && let Ok(mut runtime) = state.lock()
                            && runtime.controller().settings().is_ok()
                            && let Err(error) =
                                runtime.controller_mut().set_window_size(width, height)
                        {
                            eprintln!("{error}");
                        }
                    }
                }
                _ => {}
            }
        })
        .build(context)?;
    let on_exit = |handle: &AppHandle, event| {
        if matches!(event, tauri::RunEvent::Exit)
            && let Some(state) = handle.try_state::<DesktopRuntime>()
            && let Err(e) = state.shutdown()
        {
            eprintln!("{}", e.message);
        }
    };
    if self_test.is_none() {
        let code = app.run_return(on_exit);
        return Ok(code == 0 && !startup_failed.load(Ordering::Acquire));
    }
    let watchdog = SelfTestWatchdog::start(app.handle().clone(), completed.clone())?;
    let code = app.run_return(on_exit);
    drop(watchdog);
    Ok(code == 0 && completed.load(Ordering::Acquire))
}

use minase_desktop::bundle::{
    BundleArch, BundlePlatform, BundledPaths, EngineManifest, STANDARD_NET_FILENAME,
    resolve_bundled_paths, verify_bundled_startup_files,
};
use minase_desktop::cli::SelfTestOptions;
use minase_desktop::controller::{
    BootstrapDto, ControllerTransitionDto, MateSearchOptionsDto, NavigationAction,
    PositionPreviewDto, SessionSnapshotDto, WorkspaceMode,
};
use minase_desktop::kifu::DiagramKind;
use minase_desktop::persistence::{DesktopSettings, Language, MultiPvCount};
use minase_desktop::runtime::{
    CommandError, DesktopEngineCoordinator, DesktopRuntime, RuntimeError, backup_stamp,
};
use minase_desktop::selftest::{
    SelfTestEnvironment, SelfTestError, SelfTestReport, WebViewSelfTestSummary,
    run_backend_self_test_in, webview_probe, write_self_test_report,
};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

fn bundled_paths() -> Result<BundledPaths, Box<dyn std::error::Error>> {
    #[cfg(target_os = "windows")]
    let platform = BundlePlatform::Windows;
    #[cfg(target_os = "macos")]
    let platform = BundlePlatform::MacOs;
    #[cfg(target_os = "linux")]
    let platform = BundlePlatform::Linux;
    #[cfg(target_arch = "x86_64")]
    let arch = BundleArch::X86_64(minase_desktop::cpu::select_x86_64_engine_variant(
        minase_desktop::cpu::detect_host_x86_features(),
        None,
    )?);
    #[cfg(target_arch = "aarch64")]
    let arch = BundleArch::Aarch64;
    let executable = std::env::current_exe()?;
    if cfg!(debug_assertions)
        && executable
            .parent()
            .is_some_and(|dir| dir.ends_with("target/debug"))
    {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace = manifest_dir.join("../../..").canonicalize()?;
        let engine_binary = match std::env::var_os("MINASE_DESKTOP_DEV_ENGINE") {
            Some(path) => {
                let path = PathBuf::from(path).canonicalize()?;
                if !path.is_file() {
                    return Err(format!("not an engine file: {}", path.display()).into());
                }
                path
            }
            None => workspace.join("target/debug").join(if cfg!(windows) {
                "minase.exe"
            } else {
                "minase"
            }),
        };
        let resource_dir = match std::env::var_os("MINASE_DESKTOP_DEV_RESOURCE_DIR") {
            Some(path) => {
                let path = PathBuf::from(path).canonicalize()?;
                if !path.is_dir() {
                    return Err(format!("not a resource directory: {}", path.display()).into());
                }
                path
            }
            None => manifest_dir.join("resources"),
        };
        return Ok(BundledPaths {
            engine_binary,
            resource_dir,
            eval_file_name: minase_desktop::bundle::EvalFileName::standard(),
        });
    }
    Ok(resolve_bundled_paths(
        platform,
        arch,
        &executable,
        STANDARD_NET_FILENAME,
    )?)
}

type Reply<T> = Result<T, CommandError>;
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Diagram {
    StandardGame,
    MateProblem,
}
impl From<Diagram> for DiagramKind {
    fn from(value: Diagram) -> Self {
        match value {
            Diagram::StandardGame => Self::StandardGame,
            Diagram::MateProblem => Self::MateProblem,
        }
    }
}

#[tauri::command]
async fn desktop_bootstrap(state: State<'_, DesktopRuntime>) -> Reply<BootstrapDto> {
    Ok(state.lock()?.controller().bootstrap())
}
#[tauri::command]
async fn desktop_recover_corrupted_settings(
    state: State<'_, DesktopRuntime>,
) -> Reply<BootstrapDto> {
    Ok(state
        .lock()?
        .controller_mut()
        .recover_corrupted_settings(&backup_stamp()?)?)
}
#[tauri::command]
async fn desktop_exit_app(state: State<'_, DesktopRuntime>, app: AppHandle) -> Reply<()> {
    state.shutdown()?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
async fn desktop_update_settings(
    state: State<'_, DesktopRuntime>,
    mut settings: DesktopSettings,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let current = runtime.controller().settings()?;
    settings.window_width = current.window_width;
    settings.window_height = current.window_height;
    runtime.controller_mut().update_settings(settings)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_after_settings_change()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_set_language(
    state: State<'_, DesktopRuntime>,
    language: Language,
    confirm_abort_match: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime
        .controller_mut()
        .set_language(language, confirm_abort_match)?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_set_sound_enabled(
    state: State<'_, DesktopRuntime>,
    enabled: bool,
) -> Reply<DesktopSettings> {
    Ok(state.lock()?.controller_mut().set_sound_enabled(enabled)?)
}
#[tauri::command]
async fn desktop_set_rules(
    state: State<'_, DesktopRuntime>,
    rules: String,
    confirm_discard_dirty: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    runtime
        .controller_mut()
        .set_rules(&rules, confirm_discard_dirty)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_workspace()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_query_destinations(
    state: State<'_, DesktopRuntime>,
    board_sfen: String,
    square: String,
) -> Reply<Vec<String>> {
    Ok(state
        .lock()?
        .controller()
        .query_destinations(&board_sfen, &square)?)
}
#[tauri::command]
async fn desktop_preview_position(
    state: State<'_, DesktopRuntime>,
    base_sfen: String,
    moves: Vec<String>,
    rules: String,
) -> Reply<PositionPreviewDto> {
    Ok(state
        .lock()?
        .controller()
        .preview_position(&base_sfen, &moves, &rules)?)
}
#[tauri::command]
async fn desktop_apply_editor_position(
    state: State<'_, DesktopRuntime>,
    input: String,
    kind: Diagram,
    confirm_discard_dirty: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    runtime
        .controller_mut()
        .apply_editor_position(&input, kind.into(), confirm_discard_dirty)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_workspace()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_import_sfen_or_usi(
    state: State<'_, DesktopRuntime>,
    input: String,
    kind: Diagram,
    confirm_discard_dirty: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    runtime
        .controller_mut()
        .import_sfen_or_usi(&input, kind.into(), confirm_discard_dirty)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_workspace()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_new_kifu(
    state: State<'_, DesktopRuntime>,
    rules: Option<String>,
    confirm_discard_dirty: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    runtime
        .controller_mut()
        .new_kifu(rules.as_deref(), confirm_discard_dirty)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_workspace()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
fn dialog_path(path: tauri_plugin_dialog::FilePath) -> Reply<PathBuf> {
    path.into_path()
        .map_err(|e| RuntimeError::Message(e.to_string()).into())
}
#[tauri::command]
async fn desktop_open_kifu_dialog(
    state: State<'_, DesktopRuntime>,
    app: AppHandle,
    confirm_discard_dirty: bool,
) -> Reply<Option<SessionSnapshotDto>> {
    state.lock()?.controller().settings()?;
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("Minase kifu", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let mut runtime = state.lock()?;
    runtime
        .controller_mut()
        .open_kifu(&dialog_path(path)?, confirm_discard_dirty)?;
    let (snapshot, directives) = runtime.controller_mut().refresh_workspace()?;
    state.execute(&mut runtime, directives)?;
    Ok(Some(snapshot))
}
#[tauri::command]
async fn desktop_save_kifu_dialog(
    state: State<'_, DesktopRuntime>,
    app: AppHandle,
    save_as: bool,
) -> Reply<Option<SessionSnapshotDto>> {
    let snapshot = state.lock()?.controller().snapshot()?;
    let path = if save_as || snapshot.file_path.is_none() {
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("Minase kifu", &["json"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        Some(dialog_path(path)?)
    } else {
        None
    };
    Ok(Some(
        state.lock()?.controller_mut().save_kifu(path.as_deref())?,
    ))
}
#[tauri::command]
async fn desktop_switch_mode(
    state: State<'_, DesktopRuntime>,
    target: WorkspaceMode,
    confirm_abort_match: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime
        .controller_mut()
        .switch_mode(target, confirm_abort_match)?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_navigate(
    state: State<'_, DesktopRuntime>,
    action: NavigationAction,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime.controller_mut().navigate_with_directives(action)?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_set_analysis_multipv(
    state: State<'_, DesktopRuntime>,
    multipv: MultiPvCount,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime.controller_mut().set_analysis_multipv(multipv)?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_start_mate_search(
    state: State<'_, DesktopRuntime>,
    options: MateSearchOptionsDto,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime.controller_mut().start_mate_search(options)?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_stop_mate_search(state: State<'_, DesktopRuntime>) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime.controller_mut().stop_mate_search()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_start_human_vs_ai(
    state: State<'_, DesktopRuntime>,
    from_current_position: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (_, directives) = runtime
        .controller_mut()
        .start_human_vs_ai(from_current_position, state.now_ms())?;
    state.execute(&mut runtime, directives)?;
    Ok(runtime.controller().snapshot_at(state.now_ms())?)
}
#[tauri::command]
async fn desktop_start_ai_vs_ai(
    state: State<'_, DesktopRuntime>,
    from_current_position: bool,
) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (_, directives) = runtime
        .controller_mut()
        .start_ai_vs_ai(from_current_position, state.now_ms())?;
    state.execute(&mut runtime, directives)?;
    Ok(runtime.controller().snapshot_at(state.now_ms())?)
}
#[tauri::command]
async fn desktop_abort_match(state: State<'_, DesktopRuntime>) -> Reply<SessionSnapshotDto> {
    let mut runtime = state.lock()?;
    let (snapshot, directives) = runtime.controller_mut().abort_match()?;
    state.execute(&mut runtime, directives)?;
    Ok(snapshot)
}
#[tauri::command]
async fn desktop_resign_human(state: State<'_, DesktopRuntime>) -> Reply<ControllerTransitionDto> {
    let mut runtime = state.lock()?;
    let (snapshot, sound, directives) = runtime.controller_mut().resign_human()?;
    state.execute(&mut runtime, directives)?;
    Ok(ControllerTransitionDto {
        snapshot,
        sound: Some(sound),
    })
}
#[tauri::command]
async fn desktop_play_move(
    state: State<'_, DesktopRuntime>,
    usi_move: String,
) -> Reply<ControllerTransitionDto> {
    let mut runtime = state.lock()?;
    let (snapshot, sound, directives) = runtime
        .controller_mut()
        .play_move(&usi_move, state.now_ms())?;
    state.execute(&mut runtime, directives)?;
    Ok(ControllerTransitionDto {
        snapshot,
        sound: Some(sound),
    })
}

struct SelfTestRun {
    report: Mutex<Option<SelfTestReport>>,
    report_out: PathBuf,
    completed: Arc<AtomicBool>,
}

#[tauri::command]
async fn desktop_complete_self_test(
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
    summary: WebViewSelfTestSummary,
) -> Result<(), String> {
    let state = app
        .try_state::<SelfTestRun>()
        .ok_or("self-test mode required")?;
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut report = state
            .report
            .lock()
            .map_err(|_| "self-test report lock poisoned")?
            .take()
            .ok_or("self-test already completed")?;
        if summary.lang != report.language
            || summary.piece_count != 92
            || summary.decoded_piece_images < 42
            || summary.moved_piece_count != 1
            || summary.canvas_width == 0
            || summary.canvas_height == 0
            || summary.non_transparent_pixels == 0
            || !summary.js_errors.is_empty()
        {
            return Err(format!("WebView self-test failed: {summary:?}").into());
        }
        let snapshot = runtime
            .lock()
            .map_err(|e| e.message)?
            .controller()
            .snapshot()?;
        if snapshot.mode != WorkspaceMode::FreePlay
            || snapshot.displayed_ply != 1
            || snapshot.entries.len() != 1
            || snapshot.entries[0].usi != "7i7h"
        {
            return Err("self-test move did not reach the controller".into());
        }
        runtime.shutdown().map_err(|e| e.message)?;
        report.webview = Some(summary);
        write_self_test_report(&state.report_out, &report)?;
        state.completed.store(true, Ordering::Release);
        Ok(())
    })();
    match result {
        Ok(()) => {
            app.exit(0);
            Ok(())
        }
        Err(error) => {
            eprintln!("{error}");
            if let Err(error) = runtime.shutdown() {
                eprintln!("{}", error.message);
            }
            app.exit(1);
            Err(error.to_string())
        }
    }
}

struct SelfTestWatchdog {
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl SelfTestWatchdog {
    #[expect(
        clippy::disallowed_methods,
        reason = "Bound real WebView startup and rendering by a watchdog timeout"
    )]
    fn start(app: AppHandle, completed: Arc<AtomicBool>) -> std::io::Result<Self> {
        let (stop, receiver) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("desktop-self-test-watchdog".into())
            .spawn(move || {
                if receiver.recv_timeout(Duration::from_secs(90))
                    == Err(mpsc::RecvTimeoutError::Timeout)
                    && !completed.load(Ordering::Acquire)
                {
                    eprintln!("WebView self-test timed out");
                    if let Some(runtime) = app.try_state::<DesktopRuntime>()
                        && let Err(error) = runtime.shutdown()
                    {
                        eprintln!("{}", error.message);
                    }
                    app.exit(1);
                }
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for SelfTestWatchdog {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            eprintln!("WebView self-test watchdog panicked");
        }
    }
}
