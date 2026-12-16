"""Count active contrasts in the original sample. Evaluate the published coefficients as-is."""

import json
import sys
from pathlib import Path

import numpy as np

ROW = np.dtype(
    [
        ("base", "<i2"),
        ("ply", "u1"),
        ("q", "u1"),
        ("z", "u1"),
        ("side", "u1"),
        ("length", "u1"),
        ("file", "u1"),
        ("x", "i1", 273),
    ]
)
FIRST = 19 * 7


def read_inputs(folder, summary):
    header, *files = [json.loads(s) for s in (folder / "inputs.jsonl").read_bytes().splitlines()]
    assert header == summary["base"]["checksum"]
    assert len(files) == len(summary["data"]) == 30
    for left, right in zip(files, summary["data"], strict=True):
        assert Path(left["path"]).name == Path(right["path"]).name
        assert {**left, "path": right["path"]} == right
    assert summary["seed"] == 20261103 and summary["selected_tau"] == 80
    assert summary["kinds"][19] == "Kirin"
    theta = np.concatenate(
        [
            np.array(summary[key], dtype=np.float64).ravel()
            for key in ("rank_coefficients", "file_coefficients")
        ]
    )
    assert len(theta) == 273
    return theta


def mean_error(x):
    assert len(x) > 1
    m = float(np.mean(x))
    se = float(np.std(x, ddof=1) / np.sqrt(len(x)))
    return dict(n=len(x), mean=m, se=se, interval=[m - 1.96 * se, m + 1.96 * se])


def change_error(values, base):
    assert len(values) == len(base)
    g = values - values.mean()
    return dict(
        game=float(g.std(ddof=1) * np.sqrt(len(g))),
        file=float(np.linalg.norm(np.bincount(base, weights=g)) * np.sqrt(30 / 29)),
    )


def measure(folder, summary, theta, key):
    rows = np.memmap(folder / "samples" / key, mode="r", dtype=ROW)
    start = np.flatnonzero(rows["length"])
    lengths = rows["length"][start].astype(int)
    assert len(rows) == summary["positions"][key] and len(start) == summary["games"][key]
    assert (lengths <= 5).all() and np.array_equal(start + lengths, np.r_[start[1:], len(rows)])
    assert (np.abs(rows["base"]) < 3000).all() and (rows["q"] <= 90).all()
    files = rows["file"][start].astype(int)
    assert np.array_equal(np.unique(files), np.arange(30))
    assert np.array_equal(np.repeat(files, lengths), rows["file"])
    assert (np.diff(files) >= 0).all()
    assert (rows["ply"] >= 60).all() and (rows["ply"] < 160).all()
    # A feature is active only when the two players have different counts.
    ranks = rows["x"][:, FIRST : FIRST + 4].astype(int)
    assert np.max(np.abs(ranks)) <= 1
    flags = np.column_stack((ranks != 0, ranks[:, 0] * ranks[:, 1] == -1))
    active = np.logical_or.reduceat(flags, start, axis=0)
    fp = np.bincount(files, weights=active[:, 0]).astype(int)
    k = summary["calibration"]
    logit = np.asarray(k["cp_per_logit"])[(rows["ply"] - 60) // 20]
    scales = rows["q"] / (90.0 * logit)
    z = rows["z"] / 2.0
    side = np.array([k["side_intercept"][c] for c in ("black", "white")])
    offsets = rows["base"] / logit + side[rows["side"]]
    p = theta[FIRST] - theta[FIRST + 1]
    # Game weights sum to one even if fewer than 5 positions were selected.
    weights = np.repeat(1.0 / lengths, lengths)
    losses = np.empty(len(rows))
    delta = np.empty(len(rows))
    precision = summary["selected_tau"] ** -2
    h = np.eye(len(theta)) * precision
    score = precision * theta
    residual = np.empty(len(rows))
    for low in range(0, len(rows), 8192):
        s = slice(low, low + 8192)
        x = rows["x"][s].astype(float) * scales[s, None]
        a = x @ theta + offsets[s]
        b = a - x[:, FIRST] * p
        losses[s] = np.logaddexp(0, a) - z[s] * a
        delta[s] = np.logaddexp(0, b) - z[s] * b - losses[s]
        if key == "training":
            prob = 1 / (1 + np.exp(-a))
            h += x.T @ (x * (weights[s] * prob * (1 - prob))[:, None])
            residual[s] = weights[s] * (prob - z[s])
            score += x.T @ residual[s]
    loss = np.add.reduceat(losses * weights, start).mean()
    change = np.add.reduceat(delta * weights, start)
    assert np.all(change[~active[:, 0]] == 0)
    r = dict(
        positions=len(rows),
        games=len(start),
        positions_active=flags.sum(0).tolist(),
        games_active=active.sum(0).tolist(),
        first_games_by_file=fp.tolist(),
        games_by_file=np.bincount(files).tolist(),
        positions_by_file=np.bincount(rows["file"]).tolist(),
        mean_loss=float(loss),
        alternative=mean_error(change),
        affected=mean_error(change[active[:, 0]]),
    )
    if key == "training":
        r["score_max"] = float(np.max(np.abs(score)))
        v = np.zeros(len(theta))
        v[FIRST : FIRST + 2] = [1, -1]
        inv = np.linalg.solve(h, v)
        influence = np.empty(len(rows))
        for low in range(0, len(rows), 8192):
            s = slice(low, low + 8192)
            influence[s] = (rows["x"][s].astype(float) @ inv) * scales[s] * residual[s]
        values = np.add.reduceat(influence, start)
        assert np.isclose(values.sum(), inv @ (score - precision * theta))
        r["contrast"] = dict(
            value=p, curvature=float(np.sqrt(v @ inv)), **change_error(values, files)
        )
    elif key == "tau_selection":
        stored = [u["loss"] for u in summary["tau_losses"] if u["tau"] == 80]
        assert len(stored) == 1 and abs(stored[0] - loss) < 1e-11
    return r


def study(folder, summary_path):
    summary = json.loads(summary_path.read_bytes())
    theta = read_inputs(folder, summary)
    results = {
        k: measure(folder, summary, theta, k) for k in ("training", "tau_selection", "decision")
    }
    for key in ("games", "positions"):
        x = np.sum([r[key + "_by_file"] for r in results.values()], axis=0)
        assert x.tolist() == [r["selected_" + key] for r in summary["data"]]
    return results


if __name__ == "__main__":
    print(json.dumps(study(*map(Path, sys.argv[1:])), allow_nan=False))
