#!/usr/bin/env python3
"""Check that settled docs/research/ notes are archived and indexed consistently.

Usage:

    python3 scripts/ci/check_research_archive.py
    python3 scripts/ci/check_research_archive.py --root PATH

Checks enforced against the repository's Markdown files:

1. `docs/research/README.md` has `## 現役の調査メモ` followed by `## 決着した調査メモ`, and rows
   within each table are ordered by creation date (oldest first).
2. Every standalone research note outside `docs/research/archived/` (excluding `protocols/`
   and appendix files under `<note>/` that belong to `<note>.md`) is indexed once under
   `現役の調査メモ`, and every standalone note under `docs/research/archived/` is indexed once
   under `決着した調査メモ`. Every note under `docs/research/protocols/` is linked from
   `docs/research/protocols/README.md`.
3. No active research note outside `docs/research/archived/` is referenced solely by settled
   documents (`docs/plans/archived/`, `docs/proposals/archived/`, or `docs/adr/`) without any
   incoming link from an active plan (`docs/plans/*.md`) or open proposal (`docs/proposals/*.md`).
"""

from __future__ import annotations

import argparse
import os
import pathlib
import re
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_doc_links  # noqa: E402

RESEARCH_README = "docs/research/README.md"
PROTOCOLS_README = "docs/research/protocols/README.md"
ACTIVE_HEADING = "## 現役の調査メモ"
SETTLED_HEADING = "## 決着した調査メモ"
DATE_RE = re.compile(r"^(\d{4})年(\d{1,2})月(\d{1,2})日$")


def owner_research_doc(path: str, all_files: frozenset[str]) -> str | None:
    """Return the standalone research note owning `path`, or None if not a research note."""
    if not path.startswith("docs/research/") or not path.endswith(".md"):
        return None
    if path in {RESEARCH_README, PROTOCOLS_README} or path.endswith("/README.md"):
        return None
    if path.startswith("docs/research/protocols/"):
        return path

    prefix = (
        "docs/research/archived/"
        if path.startswith("docs/research/archived/")
        else "docs/research/"
    )
    rest = path[len(prefix) :]
    if "/" in rest:
        top_dir = rest.split("/", 1)[0]
        parent_doc = f"{prefix}{top_dir}.md"
        if parent_doc in all_files:
            return parent_doc
    return path


def _parse_section_tables(
    section_name: str, text: str
) -> tuple[list[str], list[str]]:
    """Parse table rows in one README section and return (indexed doc paths, errors)."""
    indexed: list[str] = []
    errors: list[str] = []
    prev_date: tuple[int, int, int] | None = None
    prev_date_str = ""
    in_table = False

    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line.startswith("|"):
            in_table = False
            prev_date = None
            continue
        if line.startswith("| 作成日 |") or line.startswith("|---|"):
            in_table = True
            continue
        if not in_table:
            continue

        cols = [c.strip() for c in line.split("|")]
        if len(cols) < 4:
            continue
        date_str, doc_col = cols[1], cols[2]
        m_date = DATE_RE.match(date_str)
        if m_date is None:
            errors.append(f"{RESEARCH_README}: invalid date '{date_str}' in '{section_name}'")
        else:
            curr_date = (int(m_date.group(1)), int(m_date.group(2)), int(m_date.group(3)))
            if prev_date is not None and curr_date < prev_date:
                errors.append(
                    f"{RESEARCH_README}: date {date_str} precedes {prev_date_str} in '{section_name}'"
                )
            prev_date = curr_date
            prev_date_str = date_str

        targets = check_doc_links.link_targets(doc_col)
        if not targets:
            errors.append(f"{RESEARCH_README}: missing document link in '{section_name}' row: {line}")
            continue
        resolved = check_doc_links.resolve(RESEARCH_README, targets[0][1])
        if resolved is not None:
            indexed.append(resolved)

    return indexed, errors


def _is_active_referrer(path: str) -> bool:
    if path.endswith("/README.md"):
        return False
    return (
        path.startswith("docs/plans/") and not path.startswith("docs/plans/archived/")
    ) or (
        path.startswith("docs/proposals/") and not path.startswith("docs/proposals/archived/")
    )


def _is_settled_referrer(path: str) -> bool:
    if path.endswith("/README.md"):
        return False
    return (
        path.startswith("docs/plans/archived/")
        or path.startswith("docs/proposals/archived/")
        or path.startswith("docs/adr/")
    )


