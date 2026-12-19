"""Estimate both paired score contrasts with the same 200 openings."""

import json
import math
import runpy
from pathlib import Path
from statistics import NormalDist, mean, stdev

HERE = Path(__file__).resolve().parent


def bounds(points):
    assert len(points) == 2 and all(p in (0, 1, 2, None) for p in points)
    lo = sum(v for v in points if v is not None) / 4
    return lo, lo + points.count(None) / 2


def compare(a, b):
    rows = [(l - y, h - x) for (l, h), (x, y) in zip(a, b, strict=True)]
    assert len(rows) == 200 and all(-1 <= l <= h <= 1 for l, h in rows)
    left, right = zip(*rows, strict=True)
    z = NormalDist().inv_cdf(1 - 0.05 / 4)
    band = [
        mean(left) - z * stdev(left) / math.sqrt(len(rows)),
        mean(right) + z * stdev(right) / math.sqrt(len(rows)),
    ]
    valid = [l for l, h in rows if l == h]
    value = mean(valid)
    half = 1.96 * stdev(valid) / math.sqrt(len(valid))
    return {
        "n": len(valid),
        "difference": value,
        "interval": [value - half, value + half],
        "bounds": [mean(left), mean(right)],
        "band": band,
    }


def analyze(base, probes):
    trend = runpy.run_path(str(base / "direct-screlu-generation-matches/trend.py"))
    check = runpy.run_path(str(base / "direct-screlu-archived-recipes/verify.py"))[
        "verify"
    ]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    read = trend["load"]
    p = read(HERE / "combined.json")
    jobs = read(HERE / "allocation.json")["jobs"]
    assert p["seed"] == read(HERE / "offset.json")["seed"] == 6813004000000
    assert p["labels"] == {
        "gc3": ["c", "g"],
        "gjgg": ["gm11", "g"],
        "gjcg": ["c", "gm11"],
    }
    assert probes["network"] == p["converted_sha256"]["gm11"]
    assert set(jobs) == set(p["labels"]) and p["openings"] == 200
    table = {}
    for tag, labels in p["labels"].items():
        stats = check(trend, p, jobs, tag)
        sample = []
        for j, rate in enumerate(stats["scores"]):
            path = Path(
                "data/matches", p["folders"][tag], "pairs", f"{j + 1:020d}.json"
            )
            pair = read(path)
            pts = []
            for game in pair["games"]:
                pts.append(point(game))
                turn = game["turns"][0]
                role = int(turn["side"] != game["candidate_color"])
                label = labels[role]
                if label != "c":
                    item = probes["before" if label == "g" else "after"][j]
                    assert item["pair"] == j + 1
                    assert turn["side"] == ("black", "white")[item["side"]]
                    assert turn["response"]["usi"] == item["20000"][0]
                    assert turn["evaluation"]["depth"] == item["20000"][1]
            low, high = bounds(pts)
            assert rate == (low if low == high else None)
            sample.append((low, high))
        assert len(sample) == 200
        table[tag] = sample
    # C is the candidate in both common-opponent matches.
    return {
        "direct": compare(table["gjgg"], [(0.5, 0.5)] * 200),
        "against_c": compare(table["gc3"], table["gjcg"]),
    }


if __name__ == "__main__":
    import sys

    assert __debug__ and len(sys.argv) == 3
    result = analyze(Path(sys.argv[1]), json.loads(Path(sys.argv[2]).read_bytes()))
    print(json.dumps(result, indent=2, allow_nan=False))
