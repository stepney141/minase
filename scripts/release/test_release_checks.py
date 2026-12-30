#!/usr/bin/env python3
"""Unit tests for scripts/release/release_checks.py."""

from __future__ import annotations

import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import dist  # noqa: E402
import release_checks  # noqa: E402

SAMPLE_CHANGELOG = """\
## v3.0.0-alpha.1 (2026-11-20)

Summary line for alpha.

### Features

- **eval:** Read the NNUE network from EvalFile

## v2.6.0 (2026-10-25)

### Bug fixes

- **search:** Fix deadline handling

## minase-core-v0.3.0 (2026-11-20)

### Performance

- **movegen:** Speed up slider lookups
"""
V2_6_NOTES = "### Bug fixes\n\n- **search:** Fix deadline handling\n"

# The package ships the non-production assets listed in the release policy.
PACKAGE_NETS = {
    "nets/nnue-epoch0-pst.bin",
    "nets/pst-init.bin",
    "nets/pst.bin",
    "nets/test-layer-stack.bin",
}


def _write_fake_workspace(root: pathlib.Path, engine_ver: str, core_ver: str) -> None:
    (root / "crates/minase").mkdir(parents=True)
    (root / "crates/minase-core").mkdir(parents=True)
    (root / "crates/minase/Cargo.toml").write_text(
        f'[package]\nname = "minase"\nversion = "{engine_ver}"\n',
        encoding="utf-8",
    )
    (root / "crates/minase-core/Cargo.toml").write_text(
        f'[package]\nname = "minase-core"\nversion = "{core_ver}"\n',
        encoding="utf-8",
    )
    (root / "CHANGELOG.md").write_text(SAMPLE_CHANGELOG, encoding="utf-8")
    (root / "crates/minase-core/CHANGELOG.md").write_text(SAMPLE_CHANGELOG, encoding="utf-8")


def _populate_engine_artifacts(directory: pathlib.Path, version: str) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    for target_id in dist.TARGETS:
        (directory / dist.archive_name(target_id, version)).write_bytes(b"archive")


class ResolveTagMetadataTests(unittest.TestCase):
    def test_resolves_engine_prerelease_tag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0-alpha.1", "0.3.0")
            meta = release_checks.resolve_tag_metadata(
                "v3.0.0-alpha.1", root, expected_crate="minase"
            )
            self.assertEqual(
                meta,
                {
                    "crate": "minase",
                    "version": "3.0.0-alpha.1",
                    "changelog": "CHANGELOG.md",
                    "prerelease": "true",
                    "title": "minase v3.0.0-alpha.1",
                },
            )

    def test_resolves_core_stable_tag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0", "0.3.1")
            meta = release_checks.resolve_tag_metadata(
                "minase-core-v0.3.1", root, expected_crate="minase-core"
            )
            self.assertEqual(
                meta,
                {
                    "crate": "minase-core",
                    "version": "0.3.1",
                    "changelog": "crates/minase-core/CHANGELOG.md",
                    "prerelease": "false",
                    "title": "minase-core v0.3.1",
                },
            )

    def test_rejects_expected_crate_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0", "0.3.1")
            with self.assertRaisesRegex(ValueError, "expected 'minase'"):
                release_checks.resolve_tag_metadata(
                    "minase-core-v0.3.1", root, expected_crate="minase"
                )
            with self.assertRaisesRegex(ValueError, "expected 'minase-core'"):
                release_checks.resolve_tag_metadata(
                    "v3.0.0", root, expected_crate="minase-core"
                )

    def test_rejects_version_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0-alpha.1", "0.3.0")
            with self.assertRaisesRegex(ValueError, "expects minase version 3.0.0"):
                release_checks.resolve_tag_metadata("v3.0.0", root)

    def test_rejects_unsupported_prefix_and_empty_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0", "0.3.0")
            with self.assertRaisesRegex(ValueError, "unsupported release tag"):
                release_checks.resolve_tag_metadata("net-nnue-p-20261121", root)
            with self.assertRaisesRegex(ValueError, "empty version"):
                release_checks.resolve_tag_metadata("v", root)


