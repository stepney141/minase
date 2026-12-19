"""Compare two disjoint sets of entries in the starting-position matches."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist


def records(d, archive, plan, tag, result):
    folder = d if tag in plan["new_runs"] else archive
    raw = (folder / tag / "checked.json").read_bytes()
    if tag in plan["controls"]:
        assert sha256(raw).hexdigest() == plan["controls"][tag]
    stats = json.loads(raw)
    data = Path("data/matches", plan["folders"][tag], "pairs")
    scores = stats["scores"]
    assert len(scores) == 200
    lower, upper = [], []
    for i, score in enumerate(scores, 1):
        rec = json.loads((data / f"{i:020d}.json").read_bytes())
        assert rec["pair_number"] == i and len(rec["games"]) == 2
        a = [result(g) for g in rec["games"]]
        worst = sum(t for t in a if t is not None)
        lost = a.count(None)
        lower.append(worst / 2)
        upper.append((worst + lost) / 2)
        if lost:
            assert score is None
        else:
            assert score == worst / 2
    return {"scores": scores, "lower": lower, "upper": upper}


def main(d, archive, analysis):
    assert __debug__
    plan = json.loads((d / "combined.json").read_bytes())
    assert (
        sha256((archive / "combined.json").read_bytes()).hexdigest() == plan["archive"]
    )
    tool = runpy.run_path(str(analysis))
    compare = tool["compare"]
    runs = {k: records(d, archive, plan, k, tool["result"]) for k in plan["labels"]}
    terms = plan["terms"]
    groups = plan["groups"]
    z = NormalDist().inv_cdf(1 - 0.05 / 8)
    out = {}
    for opp, keys in groups.items():
        assert [plan["labels"][k] for k in keys] == [
            [w, opp] for w in ("u", "ue", "ce", "c")
        ]
        data = [runs[k] for k in keys]
        row = {
            name: compare(data, v, z if name in {"elephant", "rest"} else None)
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
