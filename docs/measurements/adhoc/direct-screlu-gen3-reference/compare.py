"""Compare checkpoint choices against C on the same starts as the published model."""

import json
import math
import runpy
import sys
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def compare(plan, spec, scores, summarize):
    n = plan["openings"]
    assert n == 200 and set(scores) == set(plan["labels"])
    assert all(len(v) == n and all(len(r) == 2 for r in v) for v in scores.values())
    grid = plan["assignments"]
    assert list(spec["arms"]) == ["a", "d", "f", "s", "g"]
    assert grid["g"][0] == grid["g"][1]
    for letter in spec["arms"]:
        for part in grid[letter]:
            if "run" in part:
                assert part["inputs"] == plan["labels"][part["run"]]
                assert part["inputs"][1] == "c"
    # Retain even the games with coefficient zero to enforce one common sample.
    runs = sorted({w["run"] for key in spec["arms"] for w in grid[key] if "run" in w})
    common = [i for i in range(n) if all(None not in scores[r][i] for r in runs)]
    assert len(common) > 1
    missing = [i + 1 for i in range(n) if i not in common]
    cells = {}
    for key in spec["arms"]:
        pair = grid[key]
        rates = [
            None
            if "run" not in p
            else sum(sum(scores[p["run"]][i]) for i in common) / (4 * len(common))
            for p in pair
        ]
        cells[key] = rates + [sum(rates) / 2 if None not in rates else None]
    effects = {}
    assert len(spec["effects"]) == 7
    for name, weights in spec["effects"].items():
        assert sum(weights) == 0
        terms = [(0, {"run": r}) for r in runs]
        for key, weight in zip(spec["arms"], weights, strict=True):
            if weight:
                terms.extend((weight / 2, part) for part in grid[key])
        result = summarize(terms, scores, n, 7)
        if result["status"] != "loss":
            mean = sum(
                w * cells[k][2] for k, w in zip(spec["arms"], weights, strict=True) if w
            )
            assert result["excluded"] == missing and math.isclose(
                result["estimate"], mean, abs_tol=1e-14
            )
        effects[name] = result
    return {"excluded": missing, "cells": cells, "effects": effects}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    source, first, later = map(Path, sys.argv[1:])
    root = Path(__file__).parent
    core = runpy.run_path(str(first / "compare.py"))
    join = runpy.run_path(str(later / "compare.py"))["joined"]
    previous = join(read(first / "combined.json"), read(later / "combined.json"))
    plan = join(previous, read(root / "combined.json"))
    check = runpy.run_path(
        str(source / "direct-screlu-integrated-vs-v360-nodes20000" / "depths.py")
    )["check"]
    point = runpy.run_path(
        str(source / "direct-screlu-combined-vs-v350-stc" / "fixed.py")
    )["point"]
    scores = core["collect"](plan, check, point)
    spec = read(root / "reference.json")
    print(
        json.dumps(
            compare(plan, spec, scores, core["summarize"]), allow_nan=False, indent=2
        )
    )
