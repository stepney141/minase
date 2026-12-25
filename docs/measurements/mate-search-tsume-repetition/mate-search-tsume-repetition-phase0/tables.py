#!/usr/bin/env python3
"""測定JSONから、容量別の集計と条件S/V/NS/MS/diagの個票をMarkdownに書く。

python3 tables.py --out tables.md out/base-cond-*.json

行の「時間」はエンジン内部の探索時間で、表の確保を含まない。
個票の工程時刻はUSIの進捗に従い、確保を含む。観測していない欄は空欄とする。
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from pathlib import Path

from measure import read_json
from verify import COMPLETED_COOK, cook_status, exact, restored, verified


def table(out, heading, rows):
    def text(value):
        return "" if value is None else str(value).replace("|", r"\|")

    for row in (heading, ["---"] * len(heading), *rows):
        if len(row) != len(heading):
            raise ValueError("incorrect table width")
        print("| " + " | ".join(map(text, row)) + " |", file=out)
    print(file=out)


def collect(paths):
    summary, details = [], []
    for path in paths:
        data = read_json(path)
        group = defaultdict(list)
        for row in data["records"]:
            group[row["hash_mib"]].append(row)
        for size, rows in sorted(group.items(), reverse=True):
            counts = Counter(verified(r) for r in rows)
            known = [r["stats"] for r in rows if not r["error"]]
            rss = max((r["max_rss_kib"] for r in rows if r["max_rss_kib"] is not None), default=None)
            summary.append((path.stem, data["cond"], size, len(rows), counts["mate"], counts["nomate"],
                            len(known) - counts["mate"] - counts["nomate"], counts[None],
                            sum(exact(r) is not None for r in rows), sum(restored(r) for r in rows),
                            sum(cook_status(r) in COMPLETED_COOK for r in rows),
                            *(sum(s[key] for s in known) for key in ("visits", "nodes", "verifier_positions")),
                            f"{sum(s['total_us'] for s in known) / 1e6:.3f}",
                            f"{rss / 1024:.2f}" if rss is not None else None))
            if data["cond"] in ("S", "V", "NS", "MS", "TAIL", "TAILH", "P", "diag"):
                for r in rows:
                    events = {s["name"]: s for s in r["stages"]}
                    shortest = r["shortest"]
                    rss = r["max_rss_kib"]
                    details.append((path.stem, size, r["id"], verified(r), len(r["moves"]), exact(r),
                                    shortest.get("reason", r["stats"].get("reason")) if shortest else r["stats"].get("reason"),
                                    r["stats"].get("visits"),
                                    *(events.get(name, {}).get("time_us") for name in ("exists", "shortest", "main_line", "cooks")),
                                    sum(s["name"] == "upper" for s in r["stages"]),
                                    f"{r['stats']['total_us'] / 1e6:.3f}" if not r["error"] else None,
                                    f"{rss / 1024:.2f}" if rss is not None else None))
    return summary, details


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("input", type=Path, nargs="+")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    summary, details = collect(args.input)
    with args.out.open("x", encoding="utf-8") as out:
        table(out, ("測定", "条件", "置換表（MiB）", "問題数", "詰み", "不詰", "不明", "根を拒否",
                    "最短確定", "本手順復元", "余詰判定", "訪問数", "展開数", "検証局面数", "時間（秒）",
                    "最大常駐メモリ（MiB）"), summary)
        if details:
            table(out, ("測定", "置換表（MiB）", "問題", "結論", "手順長", "最短手数", "停止理由", "訪問数",
                        "初回の詰み（µs）", "最短確定（µs）", "本手順復元（µs）", "余詰判定（µs）",
                        "上界更新数", "時間（秒）", "最大常駐メモリ（MiB）"), details)


if __name__ == "__main__":
    main()
