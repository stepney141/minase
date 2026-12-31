#!/usr/bin/env python3
"""Build and inspect the desktop architecture probe on one native CI runner."""

import argparse
import json
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import zipfile
from dataclasses import replace
from pathlib import Path

for stream in (sys.stdout, sys.stderr):
    if hasattr(stream, "reconfigure"):
        stream.reconfigure(encoding="utf-8", errors="replace")

ROOT = Path(__file__).resolve().parents[3]
DESKTOP = ROOT / "apps/desktop"
TAURI = DESKTOP / "src-tauri"
BINARIES = TAURI / "binaries"
NET = TAURI / "resources/test-layer-stack.bin"
PRODUCT_NET_BYTES = 1_811_602

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts/release"))
import dist

RUNNERS = {
    "windows-x86_64": "windows-latest",
    "windows-aarch64": "windows-11-arm",
    "macos-aarch64": "macos-15",
    "macos-x86_64": "macos-15-intel",
    "linux-x86_64": "ubuntu-24.04",
    "linux-aarch64": "ubuntu-24.04-arm",
}
MODES = {
    "B": "mode-sidecar",
    "A-native": "mode-embedded-native,alloc-mimalloc",
    "A-minimal": "mode-embedded-minimal,alloc-mimalloc",
}
LINUX_ENV = {"WEBKIT_DISABLE_DMABUF_RENDERER": "1", "LIBGL_ALWAYS_SOFTWARE": "1",
             "NO_AT_BRIDGE": "1"}
LINUX_DISPLAY = ["xvfb-run", "-a", "-s", "-screen 0 1280x800x24", "dbus-run-session", "--"]


def kill_process_tree(process):
    if os.name == "nt":
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(process.pid)],
                       check=True, timeout=30)
    else:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass  # The process group has already exited.


def command(args, *, cwd=None, env=None, check=True, timeout=None, quiet=False):
    args = [str(arg) for arg in args]
    print(f"+ {args}", flush=True)
    start = time.perf_counter()
    deadline = None if timeout is None else start + timeout
    process = subprocess.Popen(
        args, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, encoding="utf-8", errors="replace", bufsize=1,
        start_new_session=os.name != "nt",
    )
    lines = []
    errors = []

    def read_output():
        try:
            for line in process.stdout:
                lines.append(line)
                if not quiet:
                    print(line, end="", flush=True)
        except Exception as error:
            errors.append(error)

    def remaining():
        return None if deadline is None else max(0, deadline - time.perf_counter())

    reader = threading.Thread(target=read_output, daemon=True)
    try:
        reader.start()
        process.wait(timeout=remaining())
        reader.join(timeout=remaining())
        if reader.is_alive():
            raise subprocess.TimeoutExpired(args, timeout)
    except BaseException as error:
        try:
            kill_process_tree(process)
        finally:
            process.wait(timeout=30)
            if reader.ident is not None:
                reader.join(timeout=5)
            if reader.is_alive():
                raise RuntimeError(f"output reader did not stop: {args}")
        if isinstance(error, subprocess.TimeoutExpired):
            error.output = "".join(lines)
            if quiet:
                print(error.output, end="", flush=True)
        raise
    finally:
        if not reader.is_alive():
            process.stdout.close()
    if errors:
        raise errors[0]
    output = "".join(lines)
    record = dict(command=args, elapsed_sec=time.perf_counter() - start,
                  returncode=process.returncode, output=output)
    if quiet and process.returncode:
        print(output, end="", flush=True)
    if check and process.returncode:
        raise RuntimeError(f"{args} exited with {process.returncode}:\n{output}")
    return record


def tool_output(*args):
    return command(args, quiet=True)["output"]


def only(paths):
    paths = list(paths)
    if len(paths) != 1:
        raise RuntimeError(f"expected exactly one artifact, found {paths}")
    return paths[0]


def tree_size(path):
    return sum(item.lstat().st_size for item in path.rglob("*")
               if item.is_symlink() or item.is_file())


def sizes(unpacked, archive):
    delta = PRODUCT_NET_BYTES - NET.stat().st_size
    return dict(
        expanded_bytes=tree_size(unpacked),
        compressed_bytes=archive.stat().st_size,
        test_net_bytes=NET.stat().st_size,
        production_net_bytes=PRODUCT_NET_BYTES,
        estimated_production_expanded_bytes=tree_size(unpacked) + delta,
        # The actual compressed production network is not available in CI.
        estimated_production_compressed_bytes_raw_delta=archive.stat().st_size + delta,
    )


