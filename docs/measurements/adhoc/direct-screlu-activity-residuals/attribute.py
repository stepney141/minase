"""Attribute changes in early activity and score on the same paired openings."""

import json
import runpy
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

GROUPS = (1, 2, 4)


def score(row):
    result = row["outcome"]
    match result["kind"]:
        case "adjudicated_win":
            assert result["winner"] in ("black", "white")
            return float(result["winner"] == row["candidate"])
        case "adjudicated_draw":
            return 0.5
        case "cutoff":
            assert row["plies"] == 4096 and not row["valid"]
            return None
        case _:
            raise ValueError(result)


def estimate(values):
    n = len(values)
    center = mean(values)
    se = stdev(values) / sqrt(n)
    span = NormalDist().inv_cdf(1 - 0.05 / 24) * se
    return {"mean": center, "se": se, "adjusted": [center - span, center + span]}


def contrasts():
    terms = {"gap": {0: -1, 7: 1}}
    for bit in GROUPS:
        effect = {}
        for prior in range(8):
            if prior & bit:
                continue
            high = prior | bit
            # All six orders: a first or last position occurs twice, either middle once.
            mass = 1 / 6 if prior.bit_count() == 1 else 1 / 3
            effect[prior] = -mass
            effect[high] = mass
            terms[f"{prior}-{high}"] = {prior: -1, high: 1}
        terms[str(bit)] = effect
    return terms


def analyze(series):
    assert set(series) == set(range(8))
    keep = []
    totals = {}
    for i in range(200):
        if all(series[k][j][1] is not None for k in series for j in (2 * i, 2 * i + 1)):
            keep.append(i)
    assert len(keep) > 1
    for k, rows in series.items():
        assert len(rows) == 400
        aggregate = Counter()
        for obs, _ in rows:
            aggregate.update(obs)
        aggregate["score"] = mean(rows[j][1] for i in keep for j in (2 * i, 2 * i + 1))
        aggregate["missing"] = sum(s is None for _, s in rows)
        totals[k] = dict(aggregate)

    output = {}
    sample = {}
    for sign, coef in contrasts().items():
        assert abs(sum(coef.values())) < 1e-12
        inactive = []
        lower = []
        upper = []
        for i in range(200):
            effect = lo = hi = 0
            for k, w in coef.items():
                for obs, s in series[k][2 * i : 2 * i + 2]:
                    effect += w * obs["any"] / 2
                    if s is None:
                        lo += min(w, 0) / 2
                        hi += max(w, 0) / 2
                    else:
                        lo += w * s / 2
                        hi += w * s / 2
            inactive.append(effect)
            lower.append(lo)
            upper.append(hi)
        assert all(lower[i] == upper[i] for i in keep)
        points = [lower[i] for i in keep]
        sample[sign] = (inactive, points)
        output[sign] = {
            "inactive": estimate(inactive),
            "score": estimate(points),
            "bounds": [mean(lower), mean(upper)],
        }
    for j in (0, 1):
        a, b, h = (sample[str(bit)][j] for bit in GROUPS)
        assert all(
            abs(x + y + z - v) < 1e-11 for x, y, z, v in zip(a, b, h, sample["gap"][j], strict=True)
        )
    return {
        "dropped": [i + 1 for i in range(200) if i not in keep],
        "totals": totals,
        "effects": output,
    }


def run(base, folder, studies):
    plan = json.loads((studies / "combined.json").read_bytes())
    jobs = json.loads((studies / "allocation.json").read_bytes())["jobs"]
    tools = base / "adhoc/direct-screlu-piece-mobility"
    trend = runpy.run_path(str(base / "adhoc/direct-screlu-generation-matches/trend.py"))
    activity = runpy.run_path(str(base / "adhoc/direct-screlu-square-activity/compare.py"))
    api = runpy.run_path(
        str(base / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py")
    )
    order = None
    config = None
    data = {"g": {}, "j": {}}
    for tag, (label, rival) in plan["labels"].items():
        name = plan["folders"][tag]
        actual = trend["settings"](plan, jobs, tag, Path("data/matches") / name)
        if config is None:
            config = actual
        assert actual == config
        moves, activity_rows = activity["observations"](api, tools, name, folder)
        if order is None:
            order = moves
        assert moves == order and all(order[i][0] == order[i + 1][0] for i in range(0, 400, 2))
        b = plan["mask"][tag]
        assert label == ("avg" if b == 0 else "c" if b == 7 else f"f{b}")
        assert b not in data[rival]
        rows = [json.loads(line) for line in (folder / (name + ".jsonl")).read_bytes().splitlines()]
        data[rival][b] = list(zip(activity_rows, map(score, rows), strict=True))
    return {r: analyze(series) for r, series in data.items()}


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(run(*map(Path, sys.argv[1:])), sort_keys=True, allow_nan=False))
