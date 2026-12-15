"""Fit material-scaled proximity associations and paired differences."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def differences(x):
    d0, d2, s1, s2 = x.T
    return {
        "s1-d0b": s1 - d0,
        "s2-d2": s2 - d2,
        "d2-d0b": d2 - d0,
        "s2-s1": s2 - s1,
        "interaction": (s2 - d2) - (s1 - d0),
    }


def stats(rows, data, group, legacy, study, names):
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in rows
        ]
    )
    results = {"n": len(rows)}
    kinds = ["integer", "total", "early", "late"]
    y = np.column_stack([d[k] for k in kinds for d in data])
    for label, a in [("all", x), ("omit", x[:, :-1])]:
        coef = study["fit"](a, y, group)
        assert (coef[0, 1] > 0).all() and (coef[:, 1, :8] > 0).all()
        assert (coef[:, 1] != 0).all()
        proximity = 1000 * coef[:, 2] / coef[:, 1]
        if label == "all":
            for i in range(y.shape[1]):
                point = legacy["fit"](rows, y[:, i])["own_near_in_material"]
                assert abs(point - proximity[0, i]) < 1e-6
        by = dict(zip(kinds, np.split(proximity, len(kinds), axis=1), strict=True))
        by["quantization"] = by["integer"] - by["total"]
        for endpoint in ("early", "late"):
            by[endpoint + "_delta"] = by[endpoint] - by["total"]
        results[label] = {
            k: {name: study["interval"](v) for name, v in zip(names, b.T, strict=True)}
            for k, b in by.items()
        }
        results[label]["contrasts"] = {
            key: study["interval"](val) for key, val in differences(by["integer"]).items()
        }
        results[label]["slopes"] = (coef[0, 1, :4] / 1000).tolist()
        results[label]["nonpositive"] = {
            k: counts.tolist()
            for k, counts in zip(
                kinds, np.split((coef[1:, 1] <= 0).sum(axis=0), len(kinds)), strict=True
            )
        }
    return results


def quality(v):
    error = abs(v["integer"] - v["total"])
    q = {"mae": float(error.mean()), "maximum": float(error.max())}
    for name in ("input", "quantized_upper", "hidden_lower", "hidden_upper"):
        if name in v:
            q[name] = float(v[name].mean())
    return q


def run(folder, app, analysis, source):
    legacy = runpy.run_path(str(analysis))
    study = runpy.run_path(str(source / "study.py"))
    names = runpy.run_path(str(Path(__file__).with_name("evaluate.py")))["NAMES"]
    rows, labels = runpy.run_path(str(app / "score.py"))["read"]()
    group = runpy.run_path(str(app / "fit.py"))["groups"](legacy, rows)
    data = []
    for name in names:
        with np.load(folder / (name + ".npz"), allow_pickle=False) as raw:
            data.append({k: raw[k] for k in raw})
    assert np.array_equal(
        np.column_stack([x["integer"] for x in data]), np.loadtxt(folder / "integers.txt")
    )
    report = {"all": {"n": len(rows), "quality": dict(zip(names, map(quality, data), strict=True))}}
    lead = np.array([p["lead"] for p in rows])
    active = np.zeros(len(rows), bool)
    active[[i for i, k, _ in labels if k == "cp"]] = True
    assert active.sum() == 8359
    for key, test in legacy["BANDS"].items():
        mask = test(lead) & active
        selected = [{k: v[mask] for k, v in data[i].items()} for i in range(4)]
        values = stats(
            [r for r, m in zip(rows, mask, strict=True) if m],
            selected,
            group[mask],
            legacy,
            study,
            names,
        )
        values["quality"] = dict(zip(names, map(quality, selected), strict=True))
        report[key] = values
    print(json.dumps(report, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
