"""Conditional sensitivity of recorded SPSA updates to unfinished games."""

import json
import runpy
import sys
from collections import Counter
from itertools import product
from pathlib import Path

import numpy as np


def score(end, plus):
    match end["kind"]:
        case "adjudicated_win":
            return 1 if end["winner"] == plus else -1
        case "adjudicated_draw":
            return 0
        case "cutoff":
            return None
        case "forfeit":
            assert end["reason"] == "crash"
            return -1 if end["loser"] == plus else 1
        case _:
            raise ValueError(end)


def exceptional(folder, rows):
    totals = Counter()
    events = np.zeros((len(rows) + 1, 2), dtype=int)
    crashes = []
    for r in rows:
        if r["clean"]:
            continue
        k = r["k"]
        record = json.loads((folder / "iterations" / f"{k:020}.json").read_bytes())
        assert record["application"] == r["application"]
        fixed = missing = 0
        for pair, saved in zip(record["pairs"], r["scores"], strict=True):
            ends = pair["terminations"]
            scores = [score(t, side) for t, side in zip(ends, ("black", "white"), strict=True)]
            assert (0 if None in scores else sum(scores)) == saved
            if None in scores:
                assert not any(pair["failures"].values())
                totals["pairs"] += 1
                missing += scores.count(None)
                fixed += sum(s for s in scores if s is not None)
            for end, value in zip(ends, scores, strict=True):
                if end["kind"] == "forfeit":
                    assert value == 1 and saved == 2
                    crashes.append((k, pair["values"]["number"]))
        events[k] = fixed, missing
        totals["cutoffs"] += missing
        totals["completed_score_difference"] += fixed
    return totals, events, crashes


def replay(folder, hs):
    cfg, rows = hs["read"](folder)
    totals, events, crashes = exceptional(folder, rows)
    params = cfg["parameters"]
    assert len(params) == 103 and len(crashes) <= 2
    assert len({k for k, _ in crashes}) == len(crashes)
    variants = list(product((1, 0, -1), repeat=len(crashes)))
    by_k = np.zeros((len(rows) + 1, len(variants)), dtype=int)
    for i, (k, _) in enumerate(crashes):
        by_k[k] = [v[i] - 1 for v in variants]

    def values(field):
        return np.array([p[field] for p in params])

    start = values("start")
    low, high = values("min"), values("max")
    c_end, r_end = values("c_end"), values("r_end")
    n, offset = cfg["iterations"], cfg["a"]
    gamma, alpha = cfg["gamma"], cfg["alpha"]
    # Rows after the crash variants: draws at the ply cap, lower and upper endpoints.
    theta = np.tile(start, (len(variants) + 3, 1))
    for r in rows:
        k, d = r["k"], r["d"]
        c = c_end * n**gamma / k**gamma
        a = r_end * c_end**2 * (offset + n) ** alpha / (offset + k) ** alpha
        scale = (a / c) * r["flip"]
        fixed, missing = events[k]
        delta = by_k[k]
        theta[:-3] += scale * (d + delta[:, None])
        theta[-3] += scale * (d + fixed)
        theta[-2] += scale * (d + fixed - np.sign(scale) * missing)
        theta[-1] += scale * (d + fixed + np.sign(scale) * missing)
        np.clip(theta, low, high, out=theta)
        np.testing.assert_allclose(theta[0], r["theta"], rtol=0, atol=1e-10)
    rounded = hs["rounded"](theta)
    assert np.all(rounded[-2] <= rounded[-3]) and np.all(rounded[-3] <= rounded[-1])
    output = {}
    for i, p in enumerate(params):
        output[p["name"]] = {
            "start": int(start[i]),
            "recorded": int(rounded[0, i]),
            "crash": rounded[:-3, i].tolist(),
            "draw": int(rounded[-3, i]),
            "lower": int(rounded[-2, i]),
            "upper": int(rounded[-1, i]),
        }
    return {
        "totals": totals,
        "crashes": crashes,
        "crash_scores": variants,
        "coefficients": output,
    }


if __name__ == "__main__":
    assert __debug__
    ref, root = sys.argv[1:]
    hs = runpy.run_path(ref)
    print(json.dumps({k: replay(Path(root, k), hs) for k in hs["RUNS"]}, indent=2))
