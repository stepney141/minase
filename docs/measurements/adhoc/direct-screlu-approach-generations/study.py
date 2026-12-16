"""Track proximity to the opponent's royals using the same openings and turn selection."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def interval(series):
    return [float(series[0]), *np.quantile(series[1:], [0.025, 0.975]).tolist()]


def fit(x, y, group):
    rng = np.random.default_rng(1)
    w = np.vstack([np.ones(20), rng.multinomial(20, [1 / 20] * 20, 10000)])

    def sums(b):
        parts = []
        for j in range(20):
            m = group == j
            assert m.any()
            parts.append(x[m].T @ b[m])
        return np.einsum("ng,gij->nij", w, np.stack(parts))

    c = np.linalg.solve(sums(x), sums(y))
    assert np.allclose(c[0], np.linalg.lstsq(x, y, rcond=None)[0])
    return c


def analyze(legacy, rows, values, group):
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in rows
        ]
    )
    results = {"positions": len(rows)}
    for name, design in (("full", x), ("omit_end", x[:, :-1])):
        c = fit(design, values, group)
        assert (c[:, 1, :5] > 0).all()
        ratio = 1000 * c[:, 2, :5] / c[:, 1, :5]
        linear = 1000 * c[:, 2, 5:] / c[:, 1, :4]
        if name == "full":
            for j in range(5):
                point = legacy["fit"](rows, values[:, j])["own_near_in_material"]
                assert abs(point - ratio[0, j]) < 1e-6
        results[name] = {
            "near": [interval(r) for r in ratio.T],
            "linear": linear[0].tolist(),
            "change": [interval(r) for r in np.diff(ratio, axis=1).T],
            "search_minus_previous": interval(ratio[:, 4] - ratio[:, 2]),
            "slopes": (c[0, 1, :5] / 1000).tolist(),
        }
    return results


def run(source, app, legacy):
    model = runpy.run_path(str(legacy))
    rows, labels = runpy.run_path(str(app / "score.py"))["read"]()
    group = runpy.run_path(str(app / "fit.py"))["groups"](model, rows)
    lead = np.array([p["lead"] for p in rows])
    search = np.full(len(rows), np.nan)
    for i, kind, v in labels:
        assert kind in ("cp", "mate")
        if kind == "cp":
            search[i] = v
    assert np.isfinite(search).sum() == 8359
    records = [json.loads((source / f"gen{i}.json").read_bytes()) for i in range(4)]
    data = np.column_stack(
        [
            *[r["evaluation"] for r in records],
            search,
            *[np.array(r["psqt"]) / r["fv-scale"] for r in records],
        ]
    )
    out = {}
    for name, test in model["BANDS"].items():
        m = test(lead) & np.isfinite(search)
        out[name] = analyze(
            model, [r for r, k in zip(rows, m, strict=True) if k], data[m], group[m]
        )
    print(json.dumps(out, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
