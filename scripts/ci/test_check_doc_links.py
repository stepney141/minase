#!/usr/bin/env python3
"""Tests for scripts/ci/check_doc_links.py, run against throwaway git repositories."""

from __future__ import annotations

import io
import os
import pathlib
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout

import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_doc_links  # noqa: E402


def git(root: pathlib.Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(root), *args], capture_output=True, check=True, text=True
    ).stdout.strip()


class RepositoryTestCase(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self._tmp.name)
        git(self.root, "init", "-q")
        git(self.root, "config", "user.email", "test@example.com")
        git(self.root, "config", "user.name", "test")
        self._cwd = os.getcwd()
        os.chdir(self.root)

    def tearDown(self) -> None:
        os.chdir(self._cwd)
        self._tmp.cleanup()

    def write(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def commit(self) -> str:
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "-m", "commit")
        return git(self.root, "rev-parse", "HEAD")

    def check(self, *args: str) -> tuple[int, list[str]]:
        out = io.StringIO()
        with redirect_stdout(out):
            status = check_doc_links.main(list(args))
        return status, out.getvalue().splitlines()


class WorkingTreeTest(RepositoryTestCase):
    def test_link_left_behind_by_a_move_into_a_subdirectory_is_reported(self) -> None:
        # docs/plans/a.md moved to docs/plans/archived/a.md keeps a link that was right before.
        self.write("docs/plans/b.md", "# B\n")
        self.write("docs/plans/archived/a.md", "# A\n\nSee [B](b.md) and [B again](../b.md).\n")
        status, lines = self.check()
        self.assertEqual(status, 1)
        self.assertEqual(lines, ["docs/plans/archived/a.md:3: b.md"])

    def test_links_resolve_from_the_file_directory_and_from_the_root(self) -> None:
        self.write("docs/guide.md", "# Guide\n")
        self.write(
            "docs/plans/archived/a.md",
            "[guide](../../guide.md#section) [root](/docs/guide.md) [readme](../../../README.md)\n",
        )
        self.write("README.md", "[a](docs/plans/archived/a.md)\n")
        self.assertEqual(self.check(), (0, []))

    def test_code_external_urls_and_non_markdown_targets_are_not_checked(self) -> None:
        self.write(
            "a.md",
            "\n".join(
                [
                    "```markdown",
                    "[in a fence](missing-1.md)",
                    "```",
                    "~~~~",
                    "```",
                    "[in a tilde fence holding a backtick line](missing-2.md)",
                    "~~~~",
                    "`[in a code span](missing-3.md)`",
                    "[url](https://example.com/missing.md) [anchor](#heading)",
                    "[code](src/missing.rs) [data](data/missing.json) [dir](missing/)",
                ]
            )
            + "\n",
        )
        self.assertEqual(self.check(), (0, []))

    def test_reference_definitions_and_angle_bracket_targets_are_checked(self) -> None:
        self.write("a.md", "[x][ref] [y](<missing 2.md>)\n\n[ref]: missing-1.md\n[^note]: not a link\n")
        status, lines = self.check()
        self.assertEqual(status, 1)
        self.assertEqual(lines, ["a.md:1: <missing 2.md>", "a.md:3: missing-1.md"])

    def test_link_that_climbs_above_the_repository_is_reported(self) -> None:
        self.write("docs/a.md", "[outside](../../outside.md)\n")
        status, lines = self.check()
        self.assertEqual(status, 1)
        self.assertEqual(lines, ["docs/a.md:1: ../../outside.md"])

    def test_untracked_file_counts_but_ignored_file_does_not(self) -> None:
        self.write(".gitignore", "/data\n")
        self.write("new.md", "# not yet added\n")
        self.write("data/record.md", "# ignored\n")
        self.write("a.md", "[new](new.md) [ignored](data/record.md)\n")
        status, lines = self.check()
        self.assertEqual(status, 1)
        self.assertEqual(lines, ["a.md:1: data/record.md"])


class CommittedTreeTest(RepositoryTestCase):
    def test_rev_checks_the_commit_not_the_uncommitted_fix(self) -> None:
        self.write("a.md", "[b](b.md)\n")
        broken = self.commit()
        self.write("b.md", "# B\n")
        self.assertEqual(self.check(), (0, []))
        status, lines = self.check("--rev", broken)
        self.assertEqual(status, 1)
        self.assertEqual(lines, ["a.md:1: b.md"])

    def test_rev_reads_markdown_from_the_commit(self) -> None:
        self.write("b.md", "# B\n")
        self.write("a.md", "[b](b.md)\n")
        clean = self.commit()
        self.write("a.md", "[c](c.md)\n")
        self.assertEqual(self.check("--rev", clean), (0, []))

    def test_pre_push_hook_rejects_a_pushed_commit_with_a_broken_link(self) -> None:
        hook = pathlib.Path(__file__).resolve().parents[2] / ".githooks" / "pre-push"
        checker = pathlib.Path(check_doc_links.__file__).resolve()
        (self.root / "scripts/ci").mkdir(parents=True)
        (self.root / "scripts/ci/check_doc_links.py").write_bytes(checker.read_bytes())
        self.write("b.md", "# B\n")
        self.write("a.md", "[b](b.md)\n")
        clean = self.commit()
        self.write("a.md", "[c](c.md)\n")
        broken = self.commit()
        zero = "0" * 40

        def push(local_sha: str) -> subprocess.CompletedProcess[str]:
            line = f"refs/heads/master {local_sha} refs/heads/master {zero}\n"
            return subprocess.run(
                ["sh", str(hook), "origin", "url"],
                input=line, capture_output=True, text=True, cwd=self.root,
            )

        self.assertEqual(push(clean).returncode, 0)
        rejected = push(broken)
        self.assertEqual(rejected.returncode, 1)
        self.assertIn("a.md:1: c.md", rejected.stdout)
        deletion = subprocess.run(
            ["sh", str(hook), "origin", "url"],
            input=f"(delete) {zero} refs/heads/old {broken}\n",
            capture_output=True, text=True, cwd=self.root,
        )
        self.assertEqual(deletion.returncode, 0)


if __name__ == "__main__":
    unittest.main()
