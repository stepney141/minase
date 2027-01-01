use std::path::{Path, PathBuf};
use std::process::Command;

use minase_desktop::bundle::{BundleError, STANDARD_NET_FILENAME};
use minase_desktop::cli::{LaunchMode, SelfTestOptions, parse_arguments};
use minase_desktop::cpu::X86EngineVariant;
use minase_desktop::persistence::Language;
use minase_desktop::selftest::{
    SelfTestError, WebViewSelfTestSummary, read_self_test_report, run_backend_self_test,
    webview_probe, write_self_test_report,
};

const TEST_NET_SHA256: &str = "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3";

fn required_engine_binary() -> PathBuf {
    let raw = std::env::var_os("MINASE_DESKTOP_TEST_ENGINE").unwrap_or_else(|| {
        panic!("MINASE_DESKTOP_TEST_ENGINE must point to a built minase executable")
    });
    let path = PathBuf::from(raw);
    assert!(path.is_absolute() && path.is_file());
    path
}

fn repo_test_network() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/minase/nets/test-layer-stack.bin")
        .canonicalize()
        .expect("canonicalize test-layer-stack.bin")
}

fn stage_platform_bundle(base: &Path, engine_src: &Path) -> (PathBuf, PathBuf) {
    let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
    let sidecars: &[&str] = if cfg!(target_arch = "x86_64") {
        &["minase-v2", "minase-v3"]
    } else {
        &["minase"]
    };

    let (exe_path, sidecar_dir, resource_dir) = if cfg!(target_os = "windows") {
        (
            base.join("minase-desktop.exe"),
            base.to_path_buf(),
            base.join("resources"),
        )
    } else if cfg!(target_os = "macos") {
        let contents = base.join("Minase.app/Contents");
        (
            contents.join("MacOS/minase-desktop"),
            contents.join("MacOS"),
            contents.join("Resources/resources"),
        )
    } else {
        (
            base.join("bin/minase-desktop"),
            base.join("bin"),
            base.join("lib/Minase/resources"),
        )
    };

    std::fs::create_dir_all(&sidecar_dir).expect("create sidecar dir");
    std::fs::create_dir_all(&resource_dir).expect("create resource dir");
    let current_test_exe = std::env::current_exe().expect("current test exe");
    // Copy a real executable so Windows console probe subcommand invocations have a runnable binary path when needed.
    std::fs::copy(current_test_exe, &exe_path).expect("copy stub gui executable");
    for name in sidecars {
        let dst = sidecar_dir.join(format!("{name}{exe_suffix}"));
        std::fs::copy(engine_src, &dst).expect("copy sidecar engine");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755))
                .expect("chmod 0755 sidecar");
        }
    }
    (exe_path, resource_dir)
}

#[test]
fn cli_supports_isolated_probe_child_console_mode_and_rejects_mixed_or_invalid_pid() {
    assert_eq!(
        parse_arguments(["--probe-child-console", "4242"]),
        Ok(LaunchMode::ProbeChildConsole(4242))
    );
    assert!(parse_arguments(["--probe-child-console", "0"]).is_err());
    assert!(parse_arguments(["--probe-child-console", "not-a-pid"]).is_err());
    assert!(
        parse_arguments([
            "--probe-child-console",
            "4242",
            "--self-test",
            "--lang",
            "ja",
            "--report-out",
            "out.json"
        ])
        .is_err()
    );
}

