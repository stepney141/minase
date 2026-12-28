#!/usr/bin/env python3
"""Build settings, dependency policy and archive handling for binary releases."""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import zipfile
import zlib
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType

ROOT = Path(__file__).resolve().parents[2]
TEMPLATES = Path(__file__).with_name("dist")


@dataclass(frozen=True)
class Target:
    rust_target: str
    cpu: str
    build_runner: str
    verify_runner: str
    archive_format: str
    extra_flags: str = ""
    deployment_target: str = ""
    image: str = ""
    qemu_cpu: str = ""

    @property
    def exe_name(self) -> str:
        return "minase.exe" if self.rust_target.endswith("-msvc") else "minase"


TARGETS = MappingProxyType({
    "windows-x86_64-sse42": Target("x86_64-pc-windows-msvc", "x86-64-v2", "windows-latest", "windows-latest", "zip", "-C target-feature=+crt-static"),
    "windows-x86_64-avx2": Target("x86_64-pc-windows-msvc", "x86-64-v3", "windows-latest", "windows-latest", "zip", "-C target-feature=+crt-static"),
    "windows-aarch64": Target("aarch64-pc-windows-msvc", "generic", "windows-11-arm", "windows-11-arm", "zip", "-C target-feature=+crt-static"),
    "macos-aarch64": Target("aarch64-apple-darwin", "apple-m1", "macos-15", "macos-15", "zip", deployment_target="11.0"),
    "macos-x86_64-sse42": Target("x86_64-apple-darwin", "x86-64-v2", "macos-15-intel", "macos-15-intel", "zip", deployment_target="11.0"),
    "macos-x86_64-avx2": Target("x86_64-apple-darwin", "x86-64-v3", "macos-15-intel", "macos-15-intel", "zip", deployment_target="11.0"),
    "linux-x86_64-sse42": Target("x86_64-unknown-linux-gnu", "x86-64-v2", "ubuntu-24.04", "ubuntu-24.04", "tar.gz", image="quay.io/pypa/manylinux_2_28_x86_64", qemu_cpu="Nehalem"),
    "linux-x86_64-avx2": Target("x86_64-unknown-linux-gnu", "x86-64-v3", "ubuntu-24.04", "ubuntu-24.04", "tar.gz", image="quay.io/pypa/manylinux_2_28_x86_64", qemu_cpu="Haswell-noTSX"),
    "linux-aarch64": Target("aarch64-unknown-linux-gnu", "generic", "ubuntu-24.04-arm", "ubuntu-24.04-arm", "tar.gz", image="quay.io/pypa/manylinux_2_28_aarch64"),
})

WINDOWS_DLLS = frozenset({
    "kernel32.dll", "ntdll.dll", "bcryptprimitives.dll", "advapi32.dll",
    "api-ms-win-core-synch-l1-2-0.dll",
})
LINUX_LIBRARIES = frozenset({
    "libc.so.6", "libm.so.6", "libpthread.so.0", "libdl.so.2", "libgcc_s.so.1",
    "ld-linux-x86-64.so.2", "ld-linux-aarch64.so.1",
})
COPYING = "COPYING"
CORE_LICENSE = "LICENSE-MIT-minase-core"
NOTICE = "NOTICE.txt"
THIRD_PARTY = "THIRD-PARTY-LICENSES.txt"
README = "README-BINARY.txt"


def parse_version(version: str) -> str:
    number = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"{number}\.{number}\.{number}(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?", version):
        raise ValueError(f"invalid version: {version!r}")
    return version


def matrix() -> dict:
    fields = ("rust_target", "build_runner", "verify_runner", "image", "qemu_cpu", "exe_name")
    return {"include": [dict(id=key, **{field: getattr(target, field) for field in fields})
                        for key, target in TARGETS.items()]}


