#!/usr/bin/env python3
"""Fast unit tests for the desktop architecture probe scripts."""

import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from collections.abc import Mapping
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True

import ci_probe
import measure_build_times
import measure_local


class ClearBinariesTests(unittest.TestCase):
    def setUp(self):
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.object(ci_probe, "BINARIES", self.directory))
        self.names = (
            "minase-v2-x86_64-pc-windows-msvc.exe", "minase-v3-x86_64-pc-windows-msvc.exe",
            "minase-aarch64-pc-windows-msvc.exe", "minase-aarch64-apple-darwin",
            "minase-v2-x86_64-apple-darwin", "minase-v3-x86_64-apple-darwin",
            "minase-v2-x86_64-unknown-linux-gnu", "minase-v3-x86_64-unknown-linux-gnu",
            "minase-aarch64-unknown-linux-gnu",
        )
        for name in self.names:
            (self.directory / name).write_bytes(b"binary")

    def test_removes_only_expected_binaries(self):
        ci_probe.clear_binaries()
        self.assertEqual(list(self.directory.iterdir()), [])

    def test_unknown_file_preserves_every_entry(self):
        for name in ("notes.txt", "minase-backup", "minase-local.exe"):
            with self.subTest(name=name):
                unknown = self.directory / name
                unknown.write_bytes(b"keep")
                with self.assertRaisesRegex(RuntimeError, name):
                    ci_probe.clear_binaries()
                self.assertEqual({path.name: path.read_bytes() for path in self.directory.iterdir()},
                                 {**dict.fromkeys(self.names, b"binary"), name: b"keep"})
                unknown.unlink()

    def test_directory_preserves_every_entry(self):
        unknown = self.directory / self.names[0]
        unknown.unlink()
        unknown.mkdir()
        (unknown / "nested").write_bytes(b"keep")
        with self.assertRaisesRegex(RuntimeError, self.names[0]):
            ci_probe.clear_binaries()
        self.assertEqual({path.name for path in self.directory.iterdir()},
                         {*self.names, unknown.name})
        self.assertEqual((unknown / "nested").read_bytes(), b"keep")
        for name in self.names[1:]:
            self.assertEqual((self.directory / name).read_bytes(), b"binary")

    @unittest.skipIf(os.name == "nt", "creating symlinks requires Windows privileges")
    def test_symlink_preserves_every_entry(self):
        link = self.directory / self.names[0]
        link.unlink()
        link.symlink_to(self.directory / self.names[1])
        with self.assertRaisesRegex(RuntimeError, self.names[0]):
            ci_probe.clear_binaries()
        self.assertTrue(link.is_symlink())
        for name in self.names:
            self.assertEqual((self.directory / name).read_bytes(), b"binary")


class SidecarBuildTests(unittest.TestCase):
    @unittest.skipIf(os.name == "nt", "creating symlinks requires Windows privileges")
    def test_sidecar_build_uses_resolved_target_directory(self):
        target_id = "macos-aarch64"
        target = ci_probe.dist.TARGETS[target_id]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            real = root / "real"
            real.mkdir()
            link = root / "link"
            link.symlink_to(real, target_is_directory=True)

            def build(args, *, cwd, env):
                target_dir = Path(env["CARGO_TARGET_DIR"])
                self.assertEqual(target_dir.parent, real)
                binary = target_dir / target.rust_target / "release" / target.exe_name
                binary.parent.mkdir(parents=True)
                binary.write_bytes(b"engine")
                return {"elapsed_sec": 2.0}

            with (patch.object(tempfile, "tempdir", str(link)),
                  patch.object(ci_probe, "BINARIES", root / "binaries"),
                  patch.object(ci_probe, "command", side_effect=build),
                  patch.object(ci_probe.dist, "check_deps") as check_deps,
                  patch.object(ci_probe.dist, "sign_macos")):
                record = {}
                ci_probe.build_sidecars([(target_id, target)], {}, record)
            binary = check_deps.call_args.args[1]
            self.assertEqual(binary.parents[3], real)
            self.assertTrue(record[target_id]["dependencies_passed"])

    def test_windows_dumpbin_receives_case_insensitive_environment(self):
        # A Windows os._Environ iterates uppercase keys but looks them up case-insensitively.
        class WindowsEnvironment(Mapping):
            def __init__(self, values):
                self.values = values

            def __getitem__(self, key):
                return self.values[key.upper()]

            def __iter__(self):
                return iter(self.values)

            def __len__(self):
                return len(self.values)

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            vswhere = root / "Microsoft Visual Studio/Installer/vswhere.exe"
            vswhere.parent.mkdir(parents=True)
            vswhere.touch()
            dumpbin = root / "dumpbin.exe"
            dumpbin.touch()
            env = WindowsEnvironment({"PROGRAMFILES(X86)": str(root)})
            target_id = "windows-x86_64-sse42"
            target = ci_probe.dist.TARGETS[target_id]

            def build(args, *, cwd, env):
                binary = Path(env["CARGO_TARGET_DIR"]) / target.rust_target / "release/minase.exe"
                binary.parent.mkdir(parents=True)
                binary.write_bytes(b"engine")
                return {"elapsed_sec": 2.0}

            def output(*args):
                if args[0] == vswhere:
                    return str(dumpbin)
                self.assertEqual(args[0], dumpbin)
                self.assertEqual(args[1], "/dependents")
                return "Image has the following dependencies:\n KERNEL32.dll\n Summary\n"

            record = {}
            with (patch.object(ci_probe, "BINARIES", root / "binaries"),
                  patch.object(ci_probe.os, "environ", env),
                  patch.object(ci_probe, "command", side_effect=build),
                  patch.object(ci_probe, "tool_output", side_effect=output)):
                ci_probe.build_sidecars([(target_id, target)], dict(env), record)
            self.assertTrue(record[target_id]["dependencies_passed"])
            self.assertEqual((root / "binaries/minase-v2-x86_64-pc-windows-msvc.exe").read_bytes(),
                             b"engine")

    def test_linux_setup_and_build_have_separate_durations(self):
        target = ci_probe.dist.TARGETS["linux-x86_64-sse42"]
        calls = []

        def command(args, **kwargs):
            calls.append(args)
            return {"output": "a" * 64 + "\n", "elapsed_sec": 7.0}

        with tempfile.TemporaryDirectory() as directory:
            item = {}
            with (patch.object(ci_probe.os, "getuid", return_value=1000, create=True),
                  patch.object(ci_probe.os, "getgid", return_value=1000, create=True),
                  patch.object(ci_probe.time, "perf_counter", side_effect=[10.0, 13.0]),
                  patch.object(ci_probe, "command", side_effect=command)):
                ci_probe.build_linux_sidecar(target, Path(directory), {}, item)
            self.assertEqual(item, {"container_setup_sec": 3.0, "build_sec": 7.0,
                                    "container_total_sec": 10.0})
            self.assertEqual([args[:2] for args in calls],
                             [["docker", "run"], ["docker", "exec"], ["docker", "exec"],
                              ["docker", "rm"]])
            self.assertIn("cargo fetch --locked", calls[1][-1])
            self.assertNotIn("cargo build", calls[1][-1])
            self.assertIn('cargo build --locked --release -p minase --bin minase --target "$RUST_TARGET"',
                          calls[2][-1])
            self.assertNotIn("rustup", calls[2][-1])


