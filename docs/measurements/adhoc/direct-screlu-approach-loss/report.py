"""Pair six trained models on the same positions, holding the search executable fixed."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np

TAGS = runpy.run_path(str(Path(__file__).with_name("profiles.py")))["TAGS"]
PAIRS = (("b", "a"), ("d", "c"), ("c", "a"), ("d", "b"), ("d", "a"), ("kl129", "gen3"))


def describe(values, interval):
    assert values.shape == (10001, len(TAGS))
    by = dict(zip(TAGS, values.T, strict=True))
    out = {key: interval(col) for key, col in by.items()}
    for j, k in PAIRS:
        out[j + "-" + k] = interval(by[j] - by[k])
    out["interaction"] = interval((by["d"] - by["c"]) - (by["b"] - by["a"]))
    return out


def regression(rows, groups, mask, values, study, legacy):
    subset = [row for row, keep in zip(rows, mask, strict=True) if keep]
    y = values[mask]
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in subset
        ]
    )
    stats = {"positions": len(subset)}
    for key, design in (("full", x), ("omit_end", x[:, :-1])):
        c = study["fit"](design, y, groups[mask])
        assert (c[:, 1, :] > 0).all()
        near = 1000 * c[:, 2, :] / c[:, 1, :]
        if key == "full":
            for j, col in enumerate(y.T):
                assert abs(near[0, j] - legacy["fit"](subset, col)["own_near_in_material"]) < 1e-6
        stats[key] = describe(near, study["interval"])
    return stats


def actions(group, opts, moves, study):
    available = np.array([bool(s["enter"]) for s in opts])
    g = group[available]
    n = np.bincount(g, minlength=20)
    assert n.min() > 0 and n.sum() == 4335
    w = np.vstack([np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)])
    out = {"positions": len(g)}
    for key in ("enter", "quiet", "exit"):
        flags = np.array(
            [[m in s[key] for m in chosen] for s, chosen in zip(opts, moves, strict=True)]
        )[available]
        totals = np.stack([flags[g == i].sum(axis=0) for i in range(20)])
        rates = w @ totals / (w @ n)[:, None]
        assert np.allclose(rates[0], flags.mean(axis=0))
        result = describe(rates, study["interval"])
        counts = totals.sum(axis=0).tolist()
        out[key] = dict(
            totals=dict(zip(TAGS, counts, strict=True)),
            rates=result,
            equal=describe(w @ (totals / n[:, None]) / 20, study["interval"]),
        )
    matched = moves[available]
    out["same"] = {
        a + "-" + b: int((matched[:, TAGS.index(a)] == matched[:, TAGS.index(b)]).sum())
        for a, b in PAIRS
    }
    return out


def run(step, dest, gen, app, legacy_path, replay, values):
    assert step in ("score", "search")
    study = runpy.run_path(str(gen / "study.py"))
    legacy = runpy.run_path(str(legacy_path))
    rows, labels = runpy.run_path(str(app / "score.py"))["read"]()
    selected = [(i, u) for i, u, _ in labels if rows[i]["lead"] >= 3000]
    pick = [i for i, _ in selected]
    keep = np.array([k == "cp" for _, k in selected])
    assert len(pick) == 4621 and keep.sum() == 4366
    groups = runpy.run_path(str(app / "fit.py"))["groups"](legacy, rows)[pick]
    rows = [rows[i] for i in pick]
    first = [json.loads((dest / (tag + ".json")).read_bytes())["evaluation"] for tag in TAGS[:-1]]
    gen3 = json.loads((values / "gen3.json").read_bytes())["evaluation"]
    x = np.column_stack([*first, np.array(gen3)[pick]])
    static = regression(rows, groups, keep, x, study, legacy)
    known = [48.71, 56.00, 55.62, 55.48, 68.97, 50.32]
    assert all(
        round(static["full"][k][0], 2) == expected for k, expected in zip(TAGS, known, strict=True)
    )
    stats = {"original": static}
    if step == "search":
        chosen = set(pick)
        with (replay / "options.jsonl").open() as f:
            opts = [s for s in map(json.loads, f) if s["index"] in chosen]
        assert [s["index"] for s in opts] == pick
        arms = []
        for tag in TAGS:
            folder = replay / "search" if tag == "gen3" else dest
            with (folder / (tag + ".jsonl")).open() as f:
                data = [r for r in map(json.loads, f) if r[0] in chosen]
            assert [r[0] for r in data] == pick
            for (_, kind, _, nodes, depth, move), s in zip(data, opts, strict=True):
                assert (
                    kind in ("cp", "mate")
                    and 1 <= nodes <= 20000
                    and depth > 0
                    and move in s["legal"]
                )
            arms.append(data)
        y = np.array([[v if u == "cp" else np.nan for _, u, v, *_ in data] for data in arms]).T
        subset = keep & np.isfinite(y).all(axis=1)
        stats["common"] = regression(rows, groups, subset, x, study, legacy)
        stats["searched"] = regression(rows, groups, subset, y, study, legacy)
        stats["mates"] = dict(zip(TAGS, np.isnan(y).sum(axis=0).tolist(), strict=True))
        stats["choices"] = actions(
            groups, opts, np.array([[s[-1] for s in data] for data in arms]).T, study
        )
    print(json.dumps(stats, allow_nan=False))


if __name__ == "__main__":
    run(sys.argv[1], *map(Path, sys.argv[2:]))
