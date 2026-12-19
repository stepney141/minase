"""Compare the two budgets, pairing on the original position."""

import json
import sys
from pathlib import Path

import numpy as np


def ordinary(rows, levels):
    summaries = {}
    for limit in levels:
        group = [r["budgets"][str(limit)] for r in rows]
        values = [g["delta"] for g in group if g["delta"] is not None]
        for g in group:
            a, b = (g["answers"][t] for t in ("open", "closed"))
            if g["delta"] is not None:
                assert a["unit"] == b["unit"] == "cp"
                assert g["delta"] == -a["score"] + b["score"]
            else:
                assert "mate" in (a["unit"], b["unit"])
        summaries[str(limit)] = dict(
            opened=sum(bool(g["opens"]) for g in group),
            played=sum(r["actual"] == g["root"]["move"] for r, g in zip(rows, group, strict=True)),
            either=sum(
                g["root"]["move"] in r["actions"].values() for r, g in zip(rows, group, strict=True)
            ),
            cp=len(values),
            positive=sum(x > 0 for x in values),
            negative=sum(x < 0 for x in values),
            quartiles=np.percentile(values, [25, 50, 75]).tolist() if values else [],
        )
    return dict(n=len(rows), actual=sum(bool(r["actual_open"]) for r in rows), limits=summaries)


def contrast(short, long):
    n = len(short) // 2
    assert n * 2 == len(short) == len(long)
    for i, (x, y) in enumerate(zip(short, long, strict=True)):
        assert all(x[k] == y[k] for k in ("key", "group", "label", "opened"))
        assert x["label"] == ("open", "closed")[i % 2]
        assert x["key"] == short[i ^ 1]["key"]
    weights = np.random.default_rng(1).integers(n, size=(10000, n))

    def report(v):
        return [float(v.mean()), *np.percentile(v[weights].mean(axis=1), [2.5, 97.5]).tolist()]

    scores = np.array([[r["score"] for r in m] for m in (short, long)]).reshape(2, n, 2)
    delta = scores[:, :, 0] - scores[:, :, 1]
    return dict(
        n=n,
        contrasts=[report(v) for v in delta],
        shift=report(delta[1] - delta[0]),
        mean=report(delta.mean(axis=0)),
        same_score=[int(np.sum(scores[0, :, i] == scores[1, :, i])) for i in (0, 1)],
    )


def run(first, second):
    sample = json.loads((second / "selected.json").read_bytes())["records"]
    levels = json.loads((second / "retest.json").read_bytes())["ordinary_nodes"]
    entries = []
    for i, row in enumerate(sample):
        obj = json.loads((second / "ordinary" / f"{i:04d}.json").read_bytes())
        assert obj["key"] == row["key"] and obj["group"] == row["group"]
        assert obj["actions"] == {k: o["move"] for k, o in row["options"].items()}
        assert list(map(int, obj["budgets"])) == levels
        entries.append(obj)
    assert len(entries) == len(list((second / "ordinary").glob("*.json")))
    items = [json.loads((f / "items.json").read_bytes()) for f in (first, second)]
    reports = [json.loads((f / "report.json").read_bytes()) for f in (first, second)]
    output = {}
    for group in ("primary", "secondary"):
        rows = [r for r in entries if r["group"] == group]
        games = [[x for x in t if x["group"] == group] for t in items]
        assert [r["key"] for r in rows] == [g["key"] for g in games[0][::2]]
        both = contrast(*games)
        for i, result in enumerate(reports):
            score = result[group]["contrasts"]["score"]
            assert np.allclose(
                both["contrasts"][i], [score["diff"], *score["interval"]], rtol=0, atol=1e-12
            )
        output[group] = dict(analysis=ordinary(rows, levels), result=both)
    with (second / "contrast.json").open("x") as dest:
        json.dump(output, dest, allow_nan=False, indent=2)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