class CommandTests(unittest.TestCase):
    def test_output_is_printed_before_process_finishes(self):
        with tempfile.TemporaryDirectory() as directory:
            signal_file = Path(directory) / "continue"
            script = ("import pathlib, sys, time; print('first', flush=True)\n"
                      "while not pathlib.Path(sys.argv[1]).exists(): time.sleep(0.01)\n"
                      "print('second', flush=True)")

            def printed(message, **kwargs):
                if message == "first\n":
                    self.assertTrue(kwargs["flush"])
                    signal_file.touch()

            with patch("builtins.print", side_effect=printed):
                record = ci_probe.command([sys.executable, "-c", script, signal_file], timeout=10)
            self.assertEqual(record["output"], "first\nsecond\n")

    def test_timeout_reaps_process_and_child_holding_pipe(self):
        script = ("import subprocess, sys, time; "
                  "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); "
                  "time.sleep(60)")
        with self.assertRaises(subprocess.TimeoutExpired):
            ci_probe.command([sys.executable, "-c", script], timeout=1, quiet=True)


    @unittest.skipIf(os.name == "nt", "POSIX process groups persist after their leader exits")
    def test_timeout_reaps_descendant_after_parent_exits(self):
        script = ("import subprocess, sys; "
                  "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); "
                  "print('parent exited', flush=True)")
        with self.assertRaises(subprocess.TimeoutExpired) as raised:
            ci_probe.command([sys.executable, "-c", script], timeout=1, quiet=True)
        self.assertEqual(raised.exception.output, "parent exited\n")


class WindowsEngineTests(unittest.TestCase):
    valid = {"visibleChildWindows": 0, "childConsoleAbsent": True,
             "consolePositiveControl": True}

    def test_all_three_conditions_pass(self):
        ci_probe.verify_windows_engine(self.valid)

    def test_each_false_condition_is_rejected(self):
        for key, value in (("visibleChildWindows", 1), ("childConsoleAbsent", False),
                           ("consolePositiveControl", False)):
            with self.subTest(key=key):
                with self.assertRaisesRegex(RuntimeError, "Windows child console"):
                    ci_probe.verify_windows_engine({**self.valid, key: value})

    def test_each_missing_condition_is_rejected(self):
        for key in self.valid:
            with self.subTest(key=key):
                report = self.valid.copy()
                del report[key]
                with self.assertRaisesRegex(RuntimeError, "Windows child console"):
                    ci_probe.verify_windows_engine(report)


