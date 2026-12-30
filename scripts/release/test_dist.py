#!/usr/bin/env python3
"""Tests for distribution policy using small synthetic inputs."""

import contextlib
import io
import json
import os
import stat
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import dist

VERSION = "3.0.0-rc.1"
# Values from the release plan's target matrix.
ROWS = (
    ("windows-x86_64-sse42", "x86_64-pc-windows-msvc", "x86-64-v2", "windows-latest", "zip"),
    ("windows-x86_64-avx2", "x86_64-pc-windows-msvc", "x86-64-v3", "windows-latest", "zip"),
    ("windows-aarch64", "aarch64-pc-windows-msvc", "generic", "windows-11-arm", "zip"),
    ("macos-aarch64", "aarch64-apple-darwin", "apple-m1", "macos-15", "zip"),
    ("macos-x86_64-sse42", "x86_64-apple-darwin", "x86-64-v2", "macos-15-intel", "zip"),
    ("macos-x86_64-avx2", "x86_64-apple-darwin", "x86-64-v3", "macos-15-intel", "zip"),
    ("linux-x86_64-sse42", "x86_64-unknown-linux-gnu", "x86-64-v2", "ubuntu-24.04", "tar.gz"),
    ("linux-x86_64-avx2", "x86_64-unknown-linux-gnu", "x86-64-v3", "ubuntu-24.04", "tar.gz"),
    ("linux-aarch64", "aarch64-unknown-linux-gnu", "generic", "ubuntu-24.04-arm", "tar.gz"),
)
FILES = ("minase", "COPYING", "LICENSE-MIT-minase-core", "NOTICE.txt",
         "THIRD-PARTY-LICENSES.txt", "README-BINARY.txt")
FORMATS = (("linux-aarch64", "tar.gz"), ("macos-aarch64", "zip"))


