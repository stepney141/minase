use std::num::{NonZeroU32, NonZeroU64};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use minase_core::{Game, Rules, notation::usi};
use sha2::{Digest, Sha256};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::bundle::{
    BundleArch, BundleError, BundlePlatform, BundledPaths, EngineManifest, EvalFileName,
    STANDARD_NET_FILENAME, compute_and_verify_sha256, resolve_bundled_paths,
};
use crate::cli::SelfTestOptions;
use crate::clock::GoLimits;
use crate::cpu::CpuSelectionError;
use crate::engine_host::{EngineHostError, ManagedEngineSession, ReclaimKind};
use crate::kifu::{MateCheck, MateGoal};
use crate::persistence::{
    self, DesktopSettings, EngineHashMib, EngineThreads, Language, MultiPvCount, PersistenceError,
    SettingsLoadOutcome,
};
use crate::runtime::RuntimeError;
use crate::usi::{MateCheckmateOutcome, SearchRequest, UsiEvent, UsiPositionSpec};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WebViewSelfTestSummary {
    pub lang: String,
    pub piece_count: usize,
    pub decoded_piece_images: usize,
    pub moved_piece_count: usize,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub non_transparent_pixels: usize,
    pub js_errors: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SelfTestReport {
    pub schema_version: u32,
    pub language: String,
    pub selected_engine_binary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_supports_x86_64_v3: Option<bool>,
    pub eval_file_name: String,
    pub network_sha256: String,
    pub settings_roundtrip_ok: bool,
    pub depth1_bestmove: String,
    pub mate_solved_line: Vec<String>,
    pub post_mate_recovery_bestmove: String,
    pub protocol_errors: usize,
    pub reclaim_kind: String,
    pub windows_console_absent: Option<bool>,
    pub webview: Option<WebViewSelfTestSummary>,
}

#[derive(Debug, Error)]
pub enum SelfTestError {
    #[error("bundle error: {0}")]
    Bundle(#[from] BundleError),
    #[error("CPU selection error: {0}")]
    Cpu(#[from] CpuSelectionError),
    #[error("engine host error: {0}")]
    Engine(#[from] EngineHostError),
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("runtime error: {0}")]
    Runtime(#[from] RuntimeError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("self-test failed: {0}")]
    Failed(String),
}

const IO_TIMEOUT: Duration = Duration::from_secs(30);

pub struct SelfTestEnvironment {
    scratch: tempfile::TempDir,
    pub paths: BundledPaths,
    pub manifest: EngineManifest,
    pub settings_path: PathBuf,
}

impl SelfTestEnvironment {
    pub fn prepare(
        options: &SelfTestOptions,
        executable_path: &Path,
    ) -> Result<Self, SelfTestError> {
        #[cfg(target_os = "windows")]
        let platform = BundlePlatform::Windows;
        #[cfg(target_os = "macos")]
        let platform = BundlePlatform::MacOs;
        #[cfg(target_os = "linux")]
        let platform = BundlePlatform::Linux;
        #[cfg(target_arch = "x86_64")]
        let arch = BundleArch::X86_64(crate::cpu::select_x86_64_engine_variant(
            crate::cpu::detect_host_x86_features(),
            options.variant,
        )?);
        #[cfg(target_arch = "aarch64")]
        let arch = {
            if options.variant.is_some() {
                return Err(CpuSelectionError::RequestedVariantUnsupported.into());
            }
            BundleArch::Aarch64
        };
        let mut paths =
            resolve_bundled_paths(platform, arch, executable_path, STANDARD_NET_FILENAME)?;
        if !paths.engine_binary.is_file() {
            return Err(BundleError::MissingEngineBinary(paths.engine_binary).into());
        }
        let scratch = tempfile::tempdir()?;
        let mut manifest = EngineManifest::standard();
        if let Some(test_net) = &options.test_net {
            paths.resource_dir = scratch.path().join("Self  Test   Resources");
            std::fs::create_dir(&paths.resource_dir)?;
            paths.eval_file_name = EvalFileName::try_from("test-net.bin")?;
            std::fs::copy(test_net, paths.eval_file_path())?;
            let mut digest = Sha256::new();
            std::io::copy(
                &mut std::fs::File::open(paths.eval_file_path())?,
                &mut digest,
            )?;
            manifest.expected_net_sha256 = format!("{:x}", digest.finalize());
        }
        compute_and_verify_sha256(&paths.eval_file_path(), &manifest.expected_net_sha256)?;
        let settings_path = scratch.path().join("app-data/settings.json");
        let mut settings = DesktopSettings::default_for_cores(None);
        settings.language = options.language;
        persistence::save_settings(&settings_path, &settings)?;
        if persistence::load_or_init_settings(&settings_path, None)?
            != SettingsLoadOutcome::Loaded(settings)
        {
            return Err(SelfTestError::Failed("settings round-trip mismatch".into()));
        }
        Ok(Self {
            scratch,
            paths,
            manifest,
            settings_path,
        })
    }

    pub fn scratch_path(&self) -> &Path {
        self.scratch.path()
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "Bound each self-test engine search by a monotonic deadline"
)]
fn search_until(
    session: &mut ManagedEngineSession,
    cancelled: &AtomicBool,
) -> Result<UsiEvent, SelfTestError> {
    let start = Instant::now();
    loop {
        let remaining = IO_TIMEOUT
            .checked_sub(start.elapsed())
            .ok_or(EngineHostError::Timeout)?;
        match session.next_event(remaining, cancelled)? {
            UsiEvent::SearchInfo { .. } => {}
            event => return Ok(event),
        }
    }
}

fn depth_one(
    session: &mut ManagedEngineSession,
    rules: Rules,
    cancelled: &AtomicBool,
) -> Result<String, SelfTestError> {
    session.request_search(SearchRequest::GameMove {
        rules,
        position: UsiPositionSpec::startpos(vec![]),
        limits: GoLimits::Depth {
            depth: NonZeroU32::MIN,
        },
        multipv: MultiPvCount::MIN,
    })?;
    let event = search_until(session, cancelled)?;
    let UsiEvent::GameBestMove { bestmove, .. } = event else {
        return Err(SelfTestError::Failed(format!(
            "unexpected depth-1 event: {event:?}"
        )));
    };
    let game = Game::new(rules);
    let mv = usi::parse(game.position(), &bestmove)
        .map_err(|error| SelfTestError::Failed(format!("invalid bestmove {bestmove}: {error}")))?;
    if !game.legal_moves().contains(&mv) {
        return Err(SelfTestError::Failed(format!(
            "illegal bestmove: {bestmove}"
        )));
    }
    Ok(bestmove)
}

pub fn run_backend_self_test(
    options: &SelfTestOptions,
    executable_path: &Path,
) -> Result<SelfTestReport, SelfTestError> {
    let environment = SelfTestEnvironment::prepare(options, executable_path)?;
    run_backend_self_test_in(&environment, options, executable_path)
}

pub fn run_backend_self_test_in(
    environment: &SelfTestEnvironment,
    options: &SelfTestOptions,
    _executable_path: &Path,
) -> Result<SelfTestReport, SelfTestError> {
    let paths = &environment.paths;
    let manifest = &environment.manifest;
    let cancelled = AtomicBool::new(false);
    let (mut session, _) = ManagedEngineSession::spawn_and_prepare(
        paths,
        manifest.clone(),
        EngineThreads::MIN,
        EngineHashMib::MIN,
        Rules::JCSA,
        IO_TIMEOUT,
        &cancelled,
    )?;
    #[cfg(windows)]
    let windows_console_absent = {
        use crate::engine_host::classify_console_probe_code;
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        if session.child_has_visible_window()? {
            return Err(SelfTestError::Failed(
                "engine child has a visible window".into(),
            ));
        }
        let status = Command::new(_executable_path)
            .args(["--probe-child-console", &session.child_pid()?.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .status()?;
        if !status
            .code()
            .is_some_and(|code| classify_console_probe_code(code).is_hwnd_absent())
        {
            return Err(SelfTestError::Failed(format!(
                "engine console probe failed: {status}"
            )));
        }
        Some(true)
    };
    #[cfg(not(windows))]
    let windows_console_absent = None;
    let depth1_bestmove = depth_one(&mut session, Rules::JCSA, &cancelled)?;
    session.request_search(SearchRequest::Mate {
        rules: Rules::LISHOGI,
        position: UsiPositionSpec::sfen("12/12/12/5k6/12/12/5+R6/12/12/12/12/12 b - 1 -", vec![]),
        goal: MateGoal::Examine,
        check: MateCheck::AllRoyals,
        cook_extra_plies: 0,
        limit_ms: NonZeroU64::new(5_000),
    })?;
    let event = search_until(&mut session, &cancelled)?;
    let UsiEvent::MateFinished { summary, .. } = event else {
        return Err(SelfTestError::Failed(format!(
            "unexpected mate event: {event:?}"
        )));
    };
    let MateCheckmateOutcome::Solved(mate_solved_line) = summary.outcome else {
        return Err(SelfTestError::Failed(format!(
            "mate search failed: {:?}",
            summary.outcome
        )));
    };
    if mate_solved_line != ["7g7d"] {
        return Err(SelfTestError::Failed(format!(
            "wrong mate line: {mate_solved_line:?}"
        )));
    }
    let post_mate_recovery_bestmove = depth_one(&mut session, Rules::LISHOGI, &cancelled)?;
    let receipt = session.reclamation_receipt();
    let kind = session.shutdown()?;
    if kind != ReclaimKind::GracefulExit || receipt.protocol_errors() != 0 {
        return Err(SelfTestError::Failed(format!(
            "shutdown: {kind:?}, protocol errors: {}",
            receipt.protocol_errors()
        )));
    }
    Ok(SelfTestReport {
        schema_version: 1,
        language: match options.language {
            Language::Ja => "ja",
            Language::En => "en",
        }
        .into(),
        selected_engine_binary: paths.engine_binary.to_string_lossy().into_owned(),
        #[cfg(target_arch = "x86_64")]
        host_supports_x86_64_v3: Some(
            crate::cpu::select_x86_64_engine_variant(
                crate::cpu::detect_host_x86_features(),
                Some(crate::cpu::X86EngineVariant::V3),
            )
            .is_ok(),
        ),
        #[cfg(not(target_arch = "x86_64"))]
        host_supports_x86_64_v3: None,
        eval_file_name: paths.eval_file_name.as_str().into(),
        network_sha256: manifest.expected_net_sha256.clone(),
        settings_roundtrip_ok: true,
        depth1_bestmove,
        mate_solved_line,
        post_mate_recovery_bestmove,
        protocol_errors: receipt.protocol_errors(),
        reclaim_kind: "graceful_exit".into(),
        windows_console_absent,
        webview: None,
    })
}

pub fn write_self_test_report(
    report_out: &Path,
    report: &SelfTestReport,
) -> Result<PathBuf, SelfTestError> {
    persistence::atomic_write(
        report_out,
        serde_json::to_string_pretty(report)
            .map_err(PersistenceError::from)?
            .as_bytes(),
    )?;
    Ok(report_out.to_path_buf())
}

pub fn read_self_test_report(report_path: &Path) -> Result<SelfTestReport, SelfTestError> {
    let value = persistence::unique_json(&std::fs::read_to_string(report_path)?)
        .map_err(PersistenceError::from)?;
    let report: SelfTestReport = serde_json::from_value(value).map_err(PersistenceError::from)?;
    if report.schema_version != 1 {
        return Err(PersistenceError::SchemaVersion(report.schema_version).into());
    }
    Ok(report)
}

pub fn webview_probe(language: &str) -> String {
    // Installed at document initialization so failures during module loading are captured.
    // The move goes through the real backend and the app's subscribed state renderer.
    let script = r#";(() => {
    const expectedLang = '__LANG__';
    const js_errors = [];
    window.addEventListener('error', event => js_errors.push(String(event.message || event.error || 'resource error')), true);
    window.addEventListener('unhandledrejection', event => js_errors.push(String(event.reason)));
    const invoke = (command, args) => window.__TAURI_INTERNALS__.invoke(command, args);
    const pieces = () => Array.from(document.querySelectorAll('sg-pieces > piece'));
    const pause = () => new Promise(resolve => setTimeout(resolve, 50));
    async function waitFor(predicate) {
        while (!predicate()) {
            const alert = document.querySelector('[role=alert]');
            if (js_errors.length || (alert && alert.textContent.trim())) {
                throw new Error(js_errors.join('; ') || alert.textContent);
            }
            await pause();
        }
    }
    async function probe() {
        let summary = { lang: document.documentElement.lang, piece_count: 0, decoded_piece_images: 0, moved_piece_count: 0,
            canvas_width: 0, canvas_height: 0, non_transparent_pixels: 0, js_errors };
        try {
            await waitFor(() => document.querySelector('[data-desktop-ready="true"]')
                && document.documentElement.lang === expectedLang && pieces().length === 92
                && document.querySelector('[data-mode-tab="free_play"]'));
            const urls = new Set();
            for (const piece of pieces()) {
                const { width, height } = piece.getBoundingClientRect();
                if (!(width > 0 && height > 0)) throw new Error('Piece has an empty rectangle');
                const background = getComputedStyle(piece).backgroundImage;
                const match = background.match(/^url\((?:"([^"]+)"|'([^']+)'|([^)"']+))\)$/);
                if (!match) throw new Error('Missing piece SVG: ' + background);
                urls.add(match[1] ?? match[2] ?? match[3].trim());
            }
            if (urls.size < 42) throw new Error('Expected at least 42 unique piece SVGs, got ' + urls.size);
            await Promise.all(Array.from(urls, url => new Promise((resolve, reject) => {
                const image = new Image();
                image.onload = () => {
                    if (image.naturalWidth > 0 && image.naturalHeight > 0) resolve();
                    else reject(new Error('Empty piece image: ' + url));
                };
                image.onerror = () => reject(new Error('Failed to decode piece image: ' + url));
                image.src = url;
            })));
            summary.decoded_piece_images = urls.size;
            const tab = document.querySelector('[data-mode-tab="free_play"]');
            tab.click();
            await waitFor(() => tab.getAttribute('aria-pressed') === 'true');
            const before = new Set(pieces().map(piece => piece.style.transform));
            if (before.size !== 92 || !pieces().some(piece => piece.sgKey === '7i')) {
                throw new Error('Invalid initial board layout');
            }
            const transition = await invoke('desktop_play_move', { usiMove: '7i7h' });
            await invoke('plugin:event|emit', { event: 'desktop://state', payload: transition });
            await waitFor(() => pieces().length === 92 && pieces().some(piece => piece.sgKey === '7h')
                && !pieces().some(piece => piece.sgKey === '7i' || piece.classList.contains('anim')));
            const moved_piece_count = pieces().filter(piece => !before.has(piece.style.transform)).length;
            if (moved_piece_count !== 1) throw new Error('Expected exactly one piece to move');
            await waitFor(() => {
                const canvas = document.querySelector('.eval-card canvas');
                if (!canvas || !canvas.width || !canvas.height) return false;
                const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
                let pixels = 0;
                for (let i = 3; i < data.length; i += 4) if (data[i] !== 0) pixels++;
                if (!pixels) return false;
                summary = { lang: document.documentElement.lang, piece_count: pieces().length,
                    decoded_piece_images: summary.decoded_piece_images, moved_piece_count,
                    canvas_width: canvas.width, canvas_height: canvas.height,
                    non_transparent_pixels: pixels, js_errors };
                return true;
            });
        } catch (error) {
            js_errors.push(String(error));
        }
        await invoke('desktop_complete_self_test', { summary });
    }
    window.addEventListener('DOMContentLoaded', () => { void probe(); }, { once: true });
})();
"#;
    script.replace("__LANG__", language)
}
