"""Compare the three constant adjustments on shared opening pairs, including cutoff bounds."""

import json
import runpy
import sys
from itertools import combinations
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def limits(game):
    term = game["termination"]
    if term["kind"] == "cutoff":
        return 0, 1
    if term["kind"] == "adjudicated_draw":
        return 0.5, 0.5
    assert term["kind"] == "adjudicated_win" and term["winner"] in ("black", "white")
    point = int(game["candidate_color"] == term["winner"])
    return point, point


def read(plan, slots, script, folder, archive):
    ref = plan["existing"]
    get = script["load"]
    paths = {k: Path("data/matches", v) for k, v in plan["folders"].items()}
    settings = script["settings"]
    original = settings(plan, slots, ref, paths[ref])
    assert all(settings(plan, slots, k, p) == original for k, p in paths.items())
    data = {}
    for key, path in paths.items():
        directory = (folder if key in plan["new_runs"] else archive) / key
        recorded = get(directory / "checked.json")["scores"]
        assert len(recorded) == plan["openings"] == 200
        rows = []
        for n, expected in enumerate(recorded, 1):
            pair = get(path / "pairs" / f"{n:020d}.json")
            assert pair["pair_number"] == n
            assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
            low, high = map(mean, zip(*(limits(g) for g in pair["games"]), strict=True))
            assert 0 <= low <= high <= 1
            assert (low if low == high else None) == expected
            assert pair["category"] == (None if low != high else 4 * low)
            rows.append((low, high, pair["opening"], pair["pair_seed"]))
        data[key] = rows
    for k in data:
        assert all(u[2:] == v[2:] for u, v in zip(data[ref], data[k], strict=True))
    return data


def minus(a, b):
    out = a.copy()
    for k, v in b.items():
        assert k not in out
        out[k] = -v
    return out


def summary(data, coefs, offset, adjust):
    # Inputs are from the candidate's perspective. Against C the test network is the baseline.
    lower, upper = [], []
    for i in range(200):
        lo = hi = offset
        for label, factor in coefs.items():
            a, b = data[label][i][:2]
            lo += min(factor * a, factor * b)
            hi += max(factor * a, factor * b)
        lower.append(lo)
        upper.append(hi)
    common = [a for a, b in zip(lower, upper, strict=True) if a == b]
    n = len(common)
    m = mean(common)
    se = stdev(common) / sqrt(n)

    def ci(z):
        return [m - se * z, m + se * z]

    result = dict(n=n, mean=m, interval=ci(1.96), full=[mean(lower), mean(upper)])
    if adjust:
        result["simultaneous"] = ci(NormalDist().inv_cdf(1 - 0.05 / 12))
    return result


def comparisons(plan, data):
    direct = {a: i for i, (a, b) in plan["labels"].items() if a in plan["doses"]}
    versus = {
        b: i for i, (a, b) in plan["labels"].items() if a == "c" and b in plan["doses"]
    }
    assert direct.keys() == versus.keys() == plan["doses"].keys()
    change = {}
    reports = {}
    for label in plan["doses"]:
        new = versus[label]
        original = plan["back"][new]
        change[label] = {original: 1, new: -1}
        reports[label] = dict(
            own=summary(data, {direct[label]: 1}, -0.5, True),
            gain=summary(data, change[label], 0, True),
            before=summary(data, {original: -1}, 1, False),
            after=summary(data, {new: -1}, 1, False),
        )
    for x, y in combinations(plan["doses"], 2):
        reports[x + "-" + y] = dict(
            gain=summary(data, minus(change[x], change[y]), 0, False),
            after=summary(data, {versus[y]: 1, versus[x]: -1}, 0, False),
        )
    return reports


if __name__ == "__main__":
    assert __debug__
    root, source, trend = map(Path, sys.argv[1:])
    config = json.loads((root / "combined.json").read_bytes())
    jobs = json.loads((root / "allocation.json").read_bytes())["jobs"]
    results = read(config, jobs, runpy.run_path(str(trend)), root, source)
    print(json.dumps(comparisons(config, results), allow_nan=False, indent=2))
