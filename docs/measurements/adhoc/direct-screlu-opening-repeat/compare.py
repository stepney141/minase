"""Contrast two first moves within starts and compare the effects across budgets."""

import json
import runpy
import sys
from math import isclose, sqrt
from pathlib import Path
from statistics import mean, stdev, NormalDist


HERE = Path(__file__).resolve().parent


def score(work, source, tag, sample, budget, n, limit):
    folder = work / tag
    design = json.loads((folder / "design.json").read_bytes())
    assert design["nodes"] == budget and design["limit"] == limit
    games = runpy.run_path(str(folder / "play.py"))["data"](work / sample, design, "C")
    reader = runpy.run_path(str(folder / "analyze.py"))
    raw = reader["results"](source, "CCG", games, limit)
    pair = [arm for arm, _ in raw]
    result = reader["compare"]([pair], n)
    result["results"] = [stats for _, stats in raw]
    return pair, result


def family_interval(row, first, second, n):
    # Unchanged choices contribute exactly zero. Only games lost to the ply limit
    # may drop a start from the estimate.
    terms = [(-1, first[0]), (1, first[1])]
    if second is not None:
        terms.extend([(1, second[0]), (-1, second[1])])
    ids = set(first[0])
    assert all(set(arm) == ids for _, arm in terms)
    values = [
        sum(w * arm[i] for w, arm in terms)
        for i in ids
        if all(arm[i] is not None for _, arm in terms)
    ]
    values.extend([0] * (n - len(ids)))
    m = mean(values)
    se = stdev(values) / sqrt(len(values))
    assert row["all"]["n"] == len(values) and isclose(row["all"]["mean"], m)
    radius = NormalDist().inv_cdf(1 - 0.05 / (2 * 3)) * se
    row["simultaneous"] = [m - radius, m + radius]


def analyze(work, original, evidence):
    config = json.loads((HERE / "design.json").read_bytes())
    raw = {}
    stats = {}
    for tag, (sample, budget) in config["conditions"].items():
        source = original if tag == "O20" else evidence / tag / "evidence"
        n = config["inputs"][sample]["n"]
        raw[tag], stats[tag] = score(work, source, tag, sample, budget, n, config["limit"])
        if sample == "fresh":
            family_interval(stats[tag], raw[tag], None, n)
    contrast = runpy.run_path(str(work / "O20/analyze.py"))["compare"]
    for sample, a, b in (("original", "O80", "O20"), ("fresh", "F80", "F20")):
        n = config["inputs"][sample]["n"]
        delta = contrast([raw[a], raw[b]], n)
        if sample == "fresh":
            family_interval(delta, raw[a], raw[b], n)
        stats[a + "-" + b] = delta
    return stats


if __name__ == "__main__":
    print(json.dumps(analyze(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