def build_env(target: Target, environ) -> dict[str, str]:
    if "CARGO_ENCODED_RUSTFLAGS" in environ:
        raise ValueError("CARGO_ENCODED_RUSTFLAGS must not be set")
    flags = [f"-C target-cpu={target.cpu}", "-C llvm-args=-inline-threshold=1000"]
    if target.extra_flags:
        flags.insert(1, target.extra_flags)
    env = {"RUSTFLAGS": " ".join(flags), "RUST_TARGET": target.rust_target}
    if target.deployment_target:
        env["MACOSX_DEPLOYMENT_TARGET"] = target.deployment_target
    return env


def forbidden_dependency(name: str) -> bool:
    basename = name.rsplit("/", 1)[-1].lower()
    return "onnxruntime" in name.lower() or basename.startswith(
        ("vcruntime", "msvcp", "ucrtbase", "api-ms-win-crt-")
    )


def linux_violations(private_headers: str, symbols: str) -> list[str]:
    if not re.search(r"(?m)^Dynamic Section:\s*$", private_headers):
        raise ValueError("objdump -p output has no dynamic section")
    if not re.search(r"(?m)^DYNAMIC SYMBOL TABLE:\s*$", symbols):
        raise ValueError("objdump -T output has no dynamic symbol table")
    names = []
    for line in private_headers.splitlines():
        if re.match(r"^\s*NEEDED\b", line):
            match = re.fullmatch(r"\s*NEEDED[ \t]+(\S+)[ \t]*", line)
            if not match:
                raise ValueError(f"malformed objdump NEEDED entry: {line!r}")
            names.append(match[1])
    if not names:
        raise ValueError("objdump -p output has no NEEDED libraries")
    violations = [name for name in names if name not in LINUX_LIBRARIES or forbidden_dependency(name)]
    versions = set()
    for line in symbols.splitlines():
        if "*UND*" in line:
            versions.update(re.findall(r"(?<!\S)\(?GLIBC_([A-Za-z0-9_.]+)\)?(?=\s|$)", line))
    found_version = False
    for version in versions:
        if re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", version):
            found_version = True
            if tuple(map(int, version.split("."))) <= (2, 28):
                continue
        violations.append(f"GLIBC_{version}")
    if not found_version:
        raise ValueError("objdump -T output has no GLIBC symbol versions")
    return sorted(set(violations))


def macos_violations(output: str) -> list[str]:
    header, _, body = output.partition("\n")
    lines = [line for line in body.splitlines() if line.strip()]
    if not header.rstrip().endswith(":") or not lines:
        raise ValueError("otool -L output has no library listing")
    violations = []
    for line in lines:
        match = re.fullmatch(r"\s+(.+) \(compatibility version [^,]+, current version [^)]+\)", line)
        if not match:
            raise ValueError(f"malformed otool library entry: {line!r}")
        name = match[1]
        if not name.startswith(("/usr/lib/", "/System/Library/")) or ".." in name.split("/") or forbidden_dependency(name):
            violations.append(name)
    return violations


def windows_violations(output: str) -> list[str]:
    _, marker, entries = output.partition("Image has the following dependencies:")
    block, summary, _ = entries.partition("Summary")
    names = block.split()
    if not marker or not summary or not names or not all(name.lower().endswith(".dll") for name in names):
        raise ValueError("malformed dumpbin dependency listing")
    return [name for name in names if forbidden_dependency(name) or name.lower() not in WINDOWS_DLLS]


def tool_output(*command: str | Path) -> str:
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(f"{command[0]} exited with status {result.returncode}: {result.stderr.strip()}")
    return result.stdout


def check_deps(target: Target, binary: Path, dumpbin: Path | None) -> None:
    binary = binary.resolve(strict=True)
    if target.exe_name == "minase.exe":
        if dumpbin is None:
            raise ValueError("--dumpbin is required for Windows targets")
        violations = windows_violations(tool_output(dumpbin.resolve(strict=True), "/dependents", binary))
    elif target.deployment_target:
        violations = macos_violations(tool_output("otool", "-L", binary))
    else:
        violations = linux_violations(tool_output("objdump", "-p", binary), tool_output("objdump", "-T", binary))
    if violations:
        raise ValueError("disallowed dependencies: " + ", ".join(violations))


def archive_base(target_id: str, version: str) -> str:
    return f"minase-v{version}-{target_id}"