def gui_environment(target, target_dir, base_env):
    return {**base_env, **dist.build_env(target, base_env),
            "CARGO_TARGET_DIR": str(target_dir)}


def clear_binaries():
    if BINARIES.is_symlink():
        raise RuntimeError(f"unexpected sidecar directory: {BINARIES}")
    BINARIES.mkdir(exist_ok=True)
    expected = {sidecar_filename(name, target) for name, target in dist.TARGETS.items()}
    paths = list(BINARIES.iterdir())
    for path in paths:
        if (not path.is_file() or path.is_symlink()
                or path.name not in expected):
            raise RuntimeError(f"unexpected sidecar input: {path}")
    for path in paths:
        path.unlink()


def build_sidecars(targets, base_env, record):
    clear_binaries()
    for target_id, target in targets:
        item = record[target_id] = {
            "rust_target": target.rust_target,
            "build_env": dist.build_env(target, base_env),
        }
        with tempfile.TemporaryDirectory(prefix=f"minase-probe-{target_id}-") as directory:
            target_dir = Path(directory).resolve()

            if target.image:
                build_linux_sidecar(target, target_dir, base_env, item)
            else:
                def runner(args, *, cwd=None, env):
                    item["build_sec"] = command(
                        args, cwd=cwd, env={**env, "CARGO_TARGET_DIR": str(target_dir)}
                    )["elapsed_sec"]

                dist.build_binary(target, base_env, runner=runner)
            binary = target_dir / target.rust_target / "release" / target.exe_name
            dist.check_deps(target, binary, runner=tool_output)
            item["dependencies_passed"] = True
            if target.deployment_target:
                dist.sign_macos(binary)
            destination = BINARIES / sidecar_filename(target_id, target)
            shutil.copy2(binary, destination)
            item["bytes"] = destination.stat().st_size
            item["filename"] = destination.name


def build_linux_sidecar(target, target_dir, base_env, item):
    # Keep the release tool's toolchain setup and build command in sync.
    setup, build = dist.MANYLINUX_BUILD_SCRIPT.rstrip("\n").rsplit("\n", 1)
    if not build.startswith("cargo build --locked --release "):
        raise RuntimeError("unexpected manylinux build script")
    env = {**base_env, **dist.build_env(target, base_env)}
    start = time.perf_counter()
    container = target_dir.name
    command([
        "docker", "run", "--rm", "--detach", "--name", container,
        "--user", f"{os.getuid()}:{os.getgid()}",
        "--volume", f"{ROOT}:/work", "--workdir", "/work",
        "--volume", f"{target_dir}:/probe-target",
        "--env", "HOME=/tmp", "--env", "CARGO_TARGET_DIR=/probe-target",
        "--env", "RUSTFLAGS", "--env", "RUST_TARGET", target.image,
        "sleep", "infinity",
    ], env=env)
    try:
        prefix = ["docker", "exec", container, "bash", "-euo", "pipefail", "-c"]
        command([*prefix, setup + '\ncargo fetch --locked --target "$RUST_TARGET"'], env=env)
        item["container_setup_sec"] = time.perf_counter() - start
        item["build_sec"] = command(
            [*prefix, 'export PATH="$HOME/.cargo/bin:$PATH"\n' + build], env=env
        )["elapsed_sec"]
        item["container_total_sec"] = item["container_setup_sec"] + item["build_sec"]
    finally:
        command(["docker", "rm", "-f", container], env=env)


def sidecar_filename(target_id, target):
    suffix = ".exe" if target.exe_name.endswith(".exe") else ""
    return f"{sidecar_name(target_id)}-{target.rust_target}{suffix}"


def sidecar_name(target_id):
    if target_id.endswith("-sse42"):
        return "minase-v2"
    if target_id.endswith("-avx2"):
        return "minase-v3"
    return "minase"


def verify_windows_engine(engine):
    if (not isinstance(engine, dict)
            or type(engine.get("visibleChildWindows")) is not int
            or engine["visibleChildWindows"] != 0
            or engine.get("childConsoleAbsent") is not True
            or engine.get("consolePositiveControl") is not True):
        raise RuntimeError(f"Windows child console verification failed: {engine}")


