"""Compare the two saved widths on precisely the same positions."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def fit(rows, data, group, legacy, study):
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in rows
        ]
    )
    y = np.column_stack([d[k] for k in ("integer", "total") for d in data])
    interval = study["interval"]
    chosen = {"n": len(rows)}
    for label, a in [("full", x), ("omit", x[:, :-1])]:
        coef = study["fit"](a, y, group)
        assert (coef[:, 1] > 0).all()
        near = 1000 * coef[:, 2] / coef[:, 1]
        if label == "full":
            for i in range(4):
                expected = legacy["fit"](rows, y[:, i])["own_near_in_material"]
                assert abs(expected - near[0, i]) < 1e-6
        chosen[label] = {
            "near": [interval(v) for v in near.T],
            "integer": interval(near[:, 0] - near[:, 1]),
            "real": interval(near[:, 2] - near[:, 3]),
            "slopes": (coef[0, 1] / 1000).tolist(),
        }
    return chosen


def accuracy(data):
    err = abs(data["integer"] - data["total"])
    q = {"mean": float(err.mean()), "max": float(err.max())}
    for k, v in data.items():
        if k not in ("integer", "total"):
            q[k] = float(v.mean())
    return q


def statistic(moves, group, options, key, study):
    valid = np.array([bool(o[key]) for o in options])
    m = moves[valid]
    x = np.array([[mv in o[key] for mv in row] for row, o in zip(moves, options, strict=True)])[
        valid
    ]
    g = group[valid]
    n = np.bincount(g)
    assert len(n) == 20 and n.min() > 0
    counts = np.stack([x[g == j].sum(axis=0) for j in range(20)])
    draw = np.vstack([np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)])
    rates = draw @ counts / (draw @ n)[:, None]
    assert np.allclose(rates[0], x.mean(axis=0))
    matrix = np.zeros((2, 2), int)
    np.add.at(matrix, (x[:, 0].astype(int), x[:, 1].astype(int)), 1)
    diff = rates[:, 0] - rates[:, 1]
    assert np.isclose((matrix[1, 0] - matrix[0, 1]) / len(x), diff[0])
    return {
        "n": len(x),
        "counts": x.sum(axis=0).tolist(),
        "matrix": matrix.tolist(),
        "difference": study["interval"](diff),
        "disagree": int((m[:, 0] != m[:, 1]).sum()),
    }


def run(action, folder, gen, app, audit):
    study = runpy.run_path(str(gen / "study.py"))
    model = runpy.run_path(str(audit))
    rows, labels = runpy.run_path(str(app / "score.py"))["read"]()
    clusters = runpy.run_path(str(app / "fit.py"))["groups"](model, rows)
    lead = np.array([r["lead"] for r in rows])
    names = [128, 256]
    data = []
    for width in names:
        with np.load(folder / f"{width}.npz", allow_pickle=False) as raw:
            data.append({k: raw[k] for k in raw})
    output = {}
    if action == "evaluate":
        active = np.zeros(len(rows), bool)
        active[[i for i, k, _ in labels if k == "cp"]] = True
        assert active.sum() == 8359
        output["all"] = [accuracy(d) for d in data]
        for key, cond in model["BANDS"].items():
            mask = active & cond(lead)
            sample = [{k: v[mask] for k, v in d.items()} for d in data]
            output[key] = fit(
                [r for r, t in zip(rows, mask, strict=True) if t],
                sample,
                clusters[mask],
                model,
                study,
            )
            output[key]["quality"] = [accuracy(d) for d in sample]
    elif action == "moves":
        opts = [json.loads(x) for x in (gen / "options.jsonl").open()]
        assert [r["index"] for r in opts] == [i for i, _, _ in labels]
        items = [o for o in opts if lead[o["index"]] >= 3000]
        idx = [o["index"] for o in items]
        assert len(idx) == 4621
        group = clusters[idx]
        output["n"] = len(group)
        output["legal"] = sum(len(o["legal"]) for o in items)
        choices = []
        for d, w in zip(data, names, strict=True):
            result = [json.loads(x) for x in (folder / f"{w}-regular.jsonl").open()]
            checks = [json.loads(x) for x in (folder / f"{w}-checked.jsonl").open()]
            assert checks == result[::1000] and len(checks) == 5
            assert idx == [r["index"] for r in result]
            assert [r["value"] for r in result] == d["integer"][idx].tolist()
            assert all(
                r["best"] in o["legal"] and 0 <= r["nodes"] <= 20000
                for r, o in zip(result, items, strict=True)
            )
            output[str(w)] = {
                "zero": sum(r["depth"] == 0 for r in result),
                "depth": sum(r["depth"] for r in result) / len(result),
            }
            choices.append([r["best"] for r in result])
        moves = np.array(choices).T
        for k in ("enter", "quiet"):
            output[k] = statistic(moves, group, items, k, study)
    else:
        raise ValueError(action)
    print(json.dumps(output, allow_nan=False))


if __name__ == "__main__":
    run(sys.argv[1], *map(Path, sys.argv[2:]))
