"""Match time- and node-limited openings and compare scores and search effort."""

from collections import Counter
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean, stdev
import sys


def main(src, clock, target, limit):
    scoring = runpy.run_path(str(src / "compare.py"))
    load, roles, score = [scoring[k] for k in ("load", "ROLES", "score")]
    timed, fixed = [load(folder / "manifest.json") for folder in (clock, target)]
    for role in roles:
        assert timed[role].pop("limit") == dict(
            kind="time", base_ms=10000, increment_ms=100, byoyomi_ms=0
        )
        assert fixed[role].pop("limit") == dict(kind="fixed", depth=None, nodes=limit)
    for config in (timed, fixed):
        baseline = config["baseline"]
        [(key, name)] = baseline.pop("options")
        assert key == "EvalFile" and Path(name).name == baseline["network_sha256"] + ".bin"
    assert timed.pop("concurrency") == 10
    assert fixed.pop("concurrency") == {20000: 1, 80000: 4}[limit]
    assert timed == fixed and not timed["ponder"] and timed["rules_source"] == "lishogi"
    assert timed["mode"] == dict(kind="elo") and limit in (20000, 80000)
    paired = []
    skipped = []
    cpu = Counter()
    depth = Counter()
    missing = Counter()
    stops = {k: Counter() for k in roles}
    for i in range(1, 201):
        a, b = [load(p / "pairs" / f"{i:020d}.json") for p in (clock, target)]
        assert a["pair_number"] == b["pair_number"] == i
        assert a["opening"] == b["opening"] and a["pair_seed"] == b["pair_seed"]
        for x, y, color in zip(a["games"], b["games"], ("black", "white"), strict=True):
            assert x["candidate_color"] == y["candidate_color"] == color
            for role in roles:
                assert x[role + "_seed"] == y[role + "_seed"]
                cpu[role] += y[role + "_cpu_time_ns"]
            for t in y["turns"]:
                role = "candidate" if t["side"] == color else "baseline"
                stops[role][t["stop_reason"]] += 1
                if t["evaluation"] is None:
                    missing[role] += 1
                else:
                    depth[role] += t["evaluation"]["depth"]
        if a["category"] is None or b["category"] is None:
            skipped.append(i)
        else:
            paired.append((score(a), score(b)))
    delta = [b - a for a, b in paired]
    half = 1.96 * stdev(delta) / sqrt(len(delta))
    effort = {}
    for k in roles:
        n = stops[k].total()
        effort[k] = dict(
            n=n,
            cpu_ms=cpu[k] / n / 1e6,
            stops=stops[k],
            mean_depth=depth[k] / (n - missing[k]),
            missing=missing[k],
        )
    return dict(
        pairs=len(delta),
        skipped=skipped,
        rates=list(map(mean, zip(*paired, strict=True))),
        difference=mean(delta),
        interval=[mean(delta) - half, mean(delta) + half],
        effort=effort,
    )


if __name__ == "__main__":
    result = main(*map(Path, sys.argv[1:4]), int(sys.argv[4]))
    print(json.dumps(result, allow_nan=False, indent=2))