#[test]
fn webview_probe_survives_semicolonless_tauri_init_concatenation_and_verifies_42_unique_piece_svgs()
{
    let probe = webview_probe("ja");
    let harness = r#"
const probeSource = process.env.MINASE_PROBE_SOURCE;
const mode = process.env.MINASE_PROBE_TEST_MODE;
const listeners = new Map();
const docListeners = new Map();
const piecesList = [];
for (let i = 0; i < 92; i++) {
  const typeIdx = i < 46 ? (i % 21) : 21 + ((i - 46) % 21);
  const key = i === 0 ? "7i" : `sq-${i}`;
  piecesList.push({
    sgKey: key,
    style: { transform: `translate(${i * 10}px, 0px)` },
    classList: { contains: () => false },
    getBoundingClientRect: () => ({ width: 48, height: 48 }),
    _bg: mode === "missing_svg" && i === 10 ? "none" : `url("http://tauri.localhost/assets/piece_${typeIdx}.svg")`,
  });
}
const tab = {
  _pressed: "false",
  getAttribute(name) { return name === "aria-pressed" ? this._pressed : null; },
  click() { this._pressed = "true"; },
};
const canvas = {
  width: 300,
  height: 150,
  getContext() {
    return {
      getImageData() {
        return { data: new Uint8ClampedArray([10, 20, 30, 255, 0, 0, 0, 0]) };
      },
    };
  },
};
let completedSummary = null;
globalThis.window = {
  addEventListener(type, fn) {
    if (!listeners.has(type)) listeners.set(type, []);
    listeners.get(type).push(fn);
  },
  __TAURI_INTERNALS__: {
    async invoke(cmd, args) {
      if (cmd === "desktop_play_move") {
        piecesList[0].sgKey = "7h";
        piecesList[0].style.transform = "translate(0px, -48px)";
        return { snapshot: {}, sound: "move" };
      }
      if (cmd === "plugin:event|emit") {
        return null;
      }
      if (cmd === "desktop_complete_self_test") {
        completedSummary = args.summary;
        return null;
      }
      throw new Error("unexpected command: " + cmd);
    },
  },
};
globalThis.getComputedStyle = (el) => ({ backgroundImage: el._bg });
globalThis.Image = class {
  set src(url) {
    setTimeout(() => {
      if (mode === "broken_image" && url.includes("piece_5.svg")) {
        this.naturalWidth = 0;
        this.naturalHeight = 0;
        if (this.onerror) this.onerror(new Error("decode failed"));
      } else {
        this.naturalWidth = 64;
        this.naturalHeight = 64;
        if (this.onload) this.onload();
      }
    }, 1);
  }
};
globalThis.document = {
  documentElement: { lang: "ja" },
  querySelectorAll(sel) { return sel === "sg-pieces > piece" ? piecesList : []; },
  querySelector(sel) {
    if (sel === '[data-desktop-ready="true"]') return {};
    if (sel === '[data-mode-tab="free_play"]') return tab;
    if (sel === ".eval-card canvas") return canvas;
    if (sel === "[role=alert]") return { textContent: "" };
    return null;
  },
};

// Concatenate directly onto a semicolon-less IIFE matching Tauri 2.13.1 ipc-protocol.js!
const combined = "(() => { globalThis.__ipc_loaded = true; })()\n" + probeSource;
eval(combined);
for (const fn of listeners.get("DOMContentLoaded") || []) fn();
const deadline = Date.now() + 3000;
(function waitDone() {
  if (completedSummary !== null) {
    process.stdout.write(JSON.stringify(completedSummary));
    process.exit(0);
  }
  if (Date.now() > deadline) {
    process.stderr.write("timed out waiting for desktop_complete_self_test\n");
    process.exit(2);
  }
  setTimeout(waitDone, 10);
})();
"#;

    for (mode, expect_ok) in [
        ("ok", true),
        ("missing_svg", false),
        ("broken_image", false),
    ] {
        let output = Command::new("node")
            .args(["-e", harness])
            .env("MINASE_PROBE_SOURCE", &probe)
            .env("MINASE_PROBE_TEST_MODE", mode)
            .output()
            .expect("run node to test webview_probe");
        assert!(
            output.status.success(),
            "mode={mode} exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let summary: WebViewSelfTestSummary =
            serde_json::from_slice(&output.stdout).expect("parse WebViewSelfTestSummary");
        if expect_ok {
            assert_eq!(summary.js_errors, Vec::<String>::new());
            assert_eq!(summary.lang, "ja");
            assert_eq!(summary.piece_count, 92);
            assert_eq!(summary.decoded_piece_images, 42);
            assert_eq!(summary.moved_piece_count, 1);
            assert_eq!(summary.non_transparent_pixels, 1);
        } else {
            assert!(
                !summary.js_errors.is_empty(),
                "mode={mode} should record a JS error when piece SVGs are missing or broken"
            );
        }
    }
}

#[test]
fn backend_self_test_exercises_spaced_bundle_cpu_variants_settings_depth1_mate_recovery_and_report_output()
 {
    let engine_src = required_engine_binary();
    let test_net = repo_test_network();
    let dir = tempfile::tempdir().expect("tempdir");
    let spaced_bundle = dir.path().join("Extracted  Bundle   Root");
    let (fake_exe, resource_dir) = stage_platform_bundle(&spaced_bundle, &engine_src);

    let variants: Vec<Option<X86EngineVariant>> = if cfg!(target_arch = "x86_64") {
        vec![None, Some(X86EngineVariant::V2)]
    } else {
        vec![None]
    };

    for (idx, (language, expected_lang)) in [(Language::Ja, "ja"), (Language::En, "en")]
        .into_iter()
        .enumerate()
    {
        for (v_idx, variant) in variants.iter().copied().enumerate() {
            let report_path = dir
                .path()
                .join(format!("reports/report-{idx}-{v_idx}.json"));
            let options = SelfTestOptions {
                language,
                report_out: report_path.clone(),
                test_net: Some(test_net.clone()),
                variant,
            };
            // On Windows, run_backend_self_test spawns `executable_path --probe-child-console <pid>`,
            // so exercise backend self-test here on non-Windows and test console probe classification via cli/unit on all OSes
            // (real Windows binary `--self-test` runs in CI `smoke`).
            if !cfg!(windows) {
                let report = run_backend_self_test(&options, &fake_exe)
                    .expect("backend self-test must pass");
                assert_eq!(report.schema_version, 1);
                assert_eq!(report.language, expected_lang);
                assert_eq!(report.network_sha256, TEST_NET_SHA256);
                assert!(report.settings_roundtrip_ok);
                assert!(!report.depth1_bestmove.is_empty());
                assert_ne!(report.depth1_bestmove, "resign");
                assert_eq!(report.mate_solved_line, vec!["7g7d".to_owned()]);
                assert!(!report.post_mate_recovery_bestmove.is_empty());
                assert_ne!(report.post_mate_recovery_bestmove, "resign");
                assert_eq!(report.protocol_errors, 0);
                assert_eq!(report.reclaim_kind, "graceful_exit");
                if let Some(X86EngineVariant::V2) = variant {
                    assert!(
                        report.selected_engine_binary.contains("minase-v2"),
                        "expected minase-v2 when requested: {}",
                        report.selected_engine_binary
                    );
                }

                let written =
                    write_self_test_report(&report_path, &report).expect("write self-test report");
                assert_eq!(written, report_path);
                let roundtrip = read_self_test_report(&report_path).expect("read self-test report");
                assert_eq!(roundtrip, report);
            }
        }
    }

    // Standard-net path (`test_net: None`) must fail fast with EvalFileSha256Mismatch when bundled net bytes do not match STANDARD_NET_SHA256.
    std::fs::write(resource_dir.join(STANDARD_NET_FILENAME), b"corrupted-bytes")
        .expect("write corrupted standard net");
    let bad_std_opts = SelfTestOptions {
        language: Language::Ja,
        report_out: dir.path().join("bad-std.json"),
        test_net: None,
        variant: None,
    };
    assert!(matches!(
        run_backend_self_test(&bad_std_opts, &fake_exe),
        Err(SelfTestError::Bundle(
            BundleError::EvalFileSha256Mismatch { .. }
        ))
    ));

    // Missing sidecar executable must fail fast with MissingEngineBinary.
    let empty_bundle = dir.path().join("Empty  Bundle");
    let (missing_sidecar_exe, empty_res) = stage_platform_bundle(&empty_bundle, &engine_src);
    std::fs::copy(&test_net, empty_res.join(STANDARD_NET_FILENAME)).expect("copy net");
    for entry in std::fs::read_dir(missing_sidecar_exe.parent().expect("parent")).expect("read_dir")
    {
        let p = entry.expect("entry").path();
        if p != missing_sidecar_exe && p.is_file() {
            std::fs::remove_file(p).expect("remove sidecar");
        }
    }
    let missing_engine_opts = SelfTestOptions {
        language: Language::En,
        report_out: dir.path().join("missing-engine.json"),
        test_net: Some(test_net),
        variant: None,
    };
    assert!(matches!(
        run_backend_self_test(&missing_engine_opts, &missing_sidecar_exe),
        Err(SelfTestError::Bundle(BundleError::MissingEngineBinary(_)))
    ));
}
