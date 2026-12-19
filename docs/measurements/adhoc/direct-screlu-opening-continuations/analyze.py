"""Compare the win scores after the two forced moves on the same opening."""

import json
import runpy
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import mean, stdev

HERE = Path(__file__).resolve().parent


def interval(values):
    m = mean(values)
    err = 1.96 * stdev(values) / sqrt(len(values))
    return {"n": len(values), "mean": m, "ci": [m - err, m + err]}


def outcome(path, tag, n, opening, branch, mv, limit):
    g = json.loads(path.read_bytes())
    assert g["n"] == n and g["tag"] == tag and g["branch"] == branch
    assert opening == g["opening"] and g["moves"][0] == mv
    end = len(opening) + len(g["moves"])
    assert end <= limit
    interruptions = 0
    if "depth_zero" in g:
        assert g["depth_zero"] and all(
            len(opening) + 1 < k <= end for k in g["depth_zero"]
        )
        interruptions = len(g["depth_zero"])
    side = ("black", "white")[len(opening) % 2]
    status = g["status"]
    if status == "ongoing":
        assert end == limit
        score = None
    elif status.startswith("draw "):
        score = 0.5
    else:
        assert status.startswith(("win white ", "win black "))
        score = int(status.split()[1] == side)
    return score, len(g["moves"]) - 1, interruptions


def results(dest, tag, cases, limit):
    arms = []
    for branch, ix in (("short", 2), ("long", 3)):
        assert len(list(dest.glob(f"{tag}-*-{branch}.json"))) == len(cases)
        results = {}
        stats = Counter()
        for case in cases:
            n, opening = case[:2]
            p = dest / f"{tag}-{n:03d}-{branch}.json"
            result, turns, zero = outcome(p, tag, n, opening, branch, case[ix], limit)
            results[n] = result
            stats["turns"] += turns
            stats["no_info"] += zero
        counts = Counter(results.values())
        arms.append(
            (
                results,
                {
                    "wdl": [counts[v] for v in (1, 0.5, 0)],
                    "cutoffs": sorted(k for k, v in results.items() if v is None),
                    **stats,
                },
            )
        )
    return arms


def compare(coef, cutoff):
    short, long = coef[0]
    sample = set(short)
    assert all(set(m) == sample for pair in coef for m in pair)
    selected = []
    lo, hi = 0, 0
    separate = [[], []]
    for n in sample:
        entries = [(-1, short[n]), (1, long[n])]
        if len(coef) == 2:
            a, b = coef[1]
            entries.extend([(1, a[n]), (-1, b[n])])
        x = sum(w * v for w, v in entries if v is not None)
        lo += x + sum(w for w, v in entries if v is None and w < 0)
        hi += x + sum(w for w, v in entries if v is None and w > 0)
        if all(v is not None for w, v in entries):
            selected.append(x)
            separate[0].append(short[n])
            separate[1].append(long[n])
    total = selected + [0] * (cutoff - len(sample))
    out = {
        "all": interval(total),
        "conditional": interval(selected),
        "bounds": [lo / cutoff, hi / cutoff],
        "missing": cutoff - len(total),
        "better": sum(v > 0 for v in selected),
        "worse": sum(v < 0 for v in selected),
    }
    if len(coef) == 1:
        out["conditional"]["rates"] = list(map(mean, separate))
    return out


def main(source, dest, limit):
    design = json.loads((HERE / "design.json").read_bytes())
    get = runpy.run_path(str(HERE / "play.py"))["data"]
    labels = design["order"]
    assert 1 <= limit <= len(labels)
    raw = {}
    out = {}
    for tag in labels[:limit]:
        cases = get(source, design, tag[0])
        arms = results(dest, tag, cases, design["limit"])
        raw[tag] = [moves for moves, stats in arms]
        out[tag] = {
            "results": [stats for moves, stats in arms],
            **compare([raw[tag]], 200),
        }
    for name, changed in (("CCG", "CGG"), ("GGC", "GCC")):
        if changed in raw:
            out[name + "-" + changed] = compare([raw[name], raw[changed]], 200)
    return out


if __name__ == "__main__":
    print(
        json.dumps(
            main(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3])),
            allow_nan=False,
            indent=2,
        )
    )
