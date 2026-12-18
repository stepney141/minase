"""Compare the same pairs of recorded wins and losses for all three evaluators."""

import json
import sys
from bisect import bisect_left, bisect_right
from math import sqrt
from pathlib import Path
from statistics import NormalDist, stdev


def measures(rows, evaluator, part):
    wins, losses = [], []
    for r in rows:
        if r["result"] == 2:
            wins.append(r[evaluator][part])
        elif r["result"] == 0:
            losses.append(r[evaluator][part])
        else:
            assert r["result"] == 1
    assert wins and losses
    losses.sort()
    # Number of strictly lower loss scores, plus half the ties.
    twice = sum(bisect_left(losses, x) + bisect_right(losses, x) for x in wins)

    def signs(xs):
        return [sum(x > 0 for x in xs), xs.count(0), sum(x < 0 for x in xs)]

    w, l = signs(wins), signs(losses)
    return {
        "auc": twice / (2 * len(wins) * len(losses)),
        "accuracy": (w[0] + l[2] + (w[1] + l[1]) / 2) / (len(wins) + len(losses)),
        "wins": w,
        "losses": l,
    }


def diff(rows, step):
    a, b = (measures(rows, side, step) for side in ("g", "c"))
    return {k: a[k] - b[k] for k in ("auc", "accuracy")}


def estimate(sample):
    ref = sample["case"] == "g"
    judges = ("g", "c") if ref else ("g", "c", "self")
    starts, rows = sample["openings"], sample["records"]
    assert len(starts) >= 2 and sorted(set(starts)) == starts
    assert len({(r["tag"], r["pair"], r["side"]) for r in rows}) == len(rows)
    for r in rows:
        assert r["pair"] in starts and r["side"] == r["ply"] % 2
        assert r["lead"] >= 1500 > r["lead"] - r["credit"]
        for j in judges:
            q = r[j]
            assert 1 <= q["nodes"] <= 20000 and q["depth"] >= 1
            assert -28999 <= q["static"] <= 28999 and -30000 <= q["search"] <= 30000
    tests = 4 if ref else 8
    z = NormalDist().inv_cdf(1 - 0.025 / tests)
    result = {
        "n": len(rows),
        "openings": len(starts),
        "observed": len({r["pair"] for r in rows}),
        "draws": sum(r["result"] == 1 for r in rows),
    }
    for step in ("static", "search"):
        stats = {s: measures(rows, s, step) for s in judges}
        effect = diff(rows, step)
        omitted = [diff([r for r in rows if r["pair"] != i], step) for i in starts]
        for k, value in effect.items():
            se = (
                (len(starts) - 1) * stdev(row[k] for row in omitted) / sqrt(len(starts))
            )
            stats[k] = [value, value - z * se, value + z * se]
        result[step] = stats
    return result


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    out = {}
    for key, path in zip(("fastc", "slowc", "g"), sys.argv[1:], strict=True):
        data = json.loads(Path(path).read_bytes())
        assert data["case"] == key
        out[key] = estimate(data)
    print(json.dumps(out, indent=2, allow_nan=False))
