use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebView2Version([u32; 4]);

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
    let parts: Vec<_> = raw.split('.').collect();
    if parts.len() != 4 {
        return Err(WebView2Error::InvalidVersion(raw.to_owned()));
    }
    let mut version = [0; 4];
    for (part, number) in parts.iter().zip(&mut version) {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(WebView2Error::InvalidVersion(raw.to_owned()));
        }
        *number = part
            .parse()
            .map_err(|_| WebView2Error::InvalidVersion(raw.to_owned()))?;
    }
    if version == [0; 4] {
        return Err(WebView2Error::Zero);
    }
    Ok(WebView2Version(version))
}

pub fn select_webview2_version(
    candidates: &[Option<&str>],
) -> Result<WebView2Version, WebView2Error> {
    let mut failure = WebView2Error::Missing;
    for candidate in candidates {
        match parse_webview2_version(*candidate) {
            Ok(version) => return Ok(version),
            Err(error @ WebView2Error::InvalidVersion(_)) => failure = error,
            Err(WebView2Error::Missing | WebView2Error::Empty | WebView2Error::Zero) => {}
            Err(error) => return Err(error),
        }
    }
    Err(failure)
}

#[cfg(windows)]
pub fn detect_webview2() -> Result<WebView2Version, WebView2Error> {
    use std::io::ErrorKind;
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
    };
    const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let mut versions = Vec::new();
    let mut registry_error = None;
    for (hive, root) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE"),
        (HKEY_CURRENT_USER, r"SOFTWARE"),
    ] {
        let key = match RegKey::predef(hive)
            .open_subkey_with_flags(format!(r"{root}\{CLIENT}"), KEY_READ | KEY_WOW64_64KEY)
        {
            Ok(key) => key,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                registry_error = Some(error);
                continue;
            }
        };
        match key.get_value::<String, _>("pv") {
            Ok(version) => versions.push(version),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => registry_error = Some(error),
        }
    }
    let selected = select_webview2_version(
        &versions
            .iter()
            .map(|version| Some(version.as_str()))
            .collect::<Vec<_>>(),
    );
    match (selected, registry_error) {
        (Err(_), Some(error)) => Err(WebView2Error::Registry(error)),
        (result, _) => result,
    }
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "MessageBoxW receives live NUL-terminated UTF-16 strings"
)]
pub fn show_install_message() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<u16> = "Microsoft Edge WebView2 Runtime をインストールしてください。\nInstall Microsoft Edge WebView2 Runtime: https://developer.microsoft.com/microsoft-edge/webview2/"
        .encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "Minase".encode_utf16().chain([0]).collect();
    // SAFETY: Both pointers reference NUL-terminated strings throughout the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_first_valid_installation() {
        let valid = Some("134.0.3124.51");
        assert_eq!(
            select_webview2_version(&[Some("0.0.0.0"), valid]).unwrap(),
            WebView2Version([134, 0, 3124, 51])
        );
        assert_eq!(
            select_webview2_version(&[None, Some(""), Some("1.2"), valid, Some("2.0.0.0")])
                .unwrap(),
            WebView2Version([134, 0, 3124, 51])
        );
        assert!(matches!(
            select_webview2_version(&[None, Some(""), Some("0.0.0.0")]),
            Err(WebView2Error::Missing)
        ));
    }

    #[test]
    fn invalid_installation_is_distinguished_from_missing() {
        assert!(matches!(
            select_webview2_version(&[Some("1.2"), None, Some("0.0.0.0"), Some("")]),
            Err(WebView2Error::InvalidVersion(raw)) if raw == "1.2"
        ));
    }

    #[test]
    fn version_validation() {
        assert_eq!(
            parse_webview2_version(Some("134.0.3124.51")).unwrap(),
            WebView2Version([134, 0, 3124, 51])
        );
        for (input, error) in [
            (None, WebView2Error::Missing),
            (Some(""), WebView2Error::Empty),
            (Some("0.0.0.0"), WebView2Error::Zero),
            (Some("1.0.0"), WebView2Error::InvalidVersion("1.0.0".into())),
            (
                Some("1.0.0.1.2"),
                WebView2Error::InvalidVersion("1.0.0.1.2".into()),
            ),
            (
                Some("1..0.0"),
                WebView2Error::InvalidVersion("1..0.0".into()),
            ),
            (
                Some("1.x.0.0"),
                WebView2Error::InvalidVersion("1.x.0.0".into()),
            ),
            (
                Some("1.+1.0.0"),
                WebView2Error::InvalidVersion("1.+1.0.0".into()),
            ),
            (
                Some("4294967296.0.0.0"),
                WebView2Error::InvalidVersion("4294967296.0.0.0".into()),
            ),
        ] {
            let actual = parse_webview2_version(input).unwrap_err();
            assert_eq!(
                std::mem::discriminant(&actual),
                std::mem::discriminant(&error)
            );
        }
    }
}
