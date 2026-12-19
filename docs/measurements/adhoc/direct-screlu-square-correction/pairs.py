"""Compute the effects of a common shift and of differences between squares."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist


def main(d, archive, analysis, elephant):
    assert __debug__
    plan = json.loads((d / "combined.json").read_bytes())
    assert sha256((archive / "combined.json").read_bytes()).hexdigest() == plan["archive"]
    tool = runpy.run_path(str(analysis))
    compare = tool["compare"]
    records = runpy.run_path(str(elephant / "pairs.py"))["records"]
    runs = {k: records(d, archive, plan, k, tool["result"]) for k in plan["labels"]}
    terms = plan["terms"]
    groups = plan["groups"]
    z = NormalDist().inv_cdf(1 - 0.05 / 8)
    out = {}
    for opp, keys in groups.items():
        assert [plan["labels"][k] for k in keys] == [[w, opp] for w in ("u", "avg", "pos", "c")]
        data = [runs[k] for k in keys]
        row = {
            name: compare(data, v, z if name in {"avg", "pos"} else None)
            for name, v in terms.items()
        }
        for i, k in enumerate(keys):
            row[k] = compare(data, [int(i == j) for j in range(4)], None)
        assert len({a["n"] for a in row.values()}) == 1
        out[opp] = row
    both = [runs[k] for k in groups["g"] + groups["j"]]
    out["g-j"] = {k: compare(both, v + [-x for x in v], None) for k, v in terms.items()}
    print(json.dumps(out, allow_nan=False, indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
