#!/usr/bin/env python3
"""Tests for scripts/ci/check_research_archive.py."""

from __future__ import annotations

import io
import pathlib
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_doc_links  # noqa: E402
import check_research_archive  # noqa: E402


def make_tree(markdown: dict[str, str], extra_files: tuple[str, ...] = ()) -> check_doc_links.Tree:
    return check_doc_links.Tree(
        files=frozenset((*markdown.keys(), *extra_files)),
        markdown=dict(markdown),
    )


BASE_INDEX = """\
# 調査メモの索引

## 現役の調査メモ

### 探索

| 作成日 | 文書 | 内容 |
|---|---|---|
| 2026年10月1日 | [現役メモ](live.md) | 現役の計画が引く調査。 |
| 2026年10月1日 | [同日の準備調査](prep.md) | 起案前の準備調査。 |
| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の調査。 |

### 通信プロトコル

[protocols/](protocols/) にまとめ、[protocols/README.md](protocols/README.md) を索引とする。

## 決着した調査メモ

| 作成日 | 文書 | 内容 |
|---|---|---|
| 2026年9月10日 | [決着メモ](archived/settled.md) | 採否が決まった調査。 |
"""


def valid_docs() -> dict[str, str]:
    return {
        "docs/research/README.md": BASE_INDEX,
        "docs/research/live.md": "# Live\n\nSee [付録](live/appendix.md).\n",
        "docs/research/live/appendix.md": "# Appendix\n",
        "docs/research/prep.md": "# Prep\n",
        "docs/research/group/sub.md": "# Sub\n",
        "docs/research/archived/settled.md": "# Settled\n\nSee [付録](settled/detail.md).\n",
        "docs/research/archived/settled/detail.md": "# Detail\n",
        "docs/research/protocols/README.md": "# Protocols\n\n- [USI](usi.md)\n",
        "docs/research/protocols/usi.md": "# USI\n",
        "docs/plans/active.md": "# Plan\n\nBased on [live](../research/live.md).\n",
        "docs/proposals/open.md": "# Proposal\n\nBased on [sub](../research/group/sub.md).\n",
        "docs/plans/archived/done.md": "# Done\n\nBased on [settled](../../research/archived/settled.md).\n",
        "docs/adr/decide.md": "# Decide\n\nSee [settled](../research/archived/settled.md).\n",
    }


