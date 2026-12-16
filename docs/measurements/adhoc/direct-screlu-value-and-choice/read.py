"""Describe raw and rescaled disagreement and preference for the path chosen by each model."""

import json
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

import numpy as np


def draws_for(plan):
    n = plan["items"]
    draws = np.random.default_rng(plan["seed"]).integers(n, size=(plan["repeats"], n))
    counts = np.zeros(draws.shape, dtype=np.int16)
    np.add.at(counts, (np.arange(len(draws))[:, None], draws), 1)
    assert np.all(counts.sum(1) == n)
    return counts


def ci(x, alpha=0.05):
    return np.quantile(x, [alpha / 2, 1 - alpha / 2]).tolist()


def medians(values, weights):
    order = np.argsort(values)
    x = values[order]
    result = []
    for batch in np.array_split(weights, 10):
        cum = batch[:, order].cumsum(axis=1, dtype=np.int16)
        w = cum[:, -1, None]
        assert w.min() > 0
        lo = (2 * cum >= w).argmax(axis=1)
        hi = (2 * cum > w).argmax(axis=1)
        result.append((x[lo] + x[hi]) / 2)
    return np.concatenate(result)


def describe(data, weights):
    assert all(len(v) == weights.shape[1] for v in data.values())
    agreement = {}
    med = {}
    resampled = {}
    for key in ["gu", "ju", "gj", "gc", "uc", "jc"]:
        a, b = (data[k] for k in key)
        delta = a - b
        dist = np.abs(delta)
        med[key] = float(np.median(dist))
        resampled[key] = medians(dist, weights)
        agreement[key] = dict(
            median=med[key],
            interval=ci(resampled[key]),
            signed=float(delta.mean()),
            mean_absolute=float(dist.mean()),
            correlation=float(np.corrcoef(a, b)[0, 1]),
            opposite_sign=int((a * b < 0).sum()),
        )
    for key in ("gu", "gj"):
        agreement[key + "-ju"] = dict(
            difference=med[key] - med["ju"],
            interval=ci(resampled[key] - resampled["ju"]),
        )
    return agreement


def original(d, counts, plan):
    dataset = (d.parent / "static-adjustment/scores.jsonl").read_bytes()
    assert sha256(dataset).hexdigest() == plan["previous_scores"]
    groups = defaultdict(dict)
    for item in map(json.loads, dataset.splitlines()):
        name, n, i, moment = item["key"]
        block = groups[name + "-" + moment]
        assert (n, i) not in block and 1 <= n <= 200 and i in (1, 2)
        block[n, i] = {k: item["values"][k]["evaluation"] for k in plan["first"]}
    assert sum(map(len, groups.values())) == 5921
    output = {}
    for key, block in sorted(groups.items()):
        weights = counts[:, [n - 1 for n, _ in block]]
        raw = {
            k: np.array([row[k] for row in block.values()], float)
            for k in plan["first"]
        }
        scaled = {k: v / plan["scale"][k] for k, v in raw.items()}
        output[key] = dict(
            n=len(block),
            pairs=len({n for n, _ in block}),
            raw=describe(raw, weights),
            scaled=describe(scaled, weights),
        )
    return output


def contrast(data, counts):
    weights = counts / counts.sum(axis=1, keepdims=True)
    effects = {}
    result = {}
    for pair in ("gj", "ju", "uc"):
        a, b = pair
        # Both evaluators value the first trajectory relative to the second.
        x = data[a][a] - data[b][a]
        y = data[a][b] - data[b][b]
        effects[pair] = x - y
        result[pair] = dict(
            a=float(x.mean()),
            b=float(y.mean()),
            positive=int(((x > 0) & (y < 0)).sum()),
            negative=int(((x < 0) & (y > 0)).sum()),
            opposite=int((x * y < 0).sum()),
            ties=int(((x == 0) | (y == 0)).sum()),
        )
    effects["gj-ju"] = effects["gj"] - effects["ju"]
    for label, d in effects.items():
        dist = weights @ d
        result.setdefault(label, {}).update(
            mean=float(d.mean()), interval=ci(dist), adjusted=ci(dist, 0.0125)
        )
    return result


def follow(d, counts, plan):
    groups = defaultdict(dict)
    index = {}
    for row in map(json.loads, (d / "points.jsonl").read_bytes().splitlines()):
        i = row["i"]
        arm = row["arm"]
        stamp = row["time"]
        n = row["cluster"][1]
        assert 0 <= i < 343 and n == row["key"][1] and 1 <= n <= 200
        assert (n, row["key"]) == index.setdefault(i, (n, row["key"]))
        assert arm in plan["first"] and stamp in plan["times"]
        bucket = groups[i]
        assert (arm, stamp) not in bucket
        bucket[arm, stamp] = row
    assert set(index) == set(range(343))
    arms = plan["first"]
    times = plan["times"]
    for bucket in groups.values():
        assert len(bucket) == len(arms) * len(times)
        assert len({bucket[a, 0]["move_sha256"] for a in arms}) == 1
        for arm in arms:
            live = [bucket[arm, t]["status"] == "ongoing" for t in times]
            assert live == sorted(live, reverse=True) and live[0]
            assert live == ["values" in bucket[arm, t] for t in times]
            assert bucket[arm, 0]["values"] == bucket["g", 0]["values"]
    last = {
        i
        for i, b in groups.items()
        if all((a, times[-1]) in b and "values" in b[a, times[-1]] for a in arms)
    }
    report = {}
    for t in times:
        ended = {a: sum("values" not in b[a, t] for b in groups.values()) for a in arms}
        common = {
            i for i, b in groups.items() if all("values" in b[a, t] for a in arms)
        }
        assert last <= common
        for label, subset in [("live", common), ("fixed", last)]:
            ids = sorted(subset)
            sample = [index[i][0] - 1 for i in ids]
            w = counts[:, sample]
            outcome = dict(n=len(ids), pairs=len(set(sample)), ended=ended)
            raw = {
                a: {
                    k: np.array([groups[i][a, t]["values"][k] for i in ids], float)
                    for k in arms
                }
                for a in arms
            }
            scaled = {
                a: {k: v / plan["scale"][k] for k, v in profiles.items()}
                for a, profiles in raw.items()
            }
            for units, data in (("raw", raw), ("scaled", scaled)):
                outcome[units] = dict(
                    choice=contrast(data, w),
                    agreement={a: describe(data[a], w) for a in (arms if t else ["g"])},
                )
            report[label + "-" + str(t)] = outcome
    return report


if __name__ == "__main__":
    assert __debug__
    folder = Path(sys.argv[1])
    policy = json.loads((folder / "questions.json").read_bytes())
    read = {"original": original, "follow": follow}[sys.argv[2]]
    print(json.dumps(read(folder, draws_for(policy), policy), allow_nan=False))
