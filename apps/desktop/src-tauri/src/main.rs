#![cfg_attr(windows, windows_subsystem = "windows")]

use minase_desktop::cli::{LaunchMode, parse_arguments};

fn main() -> std::process::ExitCode {
    match parse_arguments(std::env::args_os().skip(1)) {
        Ok(LaunchMode::Gui) => {}
        Ok(LaunchMode::SelfTest(_)) => {
            // The packaging self-test is implemented with the release workflow in phase 4.
            eprintln!("The distribution self-test is not available in this phase.");
            return std::process::ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    }

    #[cfg(windows)]
    if let Err(error) = minase_desktop::webview2::detect_webview2() {
        eprintln!("{error}");
        minase_desktop::webview2::show_runtime_message(&error);
        return std::process::ExitCode::FAILURE;
    }

    match tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings_path = minase_desktop::persistence::default_app_data_dir()
                .ok_or("app data directory unavailable")?
                .join("settings.json");
            let paths = bundled_paths()?;
            let coordinator = DesktopEngineCoordinator::new(
                settings_path,
                std::thread::available_parallelism().ok(),
                paths,
                EngineManifest::standard(),
                Duration::from_secs(30),
            );
            if let Ok(settings) = coordinator.controller().settings()
                && let Some(window) = app.get_webview_window("main")
            {
                window.set_size(tauri::LogicalSize::new(
                    settings.window_width.get(),
                    settings.window_height.get(),
                ))?;
            }
            app.manage(DesktopRuntime::new(coordinator, app.handle().clone()));
            Ok(())
        })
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
            desktop_export_current_sfen,
            desktop_export_usi_position,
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
            desktop_play_move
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
        .build(tauri::generate_context!())
        .map(|app| {
            app.run(|handle, event| {
                if matches!(event, tauri::RunEvent::Exit)
                    && let Some(state) = handle.try_state::<DesktopRuntime>()
                    && let Err(e) = state.shutdown()
                {
                    eprintln!("{}", e.message);
                }
            })
        }) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

use minase_desktop::bundle::{
    BundleArch, BundlePlatform, BundledPaths, EngineManifest, STANDARD_NET_FILENAME,
    resolve_bundled_paths,
};
use minase_desktop::controller::{
    BootstrapDto, ControllerTransitionDto, MateSearchOptionsDto, NavigationAction,
    PositionPreviewDto, SessionSnapshotDto, WorkspaceMode,
};
use minase_desktop::kifu::DiagramKind;
use minase_desktop::persistence::{DesktopSettings, Language, MultiPvCount};
use minase_desktop::runtime::{
    CommandError, DesktopEngineCoordinator, DesktopRuntime, RuntimeError, backup_stamp,
};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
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
async fn desktop_export_current_sfen(state: State<'_, DesktopRuntime>) -> Reply<String> {
    Ok(state.lock()?.controller().export_current_sfen()?)
}
#[tauri::command]
async fn desktop_export_usi_position(state: State<'_, DesktopRuntime>) -> Reply<String> {
    Ok(state.lock()?.controller().export_usi_position()?)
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
