"""Compare the observed head-to-head Elo with the contrast against a common opponent."""
import json
from pathlib import Path
import sys

import numpy as np


def read(path):
    return json.loads(path.read_text())


def scores(folder, count, openings):
    for i in range(1, count + 1):
        pair = read(folder / "pairs" / f"{i:020}.json")
        if (pair["pair_number"] != i or pair["opening"] != openings.setdefault(i, pair["opening"])
                or [g["candidate_color"] for g in pair["games"]] != ["black", "white"]):
            raise ValueError((folder, i))
        value = pair["category"]
        if value is not None and value not in range(5):
            raise ValueError((folder, i, value))
        yield value


def elo(x):
    if not ((x > 0) & (x < 1)).all():
        raise ValueError("infinite Elo")
    return 400 * np.log10(x / (1 - x))


def main(corrected, v260, direct):
    a, b, c = [read(path / "manifest.json") for path in (corrected, v260, direct)]
    if (a["seed"] != b["seed"] or a["seed"] == c["seed"] or a["mode"] != {"kind": "elo"}
            or {**a, "candidate": b["candidate"]} != b
            or {**a, "baseline": b["candidate"], "seed": c["seed"]} != c):
        raise ValueError("unmatched conditions")

    joint = np.zeros((5, 5), dtype=int)
    vs = np.zeros(5, dtype=int)
    openings = {}
    for x, y in zip(scores(corrected, 200, openings), scores(v260, 200, openings), strict=True):
        if x is not None and y is not None:
            joint[x, y] += 1
    for z in scores(direct, 600, {}):
        if z is not None:
            vs[z] += 1
    print("vs Gen3: corrected (rows), v2.6.0 (columns)", joint.sum(), joint, sep="\n")
    print("head to head:", vs.sum(), vs)

    rng = np.random.default_rng(6813004)

    def resample(counts):
        n = counts.sum()
        draws = rng.multinomial(n, counts.ravel() / n, size=10000)
        return np.vstack([counts.ravel(), draws]) / n

    points = np.arange(5) / 4
    dist = resample(joint).reshape(-1, 5, 5)
    implied = elo(dist.sum(axis=2) @ points) - elo(dist.sum(axis=1) @ points)
    observed = elo(resample(vs) @ points)
    for label, value in (("indirect", implied), ("direct", observed), ("residual", observed - implied)):
        print(label, value[0], np.percentile(value[1:], [2.5, 97.5]))


if __name__ == "__main__":
    main(*(Path(p) for p in sys.argv[1:]))
