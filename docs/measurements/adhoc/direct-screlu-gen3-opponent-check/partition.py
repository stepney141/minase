"""Partition a score discrepancy by the first lead, using all games."""

import json
import runpy
import sys
from math import isclose, sqrt
from pathlib import Path
from statistics import NormalDist, stdev

MATCHES = ("ME", "MC", "EC")
GROUPS = ("depends", "remains", "neither")


def bucket(row, j, threshold):
    score, hits, _ = row
    assert score in (0, 1, 2)
    if threshold not in hits:
        return "neither", 2, score
    side, ply, margin, credit = hits[threshold]
    assert side == ply % 2 and margin >= threshold
    return ("depends" if margin - credit < threshold else "remains"), side ^ j, score


def split(rows, n, threshold):
    # Each cell stores the sum of twice the centered scores on one opening.
    clusters = [{k: [0] * 3 for k in MATCHES} for _ in range(n)]
    counts = {k: {g: [[0] * 3 for _ in range(3)] for g in GROUPS} for k in MATCHES}
    for k in MATCHES:
        assert len(rows[k]) == 2 * n
        for i in range(n):
            for j in range(2):
                g, leader, s = bucket(rows[k][i + 1, j], j, threshold)
                counts[k][g][leader][2 - s] += 1
                clusters[i][k][GROUPS.index(g)] += s - 1
    totals = {k: [sum(c[k][a] for c in clusters) for a in range(3)] for k in MATCHES}

    def differences(drop):
        z = {
            k: [
                (v - (drop[k][a] if drop else 0)) / (4 * (n - int(drop is not None)))
                for a, v in enumerate(totals[k])
            ]
            for k in MATCHES
        }
        p, x, y = (sum(z[k]) + 0.5 for k in MATCHES)
        assert 0 < x < 1 and 0 < y < 1
        d = x * (1 - y) + y * (1 - x)
        parts = [
            a - (b - c) / (2 * d)
            for a, b, c in zip(*(z[k] for k in MATCHES), strict=True)
        ]
        assert isclose(sum(parts), p - x * (1 - y) / d, abs_tol=1e-12)
        return parts

    estimate = differences(None)
    deleted = [differences(c) for c in clusters]
    critical = NormalDist().inv_cdf(1 - 0.025 / 6)
    result = {}
    for index, g in enumerate(GROUPS):
        err = stdev(row[index] for row in deleted) * (n - 1) / sqrt(n)
        radius = critical * err
        r = estimate[index]
        result[g] = [r, r - radius, r + radius]
    return {"by_leader": counts, "components": result}


def study(base, binary):
    src = base / "direct-screlu-gen3-checkpoint-games"
    study_dir = Path(__file__).parent
    extra = base / "direct-screlu-gen3-reference"
    design = json.loads((study_dir / "leads.json").read_bytes())
    join = runpy.run_path(
        str(base / "direct-screlu-gen3-crossed-schedules/compare.py")
    )["joined"]
    plan = join(*(json.loads((d / "combined.json").read_bytes()) for d in (src, extra)))
    assert (
        plan["seed"] == design["seed"] and plan["openings"] == design["openings"] == 200
    )
    assert design["levels"] == [1500, 3000] and set(design["trials"]) == set(MATCHES)
    labels = {"M": "slow1b6", "E": "slow1b3", "C": "c"}
    for match, tag in design["trials"].items():
        assert [labels[ch] for ch in match] == plan["labels"][tag]
    plan["folders"] = {tag: plan["folders"][tag] for tag in design["trials"].values()}
    readings = runpy.run_path(str(src / "front.py"))["readings"]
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
    scores = runpy.run_path(str(src / "compare.py"))["collect"](plan, check, point)
    rows = {
        k: readings(
            Path("data/matches", plan["folders"][tag]),
            scores[tag],
            api,
            price,
            design["levels"],
            judge,
        )
        for k, tag in design["trials"].items()
    }
    return {t: split(rows, design["openings"], t) for t in design["levels"]}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    print(json.dumps(study(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