def smoke(executable, cwd, os_name, variants, report_dir, records, *,
          extra_args=(), languages=("ja", "en")):
    env = os.environ.copy()
    # Direct AppImage execution must exercise the FUSE runtime.
    env.pop("APPIMAGE_EXTRACT_AND_RUN", None)
    prefix = []
    if os_name == "linux":
        env.update(LINUX_ENV)
        prefix = LINUX_DISPLAY
    for language in languages:
        for variant in variants:
            label = f"{language}-{variant}" if variant else language
            report = report_dir / f"{label}.json"
            args = [*prefix, executable, *extra_args, "--self-test", "--lang",
                    language, "--report-out", report]
            if variant:
                args.extend(["--engine-variant", variant])
            with tempfile.TemporaryDirectory(prefix="minase-probe-smoke-") as directory:
                smoke_dir = Path(directory).resolve()
                smoke_env = env.copy()
                if os_name == "linux":
                    for key in ("DATA", "CACHE", "CONFIG", "RUNTIME"):
                        home = smoke_dir / key.lower()
                        home.mkdir(mode=0o700)
                        smoke_env[f"XDG_{key}_HOME" if key != "RUNTIME" else "XDG_RUNTIME_DIR"] = str(home)
                item = records[label] = command(args, cwd=cwd, env=smoke_env, check=False, timeout=420)
            if report.is_file():
                item["report"] = json.loads(report.read_text(encoding="utf-8"))
            if item["returncode"] != 0 or not item.get("report", {}).get("passed"):
                raise RuntimeError(f"self-test failed: {label}: {item}")
            engine = item["report"].get("engine")
            if os_name == "windows":
                verify_windows_engine(engine)
            elif not isinstance(engine, dict):
                raise RuntimeError(f"missing engine report: {label}")
            if variant and variant != "auto":
                expected = "minase-" + variant + (".exe" if os_name == "windows" else "")
                if Path(engine["binary"]).name != expected:
                    raise RuntimeError(f"incorrect engine variant: {engine}")
    if "auto" in variants:
        for language in languages:
            # Successful explicit v3 proves the runner supports it.
            # Direct AppImage executions use different FUSE mount directories.
            auto = records[f"{language}-auto"]["report"]["engine"]["binary"]
            v3 = records[f"{language}-v3"]["report"]["engine"]["binary"]
            if Path(auto).name != Path(v3).name:
                raise RuntimeError(f"auto did not select v3: {auto}")


def inspect_linux(binary):
    headers = tool_output("objdump", "-p", binary)
    symbols = tool_output("objdump", "-T", binary)
    needed = re.findall(r"^\s*NEEDED\s+(\S+)\s*$", headers, re.MULTILINE)
    versions = {tuple(map(int, version.split(".")))
                for line in symbols.splitlines() if "*UND*" in line
                for version in re.findall(r"GLIBC_([0-9]+(?:\.[0-9]+)+)", line)}
    if not needed or not versions:
        raise RuntimeError("missing dynamic dependency or GLIBC information")
    return dict(needed=needed, max_glibc="GLIBC_" + ".".join(map(str, max(versions))))


def write_portable_archive(stage, archive, os_name):
    if os_name == "windows":
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as file:
            for path in sorted(stage.rglob("*")):
                if path.is_file():
                    file.write(path, path.relative_to(stage))
    else:
        with tarfile.open(archive, "w:gz") as file:
            file.add(stage, arcname="Minase")


def single_engine_sizes(record, unpacked, archive):
    record["single_engine_expanded_bytes"] = tree_size(unpacked)
    record["single_engine_compressed_bytes"] = archive.stat().st_size
    for kind in ("expanded", "compressed"):
        record[f"dual_engine_delta_{kind}_bytes"] = (
            record[f"{kind}_bytes"] - record[f"single_engine_{kind}_bytes"]
        )


