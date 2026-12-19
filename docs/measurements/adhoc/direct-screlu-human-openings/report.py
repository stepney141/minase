"""Verify all completed continuations and estimate contrasts by paired opening."""

import json
import math
import runpy
import subprocess
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def score(status, side):
    if status == "ongoing":
        return None
    if status.startswith("draw "):
        return 0.5
    assert status.startswith(("win black ", "win white "))
    return int(status.split()[1] == ("black", "white")[side])


def load(dest, starts, limit, rules, referee, verify):
    data = []
    lines = []
    folder = dest / str(limit)
    assert len(list(folder.glob("*.json"))) == 2 * len(starts)
    for i, start in enumerate(starts):
        for side in (0, 1):
            game = json.loads((folder / f"{i:03}-{side}.json").read_bytes())
            assert (game["index"], game["side"], game["nodes"]) == (i, side, limit)
            assert game["prefix"] == start["moves"] and game["moves"]
            moves = start["moves"] + game["moves"]
            end = game["status"]
            result = score(end, side)
            assert len(moves) <= 4096 and (result is not None or len(moves) == 4096)
            lines.append(json.dumps(dict(moves=moves, status=end, rules=rules)))
            zero = game["depth_zero"] if "depth_zero" in game else []
            assert all(len(start["moves"]) < ply <= len(moves) for ply in zero)
            data.append(dict(i=i, side=side, moves=moves, status=end, score=result, zero=zero))
    verify(lines, referee)
    return data[:2], data[2:]


def interval(x):
    x = np.asarray(x, dtype=float)
    assert x.size and x.ndim == 1 and np.isfinite(x).all()
    draws = np.random.default_rng(1).choice(x, size=(10000, len(x)))
    lo, hi = np.quantile(draws.mean(axis=1), [0.025, 0.975])
    return [float(x.mean()), float(lo), float(hi)]


def elo(q):
    if q <= 0:
        return "-inf"
    if q >= 1:
        return "+inf"
    return 400 * math.log10(q / (1 - q))


def tally(games):
    scores = [g["score"] for g in games]
    return dict(
        w=scores.count(1), l=scores.count(0), d=scores.count(0.5), cutoff=scores.count(None)
    )


def summarize(games):
    pairs = {}
    good = []
    excluded = []
    for a, b in zip(games[::2], games[1::2], strict=True):
        assert a["i"] == b["i"] and [a["side"], b["side"]] == [0, 1]
        if a["score"] is None or b["score"] is None:
            excluded.append([a["i"], a["score"], b["score"]])
        else:
            pairs[a["i"]] = (a["score"] + b["score"]) / 2
            good.extend([a, b])
    assert (len(pairs) + len(excluded)) * 2 == len(games) and pairs
    p = sum(pairs.values()) / len(pairs)
    radius = 1.96 * math.sqrt(sum((s - p) ** 2 for s in pairs.values())) / len(pairs)
    all_games = tally(games)
    points = all_games["w"] + all_games["d"] / 2
    bounds = [points / len(games), (points + all_games["cutoff"]) / len(games)]
    return pairs, dict(
        all=all_games,
        included=tally(good),
        black=tally(good[::2]),
        white=tally(good[1::2]),
        excluded=excluded,
        categories=Counter(int(4 * x) for x in pairs.values()),
        plies=sum(len(g["moves"]) for g in games),
        zero=sum(len(g["zero"]) for g in games),
        finishes=Counter(g["status"] for g in games),
        bounds=bounds,
        score=p,
        elo=[elo(q) for q in (p, p - radius, p + radius)],
    )


def activity(games, api, base, mobility, rules):
    folder = base / "direct-screlu-piece-mobility"
    observe = runpy.run_path(str(folder / "mobility.py"))["observe"]
    events = runpy.run_path(str(folder / "events.py"))["events"]
    start = api["parse_board"](api["START"])
    totals = [0, 0, 0]
    entries = []
    flags = []
    for game in games:
        side, moves = game["side"], game["moves"][:160]
        pcs = observe(api, moves)
        entries.append(
            json.dumps(dict(side=side, moves=moves, first=pcs[side], second=pcs[side ^ 1]))
        )
        totals[0] += 1
        totals[1] += len(moves)
        totals[2] += sum(len(r["destinations"]) for group in pcs for r in group.values())
        observed = events(api, start, moves)
        flags.append(
            [
                {
                    k + "_took": any(
                        start[s][:2] == (k, role ^ side) and "took" in row
                        for s, row in observed.items()
                    )
                    for k in "rbo"
                }
                for role in (0, 1)
            ]
        )
    rows = subprocess.check_output(
        [mobility, rules], input="\n".join(entries) + "\n", text=True
    ).splitlines()
    assert list(map(int, rows.pop().split())) == totals
    for entry, pair in zip(rows, flags, strict=True):
        tracks = json.loads(entry)
        assert len(tracks) == 20
        for role in (0, 1):
            for kind, n in (("r", 2), ("b", 2), ("o", 1)):
                runs = [r[-1] for r in tracks if r[0] == role and r[1] == kind]
                assert len(runs) == n
                if kind != "o":
                    pair[role][kind + "_blocked"] = any(run[0] >= 20 for run in runs)
                pair[role][kind + "_inactive"] = any(run[2] >= 20 for run in runs)
    effects = {}
    for name in flags[0][0]:
        v = np.array([[r[name] for r in pair] for pair in flags], dtype=int)
        assert v.shape == (len(games), 2)
        delta = (v[:, 0] - v[:, 1]).reshape(-1, 2).mean(axis=1)
        effects[name] = dict(count=v.sum(axis=0).tolist(), diff=interval(delta))
    return dict(totals=totals, effects=effects)


def report(dest, base, api, referee, mobility, budgets):
    play = runpy.run_path(str(Path(__file__).with_name("play.py")))
    spec, starts = play["inputs"](dest)
    assert budgets == spec["budgets"][: len(budgets)] and budgets
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    results = {}
    samples = []
    for limit in budgets:
        initial, games = load(dest, starts, limit, spec["rules"], referee, verify)
        pairs, stats = summarize(games)
        stats["initial"] = [{**g, "moves": len(g["moves"])} for g in initial]
        stats["activity"] = activity(games, runpy.run_path(str(api)), base, mobility, spec["rules"])
        results[str(limit)] = stats
        samples.append(pairs)
    if len(samples) == 2:
        a, b = samples
        ids = sorted(a.keys() & b.keys())
        results["change"] = dict(n=len(ids), diff=interval([b[i] - a[i] for i in ids]))
    print(json.dumps(results, ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    assert __debug__
    report(*map(Path, sys.argv[1:6]), list(map(int, sys.argv[6:])))
