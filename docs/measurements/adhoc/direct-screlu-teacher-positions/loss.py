"""Pair the validation games across all models and both score representations."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np

check = runpy.run_path(str(Path(__file__).with_name("check.py")))
KEYS = check["KEYS"]
PAIRS = [
    ("e2", "x"),
    ("y", "e2"),
    ("y2", "e22"),
    ("x", "xl"),
    ("y", "x"),
    ("e22", "e2"),
    ("y2", "y"),
    ("g", "y"),
]


def resample(data):
    count = len(data)
    assert count > 1
    rng = np.random.default_rng(1)
    yield data.sum(axis=0, keepdims=True)
    for _ in range(125):
        sample = rng.integers(0, count, size=(16, count))
        weights = np.array([np.bincount(draw, minlength=count) for draw in sample], float)
        yield weights @ data


def summarize(d):
    assert np.isfinite(d).all()
    return np.r_[d[:1], np.percentile(d[1:], [2.5, 97.5])].tolist()


def reduce(r):
    groups = np.unique(r["game"], return_index=True)[1]
    losses = check["losses"](r).reshape(len(r), -1)
    columns = np.column_stack([np.ones(len(r)), losses])
    bins = np.searchsorted([1500, 3000], np.abs(r["teacher"]), side="right")
    return np.hstack(
        [np.add.reduceat(columns * (bins[:, None] == i), groups, axis=0) for i in range(3)]
    )


def main(folder, gen):
    verified = check["read"](folder / f"checked-{gen}.json")
    data = np.vstack(
        [reduce(check["rows"](folder / str(gen), i)) for i in range(verified["files"])]
    )
    assert len(data) == verified["games"]
    draws = np.vstack(list(resample(data))).reshape(2001, 3, -1)
    draws = np.concatenate([draws.sum(axis=1, keepdims=True), draws], axis=1)
    assert draws[0, 0, 0] == verified["positions"] and np.min(draws[:, :, 0]) > 0
    stats = (1e6 * draws[:, :, 1:] / draws[:, :, :1]).reshape(2001, 4, len(KEYS), 2)
    result = []
    for i, band in enumerate(["all", "small", "medium", "large"]):
        v = stats[:, i]
        contrasts = {}
        for l, r in PAIRS:
            delta = v[:, KEYS.index(l)] - v[:, KEYS.index(r)]
            contrasts[l + "-" + r] = [summarize(z) for z in delta.T]
        quant = {k: summarize(v[:, j, 1] - v[:, j, 0]) for j, k in enumerate(KEYS)}
        result.append(
            dict(
                band=band,
                positions=int(draws[0, i, 0]),
                mse=dict(zip(KEYS, v[0].tolist(), strict=True)),
                contrasts=contrasts,
                quant=quant,
            )
        )
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]), int(sys.argv[2]))