def package_portable(release, targets, os_name, variants, workspace, record):
    suffix = ".exe" if os_name == "windows" else ""
    binary = release / f"minase-desktop{suffix}"
    stage = workspace / "stage"
    # Linux follows Tauri's resource-directory convention for an unpacked tree:
    # bin/../lib/Minase/resources. Windows resources are beside the executable.
    executable_dir = stage if os_name == "windows" else stage / "bin"
    resource_dir = stage if os_name == "windows" else stage / "lib/Minase"
    executable_dir.mkdir(parents=True)
    (resource_dir / "resources").mkdir(parents=True)
    shutil.copy2(NET, resource_dir / "resources" / NET.name)
    shutil.copy2(binary, executable_dir / binary.name)
    for target_id, target in targets:
        name = sidecar_name(target_id) + suffix
        shutil.copy2(release / name, executable_dir / name)
    unpacked = workspace / "unpacked"
    unpacked.mkdir()
    if os_name == "windows":
        archive = workspace / "Minase.zip"
        write_portable_archive(stage, archive, os_name)
        with zipfile.ZipFile(archive) as file:
            file.extractall(unpacked)
    else:
        record["gui_dependencies"] = inspect_linux(binary)
        archive = workspace / "Minase.tar.gz"
        write_portable_archive(stage, archive, os_name)
        with tarfile.open(archive, "r:gz") as file:
            file.extractall(unpacked, filter="data")
        unpacked = unpacked / "Minase"
    record.update(sizes(unpacked, archive))
    if "v3" in variants:
        (executable_dir / f"minase-v3{suffix}").unlink()
        single_archive = workspace / f"Minase-single{'.zip' if os_name == 'windows' else '.tar.gz'}"
        write_portable_archive(stage, single_archive, os_name)
        single_engine_sizes(record, stage, single_archive)
    exe = unpacked / executable_dir.relative_to(stage) / binary.name
    smoke(exe, workspace / "cwd", os_name, variants,
          workspace / "reports", record.setdefault("smoke", {}))


def package_macos(release, variants, workspace, record):
    bundle = release / "bundle"
    app = only((bundle / "macos").glob("*.app"))
    archive = workspace / "Minase.zip"
    command(["ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", app, archive])
    unpacked = workspace / "unpacked"
    command(["ditto", "-x", "-k", archive, unpacked])
    app = unpacked / app.name
    record.update(sizes(app, archive))
    if "v3" in variants:
        single_app = workspace / "single" / app.name
        single_app.parent.mkdir()
        command(["ditto", app, single_app])
        (single_app / "Contents/MacOS/minase-v3").unlink()
        single_archive = workspace / "Minase-single.zip"
        command(["ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", single_app, single_archive])
        single_engine_sizes(record, single_app, single_archive)
    binaries = sorted(path for path in (app / "Contents/MacOS").iterdir()
                      if path.is_file() and os.access(path, os.X_OK))
    if not binaries:
        raise RuntimeError("no executables in extracted app")
    verification = record["signature_checks"] = {}
    for path in [app, *binaries]:
        verification[path.name] = command(
            ["codesign", "--verify", "--deep", "--strict", "--verbose=2", path])
    dependencies = record["dependencies"] = {}
    for binary in binaries:
        output = tool_output("otool", "-L", binary)
        dependencies[binary.name] = output
        violations = dist.macos_violations(output)
        if violations:
            raise RuntimeError(f"{binary}: disallowed dependencies: {violations}")
    quarantine = workspace / "quarantine" / app.name
    quarantine.parent.mkdir()
    command(["ditto", app, quarantine])
    command(["xattr", "-w", "com.apple.quarantine", "0081;00000000;Safari;", quarantine])
    record["gatekeeper"] = command(
        ["spctl", "--assess", "--type", "execute", "--verbose=4", quarantine], check=False)
    record["finder_first_launch_verified"] = False
    smoke(app / "Contents/MacOS/minase-desktop", workspace / "cwd", "macos",
          variants, workspace / "reports", record.setdefault("smoke", {}))


def inspect_appimage(image, workspace, record, variants):
    record["compressed_bytes"] = image.stat().st_size
    errors = []
    try:
        extraction = workspace / "appimage-extraction"
        extraction.mkdir()
        command([image, "--appimage-extract"], cwd=extraction)
        expanded = extraction / "squashfs-root"
        lib_dir = expanded / "usr/lib"
        if not lib_dir.is_dir():
            raise RuntimeError(f"AppImage library directory missing: {lib_dir}")
        record.update(sizes(expanded, image))
        record["libraries"] = sorted(str(path.relative_to(lib_dir))
                                     for path in lib_dir.rglob("*")
                                     if path.is_file() or path.is_symlink())
    except Exception as error:
        record["inspection_error"] = str(error)
        errors.append(str(error))
    for label, extra in (("direct", ()), ("extract_and_run", ("--appimage-extract-and-run",))):
        item = record[label] = {"passed": False}
        try:
            reports = workspace / f"appimage-{label}"
            reports.mkdir()
            smoke(image, workspace / "cwd", "linux", variants, reports,
                  item.setdefault("smoke", {}), extra_args=extra, languages=("ja", "en"))
            item["passed"] = True
        except Exception as error:
            item["error"] = str(error)
            errors.append(str(error))
    if errors:
        raise RuntimeError("\n".join(errors))


