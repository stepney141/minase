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
        .run(tauri::generate_context!())
    {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
