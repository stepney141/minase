"""Compare inactivity and later captures for the same opening under four corrections."""

import json
import runpy
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

GROUPS = {"G": ["rug", "savg", "spog", "gc3"], "J": ["ruj", "savj", "spoj", "rcj"]}


def observations(api, tools, name, data):
    rows = (data / (name + ".jsonl")).read_bytes().splitlines()
    rays = (data / (name + ".rays.jsonl")).read_bytes().splitlines()
    assert len(rows) == len(rays) == 400
    initial = api["parse_board"](api["START"])
    games = runpy.run_path(str(tools / "departures.py"))["games"](api, name)
    events = runpy.run_path(str(tools / "events.py"))["events"]
    sample = []
    order = []
    for i, (raw, trace, (moves, side)) in enumerate(zip(rows, rays, games, strict=True)):
        row = json.loads(raw)
        assert row["pair"] == i // 2 + 1 and row["game"] == side + 1 and i % 2 == side
        assert row["candidate"] == ("black", "white")[side] and len(moves) == row["plies"]
        order.append((row["opening"], side))
        logs = events(api, initial, moves)
        gaps = {
            (kind, file): stats[-1][-1]
            for other, kind, file, *stats in json.loads(trace)
            if not other and kind in ("r", "b")
        }
        assert len(gaps) == 4
        counts = Counter()
        for start, (kind, owner, _) in initial.items():
            if owner != side or kind not in ("r", "b"):
                continue
            file, _ = api["owner_square"](side, *start)
            record = logs[start]
            source = row["first"][kind + str(file)]
            assert source["moved"] == record.get("moved") and source["promoted"] == record.get(
                "promoted"
            )
            absent = gaps[kind, file] >= 20
            counts[f"{kind}_inactive"] += int(absent)
            counts[f"{kind}_took"] += int("took" in record)
            counts[f"{kind}_lost"] += int("lost" in record)
            if absent:
                phase = "none"
                if "took" in record:
                    phase = "early" if record["took"] <= 100 else "later"
                counts[f"{kind}_{phase}"] += 1
        counts["any"] = int(counts["r_inactive"] + counts["b_inactive"] > 0)
        counts["ongoing100"] = int(row["plies"] >= 100)
        sample.append(counts)
    return order, sample


def differences(values):
    assert len(values) == 400
    pairs = [(a + b) / 2 for a, b in zip(values[::2], values[1::2], strict=True)]
    center = mean(pairs)
    margin = NormalDist().inv_cdf(1 - 0.05 / 8) * stdev(pairs) / sqrt(len(pairs))
    return [center, center - margin, center + margin]


def analyze(base, folder):
    terms = base / "adhoc/direct-screlu-square-correction/combined.json"
    sources = json.loads(terms.read_bytes())["folders"]
    tools = base / "adhoc/direct-screlu-piece-mobility"
    api = runpy.run_path(
        str(base / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py")
    )
    order = None
    output = {}
    for rival, keys in GROUPS.items():
        arms = []
        result = {}
        for tag in keys:
            sequence, rows = observations(api, tools, sources[tag], folder)
            if order is None:
                order = sequence
            assert order == sequence
            assert all(x[0] == y[0] for x, y in zip(order[::2], order[1::2], strict=True))
            table = Counter()
            for item in rows:
                table.update(item)
            for k in "rb":
                assert table[k + "_inactive"] == sum(
                    table[k + "_" + s] for s in ("early", "later", "none")
                )
                table.setdefault(k + "_later", 0)
                table.setdefault(k + "_early", 0)
            result[tag] = dict(table)
            arms.append([item["any"] for item in rows])
        levels = []
        residual = []
        changes = {}
        for u, a, p, c in zip(*arms, strict=True):
            levels.append(((a - u) + (c - p)) / 2)
            residual.append(((p - u) + (c - a)) / 2)
        for label, idx in (("U-POS", (0, 2)), ("AVG-C", (1, 3))):
            pairs = zip(arms[idx[0]], arms[idx[1]], strict=True)
            counts = Counter(pairs)
            changes[label] = [counts[(0, 0)], counts[(0, 1)], counts[(1, 0)], counts[(1, 1)]]
        output[rival] = {
            "arms": result,
            "mean": differences(levels),
            "residual": differences(residual),
            "changes": changes,
        }
    return output


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(analyze(*map(Path, sys.argv[1:])), sort_keys=True))
