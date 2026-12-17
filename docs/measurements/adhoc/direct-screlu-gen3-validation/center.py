"""Check how much a fixed offset accounts for integer conversion error."""

import hashlib
import json
import sys
from pathlib import Path

import numpy as np


def center(rows, report, scale):
    labels = report["networks"]
    assert rows.shape == (report["counts"]["sample"], 5 + 2 * len(labels))
    assert np.isfinite(rows).all()
    files = rows[:, 1].astype(int)
    assert np.array_equal(files, rows[:, 1])
    assert np.array_equal(np.unique(files), np.arange(report["counts"]["books"]))
    group = files % 2
    counts = np.bincount(group)
    assert len(counts) == 2 and counts.min() > 0
    assert np.array_equal(rows[:, 6::2], rows[:, 6::2].astype(int))

    def probability(x):
        return 1 / (1 + np.exp(-x / scale))

    teacher = probability(rows[:, 4])
    results = {}
    for j, name in enumerate(labels):
        real, integer = rows[:, 5 + 2 * j : 7 + 2 * j].T
        gap = integer - real
        shifts = np.rint(np.bincount(group, weights=gap) / counts).astype(int)
        adjusted = integer - shifts[1 - group]
        scores = np.array([real, integer, adjusted])
        loss = np.mean((probability(scores) - teacher) ** 2, axis=1)
        np.testing.assert_allclose(loss[:2], labels[name]["loss"], rtol=0, atol=1e-14)
        results[name] = {
            "shifts": shifts.tolist(),
            "adjusted_loss": float(loss[2]),
            "adjusted_mae": float(np.mean(abs(adjusted - real))),
        }
    return {"counts": counts.tolist(), "networks": results}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    folder = Path(__file__).parent
    data = json.loads((folder / "loss.json").read_bytes())
    policy = json.loads((folder / "paired-policy.json").read_bytes())
    with Path(sys.argv[1]).open("rb") as f:
        assert hashlib.file_digest(f, "sha256").hexdigest() == data["sha256"][1]
        f.seek(0)
        result = center(np.loadtxt(f), data, policy["scale"])
    print(json.dumps(result, indent=2, allow_nan=False))
