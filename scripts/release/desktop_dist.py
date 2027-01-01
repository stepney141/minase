#!/usr/bin/env python3
"""Desktop application packaging, license generation, smoke verification, and release helper."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import plistlib
import re
import shutil
import stat
import subprocess
import tempfile
import tomllib
import urllib.request
import zipfile
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath, PureWindowsPath
from types import MappingProxyType

import dist
from release_checks import parse_release_state


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


@dataclass(frozen=True)
class StandardNet:
    hf_repo: str
    hf_revision: str
    hf_path: str
    filename: str
    bytes: int
    sha256: str

    @property
    def url(self) -> str:
        return f"https://huggingface.co/{self.hf_repo}/resolve/{self.hf_revision}/{self.hf_path}"


def load_standard_net(path: Path) -> StandardNet:
    payload = read_json(path)
    if not isinstance(payload, dict):
        raise ValueError(f"{path}: expected a JSON object")
    strings = {"hf_repo", "hf_revision", "hf_path", "filename", "sha256"}
    expected = strings | {"bytes"}
    missing = expected - payload.keys()
    unexpected = payload.keys() - expected
    if missing or unexpected:
        raise ValueError(f"{path}: invalid keys (missing {sorted(missing)}, unexpected {sorted(unexpected)})")
    for key in sorted(strings):
        if not isinstance(payload[key], str) or not payload[key]:
            raise ValueError(f"{path}: {key} must be a nonempty string")
    if type(payload["bytes"]) is not int or payload["bytes"] <= 0:
        raise ValueError(f"{path}: bytes must be a positive integer")
    if not re.fullmatch(r"[0-9a-f]{64}", payload["sha256"]):
        raise ValueError(f"{path}: sha256 must be 64 lowercase hexadecimal digits")
    if payload["filename"] != payload["hf_path"].rsplit("/", 1)[-1]:
        raise ValueError(f"{path}: filename must match the last component of hf_path")
    return StandardNet(**payload)


ROOT = Path(__file__).resolve().parents[2]
DESKTOP_WORKSPACE = "apps/desktop"
STANDARD_NET = load_standard_net(ROOT / "apps/standard-net.json")
STANDARD_NET_FILENAME = STANDARD_NET.filename
STANDARD_NET_HF_REPO = STANDARD_NET.hf_repo
STANDARD_NET_HF_REVISION = STANDARD_NET.hf_revision
STANDARD_NET_SIZE_BYTES = STANDARD_NET.bytes
STANDARD_NET_SHA256 = STANDARD_NET.sha256
STANDARD_NET_URL = STANDARD_NET.url


@dataclass(frozen=True)
class DesktopTarget:
    rust_target: str
    gui_cpu: str
    runner: str
    engine_targets: tuple[str, ...]
    extra_flags: str = ""
    deployment_target: str = ""


DESKTOP_TARGETS: Mapping[str, DesktopTarget] = MappingProxyType({
    "windows-x86_64": DesktopTarget("x86_64-pc-windows-msvc", "x86-64", "windows-latest", ("windows-x86_64-sse42", "windows-x86_64-avx2"), extra_flags="-C target-feature=+crt-static"),
    "windows-aarch64": DesktopTarget("aarch64-pc-windows-msvc", "generic", "windows-11-arm", ("windows-aarch64",), extra_flags="-C target-feature=+crt-static"),
    "macos-aarch64": DesktopTarget("aarch64-apple-darwin", "apple-m1", "macos-15", ("macos-aarch64",), deployment_target="11.0"),
    "macos-x86_64": DesktopTarget("x86_64-apple-darwin", "x86-64", "macos-15-intel", ("macos-x86_64-sse42", "macos-x86_64-avx2"), deployment_target="11.0"),
    "linux-x86_64": DesktopTarget("x86_64-unknown-linux-gnu", "x86-64", "ubuntu-24.04", ("linux-x86_64-sse42", "linux-x86_64-avx2")),
    "linux-aarch64": DesktopTarget("aarch64-unknown-linux-gnu", "generic", "ubuntu-24.04-arm", ("linux-aarch64",)),
})
TAURI = ROOT / DESKTOP_WORKSPACE / "src-tauri"
TEMPLATES = Path(__file__).with_name("desktop_dist")
LICENSE_NAMES = (
    "COPYING", "LICENSE-MIT-minase-core", "NOTICE.txt", "README-DESKTOP.txt",
    "THIRD-PARTY-LICENSES-DESKTOP.txt", "THIRD-PARTY-LICENSES-ENGINE.txt",
    "THIRD-PARTY-LICENSES-NPM.txt",
)


def archive_base(target_id: str, version: str) -> str:
    if target_id not in DESKTOP_TARGETS:
        raise ValueError(f"unknown desktop target: {target_id}")
    return f"minase-desktop-v{dist.parse_version(version)}-{target_id}"


def archive_name(target_id: str, version: str) -> str:
    return f"{archive_base(target_id, version)}.zip"


def matrix() -> dict:
    return {"include": [dict(id=k, rust_target=t.rust_target, runner=t.runner)
                        for k, t in DESKTOP_TARGETS.items()]}


def npm_lock_packages(lock_path: Path) -> dict[str, dict]:
    packages = read_json(lock_path)["packages"]
    if DESKTOP_WORKSPACE not in packages:
        raise ValueError(f"missing {DESKTOP_WORKSPACE} workspace in {lock_path}")
    return packages


def resolve_desktop_release(repo_root: Path, *, tag: str | None = None) -> dict[str, str]:
    desktop = repo_root / DESKTOP_WORKSPACE
    tauri = desktop / "src-tauri"
    lock_path = repo_root / "package-lock.json"
    lock_version = npm_lock_packages(lock_path)[DESKTOP_WORKSPACE].get("version")
    if not isinstance(lock_version, str):
        raise ValueError(f"missing or invalid {DESKTOP_WORKSPACE} version in {lock_path}")
    versions = [read_json(tauri / "tauri.conf.json")["version"],
                tomllib.loads((tauri / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"],
                read_json(desktop / "package.json")["version"], lock_version]
    if any(not isinstance(value, str) for value in versions):
        raise ValueError(f"invalid desktop manifest versions: {versions}")
    version = dist.parse_version(versions[0])
    if any(dist.parse_version(v) != version for v in versions):
        raise ValueError(f"desktop manifest versions differ: {versions}")
    if tag is not None and (not tag.startswith("desktop-v") or
                            dist.parse_version(tag.removeprefix("desktop-v")) != version):
        raise ValueError(f"desktop tag does not match version {version}: {tag!r}")
    return dict(version=version, tag=f"desktop-v{version}", prerelease=str("-" in version).lower(),
                title=f"Minase Desktop v{version}", is_tag_release=str(tag is not None).lower())


def gui_build_env(target: DesktopTarget, environ: Mapping[str, str]) -> dict[str, str]:
    if "CARGO_ENCODED_RUSTFLAGS" in environ:
        raise ValueError("CARGO_ENCODED_RUSTFLAGS must not be set")
    flags = [f"-C target-cpu={target.gui_cpu}"]
    if target.extra_flags:
        flags.append(target.extra_flags)
    flags.append("-C llvm-args=-inline-threshold=1000")
    env = dict(RUSTFLAGS=" ".join(flags), RUST_TARGET=target.rust_target)
    if target.deployment_target:
        env["MACOSX_DEPLOYMENT_TARGET"] = target.deployment_target
    return env


def file_sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_net_file(path: Path, *, expected_sha256: str = STANDARD_NET_SHA256,
                    expected_size: int = STANDARD_NET_SIZE_BYTES) -> str:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"network is not a regular file: {path}")
    if path.stat().st_size != expected_size:
        raise ValueError(f"network size mismatch: {path}")
    digest = file_sha256(path)
    if digest != expected_sha256:
        raise ValueError(f"network SHA-256 mismatch: expected {expected_sha256}, got {digest}")
    return digest


def prepare_standard_net(dest_path: Path, *, net_source: Path | None = None) -> Path:
    dest_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest_path.parent) as temporary:
        staged = Path(temporary) / STANDARD_NET_FILENAME
        if net_source is not None:
            shutil.copyfile(net_source, staged)
        else:
            with urllib.request.urlopen(STANDARD_NET_URL, timeout=120) as response, staged.open("wb") as stream:
                shutil.copyfileobj(response, stream)
        verify_net_file(staged)
        staged.replace(dest_path)
    return dest_path


NPM_LICENSES = frozenset("MIT ISC Apache-2.0 BSD-2-Clause BSD-3-Clause 0BSD CC0-1.0 Unlicense GPL-3.0-or-later CC-BY-4.0 CC-BY-SA-4.0".split())


def valid_license(expression: str) -> bool:
    # Parse the allowed SPDX subset, including balanced parentheses and binary operators.
    tokens = re.findall(r"[^\s()]+|[()]", expression)
    need_operand = True
    depth = 0
    for token in tokens:
        if need_operand:
            if token == "(":
                depth += 1
            elif token in NPM_LICENSES:
                need_operand = False
            else:
                return False
        elif token == ")" and depth:
            depth -= 1
        elif token in {"AND", "OR"}:
            need_operand = True
        else:
            return False
    return not need_operand and depth == 0


def resolve_npm_dependency(packages: Mapping[str, dict], from_key: str, name: str) -> str:
    from_dir = PurePosixPath(from_key)
    for directory in (from_dir, *from_dir.parents):
        if directory.name != "node_modules":
            candidate = (directory / "node_modules" / name).as_posix()
            if candidate in packages:
                return candidate
    raise ValueError(f"unresolved npm dependency {name!r} from {from_key}")


def npm_runtime_packages(lock_path: Path) -> list[tuple[str, str, dict]]:
    """Return (real directory, package name, metadata) for desktop runtime dependencies."""
    packages = npm_lock_packages(lock_path)
    visited = {DESKTOP_WORKSPACE}
    runtime = []
    pending = [DESKTOP_WORKSPACE]
    while pending:
        from_key = pending.pop()
        info = packages[from_key]
        if "optionalDependencies" in info:
            raise ValueError(f"unexpected optionalDependencies in {from_key}")
        for dependencies in (info.get("dependencies", {}), info.get("peerDependencies", {})):
            for name in dependencies:
                key = resolve_npm_dependency(packages, from_key, name)
                entry = packages[key]
                if entry.get("link") is True:
                    workspace = entry.get("resolved")
                    if (
                        not isinstance(workspace, str)
                        or not workspace
                        or workspace not in packages
                        or packages[workspace].get("link") is True
                    ):
                        raise ValueError(f"invalid npm workspace target for {key}: {workspace!r}")
                    key = workspace
                    entry = packages[key]
                if key not in visited:
                    visited.add(key)
                    runtime.append((key, entry.get("name", name), entry))
                    pending.append(key)
    return sorted(runtime)


def generate_npm_third_party_licenses(package_lock_path: Path, node_modules_dir: Path,
                                      output_path: Path) -> None:
    if not node_modules_dir.is_dir():
        raise ValueError(f"missing npm modules directory: {node_modules_dir}")
    sections = ["Third-party licenses for Minase Desktop (npm)\n"]
    for key, name, info in npm_runtime_packages(package_lock_path):
        license_expr = info.get("license")
        if not isinstance(license_expr, str) or not valid_license(license_expr):
            raise ValueError(f"unsupported npm license for {key}: {license_expr!r}")
        if key.startswith("node_modules/"):
            package_dir = node_modules_dir / key.removeprefix("node_modules/")
        else:
            package_dir = package_lock_path.parent / key
        sections.append(f"{'=' * 79}\n{name} {info['version']}\nLicense: {license_expr}\n")
        if not package_dir.is_dir():
            raise ValueError(f"missing npm package directory: {package_dir}")
        licenses = {}
        for path in sorted(package_dir.iterdir()):
            if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING")):
                license_text = path.read_text(encoding="utf-8")
                if not license_text.strip():
                    raise ValueError(f"missing nonempty npm license: {path}")
                licenses[path] = license_text
        if not licenses:
            raise ValueError(f"missing nonempty npm license for {key}")
        if name == "@stepney141/minase-chushogi-ui":
            if package_dir / "LICENSE" not in licenses:
                raise ValueError(f"missing npm LICENSE for {key}")
            asset_license = package_dir / "pieces/ryoko_1kanji/LICENSE.md"
            if not asset_license.is_file():
                raise ValueError(f"missing piece license: {asset_license}")
            license_text = asset_license.read_text(encoding="utf-8")
            if not license_text.strip():
                raise ValueError(f"empty piece license: {asset_license}")
            licenses[asset_license] = license_text
        for path, license_text in sorted(licenses.items()):
            sections.append(f"{path.relative_to(package_dir).as_posix()}\n{license_text}\n")
    output_path.write_text("\n".join(sections), encoding="utf-8")


def generate_desktop_cargo_licenses(target: DesktopTarget, output: Path, *, runner=dist.run_checked) -> None:
    runner(["cargo", "about", "generate", "--locked", "--fail", "--target", target.rust_target,
            "--manifest-path", TAURI / "Cargo.toml", "-c", TAURI / "about.toml",
            TEMPLATES / "about.hbs", "-o", output], cwd=ROOT)


def render_desktop_notices(version: str, target_id: str) -> dict[str, bytes]:
    archive_base(target_id, version)
    return {
        "NOTICE.txt": f"""Copyright (c) 2026-2027 stepney141

