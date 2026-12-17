"""Split the observed score at first material leads. No split defines a new outcome."""

import json
import runpy
import subprocess
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

CASES = ("last", "best", "recipe", "fastc", "slowc")
LEVELS = (1500, 3000)


def replay(folder, points, judge):
    jobs, inputs = [], []
    rules = ",".join(
        json.loads((folder / "manifest.json").read_bytes())["canonical_rules"]
    )
    for i, row in enumerate(points, 1):
        if None in row:
            continue
        pair = json.loads((folder / "pairs" / f"{i:020d}.json").read_bytes())
        opening = pair["opening"]["moves"]
        for j, (game, score) in enumerate(zip(pair["games"], row, strict=True)):
            assert game["candidate_color"] == ("black", "white")[j]
            moves = opening + [t["response"]["usi"] for t in game["turns"]]
            jobs.append((i, j, score))
            inputs.append(
                json.dumps({"rules": rules, "opening": len(opening), "moves": moves})
            )
    raw = subprocess.check_output([judge], text=True, input="\n".join(inputs) + "\n")
    games = {}
    for (i, j, score), line in zip(jobs, raw.splitlines(), strict=True):
        first = {}
        for color, limit, ply, lead, _, _ in json.loads(line):
            assert color == ply % 2 and lead >= limit
            first.setdefault(limit, color ^ j)
        games[i, j] = score, first
    return games


def pieces(side, score):
    # Scores in the source are twice the game points. See fixed.py.
    if side is None:
        return 0, 0, (score - 1) / 2
    expected = 1 - side
    return expected - 0.5, score / 2 - expected, 0


def summarize(a, b, limit):
    numbers = sorted({i for i, _ in a.keys() & b.keys()})
    rows = []
    counts = [[0, 0, 0] for _ in range(3)]
    for i in numbers:
        games = []
        for run in a, b:
            for j in (0, 1):
                score, first = run[i, j]
                side = first.get(limit)
                counts[2 if side is None else side][2 - score] += 1
                games.append(pieces(side, score))
        rows.append(list(map(mean, zip(*games, strict=True))))
    estimates = []
    q = NormalDist().inv_cdf(1 - 0.025 / (len(CASES) * len(LEVELS) * 3))
    for col in zip(*rows, strict=True):
        d = mean(col)
        margin = q * stdev(col) / sqrt(len(col))
        estimates.append([d, d - margin, d + margin])
    return {"n": len(numbers), "counts": counts, "components": estimates}


def analyze(src, base, judge, cases):
    plan = json.loads((src / "combined.json").read_bytes())
    methods = runpy.run_path(str(src / "compare.py"))
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    runs = {k: [arm["run"] for arm in plan["assignments"][k]] for k in cases}
    tags = sorted({tag for row in runs.values() for tag in row})
    plan["folders"] = {k: plan["folders"][k] for k in tags}
    points = methods["collect"](plan, check, point)
    records = {
        k: replay(Path("data/matches", name), points[k], judge)
        for k, name in plan["folders"].items()
    }
    return {
        k: {n: summarize(records[a], records[b], n) for n in LEVELS}
        for k, (a, b) in runs.items()
    }


if __name__ == "__main__":
    assert __debug__
    here = Path(__file__).parent
    [program] = sys.argv[1:]
    print(
        json.dumps(
            analyze(here, here.parent, program, CASES), allow_nan=False, indent=2
        )
    )
