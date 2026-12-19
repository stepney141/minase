"""Compare two fixed-length matches that used the same openings."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(root, name):
    return json.loads((root / name).read_bytes())


def elo(p):
    if not np.all((0 < p) & (p < 1)):
        raise ValueError("cannot assign finite Elo to a shutout")
    return 400 * np.log10(p / (1 - p))


def paired(data):
    sample = np.asarray(data, dtype=np.float64)
    n = len(sample)
    rng = np.random.default_rng(1)
    indexes = rng.integers(n, size=(10000, n))
    x = sample.mean(axis=0)
    boot = sample[indexes].mean(axis=1)
    results = {}
    for label, points, samples in (("rate", x, boot), ("elo", elo(x), elo(boot))):
        delta = samples[:, 0] - samples[:, 1]
        results[label] = dict(
            values=points.tolist(),
            delta=points[0] - points[1],
            interval=np.percentile(delta, [2.5, 97.5]).tolist(),
        )
    return results


def compare(first, second, count):
    roots = [Path("data/matches", s) for s in (first, second)]
    a, b = [read(r, "manifest.json") for r in roots]
    if a["mode"] != {"kind": "elo"}:
        raise ValueError(a["mode"])
    for key in (
        "format_version",
        "mode",
        "seed",
        "max_ply",
        "ponder",
        "engine_threads",
        "hash_mb",
        "concurrency",
    ):
        if a[key] != b[key]:
            raise ValueError(key)
    if a["canonical_rules"] != b["canonical_rules"]:
        # A rules comparison must keep both engines and all other settings fixed.
        conditions = {k for k in a.keys() | b.keys() if a[k] != b[k]}
        if conditions != {"canonical_rules", "rules_source"}:
            raise ValueError(conditions)
    if not all(
        m[s]["limit"] == a["candidate"]["limit"] for m in (a, b) for s in ("candidate", "baseline")
    ):
        raise ValueError("unequal time limits")
    point = runpy.run_path(
        str(Path(__file__).parent.parent / "direct-screlu-combined-vs-v350-stc/fixed.py")
    )["point"]
    data = []
    omitted = []
    low = [0, 0]
    high = [0, 0]
    for k in range(1, count + 1):
        x, y = [read(root, f"pairs/{k:020d}.json") for root in roots]
        if x["pair_number"] != k or y["pair_number"] != k:
            raise ValueError(k)
        if x["pair_seed"] != y["pair_seed"] or x["opening"] != y["opening"]:
            raise ValueError(f"opening mismatch for pair {k}")
        for i, pair in enumerate((x, y)):
            games = pair["games"]
            if [g["candidate_color"] for g in games] != ["black", "white"]:
                raise ValueError((k, "colors"))
            points = [point(g) for g in games]
            category = None if None in points else sum(points)
            if category != pair["category"]:
                raise ValueError((k, i, points))
            low[i] += sum(v for v in points if v is not None)
            high[i] += sum(v if v is not None else 2 for v in points)
        if x["category"] is None or y["category"] is None:
            omitted.append(k)
        else:
            data.append((x["category"] / 4, y["category"] / 4))
    lo, hi = np.array(low) / (4 * count), np.array(high) / (4 * count)
    result = paired(data)
    for label, p, q in (("rate", lo, hi), ("elo", elo(lo), elo(hi))):
        result[label]["bounds"] = [p[0] - q[1], q[0] - p[1]]
    return dict(matches=[first, second], common=len(data), omitted=omitted, **result)


if __name__ == "__main__":
    x, y, count = sys.argv[1:]
    print(json.dumps(compare(x, y, int(count)), indent=2, allow_nan=False))
