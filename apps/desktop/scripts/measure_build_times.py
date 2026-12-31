#!/usr/bin/env python3
"""Measure desktop build times on whitebase with dependencies already fetched.

Run with the memory limit: compute python3 measure_build_times.py --out build-times.json
"""

import argparse
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

for stream in (sys.stdout, sys.stderr):
    if hasattr(stream, "reconfigure"):
        stream.reconfigure(encoding="utf-8", errors="replace")

ROOT = Path(__file__).resolve().parents[3]
DESKTOP = ROOT / "apps/desktop"
TAURI = DESKTOP / "src-tauri"
BINARIES = TAURI / "binaries"
NET = TAURI / "resources/test-layer-stack.bin"
RUST_TARGET = "x86_64-unknown-linux-gnu"
MODES = {
    "B": "mode-sidecar",
    "A-native": "mode-embedded-native,alloc-mimalloc",
    "A-minimal": "mode-embedded-minimal,alloc-mimalloc",
}


def check_environment(environ):
    if "CARGO_ENCODED_RUSTFLAGS" in environ:
        raise RuntimeError("CARGO_ENCODED_RUSTFLAGS must not be set")


def cargo_environment(base_env, target_dir, cpu):
    return {**base_env, "CARGO_TARGET_DIR": str(target_dir),
            "RUSTFLAGS": f"-C target-cpu={cpu} -C llvm-args=-inline-threshold=1000"}


def timed_command(args, *, cwd, env):
    print(f"+ {args} (cwd={cwd})", flush=True)
    start = time.perf_counter()
    subprocess.run(args, cwd=cwd, env=env, check=True)
    return time.perf_counter() - start


def frontend_build(env):
    return timed_command(["npm", "run", "build"], cwd=DESKTOP, env=env)


def build_engine(variant, base_env):
    with tempfile.TemporaryDirectory(prefix=f"minase-build-{variant}-") as directory:
        target_dir = Path(directory)
        env = cargo_environment(base_env, target_dir, f"x86-64-{variant}")
        start = time.perf_counter()
        timed_command(["cargo", "build", "--locked", "--release", "-p", "minase",
                       "--bin", "minase", "--target", RUST_TARGET], cwd=ROOT, env=env)
        binary = target_dir / RUST_TARGET / "release/minase"
        shutil.copy2(binary, BINARIES / f"minase-{variant}-{RUST_TARGET}")
        return time.perf_counter() - start


def gui_environment(base_env, target_dir, mode):
    env = cargo_environment(base_env, target_dir, "x86-64")
    config = "tauri.sidecar-x86_64.conf.json" if mode == "B" else "tauri.embedded.conf.json"
    env["TAURI_CONFIG"] = (TAURI / config).read_text(encoding="utf-8")
    return env


def gui_build(mode, profile, env):
    features = MODES[mode]
    args = ["cargo", "build", "--locked", "--target", RUST_TARGET, "--no-default-features"]
    if profile == "release":
        features += ",tauri/custom-protocol"
        args.append("--release")
    elif profile != "dev":
        raise ValueError(f"unknown profile: {profile}")
    return timed_command([*args, "--features", features], cwd=TAURI, env=env)


@contextmanager
def temporary_marker(path, round_number, mode):
    original = path.read_bytes()
    markers = {".rs": b'BUILD_PROBE_MARKER: &str = "baseline"',
               ".ts": b'BUILD_PROBE_MARKER = "baseline"'}
    marker = markers[path.suffix]
    if original.count(marker) != 1:
        raise RuntimeError(f"expected exactly one baseline BUILD_PROBE_MARKER in {path}")
    replacement = marker.replace(b'"baseline"', f'"probe-{round_number}-{mode}"'.encode("utf-8"))
    try:
        path.write_bytes(original.replace(marker, replacement))
        yield
    finally:
        path.write_bytes(original)


def dist_digests(directory):
    digests = {}
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            with path.open("rb") as file:
                digests[str(path.relative_to(directory))] = hashlib.file_digest(file, "sha256").hexdigest()
    if not digests:
        raise RuntimeError(f"no frontend build artifacts in {directory}")
    return digests


