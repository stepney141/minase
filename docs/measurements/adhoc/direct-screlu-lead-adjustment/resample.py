"""Check the 12 search comparisons by resampling whole openings with replacement."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def prepare(rows, key, groups, rank, plan):
    games = [r for r in rows if r["result"][key] != 0.5]
    y = np.array([r["result"][key] for r in games])
    clusters = [groups[r["key"][1]] for r in games]
    sets = {}
    for label in plan["net"]:
        values = [rank(r[label]["search"]) for r in games]
        order = sorted(range(len(y)), key=values.__getitem__)
        starts = [
            i
            for i, k in enumerate(order)
            if i == 0 or values[k] != values[order[i - 1]]
        ]
        signs = np.array([int(s > (1, 0)) - int(s < (1, 0)) for s in values])
        sets[label] = order, starts, signs
    return y, clusters, sets


def evaluate(data, comparisons, freq):
    y, clusters, sets = data
    weight = freq[:, clusters].astype(float)
    size = weight.sum(1)
    wins = weight @ y
    assert np.all((wins > 0) & (wins < size))
    points = {}
    for key, (order, starts, signs) in sets.items():
        count = np.add.reduceat(weight[:, order], starts, axis=1)
        good = np.add.reduceat(weight[:, order] * y[order], starts, axis=1)
        bad = count - good
        hits = (good * (bad.cumsum(1) - bad / 2)).sum(1)
        auc = hits / (wins * (size - wins))
        sign = weight @ (0.5 + signs * (y - 0.5)) / size
        neg = weight @ (signs < 0)
        nonpos = weight @ (signs <= 0)
        # Centered win proportions within each tie of old scores.
        share = np.divide(good, count, out=np.zeros_like(good), where=count > 0) - 0.5
        end = count.cumsum(1)
        points[key] = (auc, sign, neg, nonpos, end - count, end, share)

    results = []
    for new, old in comparisons:
        a, b, neg, nonpos = points[new][:4]
        c, d, _, _, left, right, share = points[old]
        plus = np.maximum(0, right - np.maximum(left, nonpos[:, None]))
        minus = np.maximum(0, np.minimum(right, neg[:, None]) - left)
        matched = 0.5 + (share * (plus - minus)).sum(1) / size
        results.append([a - c, b - d, b - matched])
    return np.asarray(results)


def study(base, first, original):
    plan = json.loads(Path(__file__).with_name("design.json").read_bytes())
    rank = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))[
        "rank"
    ]
    rows = list(map(json.loads, first.read_bytes().splitlines()))
    groups = {k: i for i, k in enumerate(sorted({r["key"][1] for r in rows}))}
    n = len(groups)
    assert len(rows) == 282 and n == 186
    data = [prepare(rows, k, groups, rank, plan) for k in "jv"]
    comparisons = plan["after_before"]

    def mean(samples):
        return sum(evaluate(entry, comparisons, samples) for entry in data) / 2

    check = mean(np.vstack([np.ones(n), 1 - np.eye(n)]))
    ref = json.loads(original.read_bytes())["intervals"]
    for i, (a, b) in enumerate(comparisons):
        expected = np.array(ref[a + "-" + b])
        full, leave = check[i, :, 0], check[i, :, 1:]
        actual = np.stack([full, leave.min(1), leave.max(1)], axis=1)
        np.testing.assert_allclose(actual, expected[:, [0, 3, 4]], atol=1e-12, rtol=0)

    rng = np.random.default_rng(721862)
    draws = np.concatenate(
        [mean(rng.multinomial(n, np.full(n, 1 / n), size=300)) for _ in range(160)],
        axis=2,
    )
    assert draws.shape == (4, 3, 48000)
    q = 0.025 / 12
    bands = np.quantile(draws, [q, 1 - q], axis=2)
    return {
        a + "-" + b: bands[:, i, :].T.tolist() for i, (a, b) in enumerate(comparisons)
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    print(json.dumps(study(*map(Path, sys.argv[1:])), allow_nan=False, indent=2))
