"""Bound paired means and simultaneous intervals with uncertain game outcomes."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist


def extrema(pairs, z):
    # For each attainable sum of endpoints only the largest sum of squares can
    # widen an interval. A lower (upper) limit is concave (convex) on the box.
    states = {0: 0}
    for low, high in pairs:
        assert low <= high
        updated = {}
        for total, squares in states.items():
            for value in {low, high}:
                key = total + value
                best = squares + value * value
                if key not in updated or updated[key] < best:
                    updated[key] = best
        states = updated
    n = len(pairs)
    limits = []
    for total, squares in states.items():
        width = z * sqrt((n * squares - total**2) / (n - 1))
        limits.append(((total - width) / (48 * n), (total + width) / (48 * n)))
    return {
        "means": [min(states) / (48 * n), max(states) / (48 * n)],
        "limits": [min(a for a, _ in limits), max(b for _, b in limits)],
    }


def outcomes(p, work, result):
    table = {}
    for k in p["new_runs"]:
        checked = json.loads((work / k / "checked.json").read_bytes())
        folder = Path("data/matches", p["folders"][k], "pairs")
        for j in range(p["openings"]):
            pair = json.loads((folder / f"{j + 1:020d}.json").read_bytes())
            assert pair["pair_number"] == j + 1 and len(pair["games"]) == 2
            games = []
            for g in pair["games"]:
                value = result(g)
                flag = any(
                    t["evaluation"] is None or t["stop_reason"] == "depth" for t in g["turns"]
                )
                games.append((value, flag))
            lower = sum(v for v, _ in games if v is not None) / 2
            upper = lower + sum(v is None for v, _ in games) / 2
            assert (lower, upper) == (checked["lower"][j], checked["upper"][j])
            assert checked["scores"][j] == (lower if lower == upper else None)
            table[j, k] = games
    return table


def effects(p, games, keep, rows, allow_depth):
    z = NormalDist().inv_cdf(1 - 0.025 / 15)
    out = {}
    for key, weights in (
        ("c", {"c": 1, "g": 0}),
        ("g", {"c": 0, "g": 1}),
        ("c-g", {"c": 1, "g": -1}),
    ):
        tests = {}
        for name, row in zip(
            ("total", "lmr", "pruning", "history", "quiescence"), rows, strict=True
        ):
            pairs = []
            for j in keep:
                low = high = 0
                for k in p["new_runs"]:
                    # Use half-points and twelfths of a coefficient. Two games per pair.
                    w = 12 * row[p["mask"][k]] * weights[p["labels"][k][0]]
                    assert int(w) == w
                    for value, flag in games[j, k]:
                        if value is None or (flag and allow_depth):
                            low += min(0, 2 * int(w))
                            high += max(0, 2 * int(w))
                        else:
                            low += int(2 * w * value)
                            high += int(2 * w * value)
                pairs.append((low, high))
            tests[name] = extrema(pairs, z)
        out[key] = tests
    return out


def main(qr, work):
    assert __debug__
    api = runpy.run_path(str(Path(__file__).with_name("decompose.py")))
    p = api["read"](Path(__file__).with_name("policy.json"))
    games = outcomes(p, work, runpy.run_path(str(qr))["result"])
    all_ids = list(range(p["openings"]))
    common = [
        j for j in all_ids if all(v is not None for k in p["new_runs"] for v, _ in games[j, k])
    ]
    report = {}
    for name, keep in (("common", common), ("full", all_ids)):
        sample = [item for j in keep for k in p["new_runs"] for item in games[j, k]]
        rows = api["coefficients"]()
        report[name] = {
            "n": len(keep),
            "unfinished": sum(v is None for v, _ in sample),
            "depth": sum(f for _, f in sample),
            "affected": sum(v is None or f for v, f in sample),
            "fixed_depth": effects(p, games, keep, rows, False),
            "free_depth": effects(p, games, keep, rows, True),
        }
    print(json.dumps(report, allow_nan=False, indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
