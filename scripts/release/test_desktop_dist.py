#!/usr/bin/env python3
"""Spec-first unit tests for desktop packaging, license notices, smoke report checks, and release publishing."""

from __future__ import annotations

import copy
import hashlib
import json
import os
import pathlib
import stat
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import desktop_dist  # noqa: E402

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPECTED_ROWS = (
    ("windows-x86_64", "x86_64-pc-windows-msvc", "x86-64", "windows-latest", ("windows-x86_64-sse42", "windows-x86_64-avx2")),
    ("windows-aarch64", "aarch64-pc-windows-msvc", "generic", "windows-11-arm", ("windows-aarch64",)),
    ("macos-aarch64", "aarch64-apple-darwin", "apple-m1", "macos-15", ("macos-aarch64",)),
    ("macos-x86_64", "x86_64-apple-darwin", "x86-64", "macos-15-intel", ("macos-x86_64-sse42", "macos-x86_64-avx2")),
    ("linux-x86_64", "x86_64-unknown-linux-gnu", "x86-64", "ubuntu-24.04", ("linux-x86_64-sse42", "linux-x86_64-avx2")),
    ("linux-aarch64", "aarch64-unknown-linux-gnu", "generic", "ubuntu-24.04-arm", ("linux-aarch64",)),
)
LICENSE_DOCS = (
    "COPYING",
    "LICENSE-MIT-minase-core",
    "NOTICE.txt",
    "THIRD-PARTY-LICENSES-DESKTOP.txt",
    "THIRD-PARTY-LICENSES-ENGINE.txt",
    "THIRD-PARTY-LICENSES-NPM.txt",
    "README-DESKTOP.txt",
)


def _write_fake_desktop_manifests(
    root: pathlib.Path,
    *,
    tauri_ver: str = "0.1.0",
    cargo_ver: str = "0.1.0",
    pkg_ver: str = "0.1.0",
    lock_ver: str = "0.1.0",
) -> None:
    (root / "apps/desktop/src-tauri").mkdir(parents=True, exist_ok=True)
    (root / "crates/minase").mkdir(parents=True, exist_ok=True)
    (root / "crates/minase-core").mkdir(parents=True, exist_ok=True)
    (root / "crates/minase/COPYING").write_text("GNU GENERAL PUBLIC LICENSE Version 3\n", encoding="utf-8")
    (root / "crates/minase-core/LICENSE-MIT").write_text("MIT License\n", encoding="utf-8")
    (root / "apps/desktop/src-tauri/tauri.conf.json").write_text(
        json.dumps({"productName": "Minase", "version": tauri_ver, "identifier": "net.stepney141.minase"}),
        encoding="utf-8",
    )
    (root / "apps/desktop/src-tauri/Cargo.toml").write_text(
        f'[package]\nname = "minase-desktop"\nversion = "{cargo_ver}"\n',
        encoding="utf-8",
    )
    (root / "apps/desktop/package.json").write_text(
        json.dumps({"name": "minase-desktop", "version": pkg_ver}),
        encoding="utf-8",
    )
    (root / "apps/desktop/package-lock.json").write_text(
        json.dumps(
            {
                "name": "minase-desktop",
                "version": lock_ver,
                "lockfileVersion": 3,
                "packages": {"": {"name": "minase-desktop", "version": lock_ver}},
            }
        ),
        encoding="utf-8",
    )


