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
| 2026年9月20日 | [純粋な一次資料メモ](pure.md) | 決着済みの計画とADRだけが引く外部一次資料。 |
| 2026年10月1日 | [密結合の現役メモ](coupled.md) | 現役の計画が引く旧メモ。 |
| 2026年10月1日 | [同日の準備調査](prep.md) | 起案前の純粋な準備調査。 |
| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の純粋な調査。 |

### 通信プロトコル

[protocols/](protocols/) にまとめ、[protocols/README.md](protocols/README.md) を索引とする。

## 凍結した調査メモ

| 作成日 | 文書 | 内容 |
|---|---|---|
| 2026年9月10日 | [凍結メモ](archived/settled.md) | 密結合のまま決着した調査。 |
"""


COUPLED_DISCLAIMER = "本書のminaseに関する記述は2026年10月1日時点のものである。\n\n"


def valid_docs() -> dict[str, str]:
    return {
        "docs/research/README.md": BASE_INDEX,
        "docs/research/pure.md": (
            "# Pure Primary Sources\n\n"
            "## minase-coreによる検証\n\n"
            "```markdown\n"
            "## minaseへの含意\n"
            "```\n\n"
            "See [付録](pure/appendix.md).\n"
        ),
        "docs/research/pure/appendix.md": "# Pure Appendix\n\n## 文献一覧\n",
        "docs/research/coupled.md": (
            "# Coupled Survey\n\n"
            + COUPLED_DISCLAIMER
            + "## minaseへの含意\n\n"
            + "See [付録](coupled/appendix.md).\n"
        ),
        "docs/research/coupled/appendix.md": "# Coupled Appendix\n",
        "docs/research/prep.md": "# Prep\n",
        "docs/research/group/sub.md": "# Sub\n",
        "docs/research/archived/settled.md": "# Settled\n\nSee [付録](settled/detail.md).\n",
        "docs/research/archived/settled/detail.md": "# Detail\n",
        "docs/research/protocols/README.md": "# Protocols\n\n- [USI](usi.md)\n",
        "docs/research/protocols/usi.md": "# USI\n",
        "docs/plans/active.md": "# Plan\n\nBased on [coupled](../research/coupled.md).\n",
        "docs/proposals/open.md": "# Proposal\n\nBased on [sub](../research/group/sub.md).\n",
        "docs/plans/archived/done.md": (
            "# Done\n\n"
            "Based on [pure](../../research/pure.md) and [settled](../../research/archived/settled.md).\n"
        ),
        "docs/adr/decide.md": (
            "# Decide\n\n"
            "See [pure](../research/pure.md) and [settled](../research/archived/settled.md).\n"
        ),
    }


class ResearchArchiveCheckTest(unittest.TestCase):
    def test_valid_tree_with_pure_settled_coupled_active_appendix_and_archived_docs_passes(self) -> None:
        tree = make_tree(valid_docs(), extra_files=("docs/research/pure/data.csv",))
        self.assertEqual(check_research_archive.check_tree(tree), [])

    def test_pure_primary_source_doc_referenced_only_by_settled_docs_stays_active(self) -> None:
        for referrer, link in (
            ("docs/plans/archived/finished.md", "../../research/group/sub.md"),
            ("docs/proposals/archived/closed.md", "../../research/group/sub.md"),
            ("docs/adr/use-sub.md", "../research/group/sub.md"),
            ("docs/adr/archive/old-sub.md", "../../research/group/sub.md"),
        ):
            with self.subTest(referrer=referrer):
                docs = valid_docs()
                del docs["docs/proposals/open.md"]
                docs[referrer] = f"# Ref\n\n[sub]({link})\n"
                self.assertEqual(check_research_archive.check_tree(make_tree(docs)), [])

    def test_pure_active_doc_with_project_specific_heading_is_rejected(self) -> None:
        cases = (
            ("docs/research/prep.md", "## minaseの現状", "minaseの現状"),
            ("docs/research/prep.md", "### Minaseへの当てはめ", "Minaseへの当てはめ"),
            ("docs/research/prep.md", "## 設計への含意", "設計への含意"),
            ("docs/research/prep.md", "## 中将棋への示唆", "中将棋への示唆"),
            ("docs/research/prep.md", "## 試す順序", "試す順序"),
            ("docs/research/prep.md", "## 導入候補の比較", "導入候補の比較"),
            ("docs/research/prep.md", "## 適用の可否", "適用の可否"),
            ("docs/research/pure/appendix.md", "### 設計への含意", "設計への含意"),
        )
        for target_path, heading_line, expected_heading in cases:
            with self.subTest(target_path=target_path, heading=expected_heading):
                docs = valid_docs()
                docs[target_path] += f"\n{heading_line}\n"
                self.assertEqual(
                    check_research_archive.check_tree(make_tree(docs)),
                    [
                        f"{target_path}: project-specific heading '{expected_heading}' in active research note; "
                        "split into docs/audits/ or docs/proposals/"
                    ],
                )

    def test_coupled_doc_without_active_plan_or_proposal_referrer_must_be_split_or_archived(self) -> None:
        for case_name, referrer, link in (
            ("archived_plan", "docs/plans/archived/finished.md", "../../research/coupled.md"),
            ("archived_proposal", "docs/proposals/archived/closed.md", "../../research/coupled.md"),
            ("adr", "docs/adr/use-coupled.md", "../research/coupled.md"),
            ("archived_adr", "docs/adr/archive/old-coupled.md", "../../research/coupled.md"),
            ("unreferenced", None, None),
        ):
            with self.subTest(case=case_name):
                docs = valid_docs()
                del docs["docs/plans/active.md"]
                if referrer is not None and link is not None:
                    docs[referrer] = f"# Ref\n\n[coupled]({link})\n"
                self.assertEqual(
                    check_research_archive.check_tree(make_tree(docs)),
                    [
                        "docs/research/coupled.md: coupled minase note has no active plan/proposal referrer; "
                        "split minase sections out or move to docs/research/archived/"
                    ],
                )

    def test_coupled_appendix_disclaimer_also_requires_active_referrer_on_owner(self) -> None:
        docs = valid_docs()
        docs["docs/research/pure/appendix.md"] = "# Appendix\n\n" + COUPLED_DISCLAIMER
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            [
                "docs/research/pure.md: coupled minase note has no active plan/proposal referrer; "
                "split minase sections out or move to docs/research/archived/"
            ],
        )

    def test_coupled_doc_referenced_by_both_adr_and_active_plan_or_appendix_stays_active(self) -> None:
        docs = valid_docs()
        docs["docs/plans/active.md"] = "# Plan\n\nBased on [appendix](../research/coupled/appendix.md).\n"
        docs["docs/adr/prior.md"] = "# Prior\n\n[coupled](../research/coupled.md)\n"
        self.assertEqual(check_research_archive.check_tree(make_tree(docs)), [])

    def test_unindexed_active_or_archived_doc_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/orphan.md"] = "# Orphan\n"
        docs["docs/research/archived/forgotten.md"] = "# Forgotten\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            [
                "docs/research/archived/forgotten.md: missing from '凍結した調査メモ' in docs/research/README.md",
                "docs/research/orphan.md: missing from '現役の調査メモ' in docs/research/README.md",
            ],
        )

    def test_doc_listed_in_wrong_section_or_duplicated_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/README.md"] = BASE_INDEX.replace(
            "| 2026年9月10日 | [凍結メモ](archived/settled.md) | 密結合のまま決着した調査。 |",
            "| 2026年9月10日 | [密結合の現役メモ](coupled.md) | 誤って凍結側にも重複記載。 |",
        )
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            [
                "docs/research/README.md: duplicate index entry for docs/research/coupled.md",
                "docs/research/README.md: docs/research/coupled.md is indexed in '凍結した調査メモ' but lives outside docs/research/archived/",
                "docs/research/archived/settled.md: missing from '凍結した調査メモ' in docs/research/README.md",
            ],
        )

        docs_wrong_active = valid_docs()
        docs_wrong_active["docs/research/README.md"] = (
            BASE_INDEX.replace(
                "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の純粋な調査。 |",
                "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の純粋な調査。 |\n"
                "| 2026年10月6日 | [凍結メモ](archived/settled.md) | 誤って現役側に記載。 |",
            ).replace(
                "| 2026年9月10日 | [凍結メモ](archived/settled.md) | 密結合のまま決着した調査。 |\n",
                "",
            )
        )
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs_wrong_active)),
            [
                "docs/research/README.md: docs/research/archived/settled.md is indexed in '現役の調査メモ' but lives under docs/research/archived/",
                "docs/research/archived/settled.md: missing from '凍結した調査メモ' in docs/research/README.md",
            ],
        )

    def test_out_of_order_or_invalid_dates_within_a_table_are_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/README.md"] = BASE_INDEX.replace(
            "| 2026年10月5日 | [群の中の調査](group/sub.md) | 親メモを持たない群の純粋な調査。 |",
            "| 2026年9月30日 | [群の中の調査](group/sub.md) | 前の行より古い日付。 |",
        )
        errors = check_research_archive.check_tree(make_tree(docs))
        self.assertEqual(len(errors), 1)
        self.assertIn("2026年9月30日", errors[0])
        self.assertIn("2026年10月1日", errors[0])

        docs_bad_date = valid_docs()
        docs_bad_date["docs/research/README.md"] = BASE_INDEX.replace("2026年10月5日", "2026-10-05")
        errors_bad = check_research_archive.check_tree(make_tree(docs_bad_date))
        self.assertEqual(len(errors_bad), 1)
        self.assertIn("2026-10-05", errors_bad[0])

    def test_unindexed_protocol_doc_is_reported(self) -> None:
        docs = valid_docs()
        docs["docs/research/protocols/cecp.md"] = "# CECP\n"
        self.assertEqual(
            check_research_archive.check_tree(make_tree(docs)),
            ["docs/research/protocols/cecp.md: missing from docs/research/protocols/README.md"],
        )

    def test_missing_or_legacy_section_heading_in_research_readme_is_reported(self) -> None:
        for content in (
            "# 調査メモの索引\n",
            BASE_INDEX.replace("## 凍結した調査メモ", "## 決着した調査メモ"),
        ):
            with self.subTest(content=content.splitlines()[-1]):
                docs = valid_docs()
                docs["docs/research/README.md"] = content
                self.assertEqual(
                    check_research_archive.check_tree(make_tree(docs)),
                    ["docs/research/README.md: must contain '## 現役の調査メモ' and '## 凍結した調査メモ' sections"],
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