def archive_name(target_id: str, version: str) -> str:
    return f"{archive_base(target_id, version)}.{TARGETS[target_id].archive_format}"


def package(target_id: str, version: str, binary: Path, licenses: Path, out_dir: Path) -> Path:
    target = TARGETS[target_id]
    base = archive_base(target_id, version)
    v2 = "SSE3, SSSE3, SSE4.1, SSE4.2, POPCNT, CMPXCHG16B, LAHF-SAHF"
    requirements = {
        "x86-64-v2": v2,
        "x86-64-v3": v2 + ", AVX, AVX2, BMI1, BMI2, FMA, F16C, LZCNT, MOVBE, OSXSAVE",
        "apple-m1": "Apple Silicon",
        "generic": "ARMv8 (64-bit)",
    }
    settings = dict(version=version, target_id=target_id, cpu_requirements=requirements[target.cpu],
                    exe_name=target.exe_name)
    sources = {
        target.exe_name: binary,
        COPYING: ROOT / "crates/minase/COPYING",
        CORE_LICENSE: ROOT / "crates/minase-core/LICENSE-MIT",
        THIRD_PARTY: licenses,
        **{name: (TEMPLATES / name).read_text(encoding="utf-8").format(**settings).encode("utf-8")
           for name in (NOTICE, README)},
    }
    for source in sources.values():
        if isinstance(source, Path) and not source.is_file():
            raise ValueError(f"not a regular input file: {source}")
    out_dir.mkdir(parents=True, exist_ok=True)
    archive = out_dir / archive_name(target_id, version)

    def members():
        for name, source in sorted(sources.items()):
            mode = 0o755 if name == "minase" else 0o644
            if isinstance(source, Path):
                with source.open("rb") as stream:
                    yield f"{base}/{name}", mode, os.fstat(stream.fileno()).st_size, stream
            else:
                with io.BytesIO(source) as stream:
                    yield f"{base}/{name}", mode, len(source), stream

    if target.archive_format == "zip":
        with zipfile.ZipFile(archive, "w") as zf:
            for name, mode, size, stream in members():
                entry = zipfile.ZipInfo(name)
                entry.create_system = 3  # Unix permissions, including on Windows builders.
                entry.external_attr = (stat.S_IFREG | mode) << 16
                entry.compress_type = zipfile.ZIP_DEFLATED
                entry.file_size = size
                with zf.open(entry, "w") as dest:
                    shutil.copyfileobj(stream, dest)
    else:
        with archive.open("wb") as file, gzip.GzipFile(filename="", fileobj=file, mode="wb", mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w|") as tf:
                for name, mode, size, stream in members():
                    entry = tarfile.TarInfo(name)
                    entry.mode = mode
                    entry.size = size
                    tf.addfile(entry, stream)
    return archive


def verify_members(entries, base: str, exe_name: str) -> None:
    expected = {f"{base}/{name}" for name in (exe_name, COPYING, CORE_LICENSE, NOTICE, THIRD_PARTY, README)}
    actual = set()
    seen_root = False
    for name, directory, regular, mode in entries:
        if directory and name in (base, f"{base}/") and not seen_root:
            seen_root = True
            continue
        if not regular or name not in expected or name in actual:
            raise ValueError(f"unexpected, unsafe or duplicate archive member: {name!r}")
        if name == f"{base}/minase" and not mode & stat.S_IXUSR:
            raise ValueError(f"missing executable permission: {name}")
        actual.add(name)
    if missing := expected - actual:
        raise ValueError("missing archive members: " + ", ".join(sorted(missing)))


def verify_archive(target_id: str, version: str, archive: Path, extract_to: Path) -> Path:
    expected_name = archive_name(target_id, version)
    if archive.name != expected_name:
        raise ValueError(f"expected archive named {expected_name!r}, got {archive.name!r}")
    target = TARGETS[target_id]
    base = archive_base(target_id, version)
    root = extract_to / base

    def extract(name: str, stream, mode: int) -> None:
        # Only validated members are written, under a newly created directory.
        dest = root / name.rsplit("/", 1)[1]
        with stream, dest.open("xb") as output:
            shutil.copyfileobj(stream, output)
        dest.chmod(0o644 | (mode & 0o111))

    if target.archive_format == "zip":
        with zipfile.ZipFile(archive) as zf:
            entries = zf.infolist()

            def zip_members():
                for entry in entries:
                    mode = entry.external_attr >> 16
                    kind = stat.S_IFMT(mode)
                    regular = not entry.is_dir() and kind in (0, stat.S_IFREG)
                    if entry.orig_filename == f"{base}/minase":
                        regular = entry.create_system == 3 and kind == stat.S_IFREG
                    yield entry.orig_filename, entry.is_dir(), regular, mode

            verify_members(zip_members(), base, target.exe_name)
            root.mkdir(parents=True)
            for entry in entries:
                if not entry.is_dir():
                    extract(entry.filename, zf.open(entry), entry.external_attr >> 16)
    else:
        with tarfile.open(archive, "r:gz") as tf:
            entries = tf.getmembers()
            verify_members(((e.name, e.isdir(), e.isfile(), e.mode) for e in entries), base, target.exe_name)
            root.mkdir(parents=True)
            for entry in entries:
                if entry.isfile():
                    extract(entry.name, tf.extractfile(entry), entry.mode)
    return root / target.exe_name


def checksums(directory: Path, version: str) -> None:
    expected = {archive_name(target_id, version) for target_id in TARGETS}
    entries = list(directory.iterdir())
    actual = {entry.name for entry in entries}
    issues = sorted((expected ^ actual) | {e.name for e in entries if e.is_symlink() or not e.is_file()})
    if issues:
        raise ValueError("unexpected or missing release files: " + ", ".join(issues))
    lines = []
    for name in sorted(expected):
        with (directory / name).open("rb") as archive:
            lines.append(f"{hashlib.file_digest(archive, 'sha256').hexdigest()}  {name}\n")
    (directory / "SHA256SUMS.txt").write_text("".join(lines), encoding="ascii", newline="\n")


class ArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        self.exit(2, f"{self.prog}: error: {message}\n")


def main(argv: list[str] | None = None) -> int:
    parser = ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("matrix")
    env = commands.add_parser("build-env")
    env.add_argument("--github-env", type=Path)
    deps = commands.add_parser("check-deps")
    pack = commands.add_parser("package")
    pack.add_argument("--binary", type=Path, required=True)
    pack.add_argument("--third-party-licenses", type=Path, required=True)
    pack.add_argument("--out-dir", type=Path, required=True)
    verify = commands.add_parser("verify-archive")
    verify.add_argument("--archive", type=Path, required=True)
    verify.add_argument("--extract-to", type=Path, required=True)
    sums = commands.add_parser("checksums")
    sums.add_argument("directory", type=Path)
    for command in (env, deps, pack, verify):
        command.add_argument("target_id", choices=TARGETS)
    deps.add_argument("binary", type=Path)
    deps.add_argument("--dumpbin", type=Path)
    for command in (pack, verify, sums):
        command.add_argument("--version", type=parse_version, required=True)
    args = parser.parse_args(argv)
    try:
        match args.command:
            case "matrix":
                print(json.dumps(matrix()))
            case "build-env":
                text = "".join(f"{k}={v}\n" for k, v in build_env(TARGETS[args.target_id], os.environ).items())
                if args.github_env is None:
                    print(text, end="")
                else:
                    with args.github_env.open("a", encoding="utf-8", newline="\n") as file:
                        file.write(text)
            case "check-deps":
                check_deps(TARGETS[args.target_id], args.binary, args.dumpbin)
            case "package":
                print(package(args.target_id, args.version, args.binary, args.third_party_licenses, args.out_dir))
            case "verify-archive":
                print(verify_archive(args.target_id, args.version, args.archive, args.extract_to))
            case "checksums":
                checksums(args.directory, args.version)
    except (ValueError, OSError, EOFError, RuntimeError, tarfile.TarError, zipfile.BadZipFile, zlib.error) as exc:
        parser.error(" ".join(str(exc).splitlines()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
