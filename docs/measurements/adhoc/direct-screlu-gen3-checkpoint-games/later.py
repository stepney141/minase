"""Estimate the change in head-to-head score with both training seeds on the same openings."""

import json
import runpy
import sys
from pathlib import Path
from statistics import mean


def contrast(indices, terms, scores, summarize):
    assert len(terms) == 4 and len(indices) == len(set(indices))
    subset = {k: [row[i] for i in indices] for k, row in scores.items()}
    change = summarize(terms, subset, len(indices), 2)
    skip = set(change["excluded"])
    chosen = [i for j, i in enumerate(indices, 1) if j not in skip]
    rates = [
        mean(sum(scores[group["run"]][i]) / 4 for i in chosen) for _, group in terms
    ]
    assert abs(mean(rates[2:]) - mean(rates[:2]) - change["estimate"]) < 1e-15
    return {
        "used": len(chosen),
        "excluded_openings": [indices[j - 1] + 1 for j in sorted(skip)],
        "middle": rates[:2],
        "last": rates[2:],
        "change": change["estimate"],
        "interval": change["adjusted"],
        "bounds": change["bounds"],
    }


def main(base, starts):
    d = Path(__file__).parent
    plan = json.loads((d / "combined.json").read_bytes())
    source = runpy.run_path(str(d / "compare.py"))
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    terms = []
    for key, block, weight in [("middle", 4, -0.5), ("last", 8, 0.5)]:
        for j, group in enumerate(plan["assignments"][key], 1):
            assert group["inputs"] == [f"fast{j}b{block}", f"slow{j}b{block}"]
            terms.append((weight, group))
    plan["folders"] = {a["run"]: plan["folders"][a["run"]] for _, a in terms}
    assert len(plan["folders"]) == 4
    rows = source["collect"](plan, check, point)
    keep = runpy.run_path(str(d / "starts.py"))["select"](starts, plan)
    return {
        key: contrast(ix, terms, rows, source["summarize"])
        for key, ix in [("all", range(plan["openings"])), ("filtered", keep)]
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    print(json.dumps(main(*map(Path, sys.argv[1:])), allow_nan=False, indent=2))