class CheckPackageNetsTests(unittest.TestCase):
    def test_accepts_exact_allowlist_with_other_crate_files(self) -> None:
        files = [
            "Cargo.toml",
            "src/lib.rs",
            *PACKAGE_NETS,
        ]
        release_checks.check_nets_list(files)

    def test_rejects_unexpected_production_net(self) -> None:
        files = [
            *PACKAGE_NETS,
            "nets/minase-nnue-p-jcsa-20261118-37054c9e.nnue",
        ]
        with self.assertRaisesRegex(ValueError, "unexpected files under nets/"):
            release_checks.check_nets_list(files)

    def test_rejects_missing_expected_net(self) -> None:
        files = PACKAGE_NETS - {"nets/test-layer-stack.bin"}
        with self.assertRaisesRegex(ValueError, "unexpected files under nets/"):
            release_checks.check_nets_list(files)


class VerifyPackageTests(unittest.TestCase):
    def test_verifies_minase_core_with_locked_cargo_package(self) -> None:
        calls = []

        def fake_runner(cmd, *, cwd=None, capture_output=False):
            calls.append((list(cmd), cwd, capture_output))
            return ""

        root = pathlib.Path("/repo")
        release_checks.verify_package("minase-core", root, allow_dirty=True, runner=fake_runner)
        self.assertEqual(
            calls,
            [(["cargo", "package", "-p", "minase-core", "--locked", "--allow-dirty"], root, False)],
        )

    def test_verifies_minase_nets_before_packaging(self) -> None:
        calls = []

        def fake_runner(cmd, *, cwd=None, capture_output=False):
            calls.append((list(cmd), cwd, capture_output))
            if "--list" in cmd:
                return "\n".join(["Cargo.toml", *sorted(PACKAGE_NETS)]) + "\n"
            return ""

        root = pathlib.Path("/repo")
        release_checks.verify_package("minase", root, runner=fake_runner)
        self.assertEqual(
            calls,
            [
                (["cargo", "package", "-p", "minase", "--list"], root, True),
                (["cargo", "package", "-p", "minase", "--locked", "--no-verify"], root, False),
            ],
        )

    def test_aborts_before_packaging_when_unexpected_net_is_listed(self) -> None:
        calls = []

        def fake_runner(cmd, *, cwd=None, capture_output=False):
            calls.append(list(cmd))
            return "\n".join([*sorted(PACKAGE_NETS), "nets/prod.nnue"]) + "\n"

        with self.assertRaisesRegex(ValueError, "unexpected files under nets/"):
            release_checks.verify_package("minase", pathlib.Path("/repo"), runner=fake_runner)
        self.assertEqual(len(calls), 1)


class ExtractReleaseNotesTests(unittest.TestCase):
    def test_extracts_each_release_section(self) -> None:
        for tag, expected in (
            ("v3.0.0-alpha.1",
             "Summary line for alpha.\n\n### Features\n\n- **eval:** Read the NNUE network from EvalFile\n"),
            ("v2.6.0", V2_6_NOTES),
            ("minase-core-v0.3.0", "### Performance\n\n- **movegen:** Speed up slider lookups\n"),
        ):
            with self.subTest(tag=tag):
                self.assertEqual(
                    release_checks.extract_release_notes(SAMPLE_CHANGELOG, tag), expected
                )

    def test_rejects_prefix_collision_tag(self) -> None:
        with self.assertRaisesRegex(ValueError, "not found"):
            release_checks.extract_release_notes(SAMPLE_CHANGELOG, "v3.0.0")

    def test_rejects_empty_duplicate_and_whitespace_tags(self) -> None:
        empty_changelog = "## v1.0.0 (2026-09-20)\n\n## v0.9.0 (2026-09-01)\n\n- Init\n"
        with self.assertRaisesRegex(ValueError, "empty"):
            release_checks.extract_release_notes(empty_changelog, "v1.0.0")

        dup_changelog = (
            "## v1.0.0 (2026-09-20)\n\n- First\n\n"
            "## v1.0.0 (2026-09-21)\n\n- Second\n"
        )
        with self.assertRaisesRegex(ValueError, "multiple"):
            release_checks.extract_release_notes(dup_changelog, "v1.0.0")

        with self.assertRaisesRegex(ValueError, "invalid tag"):
            release_checks.extract_release_notes(SAMPLE_CHANGELOG, "v1.0.0 extra")


