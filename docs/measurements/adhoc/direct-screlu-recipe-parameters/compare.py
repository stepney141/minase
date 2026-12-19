"""Compare six network matchups with two common sets of search parameters."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def settings(plan, tag, check):
    folder = Path("data/matches", plan["folders"][tag])
    version = plan["sensitivity"] if tag in plan["new_runs"] else plan
    trial = dict(plan, trials={tag: (folder.name, plan["nodes"])}, pairs=plan["openings"])
    [inv] = json.loads((folder / "invocations.json").read_bytes())
    if inv["runner"] != {"version": plan["runner"], "sha256": plan["runner_sha256"]}:
        raise ValueError(folder)
    config = json.loads((folder / "manifest.json").read_bytes())
    for role, key in zip(("candidate", "baseline"), plan["labels"][tag], strict=True):
        player = config[role]
        identity = player["identity"]
        [(name, net)] = player["options"]
        if (
            identity["kind"] != "commit"
            or identity["sha256"] != version["binary"]
            or name != "EvalFile"
            or Path(net).name != plan["converted_sha256"][key] + ".bin"
        ):
            raise ValueError((folder, role))
        trial[role] = version["commit"]
        trial[role + "_net"] = net
    return check(trial, tag)


def collect(plan, check, point):
    fingerprints, scores = {}, {}
    for tag in plan["folders"]:
        directory = settings(plan, tag, check)
        row = []
        for i in range(1, plan["openings"] + 1):
            pair = json.loads((directory / "pairs" / f"{i:020d}.json").read_bytes())
            games = pair["games"]
            key = (
                pair["pair_seed"],
                pair["opening"],
                [(g["candidate_seed"], g["baseline_seed"]) for g in games],
            )
            if (
                pair["pair_number"] != i
                or fingerprints.setdefault(i, key) != key
                or [g["candidate_color"] for g in games] != ["black", "white"]
            ):
                raise ValueError((tag, i))
            values = [point(g) for g in games]
            total = None if None in values else sum(values)
            if pair["category"] != total:
                raise ValueError((tag, i, values))
            row.append(None if total is None else total / 4)
        scores[tag] = row
    return scores


def compare(plan, scores):
    tags, prior = plan["new_runs"], plan["prior"]
    if (
        set(tags) != set(prior)
        or len(tags) * 2 != plan["family"]
        or set(tags + list(prior.values())) != scores.keys()
        or any(plan["labels"][t] != plan["labels"][prior[t]] for t in tags)
    ):
        raise ValueError("unmatched runs")
    [n] = {len(row) for row in scores.values()}
    common = [i for i in range(n) if all(row[i] is not None for row in scores.values())]
    if len(common) < 2:
        raise ValueError("too few complete observations")
    tail = plan["alpha"] / 2
    z = NormalDist().inv_cdf(1 - tail / plan["family"])
    individual = NormalDist().inv_cdf(1 - tail)

    def report(values, bounds):
        avg = mean(values)
        se = stdev(values) / sqrt(len(values))
        return {
            "estimate": avg,
            "adjusted": [avg - z * se, avg + z * se],
            "individual": [avg - individual * se, avg + individual * se],
            "bounds": bounds,
        }

    def bounds(row):
        filled = sum(v for v in row if v is not None)
        return [filled / n, (filled + row.count(None)) / n]

    results = {}
    for tag in tags:
        x, y = scores[tag], scores[prior[tag]]
        both = [i for i in range(n) if x[i] is not None and y[i] is not None]
        low, high = bounds(x)
        left, right = bounds(y)
        results[tag] = {
            "original": mean(y[i] for i in common),
            "legacy": report([x[i] for i in common], [low, high]),
            "change": report([x[i] - y[i] for i in common], [low - right, high - left]),
            "available": {
                "pairs": len(both),
                "legacy": mean(x[i] for i in both),
                "original": mean(y[i] for i in both),
                "change": mean(x[i] - y[i] for i in both),
            },
        }
    return {"common": [i + 1 for i in common], "z": z, "results": results}


if __name__ == "__main__":
    script, root = sys.argv
    plan = json.loads(Path(script).with_name("combined.json").read_bytes())
    check = runpy.run_path(
        str(Path(root) / "direct-screlu-integrated-vs-v360-nodes20000" / "depths.py")
    )["check"]
    point = runpy.run_path(str(Path(root) / "direct-screlu-combined-vs-v350-stc" / "fixed.py"))[
        "point"
    ]
    print(json.dumps(compare(plan, collect(plan, check, point)), allow_nan=False, indent=2))
