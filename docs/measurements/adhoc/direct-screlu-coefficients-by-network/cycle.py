"""Recount both interaction contrasts on the intersection of all four samples."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(root, name):
    return json.loads((root / name).read_bytes())


def endpoints(root):
    m = read(root, "manifest.json")
    return [(m[k]["identity"]["sha256"], m[k]["network_sha256"]) for k in ("candidate", "baseline")]


def cycle(names, n):
    assert len(names) == len(set(names)) == 4
    roots = [Path("data/matches", s) for s in names]
    (a, b), (c, d), (aa, cc), (bb, dd) = map(endpoints, roots)
    assert len({a, b, c, d}) == 4 and (a, b, c, d) == (aa, bb, cc, dd)
    assert a[0] == c[0] and b[0] == d[0] and a[1] == b[1] and c[1] == d[1]
    paired = runpy.run_path(str(Path(__file__).with_name("paired.py")))
    for i in (1, 2, 3):
        paired["compare"](names[0], names[i], n)
    keep = []
    omitted = []
    for k in range(1, n + 1):
        s = [read(root, f"pairs/{k:020d}.json")["category"] for root in roots]
        if None in s:
            omitted.append(k)
        else:
            keep.append(s)
    m = len(keep)
    assert m > 1
    scores = np.array(keep, dtype=float) / 4
    indexes = np.random.default_rng(1).integers(m, size=(10000, m))
    values = scores.mean(axis=0)
    reps = scores[indexes].mean(axis=1)
    coeff = np.array([[1, -1, 0, 0], [0, 0, 1, -1], [1, -1, -1, 1]])
    estimates = coeff @ paired["elo"](values)
    draws = paired["elo"](reps) @ coeff.T
    return dict(
        matches=names,
        common=m,
        omitted=omitted,
        rates=values.tolist(),
        elo=paired["elo"](values).tolist(),
        contrasts=estimates.tolist(),
        intervals=np.percentile(draws, [2.5, 97.5], axis=0).T.tolist(),
    )


if __name__ == "__main__":
    print(json.dumps(cycle(sys.argv[1:], 200), indent=2, allow_nan=False))