Minase Desktop and the bundled minase engine are licensed under GPL-3.0-or-later (COPYING).
GPLv3 section 6(d) Corresponding Source: https://github.com/stepney141/minase/tree/desktop-v{version}
minase-core is licensed under the MIT License (LICENSE-MIT-minase-core).
Third-party licenses: THIRD-PARTY-LICENSES-DESKTOP.txt, THIRD-PARTY-LICENSES-ENGINE.txt,
THIRD-PARTY-LICENSES-NPM.txt.

Parts of the pentanomial log-likelihood-ratio computation follow LLRcalc.py
from https://github.com/vdbergh/pentanomial — Copyright 2019-2020 Michel Van den Bergh, MIT License.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

ryoko_1kanji SVG piece set by nexxogen (https://github.com/nexxogen).
CC BY-SA 4.0: https://creativecommons.org/licenses/by-sa/4.0/
Obtained via Lishogi: https://github.com/WandererXII/lishogi/blob/master/COPYING.md
Modification: file names were changed for this project.

Standard evaluation network {STANDARD_NET_FILENAME} by stepney141.
CC BY 4.0: https://creativecommons.org/licenses/by/4.0/
Source: https://huggingface.co/{STANDARD_NET_HF_REPO}
Revision: {STANDARD_NET_HF_REVISION}
SHA-256: {STANDARD_NET_SHA256}
Distributed unmodified.
""".encode(),
        "README-DESKTOP.txt": f"""Minase Desktop v{version}
Extract the ZIP before launching.

Windows: Launch minase-desktop.exe. Microsoft Edge WebView2 Runtime is required.
If SmartScreen appears, choose More info, then Run anyway.

macOS: Open Minase-{version}-macos-{target_id.split('-', 1)[1]}.dmg and copy Minase.app to /Applications
or another real path without symlinks. Requires macOS 11+ and Safari 16.4+ WebKit.
For Gatekeeper, use Privacy & Security -> Open Anyway, or run
xattr -cr /Applications/Minase.app

Linux: After unzip, launch bin/minase-desktop directly. Requires Ubuntu 24.04
or an equivalent environment (glibc 2.39+, WebKitGTK 4.1, GStreamer audio plugins).
""".encode(),
    }


def sidecar_names(target_id: str) -> tuple[str, ...]:
    suffix = ".exe" if target_id.startswith("windows") else ""
    names = ("minase-v2", "minase-v3") if target_id.endswith("x86_64") else ("minase",)
    return tuple(name + suffix for name in names)


def archive_layout(target_id: str, version: str, net_filename: str) -> tuple[str, dict[str, int]]:
    archive_base(target_id, version)
    if (not net_filename or net_filename in {".", ".."} or net_filename.strip() != net_filename
            or "  " in net_filename or any(c in net_filename for c in "/\\:\n\r\t\0")):
        raise ValueError("invalid network filename")
    members = dict.fromkeys(LICENSE_NAMES, 0o644)
    if target_id.startswith("macos"):
        primary = f"Minase-{version}-{target_id}.dmg"
        members[primary] = 0o644
    else:
        linux = target_id.startswith("linux")
        prefix = "bin/" if linux else ""
        primary = prefix + ("minase-desktop" if linux else "minase-desktop.exe")
        for name in (primary, *(prefix + sidecar for sidecar in sidecar_names(target_id))):
            members[name] = 0o755 if linux else 0o644
        resource = "lib/Minase/resources" if linux else "resources"
        members[f"{resource}/{net_filename}"] = 0o644
    return primary, members


def package_desktop_zip(target_id: str, version: str, *, gui_artifact: Path,
                        sidecars: Mapping[str, Path], net_file: Path,
                        desktop_rust_licenses: Path, engine_rust_licenses: Path,
                        npm_licenses: Path, out_dir: Path, repo_root: Path = ROOT,
                        net_filename: str = STANDARD_NET_FILENAME) -> Path:
    primary, layout = archive_layout(target_id, version, net_filename)
    files = {primary: gui_artifact, "COPYING": repo_root / "crates/minase/COPYING",
             "LICENSE-MIT-minase-core": repo_root / "crates/minase-core/LICENSE-MIT",
             "THIRD-PARTY-LICENSES-DESKTOP.txt": desktop_rust_licenses,
             "THIRD-PARTY-LICENSES-ENGINE.txt": engine_rust_licenses,
             "THIRD-PARTY-LICENSES-NPM.txt": npm_licenses}
    expected_sidecars = () if target_id.startswith("macos") else sidecar_names(target_id)
    if set(sidecars) != set(expected_sidecars):
        raise ValueError(f"invalid sidecars for {target_id}: {list(sidecars)}")
    for name in layout:
        if Path(name).name in sidecars:
            files[name] = sidecars[Path(name).name]
        elif name.endswith(f"/{net_filename}"):
            files[name] = net_file
    notices = render_desktop_notices(version, target_id)
    out_dir.mkdir(parents=True, exist_ok=True)
    archive = out_dir / archive_name(target_id, version)
    prefix = "" if target_id.startswith("macos") else f"{archive_base(target_id, version)}/"
    with tempfile.TemporaryDirectory(dir=out_dir) as temporary:
        staged = Path(temporary) / archive.name
        with zipfile.ZipFile(staged, "w", compression=zipfile.ZIP_DEFLATED) as zip_out:
            for name, mode in sorted(layout.items()):
                info = zipfile.ZipInfo(f"{prefix}{name}")
                info.create_system = 3
                info.external_attr = (stat.S_IFREG | mode) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                zip_out.writestr(info, notices[name] if name in notices else files[name].read_bytes())
        staged.replace(archive)
    return archive


def verify_desktop_zip(target_id: str, version: str, archive: Path, extract_to: Path, *,
                       net_filename: str = STANDARD_NET_FILENAME) -> Path:
    primary, layout = archive_layout(target_id, version, net_filename)
    prefix = "" if target_id.startswith("macos") else f"{archive_base(target_id, version)}/"
    if archive.name != archive_name(target_id, version):
        raise ValueError(f"unexpected archive name: {archive.name}")
    expected = {f"{prefix}{name}": mode for name, mode in layout.items()}
    with zipfile.ZipFile(archive) as zip_in:
        entries = zip_in.infolist()
        if len(entries) != len(expected) or {entry.filename for entry in entries} != expected.keys():
            raise ValueError("unexpected or missing desktop ZIP members")
        for entry in entries:
            mode = entry.external_attr >> 16
            if entry.create_system != 3 or not stat.S_ISREG(mode):
                raise ValueError(f"invalid Unix file metadata: {entry.filename}")
            if expected[entry.filename] == 0o755 and not mode & stat.S_IXUSR:
                raise ValueError(f"missing executable permission: {entry.filename}")
            if stat.S_IMODE(mode) != expected[entry.filename]:
                raise ValueError(f"invalid file permissions: {entry.filename}")
        (extract_to / prefix).mkdir(parents=True)
        for entry in entries:
            path = extract_to / entry.filename
            path.parent.mkdir(parents=True, exist_ok=True)
            with zip_in.open(entry) as source, path.open("xb") as destination:
                shutil.copyfileobj(source, destination)
            path.chmod(0o644 | ((entry.external_attr >> 16) & 0o111))
    return extract_to / f"{prefix}{primary}"


def desktop_checksums(directory: Path, version: str) -> Path:
    expected = {archive_name(target_id, version) for target_id in DESKTOP_TARGETS}
    output = directory / "SHA256SUMS.txt"
    entries = list(directory.iterdir())
    actual = {entry.name for entry in entries if entry.name != output.name}
    if actual != expected or any(entry.is_symlink() or not entry.is_file() for entry in entries):
        raise ValueError(f"unexpected or missing release files: {sorted(actual ^ expected)}")
    output.write_text("".join(f"{file_sha256(directory / name)}  {name}\n" for name in sorted(expected)),
                      encoding="ascii", newline="\n")
    return output


def build_macos_dmg(target_id: str, version: str, gui: Path, sidecars: Mapping[str, Path],
                    net: Path, staging: Path) -> Path:
    volume = staging / "volume"
    contents = volume / "Minase.app/Contents"
    macos = contents / "MacOS"
    resources = contents / "Resources"
    macos.mkdir(parents=True)
    (resources / "resources").mkdir(parents=True)
    for name, binary in {"minase-desktop": gui, **sidecars}.items():
        shutil.copyfile(binary, macos / name)
        (macos / name).chmod(0o755)
        if name != "minase-desktop":
            dist.sign_macos(macos / name)
    shutil.copyfile(TAURI / "icons/icon.icns", resources / "icon.icns")
    shutil.copyfile(net, resources / "resources" / STANDARD_NET_FILENAME)
    with (contents / "Info.plist").open("wb") as stream:
        plistlib.dump(dict(CFBundleIdentifier="net.stepney141.minase", CFBundleName="Minase",
                           CFBundleDisplayName="Minase", CFBundleExecutable="minase-desktop",
                           CFBundleShortVersionString=version, CFBundleVersion=version,
                           CFBundlePackageType="APPL", LSMinimumSystemVersion="11.0",
                           NSHighResolutionCapable=True, CFBundleIconFile="icon.icns"), stream)
    app = contents.parent
    dist.run_checked(["codesign", "--force", "--sign", "-", "--deep", app])
    dist.run_checked(["codesign", "--verify", "--deep", "--strict", "--verbose=2", app])
    dmg = staging / f"Minase-{version}-{target_id}.dmg"
    dist.run_checked(["hdiutil", "create", "-volname", "Minase", "-srcfolder", volume,
                      "-ov", "-format", "UDZO", dmg])
    return dmg


def build_desktop_archive(target_id: str, version: str, out_dir: Path, *, net_source: Path | None = None) -> Path:
    archive_base(target_id, version)
    if resolve_desktop_release(ROOT)["version"] != version:
        raise ValueError("requested desktop version differs from manifests")
    target = DESKTOP_TARGETS[target_id]
    with tempfile.TemporaryDirectory(prefix="minase-desktop-") as temp:
        staging = Path(temp)
        sidecars = {}
        for engine_id, name in zip(target.engine_targets, sidecar_names(target_id), strict=True):
            engine_target = dist.TARGETS[engine_id]
            binary = dist.build_binary(engine_target, os.environ)
            # Both x86 variants build to the same Cargo output path.
            sidecar = staging / name
            shutil.copy2(binary, sidecar)
            if target_id.startswith("macos"):
                dist.sign_macos(sidecar)
            dist.check_deps(engine_target, sidecar)
            sidecars[name] = sidecar
        net = prepare_standard_net(staging / STANDARD_NET_FILENAME, net_source=net_source)
        npm = "npm.cmd" if os.name == "nt" else "npm"
        dist.run_checked([npm, "ci"], cwd=ROOT)
        dist.run_checked([npm, "run", "build", "--workspace", DESKTOP_WORKSPACE], cwd=ROOT)
        dist.run_checked(["cargo", "build", "--locked", "--release", "--manifest-path", TAURI / "Cargo.toml",
                          "--features", "tauri/custom-protocol", "--target", target.rust_target],
                         cwd=ROOT, env={**os.environ, **gui_build_env(target, os.environ)})
        suffix = ".exe" if target_id.startswith("windows") else ""
        gui = TAURI / "target" / target.rust_target / "release" / f"minase-desktop{suffix}"
        if target_id.startswith("macos"):
            gui = build_macos_dmg(target_id, version, gui, sidecars, net, staging)
            sidecars = {}
        desktop_licenses = staging / "desktop-licenses.txt"
        engine_licenses = staging / "engine-licenses.txt"
        npm_licenses = staging / "npm-licenses.txt"
        generate_desktop_cargo_licenses(target, desktop_licenses)
        dist.generate_third_party_licenses(dist.TARGETS[target.engine_targets[0]], engine_licenses)
        generate_npm_third_party_licenses(ROOT / "package-lock.json", ROOT / "node_modules", npm_licenses)
        return package_desktop_zip(target_id, version, gui_artifact=gui, sidecars=sidecars, net_file=net,
                                   desktop_rust_licenses=desktop_licenses, engine_rust_licenses=engine_licenses,
                                   npm_licenses=npm_licenses, out_dir=out_dir)


def check_smoke_report(report: dict, target_id: str, language: str, variant: str) -> None:
    expected = dict(schema_version=1, language=language, network_sha256=STANDARD_NET_SHA256,
                    eval_file_name=STANDARD_NET_FILENAME, settings_roundtrip_ok=True,
                    mate_solved_line=["7g7d"], protocol_errors=0,
                    reclaim_kind="graceful_exit")
    if target_id.startswith("windows"):
        expected["windows_console_absent"] = True
    for field, value in expected.items():
        if type(report[field]) is not type(value) or report[field] != value:
            raise ValueError(f"self-test {field}: expected {value!r}, got {report[field]!r}")
    selected = (PureWindowsPath if target_id.startswith("windows") else Path)(report["selected_engine_binary"])
    if selected.name not in sidecar_names(target_id):
        raise ValueError(f"self-test selected unexpected engine: {selected}")
    if target_id.endswith("x86_64"):
        if variant not in {"auto", "v2", "v3"}:
            raise ValueError(f"invalid x86_64 engine variant: {variant}")
        supports_v3 = report.get("host_supports_x86_64_v3")
        if not isinstance(supports_v3, bool):
            raise ValueError("self-test host_supports_x86_64_v3 must be a boolean")
        if variant == "v3" and not supports_v3:
            raise ValueError("self-test selected v3 on a host that does not support it")
        expected_stem = "minase-v2" if variant == "v2" or not supports_v3 else "minase-v3"
    else:
        expected_stem = "minase"
    if selected.stem != expected_stem:
        raise ValueError(f"self-test selected wrong engine: {report['selected_engine_binary']}")
    for field in ("depth1_bestmove", "post_mate_recovery_bestmove"):
        if not report[field] or report[field] == "resign":
            raise ValueError(f"self-test invalid {field}: {report[field]!r}")
    webview = report["webview"]
    if (webview["lang"] != language or webview["piece_count"] != 92 or webview["moved_piece_count"] != 1
            or webview["decoded_piece_images"] != 42
            or webview["canvas_width"] <= 0 or webview["canvas_height"] <= 0
            or webview["non_transparent_pixels"] <= 0 or webview["js_errors"] != []):
        raise ValueError(f"self-test WebView failed: {webview!r}")


def run_desktop_smoke(target_id: str, version: str, artifacts_dir: Path, extract_to: Path, *, use_xvfb: bool = False) -> None:
    extract_to = extract_to.resolve()
    spaced_dir = extract_to / "Extracted  Desktop   App"
    primary = verify_desktop_zip(target_id, version, dist.single_archive(artifacts_dir), spaced_dir)
    if target_id.startswith("macos"):
        mount = extract_to / "DMG  Mount"
        mount.mkdir()
        dist.run_checked(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, primary])
        app = primary.parent / "Minase.app"
        try:
            dist.run_checked(["ditto", mount / "Minase.app", app])
        finally:
            dist.run_checked(["hdiutil", "detach", mount])
        dist.run_checked(["codesign", "--verify", "--deep", "--strict", "--verbose=2", app])
        exe = app / "Contents/MacOS/minase-desktop"
        verify_net_file(app / "Contents/Resources/resources" / STANDARD_NET_FILENAME)
    else:
        exe = primary
        base = spaced_dir / archive_base(target_id, version)
        resource = "lib/Minase/resources" if target_id.startswith("linux") else "resources"
        verify_net_file(base / resource / STANDARD_NET_FILENAME)
    work = extract_to / "Smoke  Work   Dir"
    work.mkdir()
    prefix = ["xvfb-run", "-a", "-s", "-screen 0 1280x800x24", "dbus-run-session", "--"] if use_xvfb else []
    for language in ("ja", "en"):
        variants = ("auto", "v2", "v3") if target_id.endswith("x86_64") else ("auto",)
        supports_v3 = True
        for variant in variants:
            report_path = extract_to / f"report-{language}-{variant}.json"
            cmd = [*prefix, str(exe), "--self-test", "--lang", language, "--report-out", str(report_path)]
            if target_id.endswith("x86_64"):
                cmd.extend(["--engine-variant", variant])
            result = subprocess.run(cmd, cwd=work, timeout=180, capture_output=True, text=True)
            if variant == "v3" and not supports_v3:
                if not (result.returncode > 0 and "requested x86_64 engine variant" in result.stderr):
                    raise ValueError(f"self-test v3 did not reject the unsupported host: {result.returncode}\n"
                                     f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}")
                continue
            if result.returncode != 0:
                raise ValueError(f"self-test {target_id}/{language}/{variant} exited with {result.returncode}\n"
                                 f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}")
            report = read_json(report_path)
            check_smoke_report(report, target_id, language, variant)
            if variant == "auto" and target_id.endswith("x86_64"):
                supports_v3 = report["host_supports_x86_64_v3"]


def publish_desktop_draft(tag: str, repo: str, artifacts_dir: Path, repo_root: Path, *, runner=dist.run_checked, output_runner=dist.tool_output) -> None:
    meta = resolve_desktop_release(repo_root, tag=tag)
    sums = desktop_checksums(artifacts_dir, meta["version"])

    def release_state() -> str:
        listing = output_runner("gh", "api", "--paginate", f"repos/{repo}/releases?per_page=100",
                                "--jq", ".[] | [.tag_name, .draft] | @tsv")
        return parse_release_state(listing, tag)

    state = release_state()
    if state == "published":
        raise ValueError(f"release already published: {tag}")
    if state == "absent":
        notes = f"""GPLv3 section 6(d) Corresponding Source: https://github.com/{repo}/tree/{tag}

Standard NNUE SHA-256: `{STANDARD_NET_SHA256}`

- Windows: extract the ZIP and launch minase-desktop.exe (WebView2 Runtime required; SmartScreen More info > Run anyway).
- macOS: extract the ZIP, open the DMG, copy Minase.app to /Applications or another directory path without symlinks, and allow it in Privacy & Security if Gatekeeper prompts.
- Linux: extract with unzip and run bin/minase-desktop (glibc 2.39+, WebKitGTK 4.1).
"""
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "release-notes.md"
            path.write_text(notes, encoding="utf-8")
            cmd = ["gh", "release", "create", tag, "--repo", repo, "--draft", "--verify-tag",
                   "--title", meta["title"], "--notes-file", path]
            if meta["prerelease"] == "true":
                cmd.append("--prerelease")
            runner(cmd)
    archives = [artifacts_dir / archive_name(target, meta["version"]) for target in DESKTOP_TARGETS]
    if release_state() != "draft":
        raise ValueError(f"release is no longer a draft: {tag}")
    runner(["gh", "release", "upload", tag, *archives, sums, "--repo", repo, "--clobber"])
    release = json.loads(output_runner("gh", "release", "view", tag, "--repo", repo, "--json", "isDraft,assets"))
    expected_assets = {path.name for path in [*archives, sums]}
    if not isinstance(release, dict) or release.get("isDraft") is not True:
        raise ValueError(f"release is not a draft: {release!r}")
    assets = release.get("assets")
    if (not isinstance(assets, list)
            or any(not isinstance(asset, dict) or not isinstance(asset.get("name"), str) for asset in assets)
            or {asset["name"] for asset in assets} != expected_assets):
        raise ValueError(f"release assets do not match the expected files: {assets!r}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    resolve = sub.add_parser("resolve")
    resolve.add_argument("--tag")
    resolve.add_argument("--github-output", type=Path)
    mat = sub.add_parser("matrix")
    mat.add_argument("--github-output", type=Path)
    build = sub.add_parser("build-archive")
    smoke = sub.add_parser("smoke")
    for cmd in (build, smoke):
        cmd.add_argument("--target", required=True, choices=DESKTOP_TARGETS)
        cmd.add_argument("--version", required=True)
    build.add_argument("--out-dir", type=Path, required=True)
    build.add_argument("--net-source", type=Path)
    smoke.add_argument("--artifacts-dir", type=Path, required=True)
    smoke.add_argument("--extract-to", type=Path, required=True)
    smoke.add_argument("--xvfb", action="store_true")
    sums = sub.add_parser("checksums")
    sums.add_argument("--artifacts-dir", type=Path, required=True)
    sums.add_argument("--version", required=True)
    publish = sub.add_parser("publish-draft")
    publish.add_argument("--tag", required=True)
    publish.add_argument("--repo", required=True)
    publish.add_argument("--artifacts-dir", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "resolve":
            for key, value in resolve_desktop_release(ROOT, tag=args.tag).items():
                dist.write_output(args.github_output, key, value)
        elif args.command == "matrix":
            dist.write_output(args.github_output, "matrix", json.dumps(matrix(), separators=(",", ":")))
        elif args.command == "build-archive":
            print(build_desktop_archive(args.target, args.version, args.out_dir, net_source=args.net_source))
        elif args.command == "smoke":
            run_desktop_smoke(args.target, args.version, args.artifacts_dir, args.extract_to, use_xvfb=args.xvfb)
        elif args.command == "checksums":
            print(desktop_checksums(args.artifacts_dir, args.version))
        else:
            publish_desktop_draft(args.tag, args.repo, args.artifacts_dir, ROOT)
    except (ValueError, OSError, subprocess.SubprocessError, KeyError, zipfile.BadZipFile) as error:
        parser.exit(1, f"{error}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
