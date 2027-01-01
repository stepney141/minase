use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebView2Version(pub [u32; 4]);

#[derive(Debug, Error)]
pub enum WebView2Error {
    #[error("WebView2 runtime is missing")]
    Missing,
    #[error("WebView2 version is empty")]
    Empty,
    #[error("WebView2 version is zero")]
    Zero,
    #[error("invalid WebView2 version: {0}")]
    InvalidVersion(String),
    #[error("cannot query WebView2 registry: {0}")]
    Registry(#[source] std::io::Error),
}

pub fn parse_webview2_version(raw: Option<&str>) -> Result<WebView2Version, WebView2Error> {
    let raw = raw.ok_or(WebView2Error::Missing)?;
    if raw.is_empty() {
        return Err(WebView2Error::Empty);
    }
    let invalid = || WebView2Error::InvalidVersion(raw.to_owned());
    let mut parts = raw.split('.');
    let mut version = [0; 4];
    for field in &mut version {
        let part = parts.next().ok_or_else(invalid)?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        *field = part.parse().map_err(|_| invalid())?;
    }
    if parts.next().is_some() {
        return Err(invalid());
    }
    if version == [0; 4] {
        return Err(WebView2Error::Zero);
    }
    Ok(WebView2Version(version))
}

pub fn select_webview2_version(
    candidates: &[Option<&str>],
) -> Result<WebView2Version, WebView2Error> {
    let mut error = WebView2Error::Missing;
    for raw in candidates {
        match parse_webview2_version(*raw) {
            Ok(version) => return Ok(version),
            Err(e @ WebView2Error::InvalidVersion(_)) => error = e,
            Err(_) => {}
        }
    }
    Err(error)
}

#[cfg(windows)]
pub fn detect_webview2() -> Result<WebView2Version, WebView2Error> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
    };
    let client = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let mut registry_error = None;
    let mut candidates = Vec::new();
    for (hive, prefix) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE"),
        (HKEY_CURRENT_USER, "SOFTWARE"),
    ] {
        let raw = RegKey::predef(hive)
            .open_subkey_with_flags(format!(r"{prefix}\{client}"), KEY_READ | KEY_WOW64_64KEY)
            .and_then(|key| key.get_value::<String, _>("pv"));
        match raw {
            Ok(value) => candidates.push(value),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                registry_error = Some(e);
            }
        }
    }
    match select_webview2_version(
        &candidates
            .iter()
            .map(|v| Some(v.as_str()))
            .collect::<Vec<_>>(),
    ) {
        Err(WebView2Error::Missing) if candidates.is_empty() => {
            Err(registry_error.map_or(WebView2Error::Missing, WebView2Error::Registry))
        }
        result => result,
    }
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "MessageBoxW receives live, nul-terminated UTF-16 strings"
)]
pub fn show_runtime_message(error: &WebView2Error) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let title: Vec<u16> = "Minase\0".encode_utf16().collect();
    let message = match error {
        WebView2Error::Missing | WebView2Error::Empty | WebView2Error::Zero => {
            "Microsoft Edge WebView2 Runtime をインストールしてください。\nPlease install Microsoft Edge WebView2 Runtime."
        }
        WebView2Error::InvalidVersion(_) => {
            "Microsoft Edge WebView2 Runtime のバージョン情報が不正です。ランタイムを修復してください。\nThe WebView2 Runtime version is invalid. Please repair the runtime."
        }
        WebView2Error::Registry(_) => {
            "Microsoft Edge WebView2 Runtime の情報を取得できませんでした。レジストリの読み取り権限を確認してください。\nCannot read WebView2 Runtime information. Please check registry access."
        }
    };
    let message: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
