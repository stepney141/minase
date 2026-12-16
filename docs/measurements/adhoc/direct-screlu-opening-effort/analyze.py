"""Count response changes on paired openings with fixed budgets and common depths."""

import json
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import mean, stdev


def read(d, key, count):
    rows = {}
    for i, line in enumerate((d / (key + ".jsonl")).read_bytes().splitlines(), 1):
        n, moves, clock, steps, info = json.loads(line)
        assert i == n and len(steps) == 3
        assert 0 < steps[0] <= steps[1] <= steps[2] == len(info)
        assert all(entry[0] == j for j, entry in enumerate(info, 1))
        entries = [info[j - 1] for j in steps]
        same = clock[1] <= len(info)
        r = {
            "opening": moves,
            "clock": clock[0],
            "steps": steps,
            "info": info,
            "matches": same,
        }
        if same:
            depth, move, u, v, _ = info[clock[1] - 1]
            r["reproduced"] = [move, depth, u, v] == clock
        r["choices"] = [x[1] for x in entries]
        rows[n] = r
    assert len(rows) == count
    return rows


def paired(c, u):
    tab = Counter(zip(c, u, strict=True))
    changed = [int(x) - int(y) for x, y in zip(c, u, strict=True)]
    m = mean(changed)
    half = 1.96 * stdev(changed) / sqrt(len(changed))
    return {
        "count": len(c),
        "only_c": tab[(True, False)],
        "only_u": tab[(False, True)],
        "both": tab[(True, True)],
        "neither": tab[(False, False)],
        "change": m,
        "interval": [m - half, m + half],
    }


def compare(data, selected, key):
    changes = {label: [key(rows[i]) for i in selected] for label, rows in data.items()}
    return {
        "changed": {label: sum(v) for label, v in changes.items()},
        "cu": paired(changes["C"], changes["U"]),
    }


def analyze(d, base):
    policy = json.loads(Path(__file__).with_name("policy.json").read_bytes())
    study = json.loads((base / "direct-screlu-clock-and-nodes/study.json").read_bytes())
    assert policy["nodes"] == [20000, 80000, 200000]
    count = study["pairs"]
    data = {k: read(d, k, count) for k in policy["pairings"]}
    lo, hi = policy["depth"]
    positions = list(range(1, count + 1))
    for i in positions:
        assert len({tuple(r[i]["opening"]) for r in data.values()}) == 1
    common = [
        i for i in positions if all(len(r[i]["info"]) >= hi for r in data.values())
    ]
    moderate = [
        i
        for i in positions
        if all(
            (e := r[i]["info"][r[i]["steps"][0] - 1])[2] == "cp" and abs(e[3]) < 3000
            for r in data.values()
        )
    ]
    summary = {}
    for key, rows in data.items():
        depth = zip(*(r["steps"] for r in rows.values()), strict=True)
        values = list(rows.values())
        summary[key] = {
            "mean_depth": list(map(mean, depth)),
            "depth_cap": sum(len(p["info"]) == 256 for p in values),
            "same_depth_available": sum(p["matches"] for p in values),
            "same_depth_reproduced": sum(
                p["reproduced"] for p in values if p["matches"]
            ),
            "clock_differences": [
                sum(p["choices"][j] != p["clock"] for p in values) for j in range(3)
            ],
        }
    out = {"summary": summary}
    out["from_20_to_80"] = compare(
        data, positions, lambda p: p["choices"][0] != p["choices"][1]
    )
    out["from_20_to_200"] = compare(
        data, positions, lambda p: p["choices"][0] != p["choices"][2]
    )
    out["from_80_to_200"] = compare(
        data, positions, lambda p: p["choices"][1] != p["choices"][2]
    )
    out["at_common_depths"] = compare(
        data, common, lambda p: p["info"][lo - 1][1] != p["info"][hi - 1][1]
    )
    out["moderate"] = compare(
        data, moderate, lambda p: p["choices"][0] != p["choices"][2]
    )
    return out


if __name__ == "__main__":
    print(
        json.dumps(
            analyze(Path(sys.argv[1]), Path(sys.argv[2])), indent=2, allow_nan=False
        )
    )
