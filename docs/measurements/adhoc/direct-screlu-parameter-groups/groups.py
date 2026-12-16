"""Measure the effect on depth of four sets of search coefficients at a fixed node limit."""
from itertools import islice, permutations
import json
from pathlib import Path
import runpy
from statistics import mean
import sys


GROUPS = ((0, 28), (28, 58), (58, 82), (82, 85))


def measure(exe, nets):
    previous = Path(__file__).resolve().parents[1] / "direct-screlu-search-activation" / "activation.py"
    api = runpy.run_path(str(previous))
    cases = [m[:i] for _, m, *_ in islice(api["audit"]["load"](api["run"]), 0, 12, 2)
             for i in (70, 200)]
    if len(cases) != 12:
        raise ValueError(len(cases))
    keys = api["search_keys"]
    settings = api["overrides"]
    groups = [{k: settings[k] for k in keys[a:b] if k in settings} for a, b in GROUPS]
    if [len(g) for g in groups] != [27, 30, 23, 3]:
        raise ValueError(groups)
    for net in nets:
        for mask in range(16):
            settings.clear()
            for g, values in enumerate(groups):
                if mask & (1 << g):
                    settings.update(values)
            rows = [api["search"](exe, net, case, True, "nodes 400000") for case in cases]
            print(json.dumps({"net": Path(net).stem, "mask": mask, "rows": rows}), flush=True)


def summarize():
    results = {}
    for row in map(json.loads, sys.stdin):
        masks = results.setdefault(row["net"], {})
        if row["mask"] in masks or len(row["rows"]) != 12:
            raise ValueError(row)
        masks[row["mask"]] = row["rows"]
    for net, masks in results.items():
        if sorted(masks) != list(range(16)):
            raise ValueError(net)
        def depth(mask):
            return mean(r["depth"] for r in masks[mask])

        contributions = [[] for _ in GROUPS]
        for order in permutations(range(4)):
            mask = 0
            for g in order:
                after = mask | (1 << g)
                contributions[g].append(depth(after) - depth(mask))
                mask = after
        if abs(sum(map(mean, contributions)) - depth(15) + depth(0)) > 1e-9:
            raise ValueError(net)
        print(net, depth(0), depth(15))
        for g, deltas in enumerate(contributions):
            changed = sum(a["best"] != b["best"] for a, b in zip(masks[0], masks[1 << g], strict=True))
            print(g, "alone", round(depth(1 << g) - depth(0), 4), "changed", changed,
                  "average/min/max", *(round(f(deltas), 4) for f in (mean, min, max)))


if __name__ == "__main__":
    if sys.argv[1:] == ["summarize"]:
        summarize()
    else:
        exe, *nets = sys.argv[1:]
        if len(nets) != 3:
            raise ValueError(nets)
        measure(exe, nets)
