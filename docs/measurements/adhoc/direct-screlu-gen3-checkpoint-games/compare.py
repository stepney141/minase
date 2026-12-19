"""Compare schedule lengths and checkpoint choices at two seeds on Generation 3 teachers."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def settings(plan, tag, check):
    folder = Path("data/matches", plan["folders"][tag])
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
            or identity["sha256"] != plan["binary"]
            or name != "EvalFile"
            or Path(net).name != plan["converted_sha256"][key] + ".bin"
        ):
            raise ValueError((folder, role))
        trial[role] = plan["commit"]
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
            row.append(values)
        scores[tag] = row
    return scores


def summarize(terms, scores, n, family):
    # A half point per draw. A pair score is already divided by its maximum of four.
    if any(r.get("reason") == "loss" for _, r in terms):
        return {"status": "loss"}
    factors = {}
    for weight, part in terms:
        if part.get("reason") == "identical":
            continue
        tag = part["run"]
        factors[tag] = factors.get(tag, 0) + weight
    observations = []
    excluded = []
    low = high = 0.0
    for i in range(n):
        seen = True
        score = 0
        for tag, weight in factors.items():
            for x in scores[tag][i]:
                if x is None:
                    seen = False
                    low -= abs(weight) / 4
                    high += abs(weight) / 4
                else:
                    assert x in (0, 1, 2)
                    score += weight * (x - 1) / 4
        low += score
        high += score
        if seen:
            observations.append(score)
        else:
            excluded.append(i + 1)
    assert len(observations) >= 2
    m = mean(observations)
    se = stdev(observations) / sqrt(len(observations))

    def interval(k):
        margin = NormalDist().inv_cdf(1 - 0.025 / k) * se
        return [m - margin, m + margin]

    return {
        "status": "measured" if factors else "identical",
        "estimate": m,
        "excluded": excluded,
        "bounds": [low / n, high / n],
        "interval": interval(1),
        "adjusted": interval(family),
    }


def compare(plan, scores):
    n = plan["openings"]
    cases = plan["assignments"]
    assert set(scores) == set(plan["new_runs"]) == set(plan["labels"])
    assert n == 200 and all(len(p) == n for p in scores.values())
    assert all(len(pair) == 2 for row in scores.values() for pair in row)
    effects = {k: [(1, k)] for k in cases}
    effects["gap"] = [(1, "fastc"), (-1, "slowc")]
    extra = ("middle", "fastc", "slowc", "gap")
    assert len(effects) == 12 and set(extra).issubset(effects)
    result = {}
    for name, terms in effects.items():
        k = 4 if name in extra else 8
        by_seed = [[(sign, cases[label][j]) for sign, label in terms] for j in range(2)]
        both = [(s / 2, r) for seed in by_seed for s, r in seed]
        result[name] = {
            "both": summarize(both, scores, n, k),
            "seeds": [summarize(seed, scores, n, k) for seed in by_seed],
        }
    return result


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
