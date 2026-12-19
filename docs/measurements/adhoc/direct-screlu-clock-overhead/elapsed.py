"""Compare the elapsed time of reported iterations with the match clock."""

import json
import sys
from collections import defaultdict
from pathlib import Path
from statistics import fmean, quantiles


def summarize(data):
    cost, display, delta = zip(*data, strict=True)
    p = quantiles(delta, n=100, method="inclusive")
    return dict(
        hands=len(delta),
        mean=fmean(delta),
        median=p[49],
        p95=p[94],
        p99=p[98],
        display=fmean(display),
        total=sum(cost) / 1e9,
        share=sum(delta) * 1e6 / sum(cost),
        slow=sum(x > 15 for x in delta),
        short=sum(x < 0 for x in delta),
    )


def scan(name, last):
    root = Path("data/matches", name)
    manifest = json.loads((root / "manifest.json").read_text())
    timer = manifest["candidate"]["limit"]
    assert not manifest["ponder"] and timer == manifest["baseline"]["limit"]
    assert timer["kind"] == "time" and timer["byoyomi_ms"] == 0
    by_role = {role: defaultdict(list) for role in ("candidate", "baseline")}
    discarded = 0
    for i in range(1, last + 1):
        pair = json.loads((root / "pairs" / f"{i:020}.json").read_bytes())
        assert pair["pair_number"] == i
        if pair["category"] is None:
            discarded += 1
            continue
        for g in pair["games"]:
            assert g["turns"]
            for ply, t in enumerate(g["turns"], 1):
                if t["stop_reason"] != "soft":
                    continue
                r = "candidate" if t["side"] == g["candidate_color"] else "baseline"
                record = by_role[r]
                ev = t["evaluation"]
                assert ev["bound"] == "exact" and ev["depth"] > 0 and ev["perspective"] == t["side"]
                ns = t["think_time_ns"]
                done = t["completed_time_ms"]
                point = (ns, done, ns / 1e6 - done)
                if ply <= 2:
                    record["first"].append(point)
                else:
                    record["later"].append(point)
                    record["<=100" if ply <= 100 else ">100"].append(point)
    totals = {s: {k: summarize(v) for k, v in groups.items()} for s, groups in by_role.items()}
    for row in totals.values():
        assert row["later"]["hands"] == row["<=100"]["hands"] + row[">100"]["hands"]
    return dict(name=name, valid=last - discarded, excluded=discarded, rows=totals)


if __name__ == "__main__":
    print(json.dumps(scan(sys.argv[1], int(sys.argv[2])), indent=2))
