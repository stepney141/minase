"""Split signed static disagreement into the explicit table, the nonlinear term and rounding."""

import json
import runpy
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

import numpy as np


def split(name, fields):
    v = fields["evaluation"]
    if name in "gj":
        k = fields["fv-scale"]
        assert k == {"g": 11, "j": 12}[name]
        p = fields["psqt"] / k
        d = fields["dense"] / k
        expected = int((fields["psqt"] + fields["dense"]) / k)
    else:
        p = fields["linear"]
        d = fields["nonlinear"]
        expected = p + d
    assert min(28999, max(-28999, expected)) == v
    return np.array((v, p, d, v - (p + d)))


def difference(fields):
    v = {s: split(s, fields[s]) for s in "gjuc"}
    assert v["u"][2] == v["c"][2]
    return np.stack([v[a] - v[b] for a, b in ("gj", "ju", "uc")])


def stats(series, draws):
    numbers = sorted(series)
    subsample = draws[:, [n - 1 for n, _ in numbers]]
    obs = np.stack([series[k] for k in numbers])
    assert obs.shape == (len(numbers), 3, 4) and np.allclose(
        obs[:, :, 0], obs[:, :, 1:].sum(2)
    )
    w = subsample / subsample.sum(1, keepdims=True)
    means = obs.mean(0)
    lo, hi = np.quantile(w @ obs.reshape(len(obs), 12), (0.025, 0.975), axis=0).reshape(
        2, 3, 4
    )
    return {
        k: dict(
            n=len(numbers),
            mean=m.tolist(),
            absolute=ab.tolist(),
            low=lower.tolist(),
            high=upper.tolist(),
        )
        for k, m, ab, lower, upper in zip(
            ("gj", "ju", "uc"), means, np.abs(obs).mean(0), lo, hi, strict=True
        )
    }


def original(d, plan, draws):
    records = (d.parent / "static-adjustment/scores.jsonl").read_bytes()
    assert sha256(records).hexdigest() == plan["previous_scores"]
    known = json.loads((d / "original.json").read_bytes())
    groups = defaultdict(dict)
    for line in records.splitlines():
        row = json.loads(line)
        name, n, i, moment = row["key"]
        block = groups[name + "-" + moment]
        assert (n, i) not in block
        block[n, i] = difference(row["values"])
    assert sum(map(len, groups.values())) == 5921
    result = {}
    for key, series in groups.items():
        r = stats(series, draws)
        for pair, out in r.items():
            x = known[key]["raw"][pair]
            assert abs(out["mean"][0] - x["signed"]) < 1e-8
            assert abs(out["absolute"][0] - x["mean_absolute"]) < 1e-8
        result[key] = r
    return result


def follow(d, plan, draws):
    known = json.loads((d / "follow.json").read_bytes())
    groups = defaultdict(dict)
    for line in (d / "points.jsonl").read_bytes().splitlines():
        row = json.loads(line)
        key = tuple(row["key"][1:3])
        if row["status"] != "ongoing":
            assert "components" not in row
            continue
        assert {k: v["evaluation"] for k, v in row["components"].items()} == row[
            "values"
        ]
        arm = row["time"], row["arm"]
        assert arm not in groups[key]
        groups[key][arm] = difference(row["components"])
    result = {}
    for t in plan["times"]:
        by_game = {}
        for k, values in groups.items():
            if len(values) != 16:
                continue
            by_game[k] = np.stack(
                [
                    values[t, a][i] - values[t, b][i]
                    for i, (a, b) in enumerate(("gj", "ju", "uc"))
                ]
            )
        target = known["fixed-" + str(t)]
        assert len(by_game) == target["n"]
        r = stats(by_game, draws)
        for name, out in r.items():
            prev = target["raw"]["choice"][name]
            check = [out[k][0] for k in ("mean", "low", "high")]
            assert np.allclose(
                check, [prev["mean"], *prev["interval"]], atol=1e-9, rtol=0
            )
        result[t] = r
    return result


if __name__ == "__main__":
    assert __debug__
    root = Path(sys.argv[1])
    raw = (root / "questions.json").read_bytes()
    assert (
        sha256(raw).hexdigest()
        == json.loads((root / "parts.json").read_bytes())["base"]
    )
    policy = json.loads(raw)
    counts = runpy.run_path(str(root / "read.py"))["draws_for"](policy)
    report = {"original": original, "follow": follow}[sys.argv[2]](root, policy, counts)
    print(json.dumps(report, allow_nan=False))
