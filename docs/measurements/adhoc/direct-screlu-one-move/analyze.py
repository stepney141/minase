"""Compare the resulting game scores within each of the original opening pairs."""

import json
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

PLAN = json.loads(Path(__file__).with_name("design.json").read_bytes())


def interval(values, count):
    spread = stdev(values) / sqrt(len(values))
    h = spread * NormalDist().inv_cdf(1 - 0.025 / count)
    return [mean(values) - h, mean(values) + h]


def difference(row, weights):
    # The same move must have the same result even in a sensitivity analysis.
    by_move = Counter()
    for k, w in weights.items():
        by_move[row["choices"][k]] += w
    center = radius = 0
    for move, w in by_move.items():
        score = row["scores"][move]
        if score is None:
            radius += 0.5 * abs(w)
        else:
            center += w * (score - 0.5)
    assert sum(by_move.values()) == 0
    return len(by_move) > 1, center, center - radius, center + radius


def compare(groups, weights):
    assert sum(w for w in weights.values() if w > 0) == 1
    assert sum(weights.values()) == 0
    data = [[difference(row, weights) for row in bundle] for bundle in groups]
    flat = [d for block in data for d in block]
    values = [[mean(row[i] for row in block) for block in data] for i in [1, 2, 3]]
    overall, low, high = values
    family = len(PLAN["effects"])
    return {
        "different": sum(t[0] for t in flat),
        "higher": sum(t[1] > 0 for t in flat),
        "equal": sum(t[1] == 0 for t in flat),
        "lower": sum(t[1] < 0 for t in flat),
        "unresolved": sum(t[2] != t[3] for t in flat),
        "mean": mean(overall),
        "interval": interval(overall, 1),
        "joint": interval(overall, family),
        "bounds": [mean(low), mean(high)],
        "outer": [interval(low, family * 2)[0], interval(high, family * 2)[1]],
    }


def summarize(groups):
    flat = [r for bundle in groups for r in bundle]
    scores = {}
    for k in PLAN["labels"]:
        result = Counter(r["scores"][r["choices"][k]] for r in flat)
        win, draw, loss, cut = (result[t] for t in (1, 0.5, 0, None))
        assert win + draw + loss + cut == len(flat)
        scores[k] = {
            "outcomes": [win, loss, draw, cut],
            "mean": (win + 0.5 * (draw + cut)) / len(flat),
        }
    tests = {k: compare(groups, w) for k, w in PLAN["effects"].items()}
    return {"n": len(flat), "scores": scores, "contrasts": tests}


def main(file):
    assert __debug__
    rows = [json.loads(s) for s in file.read_bytes().splitlines()]
    assert len(rows) and len(rows) % 4 == 0 and len(rows) <= 796
    groups = [rows[i : i + 4] for i in range(0, len(rows), 4)]
    openings = sorted(set(range(1, 201)) - {89})
    for i, bundle in enumerate(groups):
        ids = [b["key"] for b in bundle]
        assert [v[0] for v in ids] == [openings[i]] * 4
        for k in (2, 3):
            assert {(v[1], v[k]) for v in ids} == {(a, b) for a in (1, 2) for b in "GC"}
        assert {(v[2], v[3]) for v in ids} == {(a, b) for a in "GC" for b in "GC"}
    actions = Counter(len(r["scores"]) for r in rows)
    if len(rows) == 796:
        assert sum(k * n for k, n in actions.items()) == 3576
    report = {
        "actions": actions,
        "plies": sum(r["turns"] for r in rows),
        "zero": sum(r["zero"] for r in rows),
        "results": Counter(str(v) for r in rows for v in r["scores"].values()),
        "all": summarize(groups),
    }
    for axis, name in [(2, "path"), (3, "follower")]:
        report[name] = {
            k: summarize([[r for r in bundle if r["key"][axis] == k] for bundle in groups])
            for k in "GC"
        }
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
