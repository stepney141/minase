"""Pair colors within each opening, then compare the placement and correction."""

import json
import sys
from pathlib import Path

import numpy as np


def values(r):
    first, second = r["amount"]
    a, b, c, d = [r["scores"][key] for key in ("none", "two", "other", "all")]
    pair = ((b - a) + (d - c)) / 2
    other = ((c - a) + (d - b)) / 2
    assert pair + other == d - a and abs((b - a) - (d - c)) <= 2
    return [
        sum(first[1:3]),
        sum(second[1:3]),
        first[0],
        second[0],
        a,
        d,
        pair,
        other,
        d - a,
        first[3] + first[4],
        second[3] + second[4],
    ]


def read(path):
    result = {}
    with path.open() as f:
        for line in f:
            r = json.loads(line)
            key = r["pair"], r["game"], r["ply"]
            assert key not in result
            result[key] = values(r)
    return result


def compare(roots):
    reference = None
    inputs = []
    for key, p in roots.items():
        inputs.append(read(p))
        raw = Path("data/matches", key)
        openings = []
        for i in range(1, 201):
            data = json.loads((raw / "pairs" / f"{i:020}.json").read_bytes())
            openings.append((data["pair_seed"], data["opening"]))
        if reference is None:
            reference = openings
        if reference != openings:
            raise ValueError("different openings")
    for ply in (80, 156):
        common = [
            n
            for n in range(1, 201)
            if all((n, j, ply) in records for j in (1, 2) for records in inputs)
        ]
        assert len(common) > 1
        paired = np.array([[[r[n, j, ply] for j in (1, 2)] for r in inputs] for n in common]).mean(
            axis=2
        )
        # One resampling of pairs is shared across all conditions and outcomes.
        rng = np.random.default_rng(1)
        indexes = rng.integers(len(common), size=(1000, len(common)))
        boot = paired[indexes].mean(axis=1)
        for j, name in enumerate(roots):
            delta = boot[:, j] - boot[:, 0]
            avg = paired[:, j].mean(axis=0)
            print(
                json.dumps(
                    dict(
                        name=name,
                        ply=ply,
                        pairs=len(common),
                        avg=avg.tolist(),
                        interval=np.percentile(boot[:, j], [2.5, 97.5], axis=0).T.tolist(),
                        difference=(avg - paired[:, 0].mean(axis=0)).tolist(),
                        delta_ci=np.percentile(delta, [2.5, 97.5], axis=0).T.tolist(),
                    ),
                    allow_nan=False,
                )
            )


if __name__ == "__main__":
    files = list(map(Path, sys.argv[1:]))
    assert files and len(files) == len(set(p.stem for p in files))
    compare({p.stem: p for p in files})
