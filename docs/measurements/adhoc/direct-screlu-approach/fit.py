"""Compare static scores on the same turns as the teacher-like search."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def groups(legacy, rows):
    starts = {}
    indices = []
    for version, (opening, moves, color, _, _) in legacy["hachu_games"]():
        group = starts.setdefault(tuple(opening), len(starts))
        for n in range(len(opening), len(moves)):
            if (n % 2 == 0) != (color == "black"):
                continue
            row = rows[len(indices)]
            assert (
                row["moves"] == moves[:n]
                and row["version"] == version
                and row["plies_to_end"] == len(moves) - n
            )
            indices.append(group)
    assert len(rows) == len(indices) and len(starts) == 20
    return np.asarray(indices)


def band_fit(legacy, rows, group, columns, mask, omit_end):
    idx = np.flatnonzero(mask)
    picked = [rows[i] for i in idx]
    x = np.array(
        [
            [1, p["lead"] / 1000, p["own_near"], p["enemy_near"], p["plies_to_end"] / 100]
            for p in picked
        ],
        float,
    )
    if omit_end:
        x = x[:, :-1]
    y = np.column_stack(list(columns.values()))[idx]
    groups = group[idx]
    assert len(set(groups)) == 20
    rng = np.random.default_rng(1)
    size = 10000
    weights = rng.multinomial(20, [1 / 20] * 20, size)
    w = np.vstack([np.ones(20), weights])

    def cross(a, b):
        by = np.array([a[groups == i].T @ b[groups == i] for i in range(20)])
        return np.einsum("ng,gij->nij", w, by)

    coef = np.linalg.solve(cross(x, x), cross(x, y))
    assert np.allclose(coef[0], np.linalg.lstsq(x, y, rcond=None)[0], atol=1e-8)

    def describe(v):
        assert np.isfinite(v).all()
        return [float(v[0]), *np.quantile(v[1:], [0.025, 0.975]).tolist()]

    ratios = {}
    estimates = {}
    for i, name in enumerate(columns):
        beta = coef[:, 1, i] / 1000
        own = coef[:, 2, i]
        if name in ("correction", "linear", "nonlinear"):
            estimates[name] = dict(material=describe(beta), own_raw=describe(own))
            continue
        assert np.all(beta > 0)
        r = own / beta
        if not omit_end:
            assert abs(r[0] - legacy["fit"](picked, y[:, i])["own_near_in_material"]) < 1e-6
        ratios[name] = r
        estimates[name] = dict(material=describe(beta), own_raw=describe(own), own=describe(r))
    contrasts = {
        a + "-" + b: describe(ratios[a] - ratios[b])
        for a, b in (
            ("corrected", "gen3"),
            ("corrected", "v260"),
            ("corrected", "base"),
            ("corrected", "teacher"),
            ("base", "gen3"),
            ("teacher", "gen3"),
        )
    }
    assert np.allclose(
        coef[:, :, list(columns).index("corrected")] - coef[:, :, list(columns).index("base")],
        coef[:, :, list(columns).index("correction")],
    )
    return dict(
        n=len(picked),
        per_opening=sorted(Counter(map(int, groups)).values()),
        estimates=estimates,
        differences=contrasts,
    )


def main(target, legacy_path):
    legacy = runpy.run_path(str(legacy_path))
    old = json.loads((legacy_path.parent / "regression.json").read_bytes())
    script = runpy.run_path(str(Path(__file__).with_name("score.py")))
    rows, labels = script["read"]()
    groups_idx = groups(legacy, rows)
    lead = np.array([r["lead"] for r in rows])
    teacher = np.full(len(rows), np.nan)
    for i, kind, value in labels:
        assert kind in ("cp", "mate")
        if kind == "cp":
            teacher[i] = value
    assert np.isfinite(teacher).sum() == 8359
    columns = {"teacher": teacher}
    data = {}
    for name, _, _ in script["cases"]:
        data[name] = json.loads((target / (name + ".json")).read_bytes())
        columns[name] = np.array(data[name]["evaluation"], float)
    assert data["base"]["nonlinear"] == data["corrected"]["nonlinear"]
    columns.update(
        correction=columns["corrected"] - columns["base"],
        linear=np.array(data["base"]["linear"]),
        nonlinear=np.array(data["base"]["nonlinear"]),
    )
    answers = {}
    for label, test in legacy["BANDS"].items():
        mask = test(lead) & np.isfinite(teacher)
        ref = old["searched"][label]
        main = band_fit(legacy, rows, groups_idx, columns, mask, False)
        assert ref["positions"] == main["n"]
        for name, baseline in (
            ("teacher", "generation_2_search"),
            ("v260", "v2.6.0"),
            ("gen3", "generation 3"),
        ):
            assert (
                abs(main["estimates"][name]["own"][0] - ref[baseline]["own_near_in_material"])
                < 1e-6
            )
        answers[label] = dict(
            full=main, omit_end=band_fit(legacy, rows, groups_idx, columns, mask, True)
        )
    print(json.dumps(answers, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
