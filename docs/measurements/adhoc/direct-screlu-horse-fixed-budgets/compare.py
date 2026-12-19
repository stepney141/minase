"""Measure the dragon horse adjustment on paired starts and two node limits."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

Z = NormalDist().inv_cdf(1 - 0.05 / 16)


def estimate(values):
    center = mean(values)
    half = Z * stdev(values) / sqrt(len(values))
    return {"mean": center, "interval": [center - half, center + half]}


def difference(left, right):
    return [(a - d, b - c) for (a, b), (c, d) in zip(left, right, strict=True)]


def compare(scores, activity):
    [n] = set(map(len, scores.values()))
    use = [i for i in range(n) if all(v[i][0] == v[i][1] for v in scores.values())]
    if len(use) < 2:
        raise ValueError("insufficient completed games")
    results = {}
    for budget, ref in [("2", "d57"), ("8", "d58")]:
        for kind in ("c", "g"):
            key = "hh" + kind + budget
            if kind == "c":
                contrast = difference(scores[key], [(0.5, 0.5)] * n)
                other = activity[key][1]
            else:
                contrast = difference(scores[key], scores[ref])
                other = activity[ref][0]
            left = activity[key][0]
            if len(left) != n or len(other) != n:
                raise ValueError("wrong activity row count")
            effects = [a - b for a, b in zip(left, other, strict=True)]
            results[key] = {
                "score": estimate([contrast[i][0] for i in use]),
                "bounds": [mean(end) for end in zip(*contrast, strict=True)],
                "inactive": estimate(effects),
                "rates": [mean(left), mean(other)],
            }
    return {"complete": [i + 1 for i in use], "z": Z, "results": results}


def inactivity(data, name, pairs, indicators):
    rows = (data / (name + ".jsonl")).read_bytes().splitlines()
    rays = (data / (name + ".rays.jsonl")).read_bytes().splitlines()
    if len(rows) != 2 * pairs or len(rays) != len(rows):
        raise ValueError(name)
    sides = [[], []]
    for i in range(1, pairs + 1):
        source = Path("data/matches", name, "pairs", f"{i:020d}.json")
        pair = json.loads(source.read_bytes())
        rates = [0.0, 0.0]
        for j, game in enumerate(pair["games"]):
            line = 2 * (i - 1) + j
            row, trace = json.loads(rows[line]), json.loads(rays[line])
            if (
                row["pair"] != i
                or row["game"] != j + 1
                or row["opening"] != pair["opening"]
                or row["candidate"] != game["candidate_color"]
                or row["outcome"] != game["termination"]
                or row["plies"] != len(game["turns"]) + len(pair["opening"]["moves"])
                or row["valid"] != (pair["category"] is not None)
            ):
                raise ValueError((name, i, j))
            for role in (0, 1):
                rates[role] += indicators(row, trace, bool(role))[0][2] / 2
        for series, rate in zip(sides, rates, strict=True):
            series.append(rate)
    return sides


def analyze(policy, adhoc, target):
    starts = runpy.run_path(str(adhoc / "direct-screlu-tuned-networks/compare.py"))
    depth = runpy.run_path(
        str(adhoc / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )
    if target in policy["trials"]:
        spec = starts["settings"](policy, target)
        return depth["describe"](spec, target)["counts"]
    folder = Path(target)
    if not folder.is_dir():
        raise ValueError(target)
    points = runpy.run_path(str(adhoc / "direct-screlu-combined-vs-v350-stc/fixed.py"))
    activity = runpy.run_path(str(adhoc / "direct-screlu-piece-mobility/impact.py"))
    scores = starts["collect"](policy, depth["check"], points["point"])
    indicators = activity["indicators"]
    observations = {
        k: inactivity(folder, name, policy["pairs"], indicators)
        for k, (name, _) in policy["trials"].items()
    }
    return compare(scores, observations)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("run without -O")
    script, directory, target = sys.argv
    policy = json.loads(Path(script).with_name("study.json").read_bytes())
    print(
        json.dumps(analyze(policy, Path(directory), target), allow_nan=False, indent=2)
    )
