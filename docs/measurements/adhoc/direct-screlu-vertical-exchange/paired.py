"""Replay continuations and summarize paired outcomes clustered by the opening."""

import json
import subprocess
from collections import Counter
from statistics import median

import numpy as np


def load(folder, i, r, label, side, limit):
    line = json.loads((folder / f"{i:04d}-{label}.json").read_bytes())
    assert line["key"] == r["key"] and line["nodes"] == limit and line["label"] == label
    moves = r["moves"] + line["moves"]
    assert len(moves) <= 4096
    end = line["status"]
    if end == "ongoing":
        assert len(moves) == 4096
        score = 0.5
    elif end.startswith("draw "):
        score = 0.5
    else:
        assert end.startswith(("win black ", "win white "))
        score = float(end.split()[1] == side)
    row = {
        "score": score,
        "cutoff": end == "ongoing",
        "status": end,
        "moves": line["moves"],
        "turns": len(line["moves"]),
        "zero": line["depth_zero"] if "depth_zero" in line else [],
    }
    assert all(len(r["moves"]) < ply <= len(moves) for ply in row["zero"])
    replay = json.dumps({"moves": moves, "status": end, "rules": r["rules"]}, separators=(",", ":"))
    return row, replay


def verify(lines, referee):
    items = [json.loads(s) for s in lines]
    result = subprocess.check_output([referee], text=True, input="\n".join(lines) + "\n")
    assert [int(x) for x in result.split()] == [len(items), sum(len(r["moves"]) for r in items)]


def pairs(rows, left, right):
    assert rows and left != right
    groups = {}
    diff, lo, hi = [], [], []
    wins = []
    zero = []
    matrix = np.zeros((3, 3), int)
    outcomes = {k: Counter() for k in (left, right)}
    for r in rows:
        key = tuple(r["cluster"])
        i = groups.setdefault(key, len(groups))
        if i == len(diff):
            diff.append([])
        a, b = r[left], r[right]
        x, y = a["score"], b["score"]
        matrix[int(2 * x), int(2 * y)] += 1
        for k in (left, right):
            z = r[k]
            outcomes[k]["W"] += int(z["score"] == 1)
            outcomes[k]["L"] += int(z["score"] == 0)
            outcomes[k]["D"] += int(z["score"] == 0.5 and not z["cutoff"])
            outcomes[k]["cutoff"] += int(z["cutoff"])
            outcomes[k]["zero"] += len(z["zero"])
        if x == y == 1:
            wins.append([a["turns"], b["turns"]])
        d = x - y
        diff[i].append(d)
        bound = 0.5 * (a["cutoff"] + b["cutoff"])
        lo.append(d - bound)
        hi.append(d + bound)
        if not a["zero"] and not b["zero"]:
            zero.append(d)
    n = len(rows)
    assert matrix.sum() == n
    size = len(groups)
    rng = np.random.default_rng(1)
    draws = rng.multinomial(size, [1 / size] * size, 10000)
    weights = np.array([len(v) for v in diff], int)
    sums = np.array([sum(v) for v in diff])
    delta = float(sums.sum() / n)
    bootstrap = (draws @ sums) / (draws @ weights)
    ci = np.quantile(bootstrap, [0.025, 0.975]).tolist()
    result = {
        "n": n,
        "clusters": size,
        "diff": delta,
        "interval": ci,
        "bounds": [sum(lo) / n, sum(hi) / n],
        "outcomes": outcomes,
        "matrix": matrix.tolist(),
        "wins": len(wins),
    }
    if wins:
        result["length"] = [float(median(v)) for v in zip(*wins, strict=True)]
        result["paired_length"] = float(median(x - y for x, y in wins))
    if zero:
        result["zero_free"] = [len(zero), sum(zero) / len(zero)]
    return result
