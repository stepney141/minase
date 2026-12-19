"""Compare the same learning schedules on matching validation games."""

import hashlib
import json
import math
import sys
from pathlib import Path

import numpy as np


def compare(rows, report, plan):
    labels = list(report["networks"])
    assert rows.shape == (report["counts"]["sample"], 5 + 2 * len(labels))
    assert np.isfinite(rows).all()
    start = np.r_[0, np.flatnonzero(np.any(np.diff(rows[:, 1:3], axis=0), axis=1)) + 1]
    n, m = len(rows), len(start)
    assert m == len(np.unique(rows[:, 1:3], axis=0)) == report["sample_games"] > 1
    sizes = np.diff(np.r_[start, n])

    def interval(delta):
        mean = float(delta.mean())
        totals = np.add.reduceat(delta, start) - sizes * mean
        radius = 1.96 * math.sqrt(m / (m - 1) * (totals @ totals)) / n
        return [mean, mean - radius, mean + radius]

    scale = plan["scale"]
    target = rows[:, 4]

    def probability(values):
        return (np.tanh(values / (2 * scale)) + 1) / 2

    teacher = probability(target)
    losses, errors = {}, {}
    for j, name in enumerate(labels):
        prediction = rows[:, 5 + 2 * j : 7 + 2 * j]
        loss = (probability(prediction) - teacher[:, None]) ** 2
        np.testing.assert_allclose(
            loss.mean(axis=0), report["networks"][name]["loss"], rtol=0, atol=1e-14
        )
        losses[name] = loss
        errors[name] = np.abs(prediction[:, 1] - target)

    contrasts = {}
    for key, pairs in plan["comparisons"].items():
        assert len(pairs) == 2
        delta = np.mean([losses[a] - losses[b] for a, b in pairs], axis=0)
        contrasts[key] = {
            "float": interval(delta[:, 0]),
            "integer": interval(delta[:, 1]),
            "change": interval(delta[:, 1] - delta[:, 0]),
        }

    pairs = plan["comparisons"]["last"]
    gap = np.mean([losses[a][:, 1] - losses[b][:, 1] for a, b in pairs], axis=0)
    mae_gap = np.mean([errors[a] - errors[b] for a, b in pairs], axis=0)
    bands = np.digitize(np.abs(target), [scale, 3 * scale])
    assert np.bincount(bands).tolist() == report["band_sizes"]
    contributions = [
        {"loss": interval(gap * (bands == i)), "mae": interval(mae_gap * (bands == i))}
        for i in range(3)
    ]
    return {"contrasts": contrasts, "bands": contributions, "mae": interval(mae_gap)}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    folder = Path(__file__).parent
    policy = json.loads((folder / "paired-policy.json").read_bytes())
    data = json.loads((folder / "loss.json").read_bytes())
    scores = Path(sys.argv[1])
    with scores.open("rb") as f:
        assert hashlib.file_digest(f, "sha256").hexdigest() == data["sha256"][1]
        f.seek(0)
        result = compare(np.loadtxt(f), data, policy)
    print(json.dumps(result, indent=2, allow_nan=False))