class TargetTests(unittest.TestCase):
    def test_build_environment(self):
        for target_id, triple, cpu, _, _ in ROWS:
            with self.subTest(target=target_id):
                extra = " -C target-feature=+crt-static" if target_id.startswith("windows") else ""
                expected = {"RUST_TARGET": triple,
                            "RUSTFLAGS": f"-C target-cpu={cpu}{extra} -C llvm-args=-inline-threshold=1000"}
                if target_id.startswith("macos"):
                    expected["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
                self.assertEqual(dist.build_env(dist.TARGETS[target_id], {}), expected)

    def test_matrix_and_names(self):
        expected = []
        for target_id, triple, _, runner, extension in ROWS:
            qemu = {"linux-x86_64-sse42": "Nehalem", "linux-x86_64-avx2": "Haswell-noTSX"}.get(target_id, "")
            expected.append(dict(id=target_id, rust_target=triple, build_runner=runner,
                                 verify_runner=runner, qemu_cpu=qemu))
            self.assertEqual(dist.archive_name(target_id, VERSION), f"minase-v{VERSION}-{target_id}.{extension}")
        self.assertEqual(sorted(dist.matrix()["include"], key=lambda row: row["id"]),
                         sorted(expected, key=lambda row: row["id"]))

    def test_unknown_target(self):
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as exc:
            dist.main(["build-archive", "linux-unknown", "--version", VERSION, "--out-dir", "out"])
        self.assertNotEqual(exc.exception.code, 0)
        self.assertIn("linux-unknown", stderr.getvalue())

    def test_encoded_flags_even_if_empty(self):
        with self.assertRaisesRegex(ValueError, "CARGO_ENCODED_RUSTFLAGS"):
            dist.build_env(dist.TARGETS["linux-aarch64"], {"CARGO_ENCODED_RUSTFLAGS": ""})

    def test_version_syntax(self):
        for version in ("3.9.0", "3.0.0-rc.1"):
            self.assertEqual(dist.parse_version(version), version)
        for version in ("v3.9.0", "3.9", "3.9.0-", "3.9.0/rc", "3.9.0\n"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                dist.parse_version(version)


class CommandLineTests(unittest.TestCase):
    def run_dist(self, *args):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(dist.main(list(args)), 0)
        return output.getvalue().strip()

    def test_matrix_command_outputs_stdout_and_github_output(self):
        matrix = json.loads(self.run_dist("matrix"))
        self.assertEqual({target["id"] for target in matrix["include"]}, {row[0] for row in ROWS})
        with tempfile.TemporaryDirectory() as tmp:
            gh_output = Path(tmp) / "github-output"
            self.assertEqual(self.run_dist("matrix", "--github-output", str(gh_output)), "")
            line = gh_output.read_text(encoding="utf-8")
            self.assertTrue(line.startswith("matrix="))
            self.assertEqual(json.loads(line.removeprefix("matrix=")), matrix)

    def test_build_archive_cli_writes_github_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out_dir = root / "artifacts"
            gh_output = root / "github-output"
            fake_archive = out_dir / f"minase-v{VERSION}-linux-aarch64.tar.gz"
            with patch.object(dist, "build_archive", return_value=fake_archive) as mock_build:
                self.run_dist(
                    "build-archive", "linux-aarch64", "--version", VERSION,
                    "--out-dir", str(out_dir), "--github-output", str(gh_output),
                )
            mock_build.assert_called_once_with("linux-aarch64", VERSION, out_dir)
            self.assertEqual(gh_output.read_text(encoding="utf-8"), f"archive={fake_archive}\n")

    def test_smoke_cli_invokes_run_smoke(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with patch.object(dist, "run_smoke") as mock_smoke:
                self.run_dist(
                    "smoke", "linux-x86_64-sse42", "--version", VERSION,
                    "--artifacts-dir", str(root / "artifacts"),
                    "--extract-to", str(root / "unpacked"),
                    "--net", str(root / "net.bin"),
                )
            mock_smoke.assert_called_once_with(
                "linux-x86_64-sse42", VERSION, root / "artifacts", root / "unpacked", root / "net.bin",
            )


class BuildAndSmokeTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_find_dumpbin_discovers_executable_and_rejects_missing_parts(self):
        with self.assertRaisesRegex(ValueError, "ProgramFiles\\(x86\\)"):
            dist.find_dumpbin({})

        pf = self.root / "ProgramFilesX86"
        with self.assertRaisesRegex(ValueError, "vswhere.exe not found"):
            dist.find_dumpbin({"ProgramFiles(x86)": str(pf)})

        vswhere = pf / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
        vswhere.parent.mkdir(parents=True)
        vswhere.write_bytes(b"vswhere")

        with self.assertRaisesRegex(ValueError, "did not find dumpbin.exe"):
            dist.find_dumpbin({"ProgramFiles(x86)": str(pf)}, runner=lambda *_: "\n")

        missing_dumpbin = self.root / "missing-dumpbin.exe"
        with self.assertRaisesRegex(ValueError, "not a file"):
            dist.find_dumpbin({"ProgramFiles(x86)": str(pf)}, runner=lambda *_: f"{missing_dumpbin}\n")

        real_dumpbin = self.root / "dumpbin.exe"
        real_dumpbin.write_bytes(b"dumpbin")
        seen = []

        def fake_runner(*args):
            seen.append(args)
            return f"  {real_dumpbin}  \r\nsecond.exe\r\n"

        found = dist.find_dumpbin({"ProgramFiles(x86)": str(pf)}, runner=fake_runner)
        self.assertEqual(found, real_dumpbin)
        self.assertEqual(seen[0][0], vswhere)
        self.assertIn("-find", seen[0])

    def test_build_binary_uses_docker_for_linux_and_cargo_for_host_targets(self):
        calls = []

        def recorder(cmd, *, cwd=None, env=None):
            calls.append(([str(x) for x in cmd], cwd, env))

        linux_bin = dist.build_binary(dist.TARGETS["linux-x86_64-avx2"], {"PATH": "/bin"}, runner=recorder)
        self.assertEqual(linux_bin, dist.ROOT / "target/x86_64-unknown-linux-gnu/release/minase")
        linux_cmd, linux_cwd, linux_env = calls[-1]
        self.assertEqual(linux_cmd[:3], ["docker", "run", "--rm"])
        self.assertIn("quay.io/pypa/manylinux_2_28_x86_64", linux_cmd)
        self.assertIsNone(linux_cwd)
        self.assertEqual(linux_env["RUST_TARGET"], "x86_64-unknown-linux-gnu")
        self.assertIn("-C target-cpu=x86-64-v3", linux_env["RUSTFLAGS"])

        win_bin = dist.build_binary(dist.TARGETS["windows-aarch64"], {"PATH": "/bin"}, runner=recorder)
        self.assertEqual(win_bin, dist.ROOT / "target/aarch64-pc-windows-msvc/release/minase.exe")
        win_cmd, win_cwd, win_env = calls[-1]
        self.assertEqual(
            win_cmd,
            ["cargo", "build", "--locked", "--release", "-p", "minase", "--bin", "minase",
             "--target", "aarch64-pc-windows-msvc"],
        )
        self.assertEqual(win_cwd, dist.ROOT)
        self.assertIn("-C target-feature=+crt-static", win_env["RUSTFLAGS"])

    def test_build_archive_signs_only_macos_and_packages_output(self):
        for target_id, expect_codesign in (("macos-aarch64", True), ("linux-aarch64", False)):
            with self.subTest(target=target_id):
                events = []
                fake_binary = self.root / f"bin-{target_id}"
                fake_binary.write_bytes(b"exe")

                def fake_runner(cmd, *, cwd=None, env=None):
                    cmd_str = [str(x) for x in cmd]
                    events.append(cmd_str[0])
                    if cmd_str[:3] == ["cargo", "about", "generate"]:
                        out_index = cmd_str.index("-o") + 1
                        Path(cmd_str[out_index]).write_text("licenses\n", encoding="utf-8")

                def fake_dep_check(target, binary):
                    events.append(f"deps:{target.rust_target}:{binary.name}")

                with patch.object(dist, "build_binary", return_value=fake_binary):
                    archive = dist.build_archive(
                        target_id, VERSION, self.root / f"out-{target_id}",
                        environ={}, runner=fake_runner, dep_checker=fake_dep_check,
                    )

                self.assertTrue(archive.is_file())
                if expect_codesign:
                    self.assertEqual(events, ["codesign", "codesign", "deps:aarch64-apple-darwin:bin-macos-aarch64", "cargo"])
                else:
                    self.assertEqual(events, ["deps:aarch64-unknown-linux-gnu:bin-linux-aarch64", "cargo"])

    def test_run_smoke_validates_single_archive_and_runs_qemu_only_when_configured(self):
        binary = self.root / "minase"
        licenses = self.root / "licenses.txt"
        net = self.root / "net.bin"
        binary.write_bytes(b"exe")
        licenses.write_bytes(b"lic")
        net.write_bytes(b"net")

        empty_dir = self.root / "empty"
        empty_dir.mkdir()
        with self.assertRaisesRegex(ValueError, "exactly one distribution archive"):
            dist.run_smoke("linux-aarch64", VERSION, empty_dir, self.root / "ex0", net)

        two_files = self.root / "two"
        two_files.mkdir()
        (two_files / "a.tar.gz").write_bytes(b"a")
        (two_files / "b.tar.gz").write_bytes(b"b")
        with self.assertRaisesRegex(ValueError, "exactly one distribution archive"):
            dist.run_smoke("linux-aarch64", VERSION, two_files, self.root / "ex2", net)

        only_subdir = self.root / "subdir-only"
        (only_subdir / "nested").mkdir(parents=True)
        with self.assertRaisesRegex(ValueError, "exactly one distribution archive"):
            dist.run_smoke("linux-aarch64", VERSION, only_subdir, self.root / "ex-dir", net)

        for target_id, expected_qemu in (("linux-x86_64-sse42", "Nehalem"), ("linux-aarch64", None)):
            with self.subTest(target=target_id):
                artifacts = self.root / f"art-{target_id}"
                dist.package(target_id, VERSION, binary, licenses, artifacts)
                commands = []
                dist.run_smoke(
                    target_id, VERSION, artifacts, self.root / f"unpacked-{target_id}", net,
                    runner=lambda cmd: commands.append([str(x) for x in cmd]),
                )
                if expected_qemu is None:
                    self.assertEqual(len(commands), 1)
                    self.assertNotIn("--", commands[0])
                else:
                    self.assertEqual(len(commands), 2)
                    self.assertNotIn("--", commands[0])
                    self.assertEqual(commands[1][-4:], ["--", "qemu-x86_64", "-cpu", expected_qemu])


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_package_round_trip_and_reproducibility(self):
        binary = self.root / "binary"
        licenses = self.root / "licenses"
        binary.write_bytes(b"exe")
        licenses.write_bytes(b"licenses")
        for target, extension in (*FORMATS, ("windows-aarch64", "zip")):
            with self.subTest(target=target):
                args = (target, VERSION, binary, licenses)
                first = dist.package(*args, self.root / "first")
                second = dist.package(*args, self.root / "second")
                self.assertEqual(first.read_bytes(), second.read_bytes())
                base = f"minase-v{VERSION}-{target}"
                self.assertEqual(first.name, f"{base}.{extension}")
                exe = dist.verify_archive(target, VERSION, first, self.root / "unpacked")
                exe_name = "minase.exe" if target.startswith("windows") else "minase"
                self.assertEqual(exe, self.root / "unpacked" / base / exe_name)
                self.assertEqual(exe.read_bytes(), b"exe")
                self.assertEqual({p.name for p in exe.parent.iterdir()}, {*FILES[1:], exe_name})
                self.assertEqual((exe.parent / "THIRD-PARTY-LICENSES.txt").read_bytes(), b"licenses")
                if exe_name == "minase" and os.name != "nt":
                    self.assertEqual(exe.stat().st_mode & 0o777, 0o755)

    def make_archive(self, target, extension, change):
        base = f"minase-v{VERSION}-{target}"
        files = [(f"{base}/{name}", 0o755 if name == "minase" else 0o644) for name in FILES]
        if change == "missing":
            files.pop()
        elif change == "no execute":
            files[0] = (files[0][0], 0o644)
        elif change in ("valid", "non-Unix mode", "missing file type"):
            pass
        else:
            entry = {"extra": f"{base}/extra", "second root": "extra/README-BINARY.txt",
                     "escape": f"{base}/../../escape", "duplicate": files[0][0]}[change]
            files.append((entry, 0o644))
        path = self.root / f"{base}.{extension}"
        if extension == "zip":
            with zipfile.ZipFile(path, "w") as archive:
                for name, mode in files:
                    entry = zipfile.ZipInfo(name)
                    entry.create_system = 3
                    if name == files[0][0] and change == "non-Unix mode":
                        entry.create_system = 0
                    kind = 0 if name == files[0][0] and change == "missing file type" else stat.S_IFREG
                    entry.external_attr = (kind | mode) << 16
                    if change == "duplicate" and name == files[0][0] and name in archive.namelist():
                        with self.assertWarns(UserWarning):
                            archive.writestr(entry, b"x")
                    else:
                        archive.writestr(entry, b"x")
        else:
            with tarfile.open(path, "w:gz") as archive:
                for name, mode in files:
                    entry = tarfile.TarInfo(name)
                    entry.mode, entry.size = mode, 1
                    archive.addfile(entry, io.BytesIO(b"x"))
        return path

    def test_invalid_archives_do_not_extract(self):
        for target, extension in FORMATS:
            for change in ("missing", "extra", "no execute", "second root", "escape", "duplicate"):
                with self.subTest(target=target, change=change):
                    path = self.make_archive(target, extension, change)
                    destination = self.root / f"extract-{target}-{change}"
                    with self.assertRaises(ValueError):
                        dist.verify_archive(target, VERSION, path, destination)
                    self.assertFalse(destination.exists())
                    self.assertFalse((self.root / "escape").exists())

    def test_valid_members_cannot_be_under_wrong_archive_name(self):
        for target, extension in FORMATS:
            with self.subTest(target=target):
                archive = self.make_archive(target, extension, "valid")
                renamed = archive.rename(self.root / f"wrong.{extension}")
                with self.assertRaisesRegex(ValueError, "expected archive named"):
                    dist.verify_archive(target, VERSION, renamed, self.root / "extract")

    def test_zip_requires_unix_regular_executable_attributes(self):
        for change in ("non-Unix mode", "missing file type"):
            with self.subTest(change=change):
                archive = self.make_archive("macos-aarch64", "zip", change)
                with self.assertRaisesRegex(ValueError, "archive member"):
                    dist.verify_archive("macos-aarch64", VERSION, archive, self.root / f"extract-{change}")

    def test_checksums_accepts_hard_links_under_distinct_expected_names(self):
        names = sorted(f"minase-v{VERSION}-{target}.{extension}" for target, _, _, _, extension in ROWS)
        first = self.root / names[0]
        first.write_bytes(b"abc")
        for name in names[1:]:
            os.link(first, self.root / name)
        dist.checksums(self.root, VERSION)
        self.assertEqual([line.split("  ")[1] for line in (self.root / "SHA256SUMS.txt").read_text().splitlines()],
                         names)

    def test_checksums_requires_exact_set(self):
        for variation in ("missing", "extra", "renamed", "exact"):
            with self.subTest(variation=variation):
                directory = self.root / variation
                directory.mkdir()
                names = [f"minase-v{VERSION}-{target}.{extension}" for target, _, _, _, extension in ROWS]
                entries = names.copy()
                if variation == "missing":
                    entries.pop()
                elif variation == "extra":
                    entries.append("extra.tar.gz")
                elif variation == "renamed":
                    entries[-1] = "wrong.tar.gz"
                for name in entries:
                    (directory / name).write_bytes(b"abc")
                output = directory / "SHA256SUMS.txt"
                if variation == "exact":
                    dist.checksums(directory, VERSION)
                    digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                    self.assertEqual(output.read_text(), "".join(f"{digest}  {name}\n" for name in sorted(names)))
                else:
                    with self.assertRaises(ValueError):
                        dist.checksums(directory, VERSION)
                    self.assertFalse(output.exists())


class DependencyTests(unittest.TestCase):
    def test_linux_imports_and_glibc_limit(self):
        headers = "\nDynamic Section:\n  NEEDED               libc.so.6\n  NEEDED               libgcc_s.so.1\n"
        symbols = "\nDYNAMIC SYMBOL TABLE:\n00000000      DF *UND*  00000000 (GLIBC_{}) fcntl\n"
        for version, expected in (("2.17", []), ("2.28", []), ("2.29", ["GLIBC_2.29"])):
            self.assertEqual(dist.linux_violations(headers, symbols.format(version)), expected)
        self.assertEqual(dist.linux_violations(headers + "  NEEDED libonnxruntime.so.1\n", symbols.format("2.28")),
                         ["libonnxruntime.so.1"])

    def test_linux_rejects_malformed_needed_alongside_valid_library(self):
        headers = "Dynamic Section:\n  NEEDED libc.so.6\n  NEEDED libm.so.6 extra\n"
        symbols = "DYNAMIC SYMBOL TABLE:\n00000000 DF *UND* 00000000 (GLIBC_2.28) fcntl\n"
        with self.assertRaisesRegex(ValueError, "malformed .*NEEDED"):
            dist.linux_violations(headers, symbols)

    def test_linux_requires_version_info_for_imported_symbols(self):
        headers = "Dynamic Section:\n  NEEDED libc.so.6\n"
        symbols = "DYNAMIC SYMBOL TABLE:\n00000000 DF *UND* 00000000 Base fcntl\n"
        with self.assertRaisesRegex(ValueError, "no GLIBC symbol versions"):
            dist.linux_violations(headers, symbols)

    def test_linux_checks_glibc_version_even_with_additional_columns(self):
        headers = "Dynamic Section:\n  NEEDED libc.so.6\n"
        symbols = (
            "DYNAMIC SYMBOL TABLE:\n"
            "00000000 DF *UND* 00000000 (GLIBC_2.28) stat\n"
            "00000000 DF *UND* 00000000 (GLIBC_2.29) fcntl extra\n"
        )
        self.assertEqual(dist.linux_violations(headers, symbols), ["GLIBC_2.29"])

    def test_macos_system_paths_only(self):
        for name, expected in (("/usr/lib/libSystem.B.dylib", []), ("/System/Library/libX.dylib", []),
                               ("/opt/homebrew/lib/libX.dylib", ["/opt/homebrew/lib/libX.dylib"]),
                               ("/usr/lib/libonnxruntime.dylib", ["/usr/lib/libonnxruntime.dylib"])):
            output = f"minase:\n\t{name} (compatibility version 1.0.0, current version 1.2.0)\n"
            self.assertEqual(dist.macos_violations(output), expected)

    def test_windows_only_known_system_dlls(self):
        output = (
            "Dump of file minase.exe\n  Image has the following dependencies:\n\n"
            "    KERNEL32.DLL\n    ntdll.dll\n    bcryptprimitives.dll\n"
            "    advapi32.dll\n    api-ms-win-core-synch-l1-2-0.dll\n{}\n  Summary\n"
        )
        self.assertEqual(dist.windows_violations(output.format("")), [])
        for dll in ("VCRUNTIME140.dll", "MSVCP140.dll", "ucrtbase.dll", "api-ms-win-crt-runtime-l1-1-0.dll",
                    "Mystery.dll", "api-ms-win-core-file-l1-1-0.dll", "api-ms-win-core-onnxruntime.dll",
                    "bcrypt.dll", "userenv.dll", "ws2_32.dll"):
            self.assertEqual(dist.windows_violations(output.format(f"    {dll}")), [dll])

    def test_check_deps_auto_discovers_dumpbin_on_windows_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            exe = root / "minase.exe"
            exe.write_bytes(b"mz")
            pf = root / "pf"
            vswhere = pf / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
            vswhere.parent.mkdir(parents=True)
            vswhere.write_bytes(b"vs")
            dumpbin = root / "dumpbin.exe"
            dumpbin.write_bytes(b"db")
            seen = []

            def fake_runner(*args):
                seen.append(args)
                if args[0] == vswhere:
                    return f"{dumpbin}\n"
                return "Image has the following dependencies:\n    kernel32.dll\nSummary\n"

            dist.check_deps(
                dist.TARGETS["windows-aarch64"], exe,
                environ={"ProgramFiles(x86)": str(pf)}, runner=fake_runner,
            )
            self.assertEqual(seen[1], (dumpbin, "/dependents", exe.resolve()))


if __name__ == "__main__":
    unittest.main()
