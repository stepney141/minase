"""Separate a change in the mean over legal moves from a change in their order."""

import json
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def summary(counts, exact, engine):
    """Rows must be grouped by position. Larger values are better for the mover."""
    start = counts.cumsum() - counts
    gap = engine - exact

    def expand_mean(x):
        return np.repeat(np.add.reduceat(x, start) / counts, counts)

    def rms(x):
        return float(np.sqrt(np.mean(x**2)))

    def spread(x):
        return rms(x - expand_mean(x))

    shift = expand_mean(gap)
    assert abs(rms(gap) ** 2 - rms(shift) ** 2 - spread(gap) ** 2) < 1e-8
    best = np.maximum.reduceat(exact, start)
    tied = engine == np.repeat(np.maximum.reduceat(engine, start), counts)
    top = np.maximum.reduceat(np.where(tied, exact, -np.inf), start)
    loss = best - top
    assert np.isfinite(loss).all() and min(loss) >= 0
    return {
        "positions": len(counts),
        "moves": len(gap),
        "signed": [float(x.mean()) for x in (exact, engine, gap)],
        "mean_absolute": [float(abs(x).mean()) for x in (exact, engine, gap)],
        "within_rms": [spread(x) for x in (exact, engine, gap)],
        "error_rms": rms(gap),
        "shift_rms": rms(shift),
        "disjoint_maxima": int((loss > 0).sum()),
        "best_loss": float(loss.mean()),
        "maximum_loss": float(loss.max()),
    }


def inspect(raw, report, weights, key_hash):
    assert report["net"]["checksum"] == weights
    assert report["evaluation_perspective"] == "side_to_move_before_move"
    assert report["standard_deviation_ddof"] == 0
    rows = report["by_position"]
    assert len(rows) == 967 and [r["index"] for r in rows] == list(range(967))
    counts = np.array([r["matched_count"] for r in rows])
    assert counts.min() > 0 and counts.sum() == 85757
    h = sha256()
    for r in raw.read_bytes().splitlines():
        h.update(r.rsplit(b"\t", 4)[0] + b"\n")
    keys = h.hexdigest()
    assert keys == key_hash
    pos, simple, a, u, b, v = np.loadtxt(raw, usecols=[0, 2, 3, 4, 5, 6], unpack=True)
    assert (pos == np.repeat(np.arange(len(rows)), counts)).all()
    assert np.isin(simple, [0, 1]).all()
    start = counts.cumsum() - counts
    for x in (a, u):
        assert (x == np.repeat(x[start], counts)).all()
    assert (a == np.trunc(a)).all() and (b == np.trunc(b)).all()
    exact, engine = -v - u, -b - a
    assert np.isfinite(exact).all() and np.isfinite(engine).all()
    assert np.allclose(engine - exact, -(b - v) - (a - u), rtol=0, atol=1e-9)
    for r, x in zip(rows, np.split(engine, start[1:]), strict=True):
        got = [len(x), x.mean(), x.std(), abs(x).mean(), abs(x).max()]
        names = ["count", "mean_cp", "std_cp", "mean_absolute_cp", "max_absolute_cp"]
        assert np.allclose(got, [r["candidate"][k] for k in names], rtol=0, atol=1e-8)
    take = simple == 1
    subset = np.add.reduceat(take, start)
    return {
        "network": weights,
        "raw": digest(raw),
        "before_error": float(np.mean(a - u)),
        "after_error": float(np.mean(b - v)),
        "all": summary(counts, exact, engine),
        "noncapturing_nonpromotion": summary(
            subset[subset > 0], exact[take], engine[take]
        ),
    }


def main(folder, raw, runs):
    contrasts = read(folder / "contrasts.json")
    ref = contrasts["fixed"]["g"]
    key_hash = "67317f95c1ceee095d57d0bdec74841fa5f7473acdf670e93d2c6cab8bcc15c6"
    notes = {
        "weights": "one per legal move; maxima and losses use one per position",
        "columns": ["before quantization", "after quantization", "after minus before"],
        "keys_sha256": key_hash,
    }
    networks = {"G": (Path("G"), ref)}
    for arm in runs:
        for j, ck in read(folder / "diagnostics" / arm / "checks.json").items():
            if ck["eligible"]:
                networks[f"{arm}-{j}"] = (Path(arm) / j, ck["sha"])
    results = {}
    for name, (tag, net) in networks.items():
        report = read(folder / "diagnostics" / tag / "moves.json")
        results[name] = inspect(raw / (name + ".tsv"), report, net, key_hash)
    return {"definition": notes, "results": results}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    root, rows = map(Path, sys.argv[1:])
    print(
        json.dumps(
            main(root, rows, read(root / "policy.json")["runs"]),
            indent=2,
            allow_nan=False,
        )
    )
