"""Check the move-pair counts and estimate paired contrasts by resampling openings."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np

PAIRS = ("g-g2", "g2-t", "g-y", "e2-x", "y-e2", "y2-e22", "x-xl")


def run(app, legacy, gen, source):
    statistics = runpy.run_path(str(gen / "study.py"))
    cases, labels = runpy.run_path(str(app / "score.py"))["read"]()
    group = runpy.run_path(str(app / "fit.py"))["groups"](runpy.run_path(str(legacy)), cases)
    valid = {i for i, kind, _ in labels if kind == "cp"}
    positions = [i for i, c in enumerate(cases) if i in valid and c["lead"] >= 3000]
    assert len(positions) == 4366
    summary = json.loads((source / "results.json").read_bytes())
    with (source / "values.jsonl").open() as f:
        keys = json.loads(next(f))["keys"]
        scores, moves, chosen = [], [], []
        for idx, line in enumerate(f):
            i, base, children = json.loads(line)
            assert i == idx
            scores.append([v for model in base for v in model[:2]])
            if children and all(children):
                left, right = children
                moves.append([[r[0] - l[0], r[1] - l[1]] for l, r in zip(left, right, strict=True)])
                chosen.append(i)
    assert len(scores) == len(group) == 12127 and len(chosen) == summary["counts"]["distinct"]
    design = [
        [1, c["lead"] / 1000, c["own_near"], c["enemy_near"], c["plies_to_end"] / 100]
        for c in cases
    ]
    fit = statistics["fit"](
        np.array(design)[positions], np.array(scores)[positions], group[positions]
    )
    assert (fit[:, 1, :] > 0).all()
    near = (1000 * fit[:, 2, :] / fit[:, 1, :]).reshape(len(fit), len(keys), 2)
    diffs = np.array(moves)
    reversed_order = diffs[:, :, 0] * diffs[:, :, 1] < 0
    counts = np.bincount(group[chosen])
    assert len(counts) == 20 and counts.min() > 0
    weights = np.vstack(
        [np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)]
    )
    assert len(weights) == len(near)
    freq = np.column_stack([np.bincount(group[chosen], weights=r) for r in reversed_order.T])
    rates = (weights @ freq) / (weights @ counts)[:, None]
    for i, k in enumerate(keys):
        assert np.allclose(near[0, i, :], summary["regression"]["ahead"]["near"][k])
        assert freq[:, i].sum() == summary["rounding"][k]["reversed"]
    interval = statistics["interval"]
    result = {}
    for pair in PAIRS:
        a, b = map(keys.index, pair.split("-"))
        assert (diffs[:, a, 1] * diffs[:, b, 1] < 0).sum() == summary["models"][pair]["integer"][
            "reversed"
        ]
        result[pair] = dict(
            reversal_rate_delta=interval(100 * (rates[:, a] - rates[:, b])),
            near_delta=interval(near[:, a, 1] - near[:, b, 1]),
            near_delta_before=interval(near[:, a, 0] - near[:, b, 0]),
        )
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
