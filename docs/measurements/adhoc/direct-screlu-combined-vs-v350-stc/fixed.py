"""Check each game's score and estimate paired differences in piece placement."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys

import numpy as np


def point(game):
    result = game["termination"]
    kind = result["kind"]
    if kind == "cutoff":
        return None
    if kind == "adjudicated_draw":
        return 1
    if kind != "adjudicated_win" or result["winner"] not in ("black", "white"):
        raise ValueError(result)
    return 2 * int(result["winner"] == game["candidate_color"])


def recount(run, count):
    root = Path("data/matches", run)
    if json.loads((root/"manifest.json").read_text())["mode"] != {"kind": "elo"}:
        raise ValueError("fixed samples only")
    colors = {"black": [0, 0, 0], "white": [0, 0, 0]}
    causes = Counter()
    freq = [0] * 5
    low = high = 0
    excluded = []
    for n in range(1, count + 1):
        pair = json.loads((root/"pairs"/f"{n:020d}.json").read_bytes())
        games = pair["games"]
        if pair["pair_number"] != n or [g["candidate_color"] for g in games] != ["black", "white"]:
            raise ValueError(n)
        results = [point(g) for g in games]
        score = None if None in results else sum(results)
        if score != pair["category"]:
            raise ValueError((n, results, pair["category"]))
        low += sum(v for v in results if v is not None)
        high += sum(v if v is not None else 2 for v in results)
        if score is None:
            excluded.append([n, results])
        else:
            freq[score] += 1
            for g, v in zip(games, results, strict=True):
                colors[g["candidate_color"]][v] += 1
                causes[g["termination"]["reason"]] += 1
    return dict(ldw_by_color=colors, causes=causes, bins=freq, excluded=excluded,
                bounds=[low / (4 * count), high / (4 * count)])


def placement(p, run, count):
    ids, _, a, b = p["load_run"]("data", run)
    if not np.array_equal(ids, np.arange(1, count + 1)):
        raise ValueError(ids)
    counts = p["load_counts"]("data")
    result = {}
    for name, refs in (("M", p["REFERENCES"]), ("human", ("human2000",))):
        metric = p["Distance"](counts, refs)
        x, y = metric.m(a.sum(axis=0)), metric.m(b.sum(axis=0))
        lo, hi, _ = p["interval"](p["bootstrap_difference"](metric, b, a))
        result[name] = dict(candidate=x, baseline=y, delta=x-y, interval=[lo, hi])
    return result


if __name__ == "__main__":
    ref, run, n = sys.argv[1:]
    count = int(n)
    results = recount(run, count)
    results["placement"] = placement(runpy.run_path(ref), run, count)
    print(json.dumps(results, indent=2, allow_nan=False))
