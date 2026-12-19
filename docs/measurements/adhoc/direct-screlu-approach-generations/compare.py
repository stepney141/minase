"""Compare static evaluation and the last complete iteration on a common set of positions."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def contrast(rows, group, static, explored, tags, reference, legacy):
    study = runpy.run_path(str(Path(__file__).with_name("study.py")))
    interval = study["interval"]
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in rows
        ]
    )
    out = {}
    for name, design in (("full", x), ("omit_end", x[:, :-1])):
        scores = np.column_stack([static, explored])
        c = study["fit"](design, scores, group)
        assert (c[:, 1, :] > 0).all()
        prox = 1000 * c[:, 2, :] / c[:, 1, :]
        if name == "full":
            for j, col in enumerate(scores.T):
                assert abs(prox[0, j] - legacy["fit"](rows, col)["own_near_in_material"]) < 1e-6
        first, last = np.hsplit(prox, 2)
        results = {}
        for j, tag in enumerate(tags):
            results[tag] = {
                "static": interval(first[:, j]),
                "searched": interval(last[:, j]),
                "gain": interval(last[:, j] - first[:, j]),
                "vs_ref": interval(last[:, j] - last[:, tags.index(reference)]),
            }
        results["paired"] = {
            k + "-" + j: interval(last[:, tags.index(k)] - last[:, tags.index(j)])
            for k, j in (
                ("gen3", "teacher3"),
                ("gen3260", "gen3"),
                ("corrected", "base"),
                ("corrected260", "corrected"),
                ("corrected260", "gen3260"),
                ("corrected", "gen3"),
            )
        }
        out[name] = results
    return out


def run(folder, source, values, app, legacy_path):
    legacy = runpy.run_path(str(legacy_path))
    script = runpy.run_path(str(app / "score.py"))
    engine = runpy.run_path(str(Path(__file__).with_name("search.py")))
    rows, labels = script["read"]()
    tags = [e[0] for e in engine["experiments"](script, legacy)]
    assert len(set(tags)) == len(tags) == 8 and tags[0] == "teacher2"
    group = runpy.run_path(str(app / "fit.py"))["groups"](legacy, rows)
    idx = [i for i, _, _ in labels]
    lead = np.array([rows[i]["lead"] for i in idx])
    records = []
    for tag in tags:
        data = [json.loads(s) for s in (folder / (tag + ".jsonl")).read_bytes().splitlines()]
        assert [r[0] for r in data] == idx
        assert all(
            u in ("cp", "mate") and 1 <= n <= 20000 and d > 0 and move
            for _, u, v, n, d, move in data
        )
        records.append(data)
    assert [r[:3] for r in records[0]] == labels
    y = np.array([[v if t == "cp" else np.nan for _, t, v, *_ in a] for a in records]).T
    pv = np.array([[r[-1] for r in a] for a in records]).T
    pairs = {"teacher2": source / "gen2.json", "teacher3": source / "gen3.json"}
    for n in ("base", "gen3", "corrected", "v260"):
        pairs[n] = values / (n + ".json")
    pairs.update(gen3260=pairs["gen3"], corrected260=pairs["corrected"])
    fixed = np.array([json.loads(pairs[tag].read_bytes())["evaluation"] for tag in tags]).T[idx]
    assert np.array_equal(fixed[:, 1], fixed[:, tags.index("gen3")])
    out = {}
    for label, test in legacy["BANDS"].items():
        keep = test(lead)
        both = keep & np.isfinite(y).all(axis=1)
        cohort = [rows[j] for j, b in zip(idx, both, strict=True) if b]
        result = contrast(cohort, group[idx][both], fixed[both], y[both], tags, "teacher2", legacy)
        result["positions"] = [int(keep.sum()), int(both.sum())]
        result["mated"] = {
            tag: dict(
                Counter(
                    (1 if t[2] > 0 else -1)
                    for t, m in zip(a, keep, strict=True)
                    if m and t[1] == "mate"
                )
            )
            for tag, a in zip(tags, records, strict=True)
        }
        result["moves"] = {
            tag: int(np.sum(pv[both, j] == pv[both, 0])) for j, tag in enumerate(tags)
        }
        out[label] = result
    assert sum(s["positions"][0] for s in out.values()) == 8624
    print(json.dumps(out, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
