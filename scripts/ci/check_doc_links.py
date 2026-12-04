#!/usr/bin/env python3
"""Check that relative links between the repository's Markdown files point to existing files.

Usage (from anywhere inside the repository):

    python3 scripts/ci/check_doc_links.py            # the working tree
    python3 scripts/ci/check_doc_links.py --rev REV  # the tree of commit REV

The working tree mode sees tracked files and untracked files that are not ignored, so a
file moved with plain `mv` counts at its new path before it is staged. The `--rev` mode
reads every file from the commit itself; the pre-push hook (`.githooks/pre-push`) uses it
so that uncommitted edits cannot hide a broken link in the commit being pushed.

Inline links `[text](target)` and reference definitions `[label]: target` whose target is a
Markdown file (`.md`) are checked; links to code, data, and directories are not, because
frozen records keep links to code as it was when they were written. Targets with a URL
scheme, pure fragments `#...`, and anything inside fenced code blocks or inline code spans
are skipped. A target's fragment is ignored, so only the existence of the file is checked.
A target starting with `/` is resolved from the repository root, as GitHub does; any other
target from the linking file's directory.

Each broken link is printed as `path:line: target`, and the exit status is 1.
"""

from __future__ import annotations

import argparse
import os
import posixpath
import re
import subprocess
import sys
from dataclasses import dataclass
from urllib.parse import unquote

FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")
CODE_SPAN = re.compile(r"(`+)(.+?)\1")
INLINE_LINK = re.compile(r"\]\(\s*(<[^>\n]*>|[^)\s]+)")
REFERENCE_DEFINITION = re.compile(r"^ {0,3}\[(?!\^)[^\]]+\]:\s*(<[^>\n]*>|\S+)")
URL_SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")


@dataclass(frozen=True)
class BrokenLink:
    path: str
    line: int
    target: str

    def __str__(self) -> str:
        return f"{self.path}:{self.line}: {self.target}"


@dataclass(frozen=True)
class Tree:
    """Repository-relative POSIX paths of the files in one tree, and the Markdown texts."""

    files: frozenset[str]
    markdown: dict[str, str]


def link_targets(text: str) -> list[tuple[int, str]]:
    """Return (line number, raw target) for every link outside code in a Markdown text."""
    targets: list[tuple[int, str]] = []
    fence: str | None = None
    for number, line in enumerate(text.splitlines(), start=1):
        opening = FENCE.match(line)
        if fence is not None:
            if opening and opening.group(1)[0] == fence[0] and len(opening.group(1)) >= len(fence):
                fence = None
            continue
        if opening:
            fence = opening.group(1)
            continue
        line = CODE_SPAN.sub(lambda m: " " * len(m.group(0)), line)
        for match in INLINE_LINK.finditer(line):
            targets.append((number, match.group(1)))
        definition = REFERENCE_DEFINITION.match(line)
        if definition:
            targets.append((number, definition.group(1)))
    return targets


def resolve(source: str, raw_target: str) -> str | None:
    """Return the repository-relative path a link to a Markdown file points to, or None.

    None means the link is not checked. A path that climbs above the repository root is
    returned with its leading `..`.
    """
    target = raw_target.strip("<>")
    if URL_SCHEME.match(target):
        return None
    target = unquote(target.split("#", 1)[0])
    if not target.endswith(".md"):
        return None
    if target.startswith("/"):
        return posixpath.normpath(target.lstrip("/"))
    return posixpath.normpath(posixpath.join(posixpath.dirname(source), target))


def broken_links(tree: Tree) -> list[BrokenLink]:
    found: list[BrokenLink] = []
    for source in sorted(tree.markdown):
        for line, raw_target in link_targets(tree.markdown[source]):
            resolved = resolve(source, raw_target)
            if resolved is not None and resolved not in tree.files:
                found.append(BrokenLink(source, line, raw_target))
    return found


def git(root: str, *args: str, stdin: bytes | None = None) -> bytes:
    return subprocess.run(
        ["git", "-C", root, *args], input=stdin, capture_output=True, check=True
    ).stdout


def working_tree(root: str) -> Tree:
    listed = git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard")
    files = frozenset(
        path
        for path in listed.decode().split("\0")
        if path and os.path.lexists(os.path.join(root, path))
    )
    markdown = {}
    for path in files:
        if path.endswith(".md") and os.path.isfile(os.path.join(root, path)):
            with open(os.path.join(root, path), encoding="utf-8") as file:
                markdown[path] = file.read()
    return Tree(files, markdown)


def committed_tree(root: str, rev: str) -> Tree:
    listed = git(root, "ls-tree", "-r", "-z", rev).decode().split("\0")
    files: set[str] = set()
    blobs: dict[str, str] = {}
    for entry in listed:
        if not entry:
            continue
        meta, path = entry.split("\t", 1)
        mode, kind, sha = meta.split(" ")
        files.add(path)
        # Mode 120000 is a symbolic link whose blob is the link target, not Markdown.
        if kind == "blob" and mode != "120000" and path.endswith(".md"):
            blobs[path] = sha
    paths = sorted(blobs)
    batch = git(root, "cat-file", "--batch", stdin="".join(f"{blobs[p]}\n" for p in paths).encode())
    markdown = {}
    offset = 0
    for path in paths:
        header_end = batch.index(b"\n", offset)
        size = int(batch[offset:header_end].split(b" ")[2])
        start = header_end + 1
        markdown[path] = batch[start : start + size].decode("utf-8")
        offset = start + size + 1
    return Tree(frozenset(files), markdown)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("--rev", help="check the tree of this commit instead of the working tree")
    args = parser.parse_args(argv)
    root = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], capture_output=True, check=True, text=True
    ).stdout.strip()
    tree = committed_tree(root, args.rev) if args.rev else working_tree(root)
    found = broken_links(tree)
    for link in found:
        print(link)
    if found:
        where = f"commit {args.rev}" if args.rev else "the working tree"
        print(f"{len(found)} broken relative link(s) in {where}.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