class PublishDraftTests(unittest.TestCase):
    def test_parse_release_state(self) -> None:
        listing = "v2.6.0\tfalse\nv3.0.0-alpha.1\ttrue\n"
        self.assertEqual(release_checks.parse_release_state(listing, "v2.6.0"), "published")
        self.assertEqual(release_checks.parse_release_state(listing, "v3.0.0-alpha.1"), "draft")
        self.assertEqual(release_checks.parse_release_state(listing, "v9.9.9"), "absent")
        with self.assertRaisesRegex(ValueError, "multiple releases"):
            release_checks.parse_release_state("v2.6.0\ttrue\nv2.6.0\tfalse\n", "v2.6.0")
        with self.assertRaisesRegex(ValueError, "unexpected release listing"):
            release_checks.parse_release_state("v2.6.0\tmaybe\n", "v2.6.0")

    def test_engine_creates_draft_with_prerelease_and_uploads_ten_assets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "3.0.0-alpha.1", "0.3.0")
            artifacts = root / "artifacts"
            _populate_engine_artifacts(artifacts, "3.0.0-alpha.1")

            calls: list[list[str]] = []
            captured_notes: list[str] = []

            def fake_runner(cmd, *, cwd=None, capture_output=False):
                cmd_list = list(cmd)
                calls.append(cmd_list)
                if cmd_list[:2] == ["gh", "api"]:
                    return ""
                if cmd_list[:3] == ["gh", "release", "create"]:
                    notes_path = pathlib.Path(cmd_list[cmd_list.index("--notes-file") + 1])
                    captured_notes.append(notes_path.read_text(encoding="utf-8"))
                return ""

            release_checks.publish_draft(
                "v3.0.0-alpha.1", "minase", "owner/minase", root,
                artifacts_dir=artifacts, runner=fake_runner,
            )

            self.assertEqual(len(calls), 3)
            self.assertEqual(calls[1][:4], ["gh", "release", "create", "v3.0.0-alpha.1"])
            self.assertIn("--draft", calls[1])
            self.assertIn("--prerelease", calls[1])
            self.assertIn("https://github.com/owner/minase/tree/v3.0.0-alpha.1", captured_notes[0])
            self.assertIn("SHA256SUMS.txt", captured_notes[0])
            self.assertEqual(calls[2][:4], ["gh", "release", "upload", "v3.0.0-alpha.1"])
            self.assertEqual(calls[2][-1], "--clobber")
            uploaded = [pathlib.Path(p).name for p in calls[2][4:-1]]
            self.assertEqual(len(uploaded), 10)
            self.assertIn("SHA256SUMS.txt", uploaded)

    def test_engine_rerun_overwrites_existing_draft_assets_without_recreating_draft(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "2.6.0", "0.3.0")
            artifacts = root / "artifacts"
            _populate_engine_artifacts(artifacts, "2.6.0")

            calls: list[list[str]] = []

            def fake_runner(cmd, *, cwd=None, capture_output=False):
                cmd_list = list(cmd)
                calls.append(cmd_list)
                return "v2.6.0\ttrue\n" if cmd_list[:2] == ["gh", "api"] else ""

            release_checks.publish_draft(
                "v2.6.0", "minase", "owner/minase", root,
                artifacts_dir=artifacts, runner=fake_runner,
            )
            self.assertEqual([c[:3] for c in calls], [["gh", "api", "--paginate"], ["gh", "release", "upload"]])

    def test_engine_refuses_to_modify_published_release(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "2.6.0", "0.3.0")
            artifacts = root / "artifacts"
            _populate_engine_artifacts(artifacts, "2.6.0")

            calls: list[list[str]] = []

            def fake_runner(cmd, *, cwd=None, capture_output=False):
                cmd_list = list(cmd)
                calls.append(cmd_list)
                return "v2.6.0\tfalse\n"

            with self.assertRaisesRegex(ValueError, "already published"):
                release_checks.publish_draft(
                    "v2.6.0", "minase", "owner/minase", root,
                    artifacts_dir=artifacts, runner=fake_runner,
                )
            self.assertEqual(len(calls), 1)

    def test_core_creates_draft_or_skips_when_release_exists(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "2.6.0", "0.3.0")

            for listing, expect_create in (("", True), ("minase-core-v0.3.0\ttrue\n", False), ("minase-core-v0.3.0\tfalse\n", False)):
                with self.subTest(listing=listing):
                    calls: list[list[str]] = []
                    captured_notes: list[str] = []

                    def fake_runner(cmd, *, cwd=None, capture_output=False):
                        cmd_list = list(cmd)
                        calls.append(cmd_list)
                        if cmd_list[:2] == ["gh", "api"]:
                            return listing
                        if cmd_list[:3] == ["gh", "release", "create"]:
                            notes_path = pathlib.Path(cmd_list[cmd_list.index("--notes-file") + 1])
                            captured_notes.append(notes_path.read_text(encoding="utf-8"))
                        return ""

                    msg = release_checks.publish_draft(
                        "minase-core-v0.3.0", "minase-core", "owner/minase", root, runner=fake_runner,
                    )
                    if expect_create:
                        self.assertEqual([c[:3] for c in calls], [["gh", "api", "--paginate"], ["gh", "release", "create"]])
                        self.assertNotIn("--prerelease", calls[1])
                        self.assertNotIn("SHA256SUMS.txt", captured_notes[0])
                    else:
                        self.assertEqual(len(calls), 1)
                        self.assertIn("skipping draft creation", msg)

    def test_publish_draft_rejects_mismatched_artifacts_dir_and_invalid_repo(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "2.6.0", "0.3.0")
            with self.assertRaisesRegex(ValueError, "--artifacts-dir is required"):
                release_checks.publish_draft("v2.6.0", "minase", "owner/minase", root)
            with self.assertRaisesRegex(ValueError, "--artifacts-dir is not allowed"):
                release_checks.publish_draft(
                    "minase-core-v0.3.0", "minase-core", "owner/minase", root, artifacts_dir=root
                )
            with self.assertRaisesRegex(ValueError, "invalid repository name"):
                release_checks.publish_draft("minase-core-v0.3.0", "minase-core", "not-a-repo", root)


