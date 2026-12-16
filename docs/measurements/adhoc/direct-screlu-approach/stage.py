"""Pool observed records by source, and stratify the first lead by ply and remaining material."""

import json
import statistics as st
import sys
from collections import Counter
from pathlib import Path


def totals(rows):
    counts = Counter(r["result"] for r in rows)
    return {
        "n": len(rows),
        "wdl": [counts[k] for k in "WDL"],
        "ply": st.median(r["ply"] for r in rows),
        "pieces": st.median(r["enemy"] for r in rows),
        "remaining": st.median(r["remain"] for r in rows),
        "near": st.mean(r["near"] for r in rows),
    }


def calculate(folder):
    runs = [
        (n, x)
        for n, x in map(json.loads, (folder / "series.jsonl").read_bytes().splitlines())
        if n.startswith("direct-screlu-combined-vs-v350")
    ]
    assert len(runs) == 4
    for limit in (1500, 3000, 5000):
        for role in (0, 1):
            group = []
            both = 0
            for n, entries in runs:
                (match,) = [t for t in entries if t["role"] == role and t["threshold"] == limit]
                cases = [
                    e
                    for _, _, rows in map(
                        json.loads, (folder / (n + ".leads.jsonl")).read_bytes().splitlines()
                    )
                    for e in rows
                    if e["threshold"] == limit and e["role"] == role
                ]
                assert len(cases) == match["n"] and totals(cases)["wdl"] == match["wdl"]
                both += match["both"]
                group.extend(cases)
            summary = {"threshold": limit, "role": role, "all": totals(group), "both": both}
            for name, predicate in (
                ("early", lambda r: r["ply"] < 160),
                ("large", lambda r: r["enemy"] >= 5000),
            ):
                for flag in (True, False):
                    chosen = [r for r in group if predicate(r) == flag]
                    if chosen:
                        summary[name + "_" + str(flag)] = totals(chosen)
            print(json.dumps(summary))


if __name__ == "__main__":
    calculate(Path(sys.argv[1]))
