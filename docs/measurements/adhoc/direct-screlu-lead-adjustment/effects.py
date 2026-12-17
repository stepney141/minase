"""Compare rankings and sign accuracy on the same material leads and continuations."""

import json
import runpy
import sys
from bisect import bisect_left, bisect_right
from itertools import groupby
from math import sqrt
from operator import itemgetter
from pathlib import Path
from statistics import NormalDist, stdev

ZERO = (1, 0)


def quality(points):
    won = [s for s, w in points if w]
    lost = sorted(s for s, w in points if not w)
    assert won and lost
    twice = sum(bisect_left(lost, s) + bisect_right(lost, s) for s in won)
    signs = sum(s > ZERO for s in won) + sum(s < ZERO for s in lost)
    ties = won.count(ZERO) + lost.count(ZERO)
    return [twice / (2 * len(won) * len(lost)), (signs + ties / 2) / len(points)]


def same_counts(before, after):
    # Assign the sorted signs after the change in the order of the old scores.
    # For each tie use the expected agreement under uniform permutations.
    assert len(before) == len(after) and before
    assert all(a[1] == b[1] for a, b in zip(before, after, strict=True))
    signs = sorted((s > ZERO) - (s < ZERO) for s, _ in after)
    i, hits = 0, 0.0
    for _, chunk in groupby(sorted(before), key=itemgetter(0)):
        group = list(chunk)
        size = len(group)
        wins = sum(w for _, w in group)
        part = signs[i : i + size]
        hits += part.count(0) / 2
        hits += (wins * part.count(1) + (size - wins) * part.count(-1)) / size
        i += size
    return hits / len(signs)


def paired(rows, comparisons, step):
    output = {}
    for player in "jv":
        games = [r for r in rows if r["result"][player] != 0.5]
        points = {
            key: [(r[key][step], int(r["result"][player])) for r in games]
            for key in ("g", "gf", "u", "uf", "c")
        }
        scores = {key: quality(vector) for key, vector in points.items()}
        changes = {}
        for new, old in comparisons:
            a, b = scores[new], scores[old]
            match = same_counts(points[old], points[new])
            changes[new + "-" + old] = [a[0] - b[0], a[1] - b[1], a[1] - match]
        output[player] = {"n": len(games), "scores": scores, "changes": changes}
    mean = {
        k: [(a + b) / 2 for a, b in zip(x, output["v"]["changes"][k], strict=True)]
        for k, x in output["j"]["changes"].items()
    }
    return {**output, "mean": mean}


def intervals(rows, comparisons, point):
    groups = sorted({r["key"][1] for r in rows})
    n = len(groups)
    assert n == 186 and len(comparisons) == 4
    omitted = [
        paired([r for r in rows if r["key"][1] != i], comparisons, "search")["mean"]
        for i in groups
    ]
    z = NormalDist().inv_cdf(1 - 0.025 / 12)
    result = {}
    for k, means in point.items():
        result[k] = []
        for j, x in enumerate(means):
            values = [v[k][j] for v in omitted]
            se = (n - 1) * stdev(values) / sqrt(n)
            result[k].append([x, x - z * se, x + z * se, min(values), max(values)])
    return result


def describe(rows, plan):
    levels = {}
    for k in plan["net"]:
        cols = [r[k] for r in rows]
        levels[k] = {
            "positive": [
                sum(t[step] > ZERO for t in cols) for step in ("static", "search")
            ],
            "zero": [
                sum(t[step] == ZERO for t in cols) for step in ("static", "search")
            ],
            "partial": sum(t["partial"] for t in cols),
        }
    best = {
        a + "-" + b: sum(r[a]["best"] != r[b]["best"] for r in rows)
        for a, b in plan["after_before"]
    }
    wdl = {}
    for k in "jv":
        v = [r["result"][k] for r in rows]
        wdl[k] = [v.count(i) for i in (1, 0, 0.5)]
    return {"levels": levels, "moves": best, "wdl": wdl}


def study(base, first, second):
    plan = json.loads(Path(__file__).with_name("design.json").read_bytes())
    rank = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))[
        "rank"
    ]
    comparisons = plan["after_before"]
    result = {}
    for tag, path, role, n in (("g15", first, 1, 282), ("c15", second, 0, 169)):
        rows = list(map(json.loads, path.read_bytes().splitlines()))
        assert len(rows) == n == len({tuple(r["key"]) for r in rows})
        for r in rows:
            name, start, game, side, threshold = r["key"]
            assert name == "direct-screlu-corrected-vs-gen3-nodes20000"
            assert (
                1 <= start <= 200
                and game in (1, 2)
                and side == role
                and threshold == 1500
            )
            assert set(r["result"]) == {"j", "v"} and set(r["result"].values()) <= {
                0,
                0.5,
                1,
            }
            for label in plan["net"]:
                value = r[label]
                assert value["depth"] > 0 and abs(value["static"]) <= 28999
                value["static"] = (1, value["static"])
                value["search"] = rank(value["search"])
        result[tag] = describe(rows, plan)
        if tag == "g15":
            for step in ("static", "search"):
                result[step] = paired(rows, comparisons, step)
            result["intervals"] = intervals(rows, comparisons, result["search"]["mean"])
    return result


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    print(json.dumps(study(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
