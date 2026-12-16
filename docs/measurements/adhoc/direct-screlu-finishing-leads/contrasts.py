"""Secondary contrasts for the same 391 leads, using all positions at each deadline."""

import json
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def view(rows, nodes):
    groups = {}
    columns = {}
    by_side = ("both", "release")

    def score(label):
        return np.array([r[label]["score"] for r in rows])

    columns["score"] = score("both") - score("release")
    if nodes == 20000:
        columns["interaction"] = (
            score("both") - score("weights") - score("coefficients") + score("release")
        )
    times = {}
    counts = {}
    for limit in (100, 300, 600):
        first, second = (
            np.array([int(r[k]["score"] == 1 and r[k]["turns"] <= limit) for r in rows])
            for k in by_side
        )
        times[limit] = [int(first.sum()), int(second.sum())]
        columns[str(limit)] = first - second
    for k in by_side:
        counts[k] = Counter(r[k]["status"].split()[-1] for r in rows if r[k]["score"] == 1)
    for i, r in enumerate(rows):
        groups.setdefault(tuple(r["cluster"]), []).append(i)
    out = {
        "n": len(rows),
        "groups": len(groups),
        "wins": times,
        "reasons": counts,
        "contrasts": intervals(groups, columns),
    }
    if nodes == 20000:
        cap = sum(
            r[k]["cutoff"] for r in rows for k in ("both", "weights", "coefficients", "release")
        )
        d = out["contrasts"]["interaction"]["difference"]
        out["bounds"] = [d - cap / (2 * len(rows)), d + cap / (2 * len(rows))]
    return out, groups, columns["score"]


def intervals(groups, columns):
    n = len(groups)
    draws = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    lengths = np.array([len(v) for v in groups.values()])
    sizes = draws @ lengths
    contrasts = {}
    for k, y in columns.items():
        sums = np.array([y[indices].sum() for indices in groups.values()])
        assert sums.sum() == y.sum() and lengths.sum() == len(y)
        draws_y = (draws @ sums) / sizes
        contrasts[k] = dict(
            difference=float(y.mean()), interval=np.quantile(draws_y, [0.025, 0.975]).tolist()
        )
    return contrasts


def read(folder, limit):
    data = json.loads((folder / f"items-1-{limit}.json").read_bytes())
    assert len(data) == 391 == len({tuple(r["key"]) for r in data})
    stats = {}
    aggregate, groups, diff = view(data, limit)
    ref = json.loads((folder / f"report-1-{limit}.json").read_bytes())
    for key, items in [("both-release", aggregate)] + [
        (name, view([r for r in data if r["rules"] == rules], limit)[0])
        for name, rules in (("lishogi", "L1,L2,P0,P3,R1,E1,E3"), ("JCSA", "L0,P0,R1,E0"))
    ]:
        paired = ref[key]
        compare = items["contrasts"]["score"]
        assert compare["difference"] == paired["diff"] and compare["interval"] == paired["interval"]
        for role, count in items["reasons"].items():
            assert sum(count.values()) == paired["outcomes"][role]["W"]
        stats[key] = items
    return stats, groups, diff, [(r["cluster"], r["key"], r["rules"]) for r in data]


def run(folder, limit):
    assert limit in (20000, 80000)
    main, groups, delta, keys = read(folder, 20000)
    out = {"20000": main}
    if limit == 80000:
        extra, paired, other, same = read(folder, limit)
        assert keys == same and paired == groups
        out["80000"] = extra
        out["change"] = intervals(groups, {"80000-20000": other - delta})
    print(json.dumps(out, allow_nan=False))


if __name__ == "__main__":
    run(Path(sys.argv[1]), int(sys.argv[2]))
