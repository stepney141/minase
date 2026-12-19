"""Score the four matched continuations and compare changes within each opening."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def zone(value):
    if isinstance(value, str):
        assert value in {"early", "prince", "missing"}
        return value
    assert 1 <= value <= 12
    if value == 1:
        return "home"
    if value <= 4:
        return "near"
    return "advanced"


def main(d, ec, early, lead, study, previous):
    assert __debug__
    plan, _, _, rows, tasks = runpy.run_path(str(d / "play.py"))["inputs"](
        d, ec, early, lead, study, previous
    )
    data = [json.loads(s) for s in (d / "positions.jsonl").read_bytes().splitlines()]
    for r, task in zip(data, tasks, strict=True):
        assert all(r[k] == task[k] for k in ("key", "cluster", "side"))
    sample = runpy.run_path(str(ec / "summary.py"))["sampler"](rows, data)
    contrast = runpy.run_path(str(ec.parent / "handoff/summary.py"))["contrast"]
    prior = json.loads((ec / "result.json").read_bytes())["rates"]["through"]
    labels = plan["continuation"]["labels"]
    scores, cap, rates, counts, mark = {}, {}, {}, {}, {}
    for label in labels:
        records = [item[label] for item in data]
        values = scores[label] = np.array([r["score"] for r in records])
        limit = cap[label] = np.array([r["cutoff"] for r in records], dtype=int)
        w, l, n = int(sum(values == 1)), int(sum(values == 0)), int(limit.sum())
        rates[label] = {
            "outcomes": [w, l, 343 - w - l - n, n],
            "mean": float(values.mean()),
            "moves": sum(r["turns"] for r in records),
            "zero": sum(len(r["zero"]) for r in records),
        }
        if label in {"u", "c"}:
            assert rates[label] == prior[label]
        counts[label] = []
        for role in (0, 1):
            zones = [zone(r["position"][role]) for r in records]
            counter = Counter(zones)
            counts[label].append(
                [
                    counter[k]
                    for k in ("home", "near", "advanced", "missing", "prince", "early")
                ]
            )
            if role == 0:
                mark[label] = np.array([z == "advanced" for z in zones], dtype=int)
    effects = {}
    placement = {}
    known = {k: np.zeros(343) for k in labels}
    for name, weights in plan["terms"].items():
        terms = dict(zip(labels, weights, strict=True))
        effects[name] = contrast(sample, scores, cap, terms, name in {"e_u", "e_c"})
        placement[name] = contrast(sample, mark, known, terms, False)
    print(
        json.dumps(
            {
                "rates": rates,
                "ranks": counts,
                "contrasts": effects,
                "advanced": placement,
            },
            allow_nan=False,
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