def build_mode(name, targets, gui_target, os_name, arch, base_env, workspace, record):
    features = MODES[name]
    is_sidecar = name == "B"
    mode_targets = targets if is_sidecar else []
    if not is_sidecar:
        clear_binaries()
    target = gui_target
    target_dir = workspace / "target"
    env = gui_environment(target, target_dir, base_env)
    record["features"] = features
    record["build_env"] = dist.build_env(target, base_env)
    config = (f"tauri.sidecar-{arch}.conf.json" if is_sidecar
              else "tauri.embedded.conf.json")
    npx = shutil.which("npx.cmd" if os_name == "windows" else "npx")
    if not npx:
        raise RuntimeError("npx not found")
    build = [npx, "tauri", "build", "--ci", "--target", target.rust_target,
             "--config", TAURI / config, "--features", features]
    # Frontend compilation was measured separately; avoid rebuilding identical assets.
    frontend_config = workspace / "frontend.conf.json"
    frontend_config.write_text(json.dumps({"build": {"beforeBuildCommand": ""}}),
                               encoding="utf-8")
    build += ["--config", frontend_config]
    bundles = ["--bundles", "app"] if os_name == "macos" else ["--no-bundle"]
    cargo_args = ["--", "--locked", "--no-default-features"]
    record["gui_build"] = command(build + bundles + cargo_args, cwd=DESKTOP, env=env)
    release = target_dir / target.rust_target / "release"
    variants = ("auto", "v2", "v3") if is_sidecar and arch == "x86_64" else (None,)
    (workspace / "cwd").mkdir()
    (workspace / "reports").mkdir()
    if os_name == "macos":
        package_macos(release, variants, workspace, record.setdefault("zip_app", {}))
        record["zip_app"]["passed"] = True
        record["dmg_passed"] = False
        record["dmg_bytes"] = None
        try:
            record["dmg_build"] = command(build + ["--bundles", "dmg"] + cargo_args,
                                          cwd=DESKTOP, env=env)
            dmg = only((release / "bundle/dmg").glob("*.dmg"))
            record["dmg_bytes"] = dmg.stat().st_size
            record["estimated_production_dmg_bytes_raw_delta"] = (
                record["dmg_bytes"] + PRODUCT_NET_BYTES - NET.stat().st_size
            )
            record["dmg_passed"] = True
        except Exception as error:
            record["dmg_error"] = str(error)
    else:
        package_portable(release, mode_targets, os_name, variants, workspace,
                         record.setdefault("zip" if os_name == "windows" else "tar_gz", {}))
        record["zip" if os_name == "windows" else "tar_gz"]["passed"] = True
    if os_name == "linux" and is_sidecar:
        appimage = record["appimage"] = {"passed": False}
        try:
            result = command(build + ["--bundles", "appimage"] + cargo_args,
                             cwd=DESKTOP, env={**env, "APPIMAGE_EXTRACT_AND_RUN": "1"}, check=False)
            appimage["build"] = result
            if result["returncode"] != 0:
                raise RuntimeError(f"AppImage build exited with {result['returncode']}")
            image = only((release / "bundle/appimage").glob("*.AppImage"))
            inspect_appimage(image, workspace, appimage, variants)
            appimage["passed"] = True
        except Exception as error:
            appimage["error"] = str(error)