def verify_frontend_changed(before, after):
    if sorted(before.values()) == sorted(after.values()):
        raise RuntimeError("frontend build artifact hashes did not change")


def measure_round(round_number, mode, base_env):
    with tempfile.TemporaryDirectory(prefix=f"minase-build-{round_number}-{mode}-") as directory:
        env = gui_environment(base_env, Path(directory), mode)

        # (a) Clean release build, including the frontend and both sidecars for B.
        clean = {"frontend_sec": frontend_build(base_env)}
        if mode == "B":
            for variant in ("v2", "v3"):
                clean[f"engine_{variant}_sec"] = build_engine(variant, base_env)
        clean["rust_sec"] = gui_build(mode, "release", env)
        clean["total_sec"] = sum(clean.values())
        result = {"a_clean_release": clean}
        if mode == "B":
            # (b) The release build above started with the engines already placed.
            with tempfile.TemporaryDirectory(prefix="minase-build-default-inline-") as default_dir:
                default_env = gui_environment(base_env, Path(default_dir), mode)
                default_env["RUSTFLAGS"] = "-C target-cpu=x86-64"
                result["b_gui_clean_release"] = {
                    "rust_sec": clean["rust_sec"],
                    "rust_default_inline_sec": gui_build(mode, "release", default_env),
                }

        # (c) Both profiles use warmed artifacts in the same configuration.
        gui_build(mode, "dev", env)
        with temporary_marker(TAURI / "src/lib.rs", round_number, mode):
            result["c_rust_rebuild"] = {
                "dev_sec": gui_build(mode, "dev", env),
                "release_sec": gui_build(mode, "release", env),
            }

        # Refresh release artifacts after restoring the Rust source, outside (d).
        gui_build(mode, "release", env)
        before = dist_digests(DESKTOP / "dist")
        with temporary_marker(DESKTOP / "src/ui-probe.ts", round_number, mode):
            frontend_sec = frontend_build(base_env)
            verify_frontend_changed(before, dist_digests(DESKTOP / "dist"))
            rust_sec = gui_build(mode, "release", env)
            result["d_frontend_rebuild"] = {
                "frontend_sec": frontend_sec,
                "rust_sec": rust_sec,
                "total_sec": frontend_sec + rust_sec,
            }
        return result


def summarize(runs):
    summary = {}
    for section, metrics in runs[0].items():
        summary[section] = {}
        for metric in metrics:
            values = [run[section][metric] for run in runs]
            summary[section][metric] = {
                "rounds": values,
                "median": statistics.median(values),
                "spread": max(values) - min(values),
            }
    return summary


def measure(rounds, base_env):
    check_environment(base_env)
    if (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        raise RuntimeError(f"measurement requires {RUST_TARGET}")
    if rounds < 1:
        raise ValueError("rounds must be positive")

    BINARIES.mkdir(exist_ok=True)
    NET.parent.mkdir(exist_ok=True)
    shutil.copy2(ROOT / "crates/minase/nets/test-layer-stack.bin", NET)
    runs = {mode: [] for mode in MODES}
    try:
        frontend_build(base_env)
        for round_number in range(1, rounds + 1):
            modes = list(MODES)
            offset = (round_number - 1) % len(modes)
            for mode in modes[offset:] + modes[:offset]:
                runs[mode].append(measure_round(round_number, mode, base_env))
    finally:
        # Source restoration precedes this build, including on measurement failure.
        frontend_build(base_env)
    return {mode: summarize(mode_runs) for mode, mode_runs in runs.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    summary = measure(args.rounds, os.environ.copy())
    output = {"rust_target": RUST_TARGET, "rounds": args.rounds, "modes": summary}
    args.out.write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")
    print(f"{'configuration':12} {'measurement':26} {'metric':18} {'median s':>12} {'spread s':>12}")
    for mode, sections in summary.items():
        for section, metrics in sections.items():
            for metric, values in metrics.items():
                print(f"{mode:12} {section:26} {metric:18} "
                      f"{values['median']:12.3f} {values['spread']:12.3f}")


if __name__ == "__main__":
    main()
