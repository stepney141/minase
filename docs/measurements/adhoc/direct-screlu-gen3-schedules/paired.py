"""Estimate paired changes in the value associated with proximity to the enemy royal."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(file):
    return json.loads(file.read_bytes())


def paired(folder, work, seeds):
    measure = runpy.run_path(str(Path(__file__).with_name("measure.py")))
    _, rows, _, group, bands = measure["inputs"](work)
    band = "lead>=3000"
    directory = folder / "positions"
    bases = {"G": read(directory / "G.json")[band]["G"]}
    choices = []
    comparison = {}
    for seed in seeds:
        selected = []
        for length in ("fast", "slow"):
            arm = length + str(seed)
            v = read(folder / "verified" / arm / "report.json")["selection"]
            chk = read(directory / (arm + ".json"))[band]
            for key in ("last", "patience", "best"):
                label = arm + "-" + str(v[key])
                if label not in chk:
                    return {"status": "incomplete"}
                if key != "best":
                    selected.append(label)
                comparison.setdefault(length + "." + key, []).append(label)
                bases[label] = chk[label]
        choices.append(selected)

    # Sum sufficient statistics for each opening before resampling the 20 openings.
    mask = bands[band]
    x = np.array(
        [
            [
                1,
                r["lead"] / 1000,
                r["own_near"],
                r["enemy_near"],
                r["plies_to_end"] / 100,
            ]
            for r in rows
        ]
    )[mask]
    scores = [np.loadtxt(directory / (k + ".txt"), usecols=(0, 1))[mask] for k in bases]
    reference = work / "docs/measurements/adhoc/direct-screlu-approach/score.py"
    same, targets = runpy.run_path(str(reference))["read"]()
    assert same == rows
    teacher = np.full(len(rows), np.nan)
    for j, kind, value in targets:
        if kind == "cp":
            teacher[j] = value
    assert np.isfinite(teacher).sum() == 8359
    y = np.column_stack([*scores, teacher[mask]])
    assert len(y) == 4366 and np.isfinite(y).all()
    mat = np.column_stack((x, y))
    terms = np.stack([x[group[mask] == g].T @ mat[group[mask] == g] for g in range(20)])
    rng = np.random.default_rng(1)
    weights = np.vstack((np.ones(20), rng.multinomial(20, [0.05] * 20, 10000)))
    normal = np.tensordot(weights, terms, axes=1)
    coef = np.linalg.solve(normal[:, :, :5], normal[:, :, 5:])
    assert coef[:, 1, :].min() > 0
    ratios = 1000 * coef[:, 2, :] / coef[:, 1, :]
    np.testing.assert_allclose(
        coef[0], np.linalg.lstsq(x, y, rcond=None)[0], rtol=0, atol=1e-7
    )
    series = {}
    for j, (name, old) in enumerate(bases.items()):
        z = ratios[:, 2 * j : 2 * j + 2]
        np.testing.assert_allclose(z[0], old["coefficient"][:2], rtol=0, atol=1e-7)
        for k, t in [
            ("integer_interval", z[:, 0]),
            ("vs_published", z[:, 0] - ratios[:, 0]),
            ("rounding", z[:, 0] - z[:, 1]),
        ]:
            np.testing.assert_allclose(
                measure["interval"](t), old[k], rtol=0, atol=1e-7
            )
        series[name] = z

    def differences(names):
        a, b, c, d = [series[k] for k in names]
        return {
            "decay": ((a - c) + (b - d)) / 2,
            "choice": ((a - b) + (c - d)) / 2,
            "interaction": (a - b) - (c - d),
            "total": a - d,
            "repeat": a - series["G"],
        }

    parts = [differences(s) for s in choices]
    output = {}
    for name in parts[0]:
        paired = np.mean([s[name] for s in parts], axis=0)
        output[name] = {
            "seeds": [s[name][0].tolist() for s in parts],
            "integer": measure["interval"](paired[:, 0]),
            "float": measure["interval"](paired[:, 1]),
        }

    def sensitivity(terms, width):
        solution = np.linalg.solve(terms[:, :width, :width], terms[:, :width, 5:])
        assert solution[:, 1, :].min() > 0
        np.testing.assert_allclose(
            solution[0],
            np.linalg.lstsq(x[:, :width], y, rcond=None)[0],
            rtol=0,
            atol=1e-7,
        )
        ratio = 1000 * solution[:, 2, :] / solution[:, 1, :]
        controls = ratio[:, -1]
        values = {name: ratio[:, 2 * j] for j, name in enumerate(bases)}
        ci = measure["interval"]
        rows = {}
        for key, names in comparison.items():
            pooled = np.mean([values[k] for k in names], axis=0)
            rows[key] = {
                "networks": names,
                "mean": ci(pooled),
                "vs_teacher": ci(pooled - controls),
                "seed2_minus_seed1": ci(values[names[1]] - values[names[0]])
                if len(names) == 2
                else None,
            }
        return {"teacher": ci(controls), "G": ci(values["G"]), "rows": rows}

    with_end = sensitivity(normal, 5)
    without_end = sensitivity(normal, 4)
    for u, t, g in [(with_end, 166.5, 50.3), (without_end, 275.6, 125.6)]:
        assert round(u["teacher"][0], 1) == t and round(u["G"][0], 1) == g
    return {
        "weights": choices,
        "effects": output,
        "full": with_end,
        "omit_end": without_end,
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    print(
        json.dumps(
            paired(Path(sys.argv[1]), Path(sys.argv[2]), [1, 2]),
            allow_nan=False,
            indent=2,
        )
    )
