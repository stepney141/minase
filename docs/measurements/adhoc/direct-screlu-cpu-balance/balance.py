"""Check per-pair process CPU time and elapsed thinking time for one-thread matches."""

import json
import runpy
import sys
from collections import Counter
from fractions import Fraction
from math import ceil
from pathlib import Path
from statistics import median

ROLES = ("candidate", "baseline")


def measure(pair, points):
    games = pair["games"]
    assert sorted(g["candidate_color"] for g in games) == ["black", "white"]
    units = [points(g) for g in games]
    category = None if None in units else sum(units)
    assert category == pair["category"]
    clock = {role: 0 for role in ROLES}
    cpu = {role: 0 for role in ROLES}
    for game in games:
        for turn in game["turns"]:
            role = ROLES[int(turn["side"] != game["candidate_color"])]
            assert turn["side"] in ("black", "white") and turn["think_time_ns"] >= 0
            clock[role] += turn["think_time_ns"]
        for role in ROLES:
            value = game[role + "_cpu_time_ns"]
            assert type(value) is int and value > 0
            cpu[role] += value
    ratios = [Fraction(cpu[r], clock[r]) for r in ROLES]
    return category, ratios[0] - ratios[1], clock, cpu


def summarize(rows):
    if not rows:
        return {"n": 0}
    gaps = sorted(a[1] for a in rows)
    clock = [sum(a[2][r] for a in rows) for r in ROLES]
    cpu = [sum(a[3][r] for a in rows) for r in ROLES]
    hist = Counter(a[0] for a in rows)
    assert set(hist) <= set(range(5))
    return {
        "n": len(rows),
        "bins": [hist[i] for i in range(5)],
        "clock": clock,
        "cpu": cpu,
        "median": float(median(gaps)),
        "low": float(gaps[ceil(len(rows) / 20) - 1]),
        "high": float(gaps[ceil(19 * len(rows) / 20) - 1]),
    }


def collect(path, options, points):
    manifest = json.loads((path / "manifest.json").read_bytes())
    assert manifest["seed"] == options["seed"] and not manifest["ponder"]
    for i, role in enumerate(ROLES):
        assert manifest["engine_threads"][role] == 1
        assert manifest[role]["network_sha256"] == options["networks"][i]
        assert manifest[role]["limit"] == options["limit"]
    assert options["limit"]["kind"] == "time"
    n = options["pairs"]
    positive = set(options["positive"])
    assert sorted(positive) == options["positive"] and positive <= set(range(1, n + 1))
    valid, dropped = [], 0
    # Each row ends with the pressure flag, one-turn flag and original pair number.
    for i in range(1, n + 1):
        pair = json.loads((path / "pairs" / f"{i:020d}.json").read_bytes())
        assert pair["pair_number"] == i
        row = measure(pair, points)
        if row[0] is None:
            dropped += 1
        else:
            both = all(len(g["turns"]) == 1 for g in pair["games"])
            valid.append((*row, i in positive, both, i))
    margin = Fraction(1, 100)
    return {
        "discarded": dropped,
        "immediate": [a[6] for a in valid if a[5]],
        "single": summarize([a for a in valid if a[5]]),
        "other": summarize([a for a in valid if not a[5]]),
        "all": summarize(valid),
        "quiet": summarize([a for a in valid if not a[4]]),
        "pressure": summarize([a for a in valid if a[4]]),
        "close": summarize([a for a in valid if abs(a[1]) < margin]),
        "above": summarize([a for a in valid if a[1] >= margin]),
        "below": summarize([a for a in valid if a[1] <= -margin]),
        "outliers": [a[6] for a in valid if abs(a[1]) >= margin],
    }


def main(directory, audit):
    if not __debug__:
        raise RuntimeError("run with assertions enabled")
    points = runpy.run_path(str(audit))["points"]
    schedule = json.loads((directory / "pressure.json").read_bytes())
    result = {
        name: collect(Path("data/matches") / name, opts, points)
        for name, opts in schedule.items()
    }
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
