"""Estimate within-opening differences and changes of those differences."""

import json
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

PLAN = json.loads(Path(__file__).with_name("design.json").read_bytes())
TESTS = ("all", "C", "G", "C-G", "protocol")


def terms(follow, test):
    if test == "protocol":
        return {"sixty": 1, "one": -1}
    if test == "C-G":
        return {"sixty": 2 if follow == "C" else -2}
    if test == "all":
        return {"sixty": 1}
    assert test in ("C", "G")
    return {"sixty": 2 if test == follow else 0}


def contribution(row, weights, test):
    # One unfinished history contributes only its combined coefficient.
    by_history = Counter()
    for protocol, factor in terms(row["key"][3], test).items():
        for k, w in weights.items():
            by_history[row[protocol][k]] += w * factor
    assert sum(by_history.values()) == 0
    center = radius = 0
    for idx, w in by_history.items():
        score = row["scores"][idx]
        if score is None:
            radius += 0.5 * abs(w)
        else:
            center += w * (score - 0.5)
    return center, radius


def compare(groups, weights, test):
    values, widths = [], []
    for group in groups:
        val, width = zip(*(contribution(row, weights, test) for row in group), strict=True)
        values.append(mean(val))
        widths.append(mean(width))
    avg, radius = mean(values), mean(widths)
    se = stdev(values) / sqrt(len(values))
    n = len(TESTS) * len(PLAN["effects"])
    assert n == 25

    def interval(count):
        half = NormalDist().inv_cdf(1 - 0.025 / count) * se
        return [avg - half, avg + half]

    return dict(
        mean=avg, se=se, individual=interval(1), joint=interval(n),
        bounds=[avg - radius, avg + radius],
    )


def summarize(rows):
    assert 8 <= len(rows) <= 796 and len(rows) % 4 == 0
    groups = [rows[i : i + 4] for i in range(0, len(rows), 4)]
    openings = sorted(set(range(1, 201)) - {89})
    for i, group in enumerate(groups):
        keys = [r["key"] for r in group]
        assert [t[0] for t in keys] == [openings[i]] * 4
        for column in (2, 3):
            assert {(t[1], t[column]) for t in keys} == {
                (leg, label) for leg in (1, 2) for label in "CG"
            }
        assert {(t[2], t[3]) for t in keys} == {(a, b) for a in "CG" for b in "CG"}
    labels = PLAN["labels"]
    for r in rows:
        assert set(r["one"]) == set(r["sixty"]) == set(labels)
        assert all(v in (0, 0.5, 1, None) for v in r["scores"])
        assert all(0 <= idx < len(r["scores"]) for p in ("one", "sixty") for idx in r[p].values())
    outcomes = {}
    for k in labels:
        counts = Counter(r["scores"][r["sixty"][k]] for r in rows)
        w, loss, draw, cut = (counts[v] for v in (1, 0, 0.5, None))
        outcomes[k] = dict(
            counts=[w, loss, draw, cut],
            score=(w + (draw + cut) / 2) / len(rows),
            ended=sum(k in row["ended"] for row in rows),
        )
    results = {}
    for key, weights in PLAN["effects"].items():
        assert sum(weights.values()) == 0
        results[key] = {test: compare(groups, weights, test) for test in TESTS}
    return dict(
        n=len(rows), outcomes=outcomes, effects=results,
        turns=sum(r["turns"] for r in rows), zero=sum(r["zero"] for r in rows),
    )


if __name__ == "__main__":
    assert __debug__
    data = [json.loads(s) for s in Path(sys.argv[1]).read_bytes().splitlines()]
    print(json.dumps(summarize(data), indent=2, allow_nan=False))
