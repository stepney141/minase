"""Compare rankings of two endpoints by the paired scores after a common restart."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def read_inputs(d, ec, early, lead, study, previous, trade):
    order = json.loads((d / "order.json").read_bytes())
    raw = (d / "points.jsonl").read_bytes()
    q = (d / "questions.json").read_bytes()
    design = (ec / "design.json").read_bytes()
    assert order["source"] == {
        "questions": sha256(q).hexdigest(),
        "points": sha256(raw).hexdigest(),
        "design": sha256(design).hexdigest(),
    }
    plan = json.loads(q)
    _, _, _, _, cases = runpy.run_path(str(ec / "play.py"))["inputs"](
        ec, early, lead, study, previous
    )
    load = runpy.run_path(str(trade / "paired.py"))["load"]
    points = {}
    for p in map(json.loads, raw.splitlines()):
        if p["time"] != 60:
            continue
        key = p["i"], p["arm"]
        assert key not in points and p["status"] == "ongoing"
        points[key] = p
    assert len(points) == 4 * len(cases) == 1372
    value = {arm: [] for arm in plan["first"]}
    score = {arm: [] for arm in value}
    cut = {arm: [] for arm in value}
    for i, case in enumerate(cases):
        side = ("black", "white")[case["side"]]
        for arm in value:
            p = points[i, arm]
            assert (p["key"], p["cluster"], p["side"]) == (
                case["key"],
                case["cluster"],
                case["side"],
            )
            assert set(p["values"]) == set(value)
            value[arm].append(p["values"])
            pair = []
            for suffix in ("g", "c"):
                r, _ = load(ec / "fixed", i, case, arm + "c" + suffix, side, 20000)
                assert len(r["moves"]) > 60
                moves = case["moves"] + r["moves"][:60]
                assert sha256(" ".join(moves).encode()).hexdigest() == p["move_sha256"]
                pair.append(r)
            score[arm].append([t["score"] for t in pair])
            cut[arm].append([t["cutoff"] for t in pair])
    counts = runpy.run_path(str(d / "read.py"))["draws_for"](plan)
    w = counts[:, [r["cluster"][1] - 1 for r in cases]]
    assert np.all(w.sum(1) > 0)
    return (
        order,
        value,
        {a: np.array(s) for a, s in score.items()},
        {a: np.array(c, float) for a, c in cut.items()},
        w / w.sum(axis=1, keepdims=True),
    )


def contrast(routes, evaluators, value, score, cut, weights):
    a, b = routes

    def choose(judge):
        return np.sign(
            [x[judge] - y[judge] for x, y in zip(value[a], value[b], strict=True)]
        )

    left, right = map(choose, evaluators)
    # Difference in probability of taking route a, breaking ties uniformly.
    change = (left - right)[:, None] / 2
    gain = change * (score[a] - score[b])
    uncertainty = abs(change) * (cut[a] + cut[b]) / 2
    deltas = np.column_stack((gain, gain[:, 1] - gain[:, 0]))
    radius = np.column_stack((uncertainty, uncertainty.sum(axis=1))).mean(0)
    effect = deltas.mean(0)
    samples = weights @ deltas
    return dict(
        reverse=int(np.sum(left * right < 0)),
        tie=int(np.sum(left * right == 0)),
        positive=(deltas > 0).sum(0).tolist(),
        negative=(deltas < 0).sum(0).tolist(),
        preferred=[
            ((score[a] + score[b] + x[:, None] * (score[a] - score[b])) / 2)
            .mean(0)
            .tolist()
            for x in (left, right)
        ],
        effect=effect.tolist(),
        bounds=np.stack((effect - radius, effect + radius), axis=1).tolist(),
        interval=np.quantile(samples, [0.025, 0.975], axis=0).T.tolist(),
        family=np.quantile(samples, [0.05 / 6, 1 - 0.05 / 6], axis=0).T.tolist(),
    )


if __name__ == "__main__":
    assert __debug__
    order, *args = read_inputs(*map(Path, sys.argv[1:]))
    out = {key: contrast(*key.split(":"), *args) for key in order["contrasts"]}
    print(json.dumps(out, allow_nan=False))