def _write_synthetic_npm_tree(root: pathlib.Path, *, include_piece_license: bool = True) -> tuple[pathlib.Path, pathlib.Path]:
    lock_path = root / "package-lock.json"
    nm = root / "node_modules"
    lock_path.write_text(
        json.dumps(
            {
                "name": "minase-desktop",
                "version": "0.1.0",
                "packages": {
                    "": {"name": "minase-desktop", "version": "0.1.0"},
                    "node_modules/@stepney141/minase-chushogi-ui": {
                        "name": "@stepney141/minase-chushogi-ui",
                        "version": "0.1.0",
                        "license": "(GPL-3.0-or-later AND CC-BY-SA-4.0)",
                    },
                    "node_modules/chart.js": {
                        "version": "4.5.1",
                        "license": "MIT",
                    },
                    "node_modules/vitest": {
                        "version": "4.0.0",
                        "dev": True,
                        "license": "PROPRIETARY-DEV-ONLY",
                    },
                },
            }
        ),
        encoding="utf-8",
    )
    ui_dir = nm / "@stepney141/minase-chushogi-ui"
    (ui_dir / "pieces/ryoko_1kanji").mkdir(parents=True, exist_ok=True)
    (ui_dir / "COPYING").write_text("GPLv3 UI text\n", encoding="utf-8")
    if include_piece_license:
        (ui_dir / "pieces/ryoko_1kanji/LICENSE.md").write_text("ryoko_1kanji CC BY-SA 4.0 by nexxogen\n", encoding="utf-8")
    chart_dir = nm / "chart.js"
    chart_dir.mkdir(parents=True, exist_ok=True)
    # Lowercase filename verifies case-insensitive discovery on Linux.
    (chart_dir / "license.md").write_text("MIT License for chart.js\n", encoding="utf-8")
    return lock_path, nm