class ProbeTests(unittest.TestCase):
    def setUp(self):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.object(ci_probe, "NET", directory / "net.bin"))
        self.enterContext(patch.dict(os.environ, {}, clear=True))
        self.enterContext(patch.object(ci_probe.platform, "system", return_value="Linux"))
        self.enterContext(patch.object(ci_probe.platform, "machine", return_value="x86_64"))
        self.enterContext(patch.object(ci_probe.shutil, "which", side_effect=lambda name: name))
        self.enterContext(patch.object(ci_probe, "clear_binaries"))
        self.enterContext(patch.object(ci_probe, "build_sidecars"))
        self.command = self.enterContext(patch.object(
            ci_probe, "command", side_effect=self.fake_command))

    def fake_command(self, args, *, cwd=None, env=None, **kwargs):
        if "appimage" in args:
            bundle = Path(env["CARGO_TARGET_DIR"]) / "x86_64-unknown-linux-gnu/release/bundle/appimage"
            bundle.mkdir(parents=True)
            (bundle / "Minase.AppImage").write_bytes(b"appimage")
        return {"returncode": 0, "elapsed_sec": 1.0}

    @staticmethod
    def successful_mode(name, targets, gui_target, os_name, arch, base_env, workspace, item):
        item["gui_build"] = {"elapsed_sec": 2.0}
        item["tar_gz"] = {"expanded_bytes": 100, "passed": True}

    @unittest.skipIf(os.name == "nt", "creating symlinks requires Windows privileges")
    def test_probe_uses_resolved_workspaces_and_test_target_directories(self):
        root = ci_probe.NET.parent.resolve()
        real = root / "real"
        real.mkdir()
        link = root / "link"
        link.symlink_to(real, target_is_directory=True)
        workspaces = []
        test_targets = []

        def build(name, targets, gui_target, os_name, arch, base_env, workspace, item):
            workspaces.append(workspace)
            self.successful_mode(name, targets, gui_target, os_name, arch, base_env, workspace, item)

        def command(args, **kwargs):
            if args[0] == "cargo":
                test_targets.append(Path(kwargs["env"]["CARGO_TARGET_DIR"]))
            return self.fake_command(args, **kwargs)

        self.command.side_effect = command
        with (patch.object(tempfile, "tempdir", str(link)),
              patch.object(ci_probe, "build_mode", side_effect=build)):
            ci_probe.run_probe("linux-x86_64", {})
        self.assertEqual(len(workspaces), len(ci_probe.MODES))
        self.assertEqual(len(test_targets), 2 * len(ci_probe.MODES))
        for path in workspaces + test_targets:
            self.assertEqual(path.parent, real)

    def test_failed_mode_does_not_prevent_later_modes(self):
        def build(name, *args):
            if name == "B":
                raise RuntimeError("B failed")
            self.successful_mode(name, *args)

        record = {}
        with patch.object(ci_probe, "build_mode", side_effect=build):
            with self.assertRaisesRegex(RuntimeError, "package B"):
                ci_probe.run_probe("linux-x86_64", record)
        self.assertIs(record["passed"], False)
        self.assertEqual(record["modes"]["B"]["error"], "B failed")
        self.assertIs(record["modes"]["B"]["passed"], False)
        for name in ("A-native", "A-minimal"):
            self.assertIs(record["modes"][name]["passed"], True)
            self.assertEqual(record["modes"][name]["tar_gz"]["expanded_bytes"], 100)

    def test_failed_nextest_does_not_prevent_other_tests_or_packages(self):
        test_commands = {}

        def command(args, **kwargs):
            if args[:2] == ["cargo", "nextest"]:
                test_commands[tuple(args)] = kwargs["env"]["CARGO_TARGET_DIR"]
            if args[:2] == ["cargo", "nextest"] and "mode-embedded-native,alloc-mimalloc" in args:
                return {"returncode": 1, "elapsed_sec": 1.0}
            return self.fake_command(args, **kwargs)

        self.command.side_effect = command
        record = {}
        with patch.object(ci_probe, "build_mode", side_effect=self.successful_mode):
            with self.assertRaisesRegex(RuntimeError, "nextest A-native"):
                ci_probe.run_probe("linux-x86_64", record)
        self.assertIs(record["passed"], False)
        self.assertIs(record["nextest"]["A-native"]["passed"], False)
        for name in ("B", "A-minimal"):
            self.assertIs(record["nextest"][name]["passed"], True)
        self.assertTrue(all(item["passed"] for item in record["modes"].values()))
        base = ("cargo", "nextest", "run", "--locked", "--target", "x86_64-unknown-linux-gnu")
        self.assertEqual(set(test_commands), {
            base,
            (*base, "--no-default-features", "--features", "mode-embedded-native,alloc-mimalloc"),
            (*base, "--no-default-features", "--features", "mode-embedded-minimal,alloc-mimalloc"),
        })
        self.assertEqual(len(set(test_commands.values())), 3)

    def test_failed_clippy_is_checkpointed_and_fails_final_probe(self):
        calls = {}
        checkpoints = []
        record = {}

        def command(args, **kwargs):
            if args[:2] == ["cargo", "clippy"]:
                feature = args[args.index("--features") + 1]
                calls[feature] = (args, kwargs["env"]["CARGO_TARGET_DIR"])
                if feature == ci_probe.MODES["A-native"]:
                    return {"returncode": 1, "elapsed_sec": 1.0}
            return self.fake_command(args, **kwargs)

        self.command.side_effect = command
        with patch.object(ci_probe, "build_mode", side_effect=self.successful_mode):
            with self.assertRaisesRegex(RuntimeError, "clippy A-native"):
                ci_probe.run_probe("linux-x86_64", record,
                                   lambda: checkpoints.append(json.loads(json.dumps(record))))
        self.assertEqual(set(calls), set(ci_probe.MODES.values()))
        self.assertEqual(len({directory for _, directory in calls.values()}), 3)
        for feature, (args, _) in calls.items():
            self.assertEqual(args, ["cargo", "clippy", "--locked", "--all-targets",
                                    "--target", "x86_64-unknown-linux-gnu",
                                    "--no-default-features", "--features", feature,
                                    "--", "-D", "warnings"])
        self.assertFalse(record["passed"])
        self.assertFalse(record["clippy"]["A-native"]["passed"])
        self.assertTrue(record["clippy"]["A-minimal"]["passed"])
        self.assertTrue(all(item["passed"] for item in record["nextest"].values()))
        self.assertTrue(all(item["passed"] for item in record["modes"].values()))
        self.assertIn("npm_ci", checkpoints[0])
        self.assertNotIn("clippy", checkpoints[0])
        self.assertTrue(any("sidecars" in snapshot and not snapshot["modes"]["B"]["passed"]
                            for snapshot in checkpoints))
        self.assertEqual(checkpoints[-1]["modes"], record["modes"])

    def test_main_saves_checkpoints_and_propagates_failure(self):
        path = ci_probe.NET.parent / "probe.json"
        snapshots = []

        def run_probe(runner_id, record, checkpoint):
            record["npm_ci"] = {"returncode": 0}
            checkpoint()
            snapshots.append(json.loads(path.read_text(encoding="utf-8")))
            raise RuntimeError("required probes failed: clippy B")

        with (patch.object(sys, "argv", ["ci_probe.py", "--runner-id", "linux-x86_64",
                                        "--out", str(path)]),
              patch.object(ci_probe, "run_probe", side_effect=run_probe)):
            with self.assertRaisesRegex(RuntimeError, "clippy B"):
                ci_probe.main()
        self.assertEqual(snapshots[0]["npm_ci"], {"returncode": 0})
        saved = json.loads(path.read_text(encoding="utf-8"))
        self.assertFalse(saved["passed"])
        self.assertEqual(saved["error"], "required probes failed: clippy B")

    def test_appimage_failure_preserves_successful_main_packages(self):
        def package(release, targets, os_name, variants, workspace, item):
            item["expanded_bytes"] = 100

        record = {}
        with (patch.object(ci_probe, "package_portable", side_effect=package),
              patch.object(ci_probe, "inspect_appimage", side_effect=RuntimeError("FUSE failed"))):
            ci_probe.run_probe("linux-x86_64", record)
        self.assertIs(record["passed"], True)
        self.assertEqual(set(record["modes"]), {"B", "A-native", "A-minimal"})
        for item in record["modes"].values():
            self.assertIs(item["passed"], True)
            self.assertEqual(item["tar_gz"]["expanded_bytes"], 100)
            self.assertEqual(item["build_env"]["RUSTFLAGS"],
                             "-C target-cpu=x86-64 -C llvm-args=-inline-threshold=1000")
        self.assertIs(record["modes"]["B"]["appimage"]["passed"], False)
        self.assertEqual(record["modes"]["B"]["appimage"]["error"], "FUSE failed")
        self.assertEqual(record["format_summary"]["B"], {"tar_gz": True, "appimage": False})

    def test_macos_dmg_failure_preserves_app(self):
        def command(args, **kwargs):
            if "dmg" in args:
                raise RuntimeError("hdiutil failed")
            return self.fake_command(args, **kwargs)

        self.command.side_effect = command
        with (patch.object(ci_probe.platform, "system", return_value="Darwin"),
              patch.object(ci_probe.platform, "machine", return_value="arm64"),
              patch.object(ci_probe, "package_macos")):
            record = {}
            ci_probe.run_probe("macos-aarch64", record)
        self.assertTrue(record["passed"])
        for mode in ci_probe.MODES:
            item = record["modes"][mode]
            self.assertTrue(item["zip_app"]["passed"])
            self.assertFalse(item["dmg_passed"])
            self.assertEqual(item["dmg_error"], "hdiutil failed")
            self.assertEqual(record["format_summary"][mode], {"zip_app": True, "dmg": False})

    def test_total_build_time_separates_container_setup(self):
        def sidecars(targets, base_env, item):
            item.update({name: {"build_sec": 5.0, "container_setup_sec": 3.0}
                         for name, _ in targets})

        record = {}
        with (patch.object(ci_probe, "build_sidecars", side_effect=sidecars),
              patch.object(ci_probe, "build_mode", side_effect=self.successful_mode)):
            ci_probe.run_probe("linux-x86_64", record)
        self.assertEqual(record["modes"]["B"]["total_build_sec"], 13.0)
        self.assertEqual(record["modes"]["B"]["total_build_with_container_setup_sec"], 19.0)

    def test_appimage_launch_methods_are_independent(self):
        workspace = ci_probe.NET.parent
        image = workspace / "Minase.AppImage"
        image.write_bytes(b"compressed")
        ci_probe.NET.write_bytes(b"net")

        def extract(args, *, cwd, **kwargs):
            library = cwd / "squashfs-root/usr/lib/libexample.so"
            library.parent.mkdir(parents=True)
            library.write_bytes(b"library")

        def smoke(executable, cwd, os_name, variants, reports, item, *, extra_args, languages):
            self.assertEqual(languages, ("ja", "en"))
            self.assertEqual(variants, ("auto", "v2", "v3"))
            if not extra_args:
                raise RuntimeError("direct failed")
            self.assertEqual(extra_args, ("--appimage-extract-and-run",))
            item.update(ja={"report": {"passed": True}}, en={"report": {"passed": True}})

        record = {}
        self.command.side_effect = extract
        with patch.object(ci_probe, "smoke", side_effect=smoke):
            with self.assertRaisesRegex(RuntimeError, "direct failed"):
                ci_probe.inspect_appimage(image, workspace, record, ("auto", "v2", "v3"))
        self.assertEqual(record["compressed_bytes"], 10)
        self.assertEqual(record["expanded_bytes"], 7)
        self.assertEqual(record["libraries"], ["libexample.so"])
        self.assertEqual(record["direct"], {"passed": False, "smoke": {}, "error": "direct failed"})
        self.assertIs(record["extract_and_run"]["passed"], True)
        self.assertEqual(set(record["extract_and_run"]["smoke"]), {"ja", "en"})


