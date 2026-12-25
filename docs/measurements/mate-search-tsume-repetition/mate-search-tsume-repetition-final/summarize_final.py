#!/usr/bin/env python3
"""最終の版と比較元の条件別JSONから、条件ごとの集計表と、条件ME2の余詰の判定の内訳を書く。

python3 -B summarize_final.py <出力先> --out results/summary.md

<出力先> には、基準の `base-cond-*.json`、対照の入力で測った基準の `basectl-cond-{c,c2}.json`、
最終の版の `final-cond-*.json`、および対照の入力で測った最終の版の `finalctl-cond-{c,c2}.json` を置く。
条件Cと条件C2の比較元は対照の入力で測った基準、ほかの条件の比較元は基準である。
読み込みと判定の関数は、フェーズ0の測定のディレクトリにある `measure.py` と `verify.py` を使う。
"""

from __future__ import annotations

import argparse
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "mate-search-tsume-repetition-phase0"))

from measure import CONDS, read_json  # noqa: E402
from verify import COMPLETED_COOK, cook_status, exact, restored, verified  # noqa: E402

ORDER = ("S", "V", "N", "A", "B", "C", "D", "C2", "L", "M", "T", "NS", "MS", "TAIL", "TAILH", "P")
CONTROL = ("C", "C2")


def records(out, tag, cond):
    return read_json(out / f"{tag}-cond-{cond.lower()}.json")["records"]


def row(rows, goal):
    counts = Counter(verified(r) for r in rows)
    staged = goal != "any"
    cooks = goal == "shortest_and_cooks"
    return dict(
        problems=len(rows),
        mate=counts["mate"],
        nomate=counts["nomate"],
        unknown=len(rows) - counts["mate"] - counts["nomate"],
        exact=sum(exact(r) is not None for r in rows) if staged else None,
        restored=sum(bool(restored(r)) for r in rows) if staged else None,
        cooks=sum(cook_status(r) in COMPLETED_COOK for r in rows) if cooks else None,
        visits=sum(r["stats"]["visits"] for r in rows),
        positions=sum(r["stats"]["verifier_positions"] for r in rows),
        contradictions=sum(r["stats"]["contradictions"] for r in rows),
        reasons=Counter((r["stats"]["verification"], r["stats"]["reason"]) for r in rows),
    )


def cell(value):
    if value is None:
        return "対象外"
    return f"{value:,}" if isinstance(value, int) else str(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out_dir", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    lines = [
        "| 条件 | 置換表（MiB） | 問題数 | 版 | 詰み / 不詰 / 不明 | 最短確定 | 本手順復元 | 余詰判定 | 訪問数の合計 | 検証局面数 | 検証の矛盾 |",
        "|---|---|---:|---|---|---:|---:|---:|---:|---:|---:|",
    ]
    reasons = []
    for cond in ORDER:
        cfg = CONDS[cond]
        base_tag = "basectl" if cond in CONTROL else "base"
        for label, tag in (("比較元", base_tag), ("最終", "final")):
            r = row(records(args.out_dir, tag, cond), cfg.goal)
            sizes = "、".join(f"{size:,}" for size in cfg.hashes)
            lines.append(
                f"| {cond} | {sizes} | {r['problems']} | {label} | {r['mate']} / {r['nomate']} / {r['unknown']} | "
                f"{cell(r['exact'])} | {cell(r['restored'])} | {cell(r['cooks'])} | {cell(r['visits'])} | "
                f"{cell(r['positions'])} | {r['contradictions']} |"
            )
            for (verification, reason), count in sorted(r["reasons"].items()):
                reasons.append(f"| {cond} | {label} | {verification} | {reason} | {count} |")
    lines += ["", "| 条件 | 版 | 検証 | 理由 | 件数 |", "|---|---|---|---|---:|", *reasons]
    me2 = records(args.out_dir, "final", "ME2")
    cooks = Counter(
        (cook_status(r), (r["cook"] or {}).get("reason") or "") for r in me2
    )
    lines += ["", "| 条件ME2の余詰の行の`status` | `reason` | 件数 |", "|---|---|---:|"]
    lines += [f"| {status} | {reason} | {count} |" for (status, reason), count in sorted(cooks.items(), key=str)]
    lines += ["", f"条件ME2の訪問数の合計は{sum(r['stats']['visits'] for r in me2):,}である。", ""]
    args.out.write_text("\n".join(lines), encoding="utf-8")
    print(f"{args.out}: {len(ORDER)} conditions")


if __name__ == "__main__":
    main()