def check_tree(tree: check_doc_links.Tree) -> list[str]:
    errors: list[str] = []
    readme = tree.markdown.get(RESEARCH_README)
    if readme is None:
        return [f"{RESEARCH_README}: file is missing"]

    heading_matches = list(
        re.finditer(r"(?m)^(## (?:現役の調査メモ|決着した調査メモ))\s*$", readme)
    )
    headings = [m.group(1) for m in heading_matches]
    if headings != [ACTIVE_HEADING, SETTLED_HEADING]:
        return [
            f"{RESEARCH_README}: must contain '{ACTIVE_HEADING}' and '{SETTLED_HEADING}' sections"
        ]

    active_body = readme[heading_matches[0].end() : heading_matches[1].start()]
    settled_body = readme[heading_matches[1].end() :]

    active_indexed_list, active_errs = _parse_section_tables("現役の調査メモ", active_body)
    settled_indexed_list, settled_errs = _parse_section_tables("決着した調査メモ", settled_body)
    errors.extend(active_errs)
    errors.extend(settled_errs)

    seen_in_index: set[str] = set()
    for section_label, expect_archived, entries in (
        ("現役の調査メモ", False, active_indexed_list),
        ("決着した調査メモ", True, settled_indexed_list),
    ):
        for doc in entries:
            if doc in seen_in_index:
                errors.append(f"{RESEARCH_README}: duplicate index entry for {doc}")
            seen_in_index.add(doc)
            is_archived = doc.startswith("docs/research/archived/")
            if expect_archived and not is_archived:
                errors.append(
                    f"{RESEARCH_README}: {doc} is indexed in '{section_label}' but lives outside docs/research/archived/"
                )
            elif not expect_archived and is_archived:
                errors.append(
                    f"{RESEARCH_README}: {doc} is indexed in '{section_label}' but lives under docs/research/archived/"
                )

    active_indexed = set(active_indexed_list)
    settled_indexed = set(settled_indexed_list)

    standalone_active: list[str] = []
    standalone_archived: list[str] = []
    protocol_docs: list[str] = []

    for path in sorted(tree.files):
        owner = owner_research_doc(path, tree.files)
        if owner is None or owner != path:
            continue
        if path.startswith("docs/research/protocols/"):
            protocol_docs.append(path)
        elif path.startswith("docs/research/archived/"):
            standalone_archived.append(path)
        else:
            standalone_active.append(path)

    for doc in standalone_archived:
        if doc not in settled_indexed:
            errors.append(f"{doc}: missing from '決着した調査メモ' in {RESEARCH_README}")

    for doc in standalone_active:
        if doc not in active_indexed:
            errors.append(f"{doc}: missing from '現役の調査メモ' in {RESEARCH_README}")

    if protocol_docs:
        proto_readme = tree.markdown.get(PROTOCOLS_README, "")
        proto_linked = {
            resolved
            for _, raw in check_doc_links.link_targets(proto_readme)
            if (resolved := check_doc_links.resolve(PROTOCOLS_README, raw)) is not None
        }
        for doc in protocol_docs:
            if doc not in proto_linked:
                errors.append(f"{doc}: missing from {PROTOCOLS_README}")

    active_refs: set[str] = set()
    settled_refs: set[str] = set()
    for src, text in tree.markdown.items():
        if src.startswith("docs/research/"):
            continue
        is_act = _is_active_referrer(src)
        is_set = _is_settled_referrer(src)
        if not (is_act or is_set):
            continue
        for _, raw in check_doc_links.link_targets(text):
            resolved = check_doc_links.resolve(src, raw)
            if resolved is None:
                continue
            owner = owner_research_doc(resolved, tree.files)
            if (
                owner is None
                or owner.startswith("docs/research/archived/")
                or owner.startswith("docs/research/protocols/")
            ):
                continue
            if is_act:
                active_refs.add(owner)
            if is_set:
                settled_refs.add(owner)

    for doc in standalone_active:
        if doc in settled_refs and doc not in active_refs:
            errors.append(
                f"{doc}: referenced only by settled plans/proposals/ADRs; move to docs/research/archived/"
            )

    return errors


def _directory_tree(root: pathlib.Path) -> check_doc_links.Tree:
    if (root / ".git").exists():
        return check_doc_links.working_tree(str(root))
    files: set[str] = set()
    markdown: dict[str, str] = {}
    for dirpath, _, filenames in os.walk(root):
        for name in filenames:
            full = pathlib.Path(dirpath) / name
            if full.is_symlink():
                continue
            rel = full.relative_to(root).as_posix()
            files.add(rel)
            if rel.endswith(".md"):
                markdown[rel] = full.read_text(encoding="utf-8")
    return check_doc_links.Tree(frozenset(files), markdown)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("--root", type=pathlib.Path, help="repository root directory to inspect")
    args = parser.parse_args(argv)
    if args.root is not None:
        root = args.root
    else:
        root = pathlib.Path(
            subprocess.run(
                ["git", "rev-parse", "--show-toplevel"],
                capture_output=True,
                check=True,
                text=True,
            ).stdout.strip()
        )
    errors = check_tree(_directory_tree(root))
    for err in errors:
        print(err)
    if errors:
        print(f"{len(errors)} research archive/index violation(s).", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