class ResearchArchiveCheckTest(unittest.TestCase):
    def test_valid_tree_with_active_prep_appendix_and_archived_docs_passes(self) -> None:
        tree = make_tree(valid_docs(), extra_files=("docs/research/live/data.csv",))
        self.assertEqual(check_research_archive.check_tree(tree), [])

    def test_top_level_doc_referenced_only_by_archived_plan_must_be_archived(self) -> None:
        docs = valid_docs()
        del docs["docs/plans/active.md"]
        docs["docs/plans/archived/finished.md"] = "# Finished\n\n[live](../../research/live.md)\n"
        errors = check_research_archive.check_tree(make_tree(docs))
        self.assertEqual(
            errors,
            ["docs/research/live.md: referenced only by settled plans/proposals/ADRs; move to docs/research/archived/"],
        )

    def test_top_level_doc_referenced_only_by_archived_proposal_or_adr_must_be_archived(self) -> None:
        for referrer, link in (
            ("docs/proposals/archived/closed.md", "../../research/group/sub.md"),
            ("docs/adr/use-sub.md", "../research/group/sub.md"),
            ("docs/adr/archive/old-sub.md", "../../research/group/sub.md"),
        ):
            with self.subTest(referrer=referrer):
                docs = valid_docs()
                del docs["docs/proposals/open.md"]
                docs[referrer] = f"# Ref\n\n[sub]({link})\n"
                errors = check_research_archive.check_tree(make_tree(docs))
                self.assertEqual(
                    errors,
                    ["docs/research/group/sub.md: referenced only by settled plans/proposals/ADRs; move to docs/research/archived/"],
                )

    def test_doc_referenced_by_both_adr_and_active_proposal_stays_active(self) -> None:
        docs = valid_docs()
        docs["docs/adr/partial.md"] = "# Partial\n\n[sub](../research/group/sub.md)\n"
        self.assertEqual(check_research_archive.check_tree(make_tree(docs)), [])

    def test_appendix_reference_counts_toward_parent_research_doc(self) -> None:
        docs = valid_docs()
        docs["docs/plans/active.md"] = "# Plan\n\nBased on [appendix](../research/live/appendix.md).\n"
        docs["docs/adr/prior.md"] = "# Prior\n\n[live](../research/live.md)\n"
        self.assertEqual(check_research_archive.check_tree(make_tree(docs)), [])

        del docs["docs/plans/active.md"]
        del docs["docs/adr/prior.md"]
        docs["docs/plans/archived/old.md"] = "# Old\n\n[appendix](../../research/live/appendix.md)\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            ["docs/research/live.md: referenced only by settled plans/proposals/ADRs; move to docs/research/archived/"],
        )

    def test_unindexed_active_or_archived_doc_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/orphan.md"] = "# Orphan\n"
        docs["docs/research/archived/forgotten.md"] = "# Forgotten\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            [
                "docs/research/archived/forgotten.md: missing from '決着した調査メモ' in docs/research/README.md",
                "docs/research/orphan.md: missing from '現役の調査メモ' in docs/research/README.md",
            ],
        )

    def test_doc_listed_in_wrong_section_or_duplicated_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/README.md"] = BASE_INDEX.replace(
            "| 2026年9月10日 | [決着メモ](archived/settled.md) | 採否が決まった調査。 |",
            "| 2026年9月10日 | [現役メモ](live.md) | 誤って決着側にも重複記載。 |",
        )
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            [
                "docs/research/README.md: duplicate index entry for docs/research/live.md",
                "docs/research/README.md: docs/research/live.md is indexed in '決着した調査メモ' but lives outside docs/research/archived/",
                "docs/research/archived/settled.md: missing from '決着した調査メモ' in docs/research/README.md",
            ],
        )

        docs_wrong_active = valid_docs()
        docs_wrong_active["docs/research/README.md"] = (
            BASE_INDEX.replace(
                "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の調査。 |",
                "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の調査。 |\n"
                "| 2026年10月6日 | [決着メモ](archived/settled.md) | 誤って現役側に記載。 |",
            ).replace(
                "| 2026年9月10日 | [決着メモ](archived/settled.md) | 採否が決まった調査。 |\n",
                "",
            )
        )
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs_wrong_active)),
            [
                "docs/research/README.md: docs/research/archived/settled.md is indexed in '現役の調査メモ' but lives under docs/research/archived/",
                "docs/research/archived/settled.md: missing from '決着した調査メモ' in docs/research/README.md",
            ],
        )

    def test_out_of_order_dates_within_a_table_are_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/README.md"] = BASE_INDEX.replace(
            "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の調査。 |",
            "| 2026年9月30日 | [群の中の調査](group/sub.md) | 前の行より古い日付。 |",
        )
        errors = check_research_archive.check_tree(make_tree(docs))
        self.assertEqual(len(errors), 1)
        self.assertIn("2026年9月30日", errors[0])
        self.assertIn("2026年10月1日", errors[0])

    def test_unindexed_protocol_doc_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/protocols/cecp.md"] = "# CECP\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            ["docs/research/protocols/cecp.md: missing from docs/research/protocols/README.md"],
        )

    def test_missing_required_sections_in_research_readme_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/README.md"] = "# 調査メモの索引\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            ["docs/research/README.md: must contain '## 現役の調査メモ' and '## 決着した調査メモ' sections"],
        )

    def test_cli_exits_nonzero_on_violation_and_zero_on_valid_directory(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            for rel, content in valid_docs().items():
                path = root / rel
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")

            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                status = check_research_archive.main(["--root", str(root)])
            self.assertEqual(status, 0)
            self.assertEqual(out.getvalue(), "")

            (root / "docs/research/unindexed.md").write_text("# Extra\n", encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                status = check_research_archive.main(["--root", str(root)])
            self.assertEqual(status, 1)
            self.assertIn("docs/research/unindexed.md", out.getvalue())


if __name__ == "__main__":
    unittest.main()
