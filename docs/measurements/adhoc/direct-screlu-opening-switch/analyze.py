"""Score the opening switch, history-only control, and their matched difference."""
from collections import Counter
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean, stdev, NormalDist
import sys

SOURCE = runpy.run_path(str(Path(__file__).with_name("play.py")))
PLAN = SOURCE["PLAN"]


def report(samples):
    assert len(samples) == 400
    pairs = [(a + b) / 2 for a, b in zip(samples[::2], samples[1::2], strict=True)]
    center = mean(pairs)
    error = stdev(pairs) / sqrt(len(pairs))
    return dict(mean=center, ci=[center - 1.96 * error, center + 1.96 * error])


def sign_probability(pairs):
    # Under symmetry, nonzero signs are fair independent flips given magnitudes.
    distribution = Counter({0: 1})
    for value in pairs:
        if not value:
            continue
        updated = Counter()
        for total, count in distribution.items():
            updated[total - abs(value)] += count
            updated[total + abs(value)] += count
        distribution = updated
    observed = sum(pairs)
    return sum(k for v, k in distribution.items() if v >= observed) / sum(distribution.values())


def contrast(a, b):
    def diffs(fill):
        return [(fill if x is None else x) - (1 - fill if y is None else y)
                for x, y in zip(a, b, strict=True)]

    observed = diffs(0.5)
    pair = [2 * (x + y) for x, y in zip(observed[::2], observed[1::2], strict=True)]
    assert all(int(v) == v for v in pair)
    out = report(observed)
    radius = NormalDist().inv_cdf(1 - 0.05 / 6) * stdev(pair) / (4 * sqrt(len(pair)))
    out["adjusted"] = [out["mean"] - radius, out["mean"] + radius]
    out["bounds"] = [mean(diffs(k)) for k in (0, 1)]
    out["pairs"] = dict(sorted(Counter(map(int, pair)).items()))
    return out, list(map(int, pair))


def origins(folder):
    items = set()
    for n in range(1, 201):
        data = json.loads((folder / f"{n:020d}.json").read_bytes())
        items.add(tuple(data["opening"]["moves"]))
    assert len(items) == 200
    return items


def summary(base, boundary, layout, price, ref, work):
    folder = SOURCE["source"]()
    first = Path("data/matches") / PLAN["discovery"] / "pairs"
    assert not origins(folder) & origins(first)
    assert __debug__ and PLAN["groups"] == ["G", "C"] and len(list(work.glob("*.json"))) == 800
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    edge = runpy.run_path(str(boundary))["edge"]
    api, value = runpy.run_path(str(layout)), runpy.run_path(str(price))["value"]
    scores, material, totals = {}, {}, {}
    for label in PLAN["groups"]:
        checks = []
        scores[label] = []
        material[label] = []
        phases = Counter()
        reasons = Counter()
        turns = prefix_plies = zero = 0
        for idx in range(400):
            record = json.loads((work / f"{idx:03d}-{label}.json").read_bytes())
            start, side, actual = SOURCE["opening"](folder, idx)
            assert record["idx"] == idx and record["label"] == label
            assert record["side"] == side and record["opening"] == start
            prefix, game = record["prefix"], record["game"]
            if label == "G":
                assert prefix == actual
            elif idx % 2 == 0:
                white = prefix
            else:
                assert prefix == white[:len(prefix)]
            moves = start + prefix
            n = len(moves)
            assert n <= 60 + side and (n == 60 + side or not game["moves"])
            row = dict(opening=len(start), side=side)
            _, phase, history = edge(api, value, row, moves, not game["moves"])
            phases[phase] += 1
            swing = history[-1][0] - history[len(start) - 1][0]
            material[label].append(swing * (1 - 2 * side))
            prefix_plies += len(prefix)
            moves.extend(game["moves"])
            status = game["status"]
            reasons[status] += 1
            turns += len(moves)
            if "depth_zero" in game:
                zero += len(game["depth_zero"])
            checks.append(json.dumps(dict(rules=PLAN["rules"], moves=moves, status=status)))
            if len(checks) == 20:
                verify(checks, ref)
                checks.clear()
            if status == "ongoing":
                assert len(moves) == PLAN["limit"]
                score = None
            elif status.startswith("draw "):
                score = 0.5
            else:
                assert status.startswith(("win black ", "win white "))
                score = int(status.split()[1] == ("black", "white")[side])
            scores[label].append(score)
        assert not checks
        totals[label] = dict(wdl=[scores[label].count(x) for x in (1, 0.5, 0, None)],
                             by_status=reasons, first=phases, material=report(material[label]),
                             plies=turns, prefix=prefix_plies, depth_zero=zero)
    g, c = scores["G"], scores["C"]
    alone, pairs = contrast(g, [0.5] * len(g))
    control, _ = contrast(c, [0.5] * len(c))
    change, _ = contrast(g, c)
    diff = [x - y for x, y in zip(material["G"], material["C"], strict=True)]
    return dict(arms=totals, switch=alone, reset=control, difference=change,
                exact_one_sided=sign_probability(pairs), material=report(diff))


if __name__ == "__main__":
    print(json.dumps(summary(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