def run_probe(runner_id, record, checkpoint=lambda: None):
    record["passed"] = False
    if "CARGO_ENCODED_RUSTFLAGS" in os.environ:
        raise RuntimeError("CARGO_ENCODED_RUSTFLAGS must not be set")
    os_name, arch = runner_id.split("-")
    actual_os = {"Windows": "windows", "Darwin": "macos", "Linux": "linux"}[platform.system()]
    actual_arch = {"AMD64": "x86_64", "x86_64": "x86_64",
                   "ARM64": "aarch64", "arm64": "aarch64", "aarch64": "aarch64"}[platform.machine()]
    if (os_name, arch) != (actual_os, actual_arch):
        raise RuntimeError(f"runner mismatch: {actual_os}-{actual_arch}")
    targets = [(name, target) for name, target in dist.TARGETS.items()
               if target.build_runner == RUNNERS[runner_id]]
    gui_cpu = "x86-64" if arch == "x86_64" else targets[0][1].cpu
    gui_target = replace(targets[0][1], cpu=gui_cpu)
    base_env = os.environ.copy()
    base_env.pop("CARGO_TARGET_DIR", None)
    npm = shutil.which("npm.cmd" if os_name == "windows" else "npm")
    if not npm:
        raise RuntimeError("npm not found")
    record["npm_ci"] = command([npm, "ci"], cwd=DESKTOP, check=False)
    checkpoint()
    if record["npm_ci"]["returncode"] != 0:
        raise RuntimeError(f"npm ci exited with {record['npm_ci']['returncode']}")
    record["frontend_build"] = command([npm, "run", "build"], cwd=DESKTOP, check=False)
    checkpoint()
    if record["frontend_build"]["returncode"] != 0:
        raise RuntimeError(f"frontend build exited with {record['frontend_build']['returncode']}")
    # Use independent target directories for test and release builds.
    for stage, base_args in (("clippy", ["cargo", "clippy", "--locked", "--all-targets"]),
                             ("nextest", ["cargo", "nextest", "run", "--locked"])):
        tests = record[stage] = {}
        for name, features in MODES.items():
            item = tests[name] = {"passed": False}
            try:
                with tempfile.TemporaryDirectory(prefix=f"minase-probe-{stage}-{name}-") as directory:
                    env = gui_environment(gui_target, Path(directory).resolve(), base_env)
                    args = [*base_args, "--target", gui_target.rust_target]
                    if stage == "clippy" or name != "B":
                        args += ["--no-default-features", "--features", features]
                    if stage == "clippy":
                        args += ["--", "-D", "warnings"]
                    item.update(command(args, cwd=TAURI, env=env, check=False))
                    if item["returncode"] != 0:
                        raise RuntimeError(f"{stage} exited with {item['returncode']}")
                item["passed"] = True
            except Exception as error:
                item["error"] = str(error)
            checkpoint()
    NET.parent.mkdir(exist_ok=True)
    shutil.copy2(ROOT / "crates/minase/nets/test-layer-stack.bin", NET)
    record["test_net_bytes"] = NET.stat().st_size
    record["production_net_bytes"] = PRODUCT_NET_BYTES
    modes = record["modes"] = {}
    format_summary = record["format_summary"] = {}
    main_format = {"windows": "zip", "macos": "zip_app", "linux": "tar_gz"}[os_name]
    for name in MODES:
        item = modes[name] = {"passed": False}
        start = time.perf_counter()
        try:
            if name == "B":
                try:
                    build_sidecars(targets, base_env, record.setdefault("sidecars", {}))
                finally:
                    checkpoint()
            with tempfile.TemporaryDirectory(prefix=f"minase-probe-{name}-") as directory:
                build_mode(name, targets, gui_target, os_name, arch, base_env,
                           Path(directory).resolve(), item)
            item["total_build_sec"] = (
                record["frontend_build"]["elapsed_sec"] + item["gui_build"]["elapsed_sec"]
                + (sum(engine["build_sec"] for engine in record["sidecars"].values())
                   if name == "B" else 0)
            )
            item["total_build_with_container_setup_sec"] = item["total_build_sec"] + (
                sum(engine["container_setup_sec"] for engine in record["sidecars"].values())
                if name == "B" and os_name == "linux" else 0
            )
            item["passed"] = True
        except Exception as error:
            item["error"] = str(error)
        finally:
            item["total_sec"] = time.perf_counter() - start
            formats = format_summary[name] = {main_format: item.get(main_format, {}).get("passed", False)}
            if os_name == "macos":
                formats["dmg"] = item.get("dmg_passed", False)
            elif os_name == "linux" and name == "B":
                formats["appimage"] = item.get("appimage", {}).get("passed", False)
            checkpoint()
    failures = [f"{stage} {name}" for stage in ("clippy", "nextest")
                for name, item in record[stage].items() if not item["passed"]]
    failures += [f"package {name}" for name, item in modes.items() if not item["passed"]]
    if failures:
        raise RuntimeError("required probes failed: " + ", ".join(failures))
    record["passed"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner-id", choices=RUNNERS, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    record = dict(runner_id=args.runner_id, passed=False)

    def checkpoint():
        temporary = args.out.with_suffix(args.out.suffix + ".tmp")
        temporary.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n",
                             encoding="utf-8")
        temporary.replace(args.out)

    try:
        checkpoint()
        run_probe(args.runner_id, record, checkpoint)
    except Exception as error:
        record["error"] = str(error)
        raise
    finally:
        checkpoint()


if __name__ == "__main__":
    main()
