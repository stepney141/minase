"""mate_probe の出力（1問1行）を条件ごとに集計する。

usage: summary.py <出力.txt>...
       summary.py --fmcs <comparison.csv> <出力.txt>...   fmcs（上限255手）の結論との食い違いも出す
"""
import csv
import sys
from pathlib import Path


def load(path):
    rows = {}
    for line in open(path):
        parts = line.split()
        if len(parts) < 5 or "=" not in parts[1]:
            raise SystemExit(f"{path}: 解釈できない行: {line.strip()[:200]}")
        row = dict(item.split("=", 1) for item in parts[1:])
        rows[parts[0]] = row
    return rows


def main():
    args = sys.argv[1:]
    fmcs = None
    if args and args[0] == "--fmcs":
        fmcs = {row["id"]: row for row in csv.DictReader(open(args[1]))}
        args = args[2:]
    for path in args:
        rows = load(path)
        total = lambda key: sum(int(row[key]) for row in rows.values())
        verified = {s: sum(row["verified"] == s for row in rows.values()) for s in ("Mate", "NoMate", "Unknown")}
        core = {s: sum(row["core"] == s for row in rows.values()) for s in ("mate", "nomate", "unknown")}
        print(
            f"{Path(path).stem} n={len(rows)}"
            f" core mate/nomate/unknown={core['mate']}/{core['nomate']}/{core['unknown']}"
            f" verified mate/nomate/unknown={verified['Mate']}/{verified['NoMate']}/{verified['Unknown']}"
            f" visits={total('visits')} nodes={total('nodes')} unique={total('unique')}"
            f" verifier={total('verifier')} research_nodes={total('research_nodes')}"
            f" contradictions={total('contradictions')} memo_hits={total('memo_hits')}"
            f" memo_cyclic={total('memo_cyclic')} tca_raises={total('tca_raises')}"
        )
        if fmcs is not None:
            # fmcs が詰みを見つけた問題は、手順の整理が終わらなくても詰みとして数える。
            conflicts = []
            for problem, row in sorted(rows.items()):
                other = fmcs.get(problem)
                if other is None:
                    continue
                answer = "mate" if other["fmcs_255_found"] == "True" else other["fmcs_255_outcome"]
                if row["verified"] != "Unknown" and row["verified"].lower() != answer:
                    conflicts.append((problem, row["verified"], answer))
            print(f"  fmcs（上限255手）と結論が異なる問題: {conflicts}")


if __name__ == "__main__":
    main()