class LinuxSmokeTests(unittest.TestCase):
    def test_auto_selects_v3_across_different_appimage_mounts(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            for auto_variant in ("v3", "v2"):
                with self.subTest(auto_variant=auto_variant):
                    def command(args, **kwargs):
                        variant = args[args.index("--engine-variant") + 1]
                        selected = auto_variant if variant == "auto" else variant
                        binary = f"/tmp/.mount_Minase-{variant}/usr/bin/minase-{selected}"
                        report = args[args.index("--report-out") + 1]
                        report.write_text(json.dumps({"passed": True, "engine": {"binary": binary}}),
                                          encoding="utf-8")
                        return {"returncode": 0}

                    with patch.object(ci_probe, "command", side_effect=command):
                        if auto_variant == "v3":
                            ci_probe.smoke(workspace / "Minase.AppImage", workspace, "linux",
                                           ("auto", "v2", "v3"), workspace, {})
                        else:
                            with self.assertRaisesRegex(RuntimeError, "auto did not select v3"):
                                ci_probe.smoke(workspace / "Minase.AppImage", workspace, "linux",
                                               ("auto", "v2", "v3"), workspace, {})

    @unittest.skipIf(os.name == "nt", "creating symlinks requires Windows privileges")
    def test_smoke_uses_resolved_temporary_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            real = root / "real"
            real.mkdir()
            link = root / "link"
            link.symlink_to(real, target_is_directory=True)

            def command(args, *, env, **kwargs):
                for key in ("XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR"):
                    self.assertEqual(Path(env[key]).parents[1], real)
                report = args[args.index("--report-out") + 1]
                report.write_text(json.dumps({"passed": True, "engine": {}}), encoding="utf-8")
                return {"returncode": 0}

            with (patch.object(tempfile, "tempdir", str(link)),
                  patch.object(ci_probe, "command", side_effect=command)):
                ci_probe.smoke(root / "minase-desktop", root, "linux", (None,), root, {})

    def test_each_smoke_has_its_own_xdg_directories(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            homes = []

            def command(args, *, env, **kwargs):
                self.assertEqual(args[:7], ["xvfb-run", "-a", "-s", "-screen 0 1280x800x24",
                                            "dbus-run-session", "--", workspace / "minase-desktop"])
                self.assertEqual(env["NO_AT_BRIDGE"], "1")
                self.assertNotIn("APPIMAGE_EXTRACT_AND_RUN", env)
                paths = [Path(env[key]) for key in ("XDG_DATA_HOME", "XDG_CACHE_HOME",
                                                    "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR")]
                for path in paths:
                    self.assertTrue(path.is_dir())
                if os.name != "nt":
                    self.assertEqual(paths[-1].stat().st_mode & 0o777, 0o700)
                homes.extend(paths)
                report = args[args.index("--report-out") + 1]
                report.write_text(json.dumps({"passed": True, "engine": {}}), encoding="utf-8")
                return {"returncode": 0}

            record = {}
            with (patch.dict(os.environ, {"APPIMAGE_EXTRACT_AND_RUN": "1"}),
                  patch.object(ci_probe, "command", side_effect=command)):
                ci_probe.smoke(workspace / "minase-desktop", workspace, "linux", (None,),
                               workspace, record)
            self.assertEqual(set(record), {"ja", "en"})
            self.assertEqual(len(set(homes)), 8)
            self.assertTrue(all(not path.exists() for path in homes))


class PortablePackageTests(unittest.TestCase):
    def test_single_engine_size_is_measured_from_recompressed_package(self):
        for os_name, suffix in (("windows", ".exe"), ("linux", "")):
            with self.subTest(os_name=os_name), tempfile.TemporaryDirectory() as directory:
                workspace = Path(directory)
                release = workspace / "release"
                release.mkdir()
                net = workspace / "net.bin"
                net.write_bytes(b"net")
                binaries = {"minase-desktop": b"gui", "minase-v2": b"v2", "minase-v3": b"v3-only"}
                for name, data in binaries.items():
                    (release / f"{name}{suffix}").write_bytes(data)
                targets = [("target-sse42", None), ("target-avx2", None)]
                record = {}
                with (patch.object(ci_probe, "NET", net),
                      patch.object(ci_probe, "inspect_linux", return_value={}),
                      patch.object(ci_probe, "smoke")):
                    ci_probe.package_portable(release, targets, os_name,
                                              ("auto", "v2", "v3"), workspace, record)
                if os_name == "windows":
                    archive = workspace / "Minase-single.zip"
                    with zipfile.ZipFile(archive) as file:
                        names = file.namelist()
                else:
                    archive = workspace / "Minase-single.tar.gz"
                    with tarfile.open(archive) as file:
                        names = file.getnames()
                self.assertIn(f"minase-v2{suffix}", [Path(name).name for name in names])
                self.assertNotIn(f"minase-v3{suffix}", [Path(name).name for name in names])
                self.assertEqual(record["dual_engine_delta_expanded_bytes"], 7)
                self.assertEqual(record["single_engine_expanded_bytes"], 8)
                self.assertEqual(record["single_engine_compressed_bytes"], archive.stat().st_size)
                self.assertEqual(record["dual_engine_delta_compressed_bytes"],
                                 record["compressed_bytes"] - archive.stat().st_size)


class EngineCleanupTests(unittest.TestCase):
    @unittest.skipIf(os.name == "nt", "local measurement uses POSIX process groups")
    def test_exception_reaps_engine_and_descendant_holding_stdout(self):
        script = ("import subprocess, sys, time; "
                  "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); "
                  "print('ready', flush=True); time.sleep(60)")
        engine = measure_local.Engine([sys.executable, "-c", script], 5.0)
        with self.assertRaisesRegex(RuntimeError, "measurement failed"):
            with engine:
                engine.receive(lambda line: line == "ready")
                raise RuntimeError("measurement failed")
        self.assertIsNotNone(engine.process.poll())
        self.assertFalse(engine.reader.is_alive())
        self.assertTrue(engine.process.stdout.closed)

    def test_reader_deadline_is_an_explicit_error(self):
        engine = measure_local.Engine(["engine"], 1.0)
        engine.process = Mock(stdin=io.StringIO(), stdout=io.StringIO())
        engine.reader = Mock()
        engine.reader.is_alive.return_value = True
        engine.stderr = io.StringIO()
        with patch.object(engine, "stop_group") as stop:
            with self.assertRaisesRegex(RuntimeError, "output reader did not stop"):
                engine.__exit__(RuntimeError, RuntimeError("failure"), None)
        stop.assert_called_once_with()
        engine.reader.join.assert_called_once_with(timeout=5.0)
        engine.process.stdout.close()


class SearchResultTests(unittest.TestCase):
    def setUp(self):
        self.lines = [
            "info depth 11 score cp 1 nodes 90 pv 7g7f",
            "info depth 12 score cp 2 nodes 100 pv 7g7f",
            "info string stop depth",
            "bestmove 7g7f",
        ]

    def parse(self, lines):
        return measure_local.parse_search_result("initial", lines, 1.0)

    def test_valid_result_uses_final_info(self):
        self.assertEqual(self.parse(self.lines),
                         dict(position="initial", depth=12, nodes=100, score=["cp", "2"],
                              bestmove="7g7f", elapsed_sec=1.0))

    def test_missing_depth_stop_is_rejected(self):
        for stop in ("info string stop nodes", "info string stop depths", ""):
            with self.subTest(stop=stop):
                with self.assertRaisesRegex(RuntimeError, "missing depth stop"):
                    self.parse([*self.lines[:2], stop, self.lines[-1]])

    def test_wrong_final_depth_is_rejected(self):
        lines = [self.lines[0], self.lines[1].replace("depth 12", "depth 11"), *self.lines[2:]]
        with self.assertRaisesRegex(RuntimeError, "expected depth 12, got 11"):
            self.parse(lines)

    def test_nonpositive_nodes_rejected(self):
        for nodes in (0, -1):
            with self.subTest(nodes=nodes), self.assertRaisesRegex(RuntimeError, "positive nodes"):
                self.parse([self.lines[0], self.lines[1].replace("nodes 100", f"nodes {nodes}"),
                            *self.lines[2:]])

    def test_invalid_bestmoves_rejected(self):
        for move in ("", "none", "(none)", "resign", "7g", "0a1b", "13a2b", "7g7z",
                     "7g7f++", "7g7f garbage", "7g 7f"):
            with self.subTest(move=move), self.assertRaisesRegex(RuntimeError, "bestmove"):
                self.parse([*self.lines[:-1], f"bestmove {move}"])
        for move in ("12a11b+", "7g7f=", "12a11b10c+", "7g7f7g", "7g7f ponder 1a1b"):
            with self.subTest(move=move):
                self.assertEqual(self.parse([*self.lines[:-1], f"bestmove {move}"])["bestmove"],
                                 move.split()[0])

    def test_signature_rejects_depth_nodes_and_bestmove_mismatch(self):
        result = self.parse(self.lines)
        reference = measure_local.signature({"positions": [result]})
        measure_local.verify_signature(reference, reference, "test")
        for field, value in (("depth", 11), ("nodes", 101), ("bestmove", "7g7h")):
            with self.subTest(field=field):
                observed = measure_local.signature({"positions": [{**result, field: value}]})
                with self.assertRaisesRegex(RuntimeError, "expected .* got"):
                    measure_local.verify_signature(reference, observed, "test")


class WhitebaseBuildTests(unittest.TestCase):
    def test_all_configurations_built_in_independent_directories(self):
        with tempfile.TemporaryDirectory() as directory:
            targets = {}
            identical = False
            names = list(measure_local.CONFIGURATIONS) + ["measure_index"]

            def build(args, *, cwd, env, check):
                target_dir = Path(env["CARGO_TARGET_DIR"])
                self.assertNotIn(target_dir, targets)
                targets[target_dir] = (args, env)
                self.assertTrue(check)
                self.assertIn("--release", args)
                self.assertIn("--locked", args)
                self.assertIn("--no-default-features", args)
                self.assertEqual(env["RUSTFLAGS"], measure_local.RUSTFLAGS)
                release = target_dir / measure_local.RUST_TARGET / "release"
                if "--example" in args:
                    binary = release / "examples/measure_index"
                elif cwd == measure_local.ROOT:
                    binary = release / "minase"
                else:
                    binary = release / "minase-desktop"
                binary.parent.mkdir(parents=True)
                binary.write_bytes(b"same" if identical else target_dir.name.encode())

            with (patch.object(measure_local.platform, "node", return_value="whitebase"),
                  patch.object(measure_local.platform, "system", return_value="Linux"),
                  patch.object(measure_local.platform, "machine", return_value="x86_64"),
                  patch.object(measure_local.subprocess, "run", side_effect=build)):
                commands, index, artifacts = measure_local.build_whitebase_v3(Path(directory), {})
                with self.assertRaisesRegex(RuntimeError, "CARGO_ENCODED_RUSTFLAGS"):
                    measure_local.build_whitebase_v3(Path(directory), {"CARGO_ENCODED_RUSTFLAGS": ""})
                self.assertEqual(len(targets), 6)
                identical = True
                with tempfile.TemporaryDirectory() as duplicate_dir:
                    with self.assertRaisesRegex(RuntimeError, "distinct binaries"):
                        measure_local.build_whitebase_v3(Path(duplicate_dir), {})
            self.assertEqual(list(artifacts), names)
            self.assertEqual(list(commands), names[:-1])
            for name, record in artifacts.items():
                self.assertEqual(record["bytes"], len(name))
                self.assertEqual(record["features"],
                                 measure_local.CONFIGURATIONS[name] if name != "measure_index" else "mode-sidecar")
                self.assertEqual(record["rustflags"], measure_local.RUSTFLAGS)
                self.assertEqual(len(record["sha256"]), 64)
            self.assertEqual(commands["B"][1:], ["--protocol", "usi"])
            for name in names[1:-1]:
                self.assertEqual(commands[name][1:], ["--internal-usi-engine", "--protocol", "usi"])
            self.assertEqual(Path(index[0]).name, "measure_index")

    def test_measure_rotates_index_with_all_engine_configurations(self):
        with tempfile.TemporaryDirectory() as directory:
            args = SimpleNamespace(out=Path(directory) / "out.json", cpu=12, rounds=3, timeout=600)
            names = list(measure_local.CONFIGURATIONS)
            calls = []

            def search(command, net, timeout):
                calls.append(command[-1])
                return {"positions": [], "elapsed_sec": 1.0, "nps": 100}

            def index(command, **kwargs):
                calls.append(command[-1])
                return json.dumps({key: {"secs": 1, "nanos": 0}
                                   for key in ("save", "load", "filter_and_sort")})

            with (patch.object(measure_local, "run_search", side_effect=search),
                  patch.object(measure_local.subprocess, "check_output", side_effect=index),
                  patch("builtins.print")):
                measure_local.measure(args, {name: [name] for name in names}, Path("net"), ["index"])
            order = names + ["index"]
            self.assertEqual(calls, order + order[1:] + order[:1] + order[2:] + order[:2])
            self.assertEqual(len(json.loads(args.out.read_text())["json_index"]["runs"]), 3)


class BuildTimesTests(unittest.TestCase):
    def test_encoded_rustflags_rejected_before_build(self):
        for value in ("", "-Ctarget-cpu=native"):
            with self.subTest(value=value):
                with patch.object(measure_build_times.platform, "system", return_value="Darwin"):
                    with self.assertRaisesRegex(RuntimeError, "CARGO_ENCODED_RUSTFLAGS"):
                        measure_build_times.measure(1, {"CARGO_ENCODED_RUSTFLAGS": value})
        measure_build_times.check_environment({"RUSTFLAGS": "-C target-cpu=native"})

    def test_temporary_marker_restores_exact_bytes_even_on_error(self):
        with tempfile.TemporaryDirectory() as directory:
            for suffix, marker in ((".rs", b'pub const BUILD_PROBE_MARKER: &str = "baseline";'),
                                   (".ts", b'export const BUILD_PROBE_MARKER = "baseline";')):
                path = Path(directory) / ("source" + suffix)
                for ending in (b"\r\n", b"\n", b""):
                    original = b"// \xe6\x97\xa5\r\n" + marker + ending
                    path.write_bytes(original)
                    expected = original.replace(b'"baseline"', b'"probe-2-A-minimal"')
                    with self.assertRaisesRegex(RuntimeError, "build failed"):
                        with measure_build_times.temporary_marker(path, 2, "A-minimal"):
                            self.assertEqual(path.read_bytes(), expected)
                            raise RuntimeError("build failed")
                    self.assertEqual(path.read_bytes(), original)
                    with measure_build_times.temporary_marker(path, 2, "A-minimal"):
                        self.assertEqual(path.read_bytes(), expected)
                    self.assertEqual(path.read_bytes(), original)
                for original in (b"", marker + b"\n" + marker):
                    path.write_bytes(original)
                    with self.assertRaisesRegex(RuntimeError, "exactly one"):
                        with measure_build_times.temporary_marker(path, 2, "A-minimal"):
                            self.fail("invalid marker accepted")
                    self.assertEqual(path.read_bytes(), original)

    def test_dist_hash_unchanged_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            dist = Path(directory)
            (dist / "nested").mkdir()
            file = dist / "nested/main.js"
            file.write_bytes(b"baseline")
            (dist / "index.html").write_bytes(b"html")
            before = measure_build_times.dist_digests(dist)
            self.assertEqual(set(before), {str(Path("nested/main.js")), "index.html"})
            file.write_bytes(b"baseline")
            with self.assertRaisesRegex(RuntimeError, "hashes did not change"):
                measure_build_times.verify_frontend_changed(before, measure_build_times.dist_digests(dist))
            renamed = file.with_name("renamed.js")
            file.rename(renamed)
            with self.assertRaisesRegex(RuntimeError, "hashes did not change"):
                measure_build_times.verify_frontend_changed(before, measure_build_times.dist_digests(dist))
            renamed.write_bytes(b"modified")
            measure_build_times.verify_frontend_changed(before, measure_build_times.dist_digests(dist))

    def test_measurement_builds_all_modes_in_isolated_target_dirs(self):
        with tempfile.TemporaryDirectory() as directory:
            desktop = Path(directory)
            tauri = desktop / "src-tauri"
            rust = tauri / "src/lib.rs"
            frontend = desktop / "src/ui-probe.ts"
            rust_original = b'pub const BUILD_PROBE_MARKER: &str = "baseline";\n'
            frontend_original = b'export const BUILD_PROBE_MARKER = "baseline";\n'
            for path, original in ((rust, rust_original), (frontend, frontend_original)):
                path.parent.mkdir(parents=True)
                path.write_bytes(original)
            (desktop / "dist").mkdir()
            for name in ("tauri.sidecar-x86_64.conf.json", "tauri.embedded.conf.json"):
                (tauri / name).write_bytes((measure_build_times.TAURI / name).read_bytes())

            cargo_calls = {}
            frontend_calls = []

            def command(args, *, cwd, env):
                if args[0] == "npm":
                    frontend_calls.append(frontend.read_bytes())
                    (desktop / "dist/main.js").write_bytes(frontend.read_bytes())
                    return 1.0
                target_dir = Path(env["CARGO_TARGET_DIR"])
                cargo_calls.setdefault(target_dir, []).append(
                    (args, env, rust.read_bytes(), frontend.read_bytes()))
                if "-p" in args:
                    binary = target_dir / "x86_64-unknown-linux-gnu/release/minase"
                    binary.parent.mkdir(parents=True)
                    binary.write_bytes(b"engine")
                return 2.0

            with (patch.object(measure_build_times, "DESKTOP", desktop),
                  patch.object(measure_build_times, "TAURI", tauri),
                  patch.object(measure_build_times, "BINARIES", tauri / "binaries"),
                  patch.object(measure_build_times, "NET", tauri / "resources/net.bin"),
                  patch.object(measure_build_times.platform, "system", return_value="Linux"),
                  patch.object(measure_build_times.platform, "machine", return_value="x86_64"),
                  patch.object(measure_build_times, "timed_command", side_effect=command)):
                summary = measure_build_times.measure(3, {})

            self.assertEqual(len(cargo_calls), 18)
            self.assertTrue(all(not path.exists() for path in cargo_calls))
            self.assertEqual(len(frontend_calls), 20)
            self.assertEqual(frontend_calls[0], frontend_original)
            self.assertEqual(frontend_calls[-1], frontend_original)
            self.assertEqual(rust.read_bytes(), rust_original)
            self.assertEqual(frontend.read_bytes(), frontend_original)
            engine_cpus = []
            for calls in cargo_calls.values():
                args, env, _, _ = calls[0]
                if "-p" in args:
                    self.assertEqual(len(calls), 1)
                    engine_cpus.append(env["RUSTFLAGS"].split()[1])
                    self.assertIn("--release", args)
                    continue
                if env["RUSTFLAGS"] == "-C target-cpu=x86-64":
                    self.assertEqual(len(calls), 1)
                    self.assertIn("--release", args)
                    self.assertIn("mode-sidecar,tauri/custom-protocol", args)
                    continue
                self.assertEqual(len(calls), 6)
                self.assertEqual(env["RUSTFLAGS"],
                                 "-C target-cpu=x86-64 -C llvm-args=-inline-threshold=1000")
                mode = args[args.index("--features") + 1].split(",")[0]
                for profile_args, _, _, _ in calls:
                    features = profile_args[profile_args.index("--features") + 1].split(",")
                    self.assertEqual("--release" in profile_args, "tauri/custom-protocol" in features)
                    self.assertIn("--no-default-features", profile_args)
                    self.assertIn("--locked", profile_args)
                config = json.loads(env["TAURI_CONFIG"])
                self.assertEqual("externalBin" in config["bundle"], mode == "mode-sidecar")
                self.assertNotIn(b"probe-", calls[0][2])
                self.assertIn(b"probe-", calls[2][2])
                self.assertEqual(calls[2][2], calls[3][2])
                self.assertEqual(calls[4][2], rust_original)
                self.assertEqual(calls[5][2], rust_original)
                self.assertIn(b"probe-", calls[5][3])
            self.assertCountEqual(engine_cpus, ["target-cpu=x86-64-v2", "target-cpu=x86-64-v3"] * 3)
            self.assertEqual(set(summary), {"B", "A-native", "A-minimal"})
            for mode, sections in summary.items():
                self.assertEqual(sections["c_rust_rebuild"]["dev_sec"],
                                 {"rounds": [2.0] * 3, "median": 2.0, "spread": 0.0})
                self.assertEqual(sections["d_frontend_rebuild"]["total_sec"]["rounds"], [3.0] * 3)
                self.assertEqual("b_gui_clean_release" in sections, mode == "B")
                if mode == "B":
                    self.assertEqual(sections["b_gui_clean_release"]["rust_sec"],
                                     sections["a_clean_release"]["rust_sec"])
                    self.assertEqual(sections["b_gui_clean_release"]["rust_default_inline_sec"]["rounds"],
                                     [2.0] * 3)
                else:
                    self.assertEqual(sections["a_clean_release"]["total_sec"]["rounds"], [3.0] * 3)


if __name__ == "__main__":
    unittest.main()
