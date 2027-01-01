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
    _write_npm_lock(root, {"apps/desktop": {"name": "minase-desktop", "version": lock_ver}})


UI_NAME = "@stepney141/minase-chushogi-ui"
UI_LICENSE = "(GPL-3.0-or-later AND CC-BY-SA-4.0)"


def _write_npm_lock(root: pathlib.Path, packages: dict) -> pathlib.Path:
    lock = root / "package-lock.json"
    lock.write_text(json.dumps({"lockfileVersion": 3, "packages": {"": {}, **packages}}), encoding="utf-8")
    return lock


class NpmLicenseTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = pathlib.Path(temporary.name)
        self.nm = self.root / "node_modules"
        self.nm.mkdir()

    def write_license(self, path: str, text: str) -> None:
        license_path = self.root / path
        license_path.parent.mkdir(parents=True, exist_ok=True)
        license_path.write_text(text, encoding="utf-8")

    def generate(self, packages: dict) -> str:
        output = self.root / "licenses.txt"
        desktop_dist.generate_npm_third_party_licenses(_write_npm_lock(self.root, packages), self.nm, output)
        return output.read_text(encoding="utf-8")

    def test_real_lock_runtime_closure_and_licenses(self) -> None:
        packages = desktop_dist.npm_runtime_packages(REPO_ROOT / "package-lock.json")
        licenses = {name: info.get("license") for _, name, info in packages}
        self.assertCountEqual(
            [name for _, name, _ in packages],
            [UI_NAME, "@tauri-apps/api", "chart.js", "shogiground", "@kurkle/color"],
        )
        self.assertEqual(licenses[UI_NAME], UI_LICENSE)
        for _, name, info in packages:
            expression = info.get("license")
            with self.subTest(package=name):
                self.assertIsInstance(expression, str)
                self.assertTrue(desktop_dist.valid_license(expression), expression)

    def test_workspace_link_uses_real_metadata_files_and_peer_dependencies(self) -> None:
        packages = {
            "apps/desktop": {"dependencies": {UI_NAME: "0.0.0"}},
            f"node_modules/{UI_NAME}": {"link": True, "resolved": "packages/chushogi-ui"},
            "packages/chushogi-ui": {
                "name": UI_NAME,
                "version": "0.0.0",
                "license": UI_LICENSE,
                "peerDependencies": {"chart.js": "4.5.1"},
            },
            "node_modules/chart.js": {"version": "4.5.1", "license": "MIT"},
        }
        self.write_license("packages/chushogi-ui/LICENSE", "GPLv3 UI text\n")
        self.write_license("packages/chushogi-ui/pieces/ryoko_1kanji/LICENSE.md", "ryoko_1kanji CC BY-SA 4.0 by nexxogen\n")
        self.write_license("node_modules/chart.js/license.md", "MIT License for chart.js\n")
        text = self.generate(packages)
        self.assertIn(f"{'=' * 79}\n{UI_NAME} 0.0.0\nLicense: {UI_LICENSE}\n", text)
        self.assertIn("LICENSE\nGPLv3 UI text", text)
        self.assertIn("pieces/ryoko_1kanji/LICENSE.md\nryoko_1kanji CC BY-SA 4.0 by nexxogen", text)
        self.assertIn("chart.js 4.5.1\nLicense: MIT\n\nlicense.md\nMIT License for chart.js", text)

        (self.root / "packages/chushogi-ui/pieces/ryoko_1kanji/LICENSE.md").unlink()
        with self.assertRaisesRegex(ValueError, "piece license"):
            self.generate(packages)

    def test_workspace_link_rejects_missing_empty_unknown_or_link_targets(self) -> None:
        for target in ({}, {"resolved": ""}, {"resolved": "packages/missing"}, {"resolved": "node_modules/indirect"}):
            with self.subTest(target=target), self.assertRaisesRegex(ValueError, "invalid npm workspace target"):
                desktop_dist.npm_runtime_packages(_write_npm_lock(self.root, {
                    "apps/desktop": {"dependencies": {UI_NAME: "0.0.0"}},
                    f"node_modules/{UI_NAME}": {"link": True, **target},
                    "node_modules/indirect": {"link": True, "resolved": "packages/chushogi-ui"},
                    "packages/chushogi-ui": {"name": UI_NAME, "version": "0.0.0", "license": UI_LICENSE},
                }))

    def test_workspace_copying_does_not_replace_required_license(self) -> None:
        self.write_license("packages/chushogi-ui/COPYING", "GPLv3 UI text\n")
        self.write_license("packages/chushogi-ui/pieces/ryoko_1kanji/LICENSE.md", "Piece license\n")
        with self.assertRaisesRegex(ValueError, "missing npm LICENSE"):
            self.generate({
                "apps/desktop": {"dependencies": {UI_NAME: "0.0.0"}},
                f"node_modules/{UI_NAME}": {"link": True, "resolved": "packages/chushogi-ui"},
                "packages/chushogi-ui": {"name": UI_NAME, "version": "0.0.0", "license": UI_LICENSE},
            })

    def test_nested_dependency_shadows_root_unless_root_is_also_reached(self) -> None:
        for direct_b in (False, True):
            with self.subTest(direct_b=direct_b):
                dependencies = {"a": "1.0.0"}
                if direct_b:
                    dependencies["b"] = "1.0.0"
                packages = {
                    "apps/desktop": {"dependencies": dependencies},
                    "node_modules/a": {"version": "1.0.0", "license": "MIT", "dependencies": {"b": "2.0.0"}},
                    "node_modules/b": {"version": "1.0.0", "license": "MIT"},
                    "node_modules/a/node_modules/b": {"version": "2.0.0", "license": "ISC"},
                }
                self.write_license("node_modules/a/LICENSE", "A license")
                self.write_license("node_modules/b/LICENSE", "Root B license")
                self.write_license("node_modules/a/node_modules/b/LICENSE", "Nested B license")
                text = self.generate(packages)
                self.assertIn("b 2.0.0\nLicense: ISC\n\nLICENSE\nNested B license", text)
                if direct_b:
                    self.assertIn("b 1.0.0\nLicense: MIT\n\nLICENSE\nRoot B license", text)
                else:
                    self.assertNotIn("b 1.0.0", text)

    def test_dependency_resolution_searches_parent_before_root(self) -> None:
        packages = {
            "apps/desktop": {"dependencies": {"a": "1.0.0"}},
            "node_modules/a": {"version": "1.0.0", "dependencies": {"b": "1.0.0"}},
            "node_modules/a/node_modules/b": {"version": "1.0.0", "dependencies": {"c": "2.0.0"}},
            "node_modules/a/node_modules/c": {"version": "2.0.0"},
            "node_modules/c": {"version": "1.0.0"},
        }
        closure = desktop_dist.npm_runtime_packages(_write_npm_lock(self.root, packages))
        self.assertEqual([info["version"] for _, name, info in closure if name == "c"], ["2.0.0"])

    def test_development_and_wasm_only_dependencies_are_not_reached(self) -> None:
        packages = {
            "apps/desktop": {"dependencies": {"api": "1.0.0"}, "devDependencies": {"vitest": "4.0.0"}},
            "apps/wasm": {"dependencies": {"wasm-only": "1.0.0"}},
            "node_modules/api": {"version": "1.0.0", "license": "MIT"},
            "node_modules/vitest": {"version": "4.0.0", "license": "UNLICENSED"},
            "node_modules/wasm-only": {"version": "1.0.0", "license": "UNLICENSED"},
        }
        self.write_license("node_modules/api/LICENSE", "API license")
        closure = desktop_dist.npm_runtime_packages(_write_npm_lock(self.root, packages))
        self.assertEqual({name for _, name, _ in closure}, {"api"})
        text = self.generate(packages)
        self.assertIn("api 1.0.0", text)
        self.assertNotIn("vitest", text)
        self.assertNotIn("wasm-only", text)

    def test_optional_and_unresolved_dependencies_fail_fast(self) -> None:
        packages = {"apps/desktop": {"dependencies": {"api": "1.0.0"}}}
        with self.assertRaisesRegex(ValueError, "unresolved.*api"):
            desktop_dist.npm_runtime_packages(_write_npm_lock(self.root, packages))
        packages["node_modules/api"] = {"version": "1.0.0", "optionalDependencies": {"opt": "1.0.0"}}
        with self.assertRaisesRegex(ValueError, "optionalDependencies"):
            desktop_dist.npm_runtime_packages(_write_npm_lock(self.root, packages))

    def test_missing_or_unsupported_license_expression_is_rejected(self) -> None:
        self.write_license("node_modules/api/LICENSE", "API license")
        for metadata in ({}, {"license": "UNLICENSED"}):
            with self.subTest(metadata=metadata), self.assertRaisesRegex(ValueError, "unsupported npm license"):
                self.generate({
                    "apps/desktop": {"dependencies": {"api": "1.0.0"}},
                    "node_modules/api": {"version": "1.0.0", **metadata},
                })

    def test_missing_or_empty_license_file_is_rejected(self) -> None:
        packages = {
            "apps/desktop": {"dependencies": {"api": "1.0.0"}},
            "node_modules/api": {"version": "1.0.0", "license": "MIT"},
        }
        (self.nm / "api").mkdir()
        with self.assertRaisesRegex(ValueError, "missing nonempty npm license"):
            self.generate(packages)
        self.write_license("node_modules/api/LICENSE", "   \n")
        with self.assertRaisesRegex(ValueError, "missing nonempty npm license"):
            self.generate(packages)

    def test_missing_node_modules_is_rejected(self) -> None:
        self.nm.rmdir()
        with self.assertRaisesRegex(ValueError, "missing npm modules directory"):
            self.generate({"apps/desktop": {}})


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
                with self.subTest(mismatch=field), self.assertRaisesRegex(ValueError, "manifest versions differ"):
                    desktop_dist.resolve_desktop_release(root, tag="desktop-v0.1.0")

    def test_resolve_desktop_release_rejects_missing_workspace_entry(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_desktop_manifests(root)
            _write_npm_lock(root, {})
            with self.assertRaisesRegex(ValueError, "missing.*apps/desktop"):
                desktop_dist.resolve_desktop_release(root)

    def test_resolve_desktop_release_rejects_missing_workspace_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_desktop_manifests(root)
            _write_npm_lock(root, {"apps/desktop": {"name": "minase-desktop"}})
            with self.assertRaisesRegex(ValueError, "missing.*apps/desktop version"):
                desktop_dist.resolve_desktop_release(root)

    def test_standard_net_metadata_and_derived_url(self) -> None:
        net = json.loads((REPO_ROOT / "apps/standard-net.json").read_text(encoding="utf-8"))
        self.assertEqual(set(net), {"hf_repo", "hf_revision", "hf_path", "filename", "bytes", "sha256"})
        self.assertEqual(net["filename"], net["hf_path"].rsplit("/", 1)[-1])
        self.assertRegex(net["sha256"], r"\A[0-9a-f]{64}\Z")
        self.assertIs(type(net["bytes"]), int)
        self.assertGreater(net["bytes"], 0)
        self.assertEqual(
            desktop_dist.STANDARD_NET_URL,
            "https://huggingface.co/stepney141/minase-nets/resolve/c26d6297bfec48871bbba835caf912d7fa35216d/"
            "nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue",
        )

    def test_load_standard_net_validates_schema_and_derives_url(self) -> None:
        valid = {
            "hf_repo": "owner/repository",
            "hf_revision": "revision",
            "hf_path": "subdirectory/standard.nnue",
            "filename": "standard.nnue",
            "bytes": 123,
            "sha256": "a" * 64,
        }
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "standard-net.json"
            path.write_text(json.dumps(valid), encoding="utf-8")
            net = desktop_dist.load_standard_net(path)
            self.assertEqual(net.url, "https://huggingface.co/owner/repository/resolve/revision/subdirectory/standard.nnue")
            self.assertEqual(net.bytes, 123)

            for payload, diagnostic in (
                *[({**valid, "bytes": size}, "bytes.*positive integer") for size in (None, 0, -1, True, "123")],
                ({key: value for key, value in valid.items() if key != "hf_repo"}, "missing.*hf_repo"),
                ({**valid, "url": net.url}, "unexpected.*url"),
                ({**valid, "hf_revision": ""}, "hf_revision.*nonempty string"),
                ({**valid, "hf_path": 42}, "hf_path.*nonempty string"),
                ({**valid, "sha256": "A" * 64}, "sha256.*lowercase"),
                ({**valid, "sha256": "a" * 63}, "sha256.*64"),
                ({**valid, "filename": "different.nnue"}, "filename.*hf_path"),
            ):
                path.write_text(json.dumps(payload), encoding="utf-8")
                with self.subTest(payload=payload), self.assertRaisesRegex(ValueError, diagnostic):
                    desktop_dist.load_standard_net(path)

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

    def test_notices_include_attributions_and_platform_guidance(self) -> None:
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
