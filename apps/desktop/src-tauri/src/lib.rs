#[cfg(any(
    all(feature = "mode-sidecar", feature = "mode-embedded-native"),
    all(feature = "mode-sidecar", feature = "mode-embedded-minimal"),
    all(feature = "mode-embedded-native", feature = "mode-embedded-minimal"),
    not(any(
        feature = "mode-sidecar",
        feature = "mode-embedded-native",
        feature = "mode-embedded-minimal"
    ))
))]
compile_error!(
    "enable exactly one engine mode: mode-sidecar, mode-embedded-native, or mode-embedded-minimal"
);

pub mod cli;
pub mod cpu;
pub mod engine_host;
pub mod kifu;
pub mod persistence;
pub mod webview2;

pub const BUILD_PROBE_MARKER: &str = "baseline";
