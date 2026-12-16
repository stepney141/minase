"""Estimate paired interactions and compare the material exchanged in the first interval."""

from collections import Counter
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean, stdev, NormalDist
import sys

HERE = Path(__file__).resolve().parent
source = runpy.run_path(str(HERE / "play.py"))
read = source["read"]


def value(status, side, n):
    if status == "ongoing":
        assert n == 4096
        return None
    if status.startswith("draw "):
        return 0.5
    assert status.startswith(("win black ", "win white "))
    return int(status.split()[1] == ("black", "white")[side])


def report(points, coeff):
    gamescores = []
    missing = 0
    for games in points:
        center = 0
        for arm, w in coeff.items():
            if games[arm] is None:
                missing += abs(w)
                center += 0.5 * w
            else:
                center += w * games[arm]
        gamescores.append(center)
    assert len(gamescores) == 400
    pairs = [(a + b) / 2 for a, b in zip(gamescores[::2], gamescores[1::2], strict=True)]
    m = mean(pairs)
    se = stdev(pairs) / sqrt(len(pairs))

    def interval(z):
        return [m - z * se, m + z * se]

    return dict(
        mean=m,
        ci=interval(1.96),
        family=interval(NormalDist().inv_cdf(1 - 0.05 / 10)),
        bounds=interval_by_cap(m, missing, len(gamescores)),
    )


def interval_by_cap(m, n, k):
    return [m - n / (2 * k), m + n / (2 * k)]


def summary(ec, early, layout_path, price_path, work):
    design = read(HERE / "design.json")
    cases = source["cases"](design)
    assert __debug__ and len(cases) == 400 and len(list(work.glob("*.json"))) == 800
    events = runpy.run_path(str(ec / "events.py"))["events"]
    layout = runpy.run_path(str(layout_path))
    price = runpy.run_path(str(price_path))["value"]
    boundary = runpy.run_path(str(early / "boundary.py"))
    score = []
    diffs = []
    counts = Counter()
    chosen = []
    for i, task in enumerate(cases):
        row = {}
        parts = {}
        for first in "GC":
            branch = read(work / f"{i:03d}-{first}.json")
            assert branch["start"] == task and branch["network"] == first and branch["idx"] == i
            seg = branch["segment"]
            moves = task["moves"] + seg
            assert len(seg) <= 60 and len(moves) <= 121
            counts[first + "-zero"] += len(branch["zero"])
            active = branch["status"] == "ongoing"
            assert set(branch["after"]) == (set("GC") if active else set())
            if active:
                assert len(moves) == 120 + task["side"]
            else:
                counts[first + "-finished"] += 1
            if len(seg) == 60:
                parts[first] = events(layout, price, task, seg)
                states = list(boundary["replay"](layout, price, moves))
                assert parts[first]["net"] == (states[-1][0] - states[-61][0]) * (
                    1 - 2 * task["side"]
                )
            for last in "GC":
                tag = first + last
                if active:
                    game = branch["after"][last]
                    assert game["moves"] and len(game["moves"]) + len(moves) <= design["limit"]
                    if "depth_zero" in game:
                        counts[tag + "-zero"] += len(game["depth_zero"])
                    row[tag] = value(game["status"], task["side"], len(game["moves"]) + len(moves))
                else:
                    row[tag] = value(branch["status"], task["side"], len(moves))
        if len(parts) == 2:
            diffs.append(
                {
                    k: parts["G"][k] - parts["C"][k]
                    for k in (
                        "net",
                        "net-points-small",
                        "net-points-others",
                        "net-increase",
                        "net-origin-brhdq",
                    )
                }
            )
        score.append(row)
        n, j = task["key"]
        rec = read(Path("data/matches") / design["input"]["name"] / "pairs" / f"{n:020d}.json")
        opening = len(rec["opening"]["moves"])
        end = opening + len(rec["games"][j - 1]["turns"])
        if len(task["moves"]) < end:
            start = dict(task, opening=opening)
            k, why, _ = boundary["edge"](layout, price, start, task["moves"], False)
            if why == "horizon":
                chosen.append(row)
    by_arm = {}
    for name in design["arms"]:
        totals = Counter(row[name] for row in score)
        by_arm[name] = [totals[k] for k in (1, 0.5, 0, None)]
    effect = {
        "early_G": {"CG": 1, "GG": -1},
        "early_C": {"CC": 1, "GC": -1},
        "late_G": {"GC": 1, "GG": -1},
        "late_C": {"CC": 1, "CG": -1},
        "change": {"CC": 1, "GC": -1, "CG": -1, "GG": 1},
    }
    bound = {name: report(score, v) for name, v in effect.items()}
    stats = {}
    for k in diffs[0]:
        sample = [r[k] for r in diffs]
        stats[k] = [
            mean(sample),
            sum(x > 0 for x in sample),
            sum(x == 0 for x in sample),
            sum(x < 0 for x in sample),
        ]
    subset = {
        name: mean(
            sum(w * (r[a] if r[a] is not None else 0.5) for a, w in v.items()) for r in chosen
        )
        for name, v in effect.items()
    }
    return dict(
        counts=counts,
        wdl_limit=by_arm,
        contrasts=bound,
        segments=len(diffs),
        material=stats,
        before_lead=len(chosen),
        sensitivity=subset,
    )


if __name__ == "__main__":
    print(json.dumps(summary(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