class DesktopReleaseTests(unittest.TestCase):
    def test_resolve_desktop_release_enforces_four_way_version_consistency_and_independent_tag_prefix(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_desktop_manifests(root, tauri_ver="0.1.0", cargo_ver="0.1.0", pkg_ver="0.1.0", lock_ver="0.1.0")
            meta_tag = desktop_dist.resolve_desktop_release(root, tag="desktop-v0.1.0")
            self.assertEqual(
                meta_tag,
                {
                    "version": "0.1.0",
                    "tag": "desktop-v0.1.0",
                    "prerelease": "false",
                    "title": "Minase Desktop v0.1.0",
                    "is_tag_release": "true",
                },
            )
            meta_dispatch = desktop_dist.resolve_desktop_release(root, tag=None)
            self.assertEqual(meta_dispatch["version"], "0.1.0")
            self.assertEqual(meta_dispatch["is_tag_release"], "false")

            _write_fake_desktop_manifests(
                root, tauri_ver="0.1.0-rc.1", cargo_ver="0.1.0-rc.1", pkg_ver="0.1.0-rc.1", lock_ver="0.1.0-rc.1"
            )
            prerelease = desktop_dist.resolve_desktop_release(root, tag="desktop-v0.1.0-rc.1")
            self.assertEqual(prerelease["prerelease"], "true")

            for bad_tag in ("v0.1.0-rc.1", "minase-core-v0.1.0", "desktop-v", "desktop-v0.2.0", "desktop-v0.1.0 "):
                with self.subTest(bad_tag=bad_tag), self.assertRaises(ValueError):
                    desktop_dist.resolve_desktop_release(root, tag=bad_tag)

            for field in ("tauri_ver", "cargo_ver", "pkg_ver", "lock_ver"):
                kwargs = {"tauri_ver": "0.1.0", "cargo_ver": "0.1.0", "pkg_ver": "0.1.0", "lock_ver": "0.1.0"}
                kwargs[field] = "0.1.1"
                _write_fake_desktop_manifests(root, **kwargs)
                with self.subTest(mismatch=field), self.assertRaises(ValueError):
                    desktop_dist.resolve_desktop_release(root, tag="desktop-v0.1.0")

    def test_target_matrix_archive_names_and_gui_build_env_flags(self) -> None:
        self.assertEqual(set(desktop_dist.DESKTOP_TARGETS), {row[0] for row in EXPECTED_ROWS})
        mat = desktop_dist.matrix()
        self.assertEqual({entry["id"] for entry in mat["include"]}, {row[0] for row in EXPECTED_ROWS})
        for target_id, triple, cpu, runner, engines in EXPECTED_ROWS:
            target = desktop_dist.DESKTOP_TARGETS[target_id]
            self.assertEqual(target.rust_target, triple)
            self.assertEqual(target.gui_cpu, cpu)
            self.assertEqual(target.runner, runner)
            self.assertEqual(target.engine_targets, engines)
            self.assertEqual(
                desktop_dist.archive_name(target_id, "0.1.0"),
                f"minase-desktop-v0.1.0-{target_id}.zip",
            )
            env = desktop_dist.gui_build_env(target, {})
            self.assertEqual(env["RUST_TARGET"], triple)
            self.assertIn(f"-C target-cpu={cpu}", env["RUSTFLAGS"])
            self.assertIn("-C llvm-args=-inline-threshold=1000", env["RUSTFLAGS"])
            if target_id.startswith("windows"):
                self.assertIn("-C target-feature=+crt-static", env["RUSTFLAGS"])
            if target_id.startswith("macos"):
                self.assertEqual(env["MACOSX_DEPLOYMENT_TARGET"], "11.0")

        with self.assertRaisesRegex(ValueError, "CARGO_ENCODED_RUSTFLAGS"):
            desktop_dist.gui_build_env(
                desktop_dist.DESKTOP_TARGETS["linux-x86_64"],
                {"CARGO_ENCODED_RUSTFLAGS": ""},
            )

    def test_verify_net_file_enforces_exact_size_and_sha256(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            net = pathlib.Path(tmp) / "sample.nnue"
            payload = b"minase-net-payload"
            digest = hashlib.sha256(payload).hexdigest()
            net.write_bytes(payload)
            self.assertEqual(
                desktop_dist.verify_net_file(net, expected_sha256=digest, expected_size=len(payload)),
                digest,
            )
            with self.assertRaises(ValueError):
                desktop_dist.verify_net_file(net, expected_sha256=digest, expected_size=len(payload) + 1)
            with self.assertRaises(ValueError):
                desktop_dist.verify_net_file(net, expected_sha256="0" * 64, expected_size=len(payload))

    def test_npm_license_generator_and_notices_enforce_license_bodies_and_include_pentanomial_mit(self) -> None:
        # Verify real lockfile SPDX expressions without requiring node_modules in ci.yml's python job.
        real_lock = json.loads((REPO_ROOT / "apps/desktop/package-lock.json").read_text(encoding="utf-8"))
        runtime_pkgs = [
            (key, info)
            for key, info in real_lock["packages"].items()
            if key and not info.get("dev", False)
        ]
        self.assertGreaterEqual(len(runtime_pkgs), 4)
        for key, info in runtime_pkgs:
            self.assertTrue(desktop_dist.valid_license(info["license"]), f"disallowed SPDX in {key}: {info}")

        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = pathlib.Path(tmp)
            lock_path, nm_dir = _write_synthetic_npm_tree(tmp_dir)
            out_npm = tmp_dir / "THIRD-PARTY-LICENSES-NPM.txt"
            desktop_dist.generate_npm_third_party_licenses(lock_path, nm_dir, out_npm)
            npm_text = out_npm.read_text(encoding="utf-8")
            for expected_text in (
                "@stepney141/minase-chushogi-ui 0.1.0",
                "GPLv3 UI text",
                "ryoko_1kanji CC BY-SA 4.0 by nexxogen",
                "chart.js 4.5.1",
                "MIT License for chart.js",
            ):
                self.assertIn(expected_text, npm_text)
            self.assertNotIn("vitest", npm_text)

            # Missing node_modules or missing package license text must fail fast.
            with self.assertRaises(ValueError):
                desktop_dist.generate_npm_third_party_licenses(lock_path, tmp_dir / "absent-nm", tmp_dir / "out.txt")

            (nm_dir / "chart.js/license.md").write_text("   \n", encoding="utf-8")
            with self.assertRaises(ValueError):
                desktop_dist.generate_npm_third_party_licenses(lock_path, nm_dir, tmp_dir / "empty.txt")
            (nm_dir / "chart.js/license.md").unlink()
            with self.assertRaises(ValueError):
                desktop_dist.generate_npm_third_party_licenses(lock_path, nm_dir, tmp_dir / "missing.txt")

            # Missing ryoko_1kanji/LICENSE.md must fail fast even if top-level COPYING exists.
            no_piece_dir = tmp_dir / "no-piece"
            no_piece_dir.mkdir()
            lock2, nm2 = _write_synthetic_npm_tree(no_piece_dir, include_piece_license=False)
            with self.assertRaises(ValueError):
                desktop_dist.generate_npm_third_party_licenses(lock2, nm2, no_piece_dir / "out.txt")

            bad_lock = tmp_dir / "bad-package-lock.json"
            bad_lock.write_text(
                json.dumps(
                    {
                        "name": "minase-desktop",
                        "version": "0.1.0",
                        "packages": {
                            "": {"name": "minase-desktop", "version": "0.1.0"},
                            "node_modules/proprietary-pkg": {"version": "1.0.0", "license": "UNLICENSED"},
                        },
                    }
                ),
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                desktop_dist.generate_npm_third_party_licenses(bad_lock, nm_dir, tmp_dir / "bad.txt")

            notices = desktop_dist.render_desktop_notices("0.1.0", "linux-x86_64")
            notice_text = notices["NOTICE.txt"].decode("utf-8")
            readme_text = notices["README-DESKTOP.txt"].decode("utf-8")
            for required in (
                "Copyright (c)",
                "stepney141",
                "GPL-3.0-or-later",
                "https://github.com/stepney141/minase/tree/desktop-v0.1.0",
                "LICENSE-MIT-minase-core",
                "THIRD-PARTY-LICENSES-DESKTOP.txt",
                "THIRD-PARTY-LICENSES-ENGINE.txt",
                "THIRD-PARTY-LICENSES-NPM.txt",
                "https://github.com/vdbergh/pentanomial",
                "Michel Van den Bergh",
                "Permission is hereby granted, free of charge",
                "nexxogen",
                "CC BY-SA 4.0",
                "Lishogi",
                "file names were changed",
                desktop_dist.STANDARD_NET_FILENAME,
                desktop_dist.STANDARD_NET_SHA256,
                desktop_dist.STANDARD_NET_HF_REVISION,
                "CC BY 4.0",
            ):
                self.assertIn(required, notice_text)
            for guidance in ("SmartScreen", "WebView2", "Gatekeeper", "/Applications", "symlinks", "bin/minase-desktop", "2.39"):
                self.assertIn(guidance, readme_text)

    def test_package_verify_and_checksums_across_all_six_targets_with_root_macos_dmg_and_unix_0755(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_desktop_manifests(root)
            net_file = root / desktop_dist.STANDARD_NET_FILENAME
            net_file.write_bytes(b"net-bytes")
            desktop_lic = root / "desktop-cargo.txt"
            desktop_lic.write_text("desktop crates\n", encoding="utf-8")
            engine_lic = root / "engine-cargo.txt"
            engine_lic.write_text("engine crates\n", encoding="utf-8")
            npm_lic = root / "npm.txt"
            npm_lic.write_text("npm packages\n", encoding="utf-8")
            out_dir = root / "dist"

            for target_id, _, _, _, _ in EXPECTED_ROWS:
                if target_id.startswith("windows"):
                    gui = root / f"{target_id}-minase-desktop.exe"
                    gui.write_bytes(b"win-gui")
                    sidecar_names = ("minase-v2.exe", "minase-v3.exe") if "x86_64" in target_id else ("minase.exe",)
                elif target_id.startswith("macos"):
                    gui = root / f"Minase-0.1.0-{target_id}.dmg"
                    gui.write_bytes(b"mac-dmg")
                    sidecar_names = ()
                else:
                    gui = root / f"{target_id}-minase-desktop"
                    gui.write_bytes(b"linux-gui")
                    sidecar_names = ("minase-v2", "minase-v3") if "x86_64" in target_id else ("minase",)
                sidecars = {}
                for sname in sidecar_names:
                    sp = root / f"{target_id}-{sname}"
                    sp.write_bytes(b"engine")
                    sidecars[sname] = sp

                archive = desktop_dist.package_desktop_zip(
                    target_id,
                    "0.1.0",
                    gui_artifact=gui,
                    sidecars=sidecars,
                    net_file=net_file,
                    desktop_rust_licenses=desktop_lic,
                    engine_rust_licenses=engine_lic,
                    npm_licenses=npm_lic,
                    out_dir=out_dir,
                    repo_root=root,
                )
                with zipfile.ZipFile(archive) as zf:
                    names = set(zf.namelist())
                if target_id.startswith("macos"):
                    # Per plan §5, macOS outer .zip stores the .dmg and 7 license files directly at the ZIP root.
                    self.assertEqual(names, {f"Minase-0.1.0-{target_id}.dmg", *LICENSE_DOCS})
                else:
                    self.assertTrue(all(n.startswith(f"minase-desktop-v0.1.0-{target_id}/") for n in names))

                extract_dir = root / f"unpacked-{target_id}"
                primary = desktop_dist.verify_desktop_zip(target_id, "0.1.0", archive, extract_dir)
                self.assertTrue(primary.is_file())
                base_dir = extract_dir if target_id.startswith("macos") else extract_dir / f"minase-desktop-v0.1.0-{target_id}"
                for doc in LICENSE_DOCS:
                    self.assertTrue((base_dir / doc).is_file(), f"missing {doc} in {target_id}")
                if target_id.startswith("linux"):
                    self.assertTrue(os.access(primary, os.X_OK))
                    for sname in sidecar_names:
                        self.assertTrue(os.access(base_dir / "bin" / sname, os.X_OK))
                    self.assertTrue((base_dir / "lib/Minase/resources" / desktop_dist.STANDARD_NET_FILENAME).is_file())
                elif target_id.startswith("macos"):
                    self.assertEqual(primary, extract_dir / f"Minase-0.1.0-{target_id}.dmg")

            # Corrupting Linux executable bit in zip must be rejected by verify_desktop_zip.
            linux_zip = out_dir / "minase-desktop-v0.1.0-linux-aarch64.zip"
            bad_zip = root / "minase-desktop-v0.1.0-linux-aarch64.zip"
            with zipfile.ZipFile(linux_zip, "r") as src, zipfile.ZipFile(bad_zip, "w") as dst:
                for info in src.infolist():
                    data = src.read(info.filename)
                    clone = zipfile.ZipInfo(info.filename)
                    clone.create_system = 3
                    clone.external_attr = (stat.S_IFREG | 0o644) << 16
                    dst.writestr(clone, data)
            with self.assertRaisesRegex(ValueError, "executable permission"):
                desktop_dist.verify_desktop_zip("linux-aarch64", "0.1.0", bad_zip, root / "bad-extract")

            # Extra or missing member in zip must be rejected by verify_desktop_zip.
            extra_dir = root / "extra-zip"
            extra_dir.mkdir()
            extra_zip = extra_dir / "minase-desktop-v0.1.0-macos-aarch64.zip"
            with zipfile.ZipFile(out_dir / "minase-desktop-v0.1.0-macos-aarch64.zip", "r") as src, zipfile.ZipFile(
                extra_zip, "w"
            ) as dst:
                for info in src.infolist():
                    dst.writestr(info, src.read(info.filename))
                extra = zipfile.ZipInfo("EXTRA.txt")
                extra.create_system = 3
                extra.external_attr = (stat.S_IFREG | 0o644) << 16
                dst.writestr(extra, b"unexpected")
            with self.assertRaisesRegex(ValueError, "unexpected or missing"):
                desktop_dist.verify_desktop_zip("macos-aarch64", "0.1.0", extra_zip, root / "extra-extract")

            sums = desktop_dist.desktop_checksums(out_dir, "0.1.0")
            lines = sums.read_text(encoding="ascii").strip().splitlines()
            self.assertEqual(len(lines), 6)

            # Extra file or missing archive must be rejected by desktop_checksums.
            stray = out_dir / "stray.zip"
            stray.write_bytes(b"stray")
            with self.assertRaises(ValueError):
                desktop_dist.desktop_checksums(out_dir, "0.1.0")
            stray.unlink()
            removed = out_dir / "minase-desktop-v0.1.0-linux-x86_64.zip"
            saved_bytes = removed.read_bytes()
            removed.unlink()
            with self.assertRaises(ValueError):
                desktop_dist.desktop_checksums(out_dir, "0.1.0")
            removed.write_bytes(saved_bytes)

    def test_check_smoke_report_enforces_engine_variants_decoded_piece_svgs_and_windows_console_absence(self) -> None:
        base_report = {
            "schema_version": 1,
            "language": "ja",
            "selected_engine_binary": "/tmp/app/bin/minase-v3",
            "host_supports_x86_64_v3": True,
            "eval_file_name": desktop_dist.STANDARD_NET_FILENAME,
            "network_sha256": desktop_dist.STANDARD_NET_SHA256,
            "settings_roundtrip_ok": True,
            "depth1_bestmove": "7i7h",
            "mate_solved_line": ["7g7d"],
            "post_mate_recovery_bestmove": "7i7h",
            "protocol_errors": 0,
            "reclaim_kind": "graceful_exit",
            "windows_console_absent": None,
            "webview": {
                "lang": "ja",
                "piece_count": 92,
                "decoded_piece_images": 42,
                "moved_piece_count": 1,
                "canvas_width": 320,
                "canvas_height": 160,
                "non_transparent_pixels": 400,
                "js_errors": [],
            },
        }
        desktop_dist.check_smoke_report(base_report, "linux-x86_64", "ja", "auto")
        desktop_dist.check_smoke_report(base_report, "linux-x86_64", "ja", "v3")

        v2_report = copy.deepcopy(base_report)
        v2_report["selected_engine_binary"] = "/tmp/app/bin/minase-v2"
        desktop_dist.check_smoke_report(v2_report, "linux-x86_64", "ja", "v2")
        # Auto on v3-capable x86_64 hosts must select minase-v3, not silently fall back to minase-v2.
        v2_on_v3_host = copy.deepcopy(v2_report)
        v2_on_v3_host["host_supports_x86_64_v3"] = True
        with self.assertRaises(ValueError):
            desktop_dist.check_smoke_report(v2_on_v3_host, "linux-x86_64", "ja", "auto")
        # Conversely, on an x86-64-v2-only host (`host_supports_x86_64_v3 = False`), `auto` must select `minase-v2`!
        v2_only_host = copy.deepcopy(v2_report)
        v2_only_host["host_supports_x86_64_v3"] = False
        desktop_dist.check_smoke_report(v2_only_host, "linux-x86_64", "ja", "auto")
        v3_on_v2_only_host = copy.deepcopy(base_report)
        v3_on_v2_only_host["host_supports_x86_64_v3"] = False
        with self.assertRaises(ValueError):
            desktop_dist.check_smoke_report(v3_on_v2_only_host, "linux-x86_64", "ja", "auto")
        missing_host_flag = copy.deepcopy(base_report)
        del missing_host_flag["host_supports_x86_64_v3"]
        with self.assertRaises(ValueError):
            desktop_dist.check_smoke_report(missing_host_flag, "linux-x86_64", "ja", "auto")

        win_report = copy.deepcopy(base_report)
        win_report["selected_engine_binary"] = r"C:\App\minase-v3.exe"
        win_report["windows_console_absent"] = True
        desktop_dist.check_smoke_report(win_report, "windows-x86_64", "ja", "auto")

        bad_cases: list[tuple[str, dict]] = []
        for field, bad_val in (
            ("schema_version", 2),
            ("language", "en"),
            ("network_sha256", "0" * 64),
            ("mate_solved_line", ["7g7e"]),
            ("protocol_errors", 1),
            ("reclaim_kind", "forced_kill"),
            ("depth1_bestmove", "resign"),
        ):
            corrupted = copy.deepcopy(base_report)
            corrupted[field] = bad_val
            bad_cases.append((field, corrupted))

        for w_field, bad_val in (
            ("piece_count", 91),
            ("decoded_piece_images", 41),
            ("moved_piece_count", 0),
            ("non_transparent_pixels", 0),
            ("js_errors", ["failed to load piece SVG"]),
        ):
            corrupted = copy.deepcopy(base_report)
            corrupted["webview"][w_field] = bad_val
            bad_cases.append((f"webview.{w_field}", corrupted))

        win_missing_console_check = copy.deepcopy(win_report)
        win_missing_console_check["windows_console_absent"] = None
        bad_cases.append(("windows_console_absent", win_missing_console_check))

        for label, corrupted in bad_cases:
            target = "windows-x86_64" if label == "windows_console_absent" else "linux-x86_64"
            with self.subTest(corrupted=label), self.assertRaises(ValueError):
                desktop_dist.check_smoke_report(corrupted, target, "ja", "auto")

    def test_publish_desktop_draft_creates_updates_verifies_assets_and_rejects_published_releases(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_desktop_manifests(root, tauri_ver="0.1.0", cargo_ver="0.1.0", pkg_ver="0.1.0", lock_ver="0.1.0")
            artifacts = root / "artifacts"
            artifacts.mkdir()
            expected_assets = {"SHA256SUMS.txt"}
            for target_id, _, _, _, _ in EXPECTED_ROWS:
                name = desktop_dist.archive_name(target_id, "0.1.0")
                (artifacts / name).write_bytes(f"zip-{target_id}".encode("utf-8"))
                expected_assets.add(name)

            # 1. Already-published release must be rejected without running gh release create/upload.
            ran: list[list[str]] = []
            with self.assertRaisesRegex(ValueError, "already published"):
                desktop_dist.publish_desktop_draft(
                    "desktop-v0.1.0",
                    "stepney141/minase",
                    artifacts,
                    root,
                    runner=lambda cmd, **_: ran.append([str(c) for c in cmd]),
                    output_runner=lambda *_: "desktop-v0.1.0\tfalse\n",
                )
            self.assertEqual(ran, [])

            # 2. Absent release creates draft (with non-symlink macOS note), re-checks draft state, uploads 7 files, and verifies 7 assets.
            states = iter(
                [
                    "v3.2.0\tfalse\n",
                    "v3.2.0\tfalse\ndesktop-v0.1.0\ttrue\n",
                    json.dumps({"isDraft": True, "assets": [{"name": n} for n in sorted(expected_assets)]}),
                ]
            )
            captured_notes = ""

            def fake_runner(cmd, **_):
                str_cmd = [str(c) for c in cmd]
                ran.append(str_cmd)
                if str_cmd[:3] == ["gh", "release", "create"]:
                    notes_idx = str_cmd.index("--notes-file") + 1
                    nonlocal captured_notes
                    captured_notes = pathlib.Path(str_cmd[notes_idx]).read_text(encoding="utf-8")

            desktop_dist.publish_desktop_draft(
                "desktop-v0.1.0",
                "stepney141/minase",
                artifacts,
                root,
                runner=fake_runner,
                output_runner=lambda *_: next(states),
            )
            self.assertEqual(len(ran), 2)
            self.assertEqual(ran[0][:3], ["gh", "release", "create"])
            self.assertIn("--draft", ran[0])
            self.assertIn("--verify-tag", ran[0])
            self.assertIn("symlinks", captured_notes)
            self.assertEqual(ran[1][:3], ["gh", "release", "upload"])
            self.assertIn("--clobber", ran[1])

            # 3. Existing draft skips create and updates assets; if concurrently published before upload, aborts before upload!
            ran.clear()
            race_states = iter(
                [
                    "desktop-v0.1.0\ttrue\n",
                    "desktop-v0.1.0\tfalse\n",
                ]
            )
            with self.assertRaisesRegex(ValueError, "draft"):
                desktop_dist.publish_desktop_draft(
                    "desktop-v0.1.0",
                    "stepney141/minase",
                    artifacts,
                    root,
                    runner=fake_runner,
                    output_runner=lambda *_: next(race_states),
                )
            self.assertEqual(ran, [])


if __name__ == "__main__":
    unittest.main()
