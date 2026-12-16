"""Decompose the material change over a fixed number of plies by counting actual events."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np

metric = runpy.run_path(str(Path(__file__).with_name("summary.py")))


def events(layout, price, case, tail):
    board = layout["parse_board"](layout["START"])
    start = len(case["moves"])
    counts = Counter()
    assert len(tail) == 60
    for n, move in enumerate(case["moves"] + tail):
        path = [(int(f), layout["RANKS"].index(r)) for f, r in layout["SQ"].findall(move)]
        piece, side, plus = board.pop(path[0])
        assert side == n % 2
        who = "self" if side == case["side"] else "rival"
        if n >= start:
            counts[who + "-moves-" + piece] += 1
        for dest in path[1:]:
            if dest not in board:
                continue
            kind, owner, raised = board.pop(dest)
            assert side != owner
            if n < start:
                continue
            bucket = "small" if not raised and kind in "pi" else "others"
            points = price(kind.upper(), raised)
            counts[who + "-takes-" + bucket] += 1
            counts[who + "-takes-by-" + piece] += 1
            counts[who + "-points-" + bucket] += points
            counts[who + "-points-from-" + kind] += points
            counts[who + "-count-from-" + kind] += 1
            sign = 1 if who == "self" else -1
            counts["net-origin-" + kind] += sign * points
            if kind in "brhdq":
                counts["net-origin-brhdq"] += sign * points
            if kind in "pi" and raised:
                counts["net-promoted-pi"] += sign * points
        if move.endswith("+"):
            assert not plus
            if n >= start:
                value = price(piece.upper(), True) - price(piece.upper(), False)
                counts[who + "-promotions"] += 1
                counts[who + "-increase"] += value
                counts[who + "-increase-" + piece] += value
            plus = True
        board[path[-1]] = piece, side, plus
    for label in ("points-small", "points-others", "increase"):
        counts["net-" + label] = counts["self-" + label] - counts["rival-" + label]
    counts["net"] = counts["net-points-small"] + counts["net-points-others"] + counts["net-increase"]
    return counts


def main(d, early, lead, study, previous, trade, layout_file, legacy, labels):
    assert __debug__ and labels in ("cg", "all")
    design, _, _, rows, tasks = metric["game"]["inputs"](d, early, lead, study, previous)
    paired = runpy.run_path(str(trade / "paired.py"))
    layout = runpy.run_path(str(layout_file))
    price = runpy.run_path(str(legacy))["value"]
    replay = runpy.run_path(str(early / "boundary.py"))["replay"]
    weights = metric["sampler"](rows, tasks)
    data = {}
    for w in ("cg" if labels == "cg" else design["fixed"]["cg"]):
        records = []
        for i, case in enumerate(tasks):
            through = metric["game"]["through"](d, early, paired, case, w, i, design["nodes"])
            if len(through["moves"]) <= 60:
                records.append(None)
                continue
            tail = through["moves"][:60]
            e = events(layout, price, case, tail)
            s = list(replay(layout, price, case["moves"] + tail))
            assert e["net"] == (s[-1][0] - s[-61][0]) * (1 - 2 * case["side"])
            records.append(e)
        data[w] = records

    keys = sorted({key for rows in data.values() for r in rows if r for key in r})
    arrays = {
        w: np.array([[r[k] if r else 0 for k in keys] for r in records], dtype=int)
        for w, records in data.items()
    }
    valid = {w: np.array([r is not None for r in records]) for w, records in data.items()}
    result = {"counts": {}, "changes": {}}
    for w, v in arrays.items():
        result["counts"][w] = {
            "n": int(valid[w].sum()),
            "events": dict(zip(keys, v.sum(axis=0).tolist(), strict=True)),
        }
    for a, b in [("g", "c"), ("c", "u"), ("u", "j"), ("j", "g"), ("two", "u"), ("other", "u")]:
        if a not in data or b not in data:
            continue
        ok = valid[a] & valid[b]
        v = (arrays[a] - arrays[b])[ok]
        mass = weights[:, ok].sum(1)
        assert mass.min() > 0
        lower, upper = np.quantile((weights[:, ok] @ v) / mass[:, None], [0.025, 0.975], axis=0)
        result["changes"][a + "-" + b] = {
            "n": int(sum(ok)),
            "events": dict(zip(keys, np.stack([v.mean(0), lower, upper], axis=1).tolist(), strict=True)),
        }
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:-1]), sys.argv[-1])
