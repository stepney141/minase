"""Pick two move classes at the same search depth and disjoint opening pairs."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def run(folder, module):
    root = runpy.run_path(str(folder / "roots.py"))
    api = runpy.run_path(str(module))
    cfg = root["config"](folder)
    design = cfg[0]
    order = root["cases"](folder)
    pilot = [design["source"][1], 147]
    assert len(order) == 501 and order[0]["key"][:2] == pilot
    results = {}
    reason = Counter()
    metrics = Counter()
    for i, case in enumerate(order):
        key = case["key"]
        x = json.loads((folder / "scores" / f"{i:04d}.json").read_bytes())
        assert key == x["key"]
        if i % 100 == 0:
            with root["player"](api, cfg, True) as p:
                assert root["analyze"](api, p, design, case) == x
            metrics["checked"] += 1
        if key[:2] == pilot:
            reason["pilot"] += 1
            continue
        metrics["any_opener"] += int(x["options"] > 0)
        top = x["top"]
        if any(t["opens"] for t in top):
            metrics["ranked_opener"] += 1
        options = {}
        for idx, t in enumerate(top, 1):
            label = "open" if t["opens"] else "closed"
            options.setdefault(label, dict(rank=idx, **t))
        if "open" not in options:
            reason["no_ranked_opener"] += 1
        elif "closed" not in options:
            reason["no_ranked_closed"] += 1
        elif {o["unit"] for o in options.values()} != {"cp"}:
            reason["mate"] += 1
        elif abs(options["closed"]["score"] - options["open"]["score"]) > design["window_cp"]:
            reason["outside_window"] += 1
        else:
            group = "secondary" if top[0]["opens"] else "primary"
            reason[group] += 1
            results[i] = dict(position=i, key=key, group=group, options=options)
    used = set()
    records = []
    for group, cap in (("primary", 128), ("secondary", 64)):
        sample = 0
        for r in results.values():
            if r["group"] != group:
                continue
            cluster = tuple(r["key"][:2])
            if cluster in used or sample == cap:
                continue
            records.append(r)
            used.add(cluster)
            sample += 1
        metrics[group] = sample
    assert sum(reason.values()) == len(order)
    assert len(records) == len(used)
    report = dict(n=len(order), counts=reason, other=metrics)
    print(json.dumps(report), flush=True)
    with (folder / "selected.json").open("x") as f:
        json.dump(dict(**report, records=records), f, indent=2)


if __name__ == "__main__":
    run(Path(sys.argv[1]), sys.argv[2])
