"""Apply the existing 1,500-point opening test to both training seeds together."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def select(path, plan):
    raw = path.read_bytes()
    assert sha256(raw).hexdigest() == "54aa3f85ac130c3ad0f8c0edcf109756fc6ac26640033cebaccf835d242a5730"
    starts = json.loads(raw)[str(plan["seed"])]
    directory = Path("data/matches", plan["folders"]["gzlast1"], "pairs")
    kept = []
    for i in range(1, plan["openings"] + 1):
        record = starts[str(i)]
        pair = json.loads((directory / f"{i:020}.json").read_bytes())
        assert pair["opening"] == record["prefix"]
        if not any(record["categories"]):
            kept.append(i - 1)
    assert len(starts) == 200 and len(kept) == 170
    return kept


def compare(plan, rows, indices, summarize):
    cases = plan["assignments"]
    scores = {k: [row[i] for i in indices] for k, row in rows.items()}
    extra = ("middle", "fastc", "slowc", "gap")
    result = {}
    for key, parts in cases.items():
        assert len(parts) == 2
        terms = [(0.5, r) for r in parts]
        result[key] = summarize(terms, scores, len(indices), 4 if key in extra else 8)
    gap = [(0.5, r) for r in cases["fastc"]] + [(-0.5, r) for r in cases["slowc"]]
    result["gap"] = summarize(gap, scores, len(indices), 4)
    return result


if __name__ == "__main__":
    assert __debug__
    directory = Path(__file__).parent
    base, path = map(Path, sys.argv[1:])
    plan = json.loads((directory / "combined.json").read_bytes())
    source = runpy.run_path(str(directory / "compare.py"))
    check = runpy.run_path(str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py"))["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))["point"]
    keep = select(path, plan)
    scores = source["collect"](plan, check, point)
    result = compare(plan, scores, keep, source["summarize"])
    print(json.dumps(result, allow_nan=False, indent=2))
