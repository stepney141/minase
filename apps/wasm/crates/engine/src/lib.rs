#![cfg(target_arch = "wasm32")]
#![expect(
    deprecated,
    reason = "The browser engine intentionally requires experimental JSPI."
)]

use std::{fmt, time::Duration};

use minase::protocol::usi::local::{
    DriveStatus, LocalEvaluation, LocalHost, LocalSessionConfig, LocalUsiSession, ReceivedLine,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    type InboxLine;

    #[wasm_bindgen(method, getter)]
    fn line(this: &InboxLine) -> String;
    #[wasm_bindgen(method, getter, js_name = receivedMs)]
    fn received_ms(this: &InboxLine) -> f64;

    #[wasm_bindgen(js_namespace = ["globalThis", "minaseEngineHost"])]
    fn take_line() -> Option<InboxLine>;
    #[wasm_bindgen(js_namespace = ["globalThis", "minaseEngineHost"])]
    fn emit_line(line: &str);
    #[wasm_bindgen(js_namespace = ["globalThis", "minaseEngineHost"])]
    fn now_ms() -> f64;
    #[wasm_bindgen(js_namespace = ["globalThis", "minaseEngineHost"], suspending)]
    fn yield_to_host(ply: u32);
}

struct BrowserHost;

impl LocalHost for BrowserHost {
    fn take_line(&self) -> Option<ReceivedLine> {
        take_line().map(|input| ReceivedLine {
            line: input.line(),
            received_ms: input.received_ms(),
        })
    }

    fn emit_line(&self, line: &str) {
        emit_line(line);
    }

    fn now_ms(&self) -> f64 {
        now_ms()
    }

    fn yield_to_host(&self, ply: u32) {
        yield_to_host(ply);
    }
}

#[derive(Debug)]
enum InputError {
    InvalidSha256,
    InvalidUnsignedInteger(&'static str),
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSha256 => f.write_str("expected SHA-256 must contain 64 hex digits"),
            Self::InvalidUnsignedInteger(field) => {
                write!(f, "{field} must be a 32-bit unsigned integer")
            }
        }
    }
}

impl std::error::Error for InputError {}

fn parse_sha256(hex: &str) -> Result<[u8; 32], InputError> {
    let digits = hex.as_bytes();
    let mut digest = [0; 32];
    if digits.len() != 2 * digest.len() {
        return Err(InputError::InvalidSha256);
    }
    let (pairs, _) = digits.as_chunks::<2>();
    for (byte, &[high, low]) in digest.iter_mut().zip(pairs) {
        let high = char::from(high)
            .to_digit(16)
            .ok_or(InputError::InvalidSha256)?;
        let low = char::from(low)
            .to_digit(16)
            .ok_or(InputError::InvalidSha256)?;
        *byte = (high << 4 | low) as u8;
    }
    Ok(digest)
}

// wasm-bindgen would coerce a JS number passed directly as u32, truncating or wrapping it.
fn unsigned_integer(value: f64, field: &'static str) -> Result<u32, InputError> {
    if (0.0..=f64::from(u32::MAX)).contains(&value) && value.fract() == 0.0 {
        Ok(value as u32)
    } else {
        Err(InputError::InvalidUnsignedInteger(field))
    }
}

#[wasm_bindgen]
pub struct Engine(LocalUsiSession);

#[wasm_bindgen]
pub fn initialize_nnue(
    bytes: &[u8],
    expected_sha256: &str,
    hash_default_mib: f64,
    hash_max_mib: f64,
    poll_interval_ms: f64,
    byoyomi_margin_ms: f64,
) -> Result<Engine, JsError> {
    initialize(
        LocalEvaluation::Nnue {
            bytes,
            expected_sha256: parse_sha256(expected_sha256)?,
        },
        hash_default_mib,
        hash_max_mib,
        poll_interval_ms,
        byoyomi_margin_ms,
    )
}

#[wasm_bindgen]
pub fn initialize_pst_fm(
    hash_default_mib: f64,
    hash_max_mib: f64,
    poll_interval_ms: f64,
    byoyomi_margin_ms: f64,
) -> Result<Engine, JsError> {
    initialize(
        LocalEvaluation::EmbeddedPstFm,
        hash_default_mib,
        hash_max_mib,
        poll_interval_ms,
        byoyomi_margin_ms,
    )
}

fn initialize(
    evaluation: LocalEvaluation<'_>,
    hash_default_mib: f64,
    hash_max_mib: f64,
    poll_interval_ms: f64,
    byoyomi_margin_ms: f64,
) -> Result<Engine, JsError> {
    let config = LocalSessionConfig {
        evaluation,
        hash_default_mib: unsigned_integer(hash_default_mib, "default USI_Hash")? as usize,
        hash_max_mib: unsigned_integer(hash_max_mib, "maximum USI_Hash")? as usize,
        poll_interval: Duration::from_millis(u64::from(unsigned_integer(
            poll_interval_ms,
            "poll interval (ms)",
        )?)),
        byoyomi_margin_ms: u64::from(unsigned_integer(byoyomi_margin_ms, "ByoyomiMargin")?),
    };
    Ok(Engine(LocalUsiSession::new(config)?))
}

#[wasm_bindgen(jspi)]
pub fn drive(engine: &mut Engine) -> Result<bool, JsError> {
    Ok(engine.0.drive(&BrowserHost)? == DriveStatus::Quit)
}

#[wasm_bindgen]
pub fn linear_memory_bytes() -> f64 {
    core::arch::wasm32::memory_size::<0>() as f64 * 65_536.0
}
