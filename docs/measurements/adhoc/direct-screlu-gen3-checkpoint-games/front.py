"""Recount first material leads without credits for capturing unpromoted P and I."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, median, stdev


def scan(api, price, moves, start, levels):
    board = api["parse_board"](api["START"])
    first, changed = {}, {}
    total = credit = 0
    for ply, move in enumerate(moves):
        role = ply % 2
        sign = 1 - 2 * role
        if ply == start:
            total = credit = 0
        if ply >= start:
            for level in levels:
                if sign * total >= level:
                    first.setdefault(level, (role, ply, sign * total, sign * credit))
                if sign * (total - credit) >= level:
                    changed.setdefault(level, (role, ply))
        src, *route = [
            (int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)
        ]
        piece, owner, promoted = board.pop(src)
        assert owner == role and len(route) in (1, 2)
        for dest in route:
            if dest not in board:
                continue
            victim, enemy, raised = board.pop(dest)
            assert enemy != owner
            amount = sign * price(victim.upper(), raised)
            total += amount
            if victim in ("p", "i") and not raised:
                credit += amount
        if move.endswith("+"):
            assert not promoted
            total += sign * (price(piece.upper(), True) - price(piece.upper(), False))
            promoted = True
        board[route[-1]] = (piece, owner, promoted)
    return first, changed


def readings(folder, scores, api, price, levels, judge):
    engine = judge["replay"](folder, scores, judge["file"])
    out = {}
    for (pair, j), (score, hits) in engine.items():
        record = json.loads((folder / "pairs" / f"{pair:020}.json").read_bytes())
        opening = record["opening"]["moves"]
        turns = record["games"][j]["turns"]
        moves = opening + [t["response"]["usi"] for t in turns]
        first, changed = scan(api, price, moves, len(opening), levels)
        assert {k: v[0] ^ j for k, v in first.items()} == {
            k: v for k, v in hits.items() if k in levels
        }
        out[pair, j] = score, first, changed
    return out


def summarize(runs, level, tests):
    shared = sorted({i for i, _ in runs[0].keys() & runs[1].keys()})
    points = []
    counts = [[[0] * 3 for _ in range(3)] for _ in range(2)]
    groups = [[[], []], [[], []]]
    for i in shared:
        changes = []
        for series in runs:
            for j in (0, 1):
                score, original, adjusted = series[i, j]
                leaders = [
                    hits[level][0] ^ j if level in hits else 2
                    for hits in (original, adjusted)
                ]
                for mode, k in enumerate(leaders):
                    counts[mode][k][2 - score] += 1
                if level in original:
                    color, ply, margin, credit = original[level]
                    assert color == ply % 2 and margin >= level
                    k = leaders[0]
                    kept = (margin - credit) >= level
                    if kept:
                        assert adjusted[level][1] <= ply
                    groups[k][int(kept)].append(
                        (score if k == 0 else 2 - score, ply, credit)
                    )
                changes.append([1, -1, 0][leaders[1]] - [1, -1, 0][leaders[0]])
        points.append(mean(changes))
    delta = mean(points)
    radius = NormalDist().inv_cdf(1 - 0.025 / tests) * stdev(points) / sqrt(len(points))

    def describe(rows):
        scores, turns, credits = [[r[k] for r in rows] for k in range(3)]
        return {
            "wdl": [scores.count(x) for x in (2, 1, 0)],
            "ply": median(turns) if turns else None,
            "credit": median(credits) if credits else None,
        }

    return {
        "n": len(shared),
        "counts": counts,
        "groups": [[describe(row) for row in role] for role in groups],
        "change": [delta, delta - radius, delta + radius],
    }


def study(src, base, binary, cases):
    policy = json.loads((src / "front.json").read_bytes())
    levels = policy["levels"]
    assert len(set(cases)) == len(cases) and set(cases) <= set(policy["cases"])
    plan = json.loads((src / "combined.json").read_bytes())
    rules = runpy.run_path(str(src / "compare.py"))
    judge = {"replay": runpy.run_path(str(src / "ahead.py"))["replay"], "file": binary}
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    price = runpy.run_path(
        str(
            base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
        )
    )["value"]
    assert price("P", False) == 100 and price("I", False) == 125
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    tags = {k: [v["run"] for v in plan["assignments"][k]] for k in cases}
    plan["folders"] = {z: plan["folders"][z] for keys in tags.values() for z in keys}
    scores = rules["collect"](plan, check, point)
    result = {}
    for key, ids in tags.items():
        assert len(ids) == 2
        rows = [
            readings(
                Path("data/matches", plan["folders"][z]),
                scores[z],
                api,
                price,
                levels,
                judge,
            )
            for z in ids
        ]
        result[key] = {
            t: summarize(rows, t, len(levels) * len(policy["cases"])) for t in levels
        }
    return result


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    path = Path(__file__).parent
    spec = json.loads((path / "front.json").read_bytes())
    print(
        json.dumps(
            study(path, Path(sys.argv[1]), sys.argv[2], spec["cases"]),
            allow_nan=False,
            indent=2,
        )
    )
