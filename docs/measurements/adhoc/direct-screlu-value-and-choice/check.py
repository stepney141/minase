"""Recalculate thresholds, static medians and paired mean contrasts independently."""

import json
import math
import statistics
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

import numpy as np


def near(a, b):
    assert math.isclose(a, b, abs_tol=1e-10, rel_tol=1e-10), (a, b)


def band(s, reported, q=40):
    edges = statistics.quantiles(map(float, s), n=q, method="inclusive")
    near(edges[0], reported[0])
    near(edges[-1], reported[1])


def check_set(report, records):
    assert len(records) == report["n"]
    for k in ("gu", "ju", "gj", "gc", "uc", "jc"):
        first, second = k
        gap = [r[first] - r[second] for r in records]
        value = report["stats"][k]
        near(statistics.median(map(abs, gap)), value["median"])
        near(statistics.fmean(gap), value["signed"])
        near(statistics.fmean(map(abs, gap)), value["mean_absolute"])
        assert sum(r[first] * r[second] < 0 for r in records) == value["opposite_sign"]
    for lhs in ("gu", "gj"):
        near(
            report["stats"][lhs]["median"] - report["stats"]["ju"]["median"],
            report["stats"][lhs + "-ju"]["difference"],
        )


def scale(r, policy, units):
    return {
        k: r[k] / (policy["scale"][k] if units == "scaled" else 1)
        for k in policy["first"]
    }


def sample(plan):
    rng = np.random.default_rng(plan["seed"])
    return [
        rng.integers(1, plan["items"] + 1, plan["items"])
        for _ in range(plan["repeats"])
    ]


def static(d, policy):
    rows = (d.parent / "static-adjustment/scores.jsonl").read_bytes()
    assert sha256(rows).hexdigest() == policy["previous_scores"]
    groups = defaultdict(list)
    for line in rows.splitlines():
        r = json.loads(line)
        name, n, _, at = r["key"]
        groups[f"{name}-{at}"].append(
            (n, {a: f["evaluation"] for a, f in r["values"].items()})
        )
    original = json.loads((d / "original.json").read_bytes())
    assert len(groups) == len(original) == 17
    for key, group in groups.items():
        out = original[key]
        assert len(set(n for n, _ in group)) == out["pairs"]
        for unit in ("raw", "scaled"):
            check_set(
                dict(n=out["n"], stats=out[unit]),
                [scale(r, policy, unit) for _, r in group],
            )
    block = groups["rjg-60"]
    by_pair = defaultdict(list)
    for n, v in block:
        by_pair[n].append((abs(v["g"] - v["u"]), abs(v["j"] - v["u"])))
    sampled = []
    for ns in sample(policy):
        a, b = zip(*(v for n in ns for v in by_pair[n]), strict=True)
        sampled.append(statistics.median(a) - statistics.median(b))
    band(sampled, original["rjg-60"]["raw"]["gu-ju"]["interval"])
    return sum(map(len, groups.values()))


def follow(d, policy):
    report = json.loads((d / "follow.json").read_bytes())
    by_time = defaultdict(lambda: defaultdict(dict))
    end = defaultdict(lambda: defaultdict(set))
    arms = policy["first"]
    for line in (d / "points.jsonl").read_bytes().splitlines():
        row = json.loads(line)
        arm, at, key = row["arm"], row["time"], tuple(row["key"][1:3])
        assert row["side"] == 2 - key[1]
        if row["status"] == "ongoing":
            assert arm not in by_time[at][key]
            by_time[at][key][arm] = row["values"]
        else:
            end[at][arm].add(key)
    times = policy["times"]
    alive = {
        t: {k for k, a in by_time[t].items() if set(a) == set(arms)} for t in times
    }
    assert len(alive[0]) == 343 and len({n for n, _ in alive[0]}) == 179
    for t in times:
        for prefix, keys in [("live", alive[t]), ("fixed", alive[times[-1]])]:
            row = report[prefix + "-" + str(t)]
            assert len(keys) == row["n"] and len({n for n, _ in keys}) == row["pairs"]
            assert {a: len(end[t][a]) for a in arms} == row["ended"]
            assert alive[0] - alive[t] == set().union(*end[t].values())
            for units in ("raw", "scaled"):
                obs = row[units]
                paths = {
                    k: {a: scale(r, policy, units) for a, r in by_time[t][k].items()}
                    for k in sorted(keys)
                }
                for arm, stats in obs["agreement"].items():
                    check_set(
                        dict(n=len(keys), stats=stats), [v[arm] for v in paths.values()]
                    )
                means = defaultdict(list)
                for m in paths.values():
                    for pair in ("gj", "ju", "uc"):
                        a, b = pair
                        means[pair].append((m[a][a] - m[a][b]) - (m[b][a] - m[b][b]))
                    means["gj-ju"].append(means["gj"][-1] - means["ju"][-1])
                for label, series in means.items():
                    near(statistics.fmean(series), obs["choice"][label]["mean"])
                if units == "raw" and prefix == "live" and t == times[-1]:
                    count = np.zeros(201)
                    numer = np.zeros((201, len(means)))
                    for i, (n, _) in enumerate(paths):
                        count[n] += 1
                        numer[n] += [s[i] for s in means.values()]
                    trials = np.array(
                        [
                            numer[draw].sum(0) / count[draw].sum()
                            for draw in sample(policy)
                        ]
                    )
                    for label, c in zip(means, trials.T, strict=True):
                        band(c, obs["choice"][label]["interval"])
                        band(c, obs["choice"][label]["adjusted"], 160)
    return {t: len(v) for t, v in alive.items()}


if __name__ == "__main__":
    assert __debug__
    root = Path(sys.argv[1])
    plan = json.loads((root / "questions.json").read_bytes())
    result = {"original": static(root, plan)}
    if sys.argv[2] == "full":
        result["follow"] = follow(root, plan)
    else:
        assert sys.argv[2] == "static"
    print(json.dumps(result))
