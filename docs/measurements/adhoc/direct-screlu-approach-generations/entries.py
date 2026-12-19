"""Compare entrance to the royal area among positions with at least one such move."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def paired(group, events, tags):
    study = runpy.run_path(str(Path(__file__).with_name("study.py")))
    interval = study["interval"]
    n = np.bincount(group, minlength=20)
    assert len(n) == 20 and n.min() > 0
    w = np.vstack([np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)])
    denom = (w @ n)[:, None]
    result = {"positions": len(group), "cluster_range": [int(n.min()), int(n.max())]}
    for key, y in events.items():
        totals = np.stack([y[group == j].sum(axis=0) for j in range(20)])
        assert np.array_equal(totals.sum(axis=0), y.sum(axis=0))
        rates = w @ totals / denom
        equal = w @ (totals / n[:, None]) / 20
        assert np.allclose(rates[0], y.mean(axis=0))
        contrasts = {}
        for a, b in (
            ("corrected260", "gen3"),
            ("corrected", "gen3"),
            ("corrected260", "gen3260"),
            ("corrected260", "corrected"),
            ("gen3260", "gen3"),
            ("teacher3", "teacher2"),
            ("corrected", "base"),
            ("gen3", "teacher3"),
        ):
            j, k = tags.index(a), tags.index(b)
            v = y[:, j].astype(int) - y[:, k].astype(int)
            diff = rates[:, j] - rates[:, k]
            assert abs(diff[0] - v.mean()) < 1e-9
            contrasts[a + "-" + b] = dict(
                only=[int((v == x).sum()) for x in (1, -1)],
                difference=interval(diff),
                equal=interval(equal[:, j] - equal[:, k]),
            )
        result[key] = dict(
            counts=dict(zip(tags, y.sum(axis=0).tolist(), strict=True)), contrasts=contrasts
        )
    return result


def run(folder, options, app, legacy_path):
    legacy = runpy.run_path(str(legacy_path))
    script = runpy.run_path(str(app / "score.py"))
    probe = runpy.run_path(str(Path(__file__).with_name("search.py")))
    tags = [s[0] for s in probe["experiments"](script, legacy)]
    assert len(set(tags)) == len(tags) == 8
    rows, labels = script["read"]()
    indices = [i for i, _, _ in labels]
    groups = runpy.run_path(str(app / "fit.py"))["groups"](legacy, rows)[indices]
    lead = np.array([rows[i]["lead"] for i in indices])
    flags = ("enter", "quiet", "rook_bishop", "exit")
    with options.open() as f:
        data = [json.loads(x) for x in f]
    assert [s["index"] for s in data] == indices
    result = {
        "audited": sum(s["checks"] for s in data),
        "legal": sum(len(s["legal"]) for s in data),
    }
    available = np.array([bool(s["enter"]) for s in data])
    nonmate = np.ones(len(data), dtype=bool)
    events = {k: np.zeros((len(data), len(tags)), dtype=bool) for k in flags}
    for j, tag in enumerate(tags):
        with (folder / (tag + ".jsonl")).open() as f:
            for n, (d, line) in enumerate(zip(data, f, strict=True)):
                index, unit, value, _, _, move = json.loads(line)
                assert index == d["index"] and move in d["legal"] and unit in ("cp", "mate")
                if j == 0:
                    assert [index, unit, value] == labels[n]
                nonmate[n] &= unit == "cp"
                for flag in flags:
                    events[flag][n, j] = move in d[flag]
    assert not np.any((events["quiet"] | events["rook_bishop"]) & ~events["enter"])
    assert not np.any(events["enter"] & events["exit"])
    for name, test in legacy["BANDS"].items():
        subset = test(lead)
        stats = {
            "positions": int(subset.sum()),
            "opportunities": {
                k: sum(bool(s[k]) for s, a in zip(data, subset, strict=True) if a) for k in flags
            },
        }
        for kind, m in (("all", subset & available), ("cp", subset & available & nonmate)):
            stats[kind] = paired(groups[m], {k: v[m] for k, v in events.items()}, tags)
        result[name] = stats
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
