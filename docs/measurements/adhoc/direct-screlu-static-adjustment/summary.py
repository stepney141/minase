"""Measure ordering of decisive results. The resampling unit is the entire opening."""

import json
import runpy
import sys
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np

UNIT = 10**6
PRIMARY = "rjg-60"


def data(d, policy):
    groups, checks = defaultdict(list), Counter()
    boards = {}
    with (d / "targets.jsonl").open() as f, (d / "scores.jsonl").open() as g:
        for left, right in zip(f, g, strict=True):
            r, s = json.loads(left), json.loads(right)
            assert r["key"] == s["key"]
            tag, op, game, step = r["key"]
            size, side = r["size"], r["side"]
            assert 1 <= op <= 200 and size > 0 and game == 2 - side
            fields = s["values"]
            assert fields.keys() == policy["weights"].keys()
            key = tuple(r["moves"])
            assert boards.setdefault(key, s["state"]) == s["state"]
            v = {k: item["evaluation"] for k, item in fields.items()}
            assert fields["g"]["fv-scale"] == 11 and fields["j"]["fv-scale"] == 12
            raw = {}
            for k in ("u", "c", "two", "other"):
                assert fields[k]["nonlinear"] == fields["u"]["nonlinear"]
                raw[k] = fields[k]["linear"]
            error = abs(raw["u"] + raw["c"] - raw["two"] - raw["other"])
            assert error <= 2
            checks[f"rounding_{error}"] += 1
            checks["clamped"] += int(any(abs(t) == 28999 for t in v.values()))
            v["delta"] = v["c"] - v["u"]
            v["d2"] = v["two"] - v["u"]
            v["drest"] = v["other"] - v["u"]
            if tag == "gc3":
                assert step == "lead" and all(r["static"][k] == v[k] for k in "gjc")
                checks["compared"] += 1
            scores = {"original": r["score"]}
            if tag == "gc3":
                scores.update(r["scores"])
            for name, outcome in scores.items():
                label = (
                    f"{tag}-{step}" if name == "original" else f"{tag}-{step}-{name}"
                )
                assert outcome in (0, 0.5, 1)
                groups[label].append((op, side, size, outcome, v))
    checks["histories"] = len(boards)
    assert checks["compared"] == 282 and len(groups) == 19
    return groups, checks


def predictors(x, scale):
    vg = x["g"] * UNIT
    vj = x["j"] * UNIT
    coef = round(UNIT * scale["g"] / scale["u"])
    jcoef = round(UNIT * scale["j"] / scale["u"])
    delta = x["delta"]
    values = {
        "g": vg,
        "j": vj,
        "u": x["u"] * UNIT,
        "c": x["c"] * UNIT,
        "d": delta * UNIT,
        "g+": vg + coef * delta,
        "j+": vj + jcoef * delta,
        "g-": vg - coef * delta,
        "half": vg + (UNIT // 2) * delta,
        "unit": vg + UNIT * delta,
        "two": vg + coef * x["d2"],
        "other": vg + coef * x["drest"],
    }

    def width(y):
        lo, hi = np.percentile(y, [25, 75])
        return hi - lo

    factor = None
    if width(x["u"]) > 0:
        factor = round(UNIT * width(x["g"]) / width(x["u"]))
        values["iqr"] = vg + factor * delta
    return values, {"g": coef, "j": jcoef, "iqr": factor}


def estimate(samples):
    finite = np.isfinite(samples)
    assert finite[0]
    return {
        "point": float(samples[0]),
        "interval": np.percentile(
            samples[finite & (np.arange(len(samples)) > 0)], [2.5, 97.5]
        ).tolist(),
        "undefined": int((~finite).sum()),
    }


def compare(predictions):
    changes = {
        "g": ["g+", "g-", "unit", "half", "two", "other", "c"],
        "j": ["j+"],
        "u": ["c", "g"],
        "d": ["g+", "j+"],
    }
    if "iqr" in predictions:
        changes["g"].append("iqr")
    return {
        "auc": {k: float(a[0]) for k, a in predictions.items()},
        "contrasts": {
            test + "/" + base: estimate(predictions[test] - predictions[base])
            for base, tests in changes.items()
            for test in tests
        },
    }


def matched(ops, wins, values, samples):
    pairs = {}
    for i, op in enumerate(ops):
        pairs.setdefault(op, []).append(i)
    ids = [
        z if wins[z[0]] == 1 else z[::-1]
        for z in pairs.values()
        if len(z) == 2 and wins[z[0]] != wins[z[1]]
    ]
    wi, lo = np.array(ids).T
    assert np.all(wins[wi] == 1) and np.all(wins[lo] == 0)
    weights = samples[:, ops[wi] - 1]
    result = {}
    for name, vector in values.items():
        success = 0.5 + 0.5 * np.sign(vector[wi] - vector[lo])
        result[name] = (weights @ success) / weights.sum(axis=1)
    return {"pairs": len(ids), **compare(result)}


def shuffled(rows, x, scale, wins, reference, auc):
    bins = defaultdict(list)
    for i, (_, seat, size, _, _) in enumerate(rows):
        bins[seat, (size - 1) // 5].append(i)
    random = np.random.default_rng(1)
    weights = np.ones((1, len(rows)), dtype=int)
    base = x["g"] * UNIT
    gains = []
    for _ in range(1000):
        values = x["delta"].copy()
        for ix in bins.values():
            values[ix] = random.permutation(values[ix])
        gains.append(
            auc(base + scale["g"] * values, wins, weights)[0] - reference["g"][0]
        )
    return {
        "range": np.percentile(gains, [2.5, 50, 97.5]).tolist(),
        "as_large": sum(
            int(g >= reference["g+"][0] - reference["g"][0]) for g in gains
        ),
        "bins": len(bins),
        "singletons": sum(len(q) == 1 for q in bins.values()),
    }


def evaluate(group, raw, policy, samples, auc):
    rows = [r for r in raw if r[3] != 0.5]
    op, _seat, _, y, v = zip(*rows, strict=True)
    wins, ops = np.array(y, int), np.array(op, int)
    x = {k: np.array([a[k] for a in v], dtype=np.int64) for k in v[0]}
    values, factors = predictors(x, policy["teacher"])
    result = {
        "selected": len(raw),
        "draws": len(raw) - len(rows),
        "pairs": len(set(op)),
        "wins": int(wins.sum()),
        "losses": int(len(wins) - wins.sum()),
        "scale": factors,
    }
    if not min(result["wins"], result["losses"]):
        return result
    weights = samples[:, ops - 1]
    measures = {name: auc(a, wins, weights) for name, a in values.items()}
    result.update(compare(measures))
    if group == PRIMARY:
        result["matched"] = matched(ops, wins, values, samples)
        result["shuffled"] = shuffled(rows, x, factors, wins, measures, auc)
        for side in (0, 1):
            chosen = [r for r in raw if r[1] == side]
            result[f"side{side}"] = evaluate(
                f"side{side}", chosen, policy, samples, auc
            )
    return result


def main(d):
    assert __debug__
    policy = json.loads((d / "study.json").read_bytes())
    api = runpy.run_path(str(d.parent / "conversion/diagnose.py"))
    groups, checks = data(d, policy)
    weights = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    samples = np.vstack((np.ones(200, dtype=int), weights))
    stats = {
        k: evaluate(k, rows, policy, samples, api["auc"]) for k, rows in groups.items()
    }
    print(json.dumps({"results": stats, "checks": checks}, allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