class CliTests(unittest.TestCase):
    def test_resolve_tag_cli(self) -> None:
        script = pathlib.Path(__file__).resolve().parent / "release_checks.py"
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _write_fake_workspace(root, "2.6.0", "0.2.0")
            gh_out = root / "gh_output.txt"
            gh_out.write_text("existing=preserved\n", encoding="utf-8")

            res = subprocess.run(
                [
                    sys.executable,
                    str(script),
                    "resolve-tag",
                    "v2.6.0",
                    "--expected-crate",
                    "minase",
                    "--repo-root",
                    str(root),
                    "--github-output",
                    str(gh_out),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, msg=res.stderr)
            self.assertEqual(res.stdout, "")
            self.assertCountEqual(
                [tuple(line.split("=", 1)) for line in gh_out.read_text(encoding="utf-8").splitlines()],
                [
                    ("existing", "preserved"),
                    ("crate", "minase"),
                    ("version", "2.6.0"),
                    ("changelog", "CHANGELOG.md"),
                    ("prerelease", "false"),
                    ("title", "minase v2.6.0"),
                ],
            )

            mismatch = subprocess.run(
                [
                    sys.executable,
                    str(script),
                    "resolve-tag",
                    "v2.6.0",
                    "--expected-crate",
                    "minase-core",
                    "--repo-root",
                    str(root),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(mismatch.returncode, 1)
            self.assertIn("expected 'minase-core'", mismatch.stderr)


if __name__ == "__main__":
    unittest.main()
