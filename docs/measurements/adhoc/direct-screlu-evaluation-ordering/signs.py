"""Check the four normal intervals with a conditional sign test on opening pairs."""

from collections import Counter
from itertools import product
import json
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev
import sys


def describe(values):
    limit = abs(sum(values))
    counts = Counter({0: 1})
    nonzero = 0
    for magnitude in map(abs, values):
        if not magnitude:
            continue
        nonzero += 1
        new = Counter()
        for total, times in counts.items():
            new[total + magnitude] += times
            new[total - magnitude] += times
        counts = new
    assert sum(counts.values()) == 2**nonzero
    probability = sum(v for k, v in counts.items() if abs(k) >= limit) / (2**nonzero)
    center = mean(values) / 8
    half = NormalDist().inv_cdf(1 - 0.05 / 8) * stdev(values) / (8 * sqrt(len(values)))
    return [center, center - half, center + half, probability, len(values), nonzero]


def analyze(rows, weights):
    # Each game is scored in half-points. A pair is averaged, then a
    # half-weighted contrast is taken, so multiplying by eight gives integers.
    assert len(rows) == 4 and all(abs(w) == 0.5 for w in weights)
    common, missing = [], []
    for i in range(200):
        limits = [
            sorted((w * r["lower"][i] * 8, w * r["upper"][i] * 8))
            for w, r in zip(weights, rows, strict=True)
        ]
        assert all(v.is_integer() for ends in limits for v in ends)
        lo, hi = map(int, map(sum, zip(*limits, strict=True)))
        assert (lo == hi) == all(r["scores"][i] is not None for r in rows)
        if lo == hi:
            common.append(lo)
        else:
            missing.append(range(lo, hi + 1))

    full = [describe(common + list(a)) for a in product(*missing)]
    ranges = [[min(col), max(col)] for col in list(zip(*full, strict=True))[:4]]
    return dict(base=describe(common), ranges=ranges)


def main(folder):
    assert __debug__
    policy = json.loads((folder / "policy.json").read_bytes())
    reports = {}
    for group, tags in policy["groups"].items():
        rows = [json.loads((folder / t / "checked.json").read_bytes()) for t in tags]
        reports[group] = {key: analyze(rows, policy["terms"][key]) for key in ("score", "order")}
    print(json.dumps(reports, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
