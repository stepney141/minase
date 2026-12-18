"""Compare schedule lengths at two seeds on one set of Generation 1 teachers."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def settings(plan, tag, check):
    folder = Path("data/matches", plan["folders"][tag])
    version = plan["sensitivity"] if tag in plan["sensitivity"]["different_search"] else plan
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
    n = plan["openings"]
    if set(scores) != set(plan["folders"]) or any(len(v) != n for v in scores.values()):
        raise ValueError("wrong number of contests or openings")
    common = [i for i in range(n) if all(values[i] is not None for values in scores.values())]
    subset = [i for i in common if i + 1 not in plan["excluded_starts"]]
    if len(common) < 2 or not subset:
        raise ValueError("insufficient complete openings")
    z = NormalDist().inv_cdf(1 - plan["alpha"] / (2 * plan["family"]))

    def summarize(terms):
        def value(i, direction=0):
            result = 0
            for k, weight in terms:
                score = scores[k][i]
                if score is None:
                    if direction == 0:
                        raise ValueError((k, i))
                    result += direction * abs(weight) / 2
                else:
                    result += weight * (score - 0.5)
            return result

        obs = [value(i) for i in common]
        m = mean(obs)
        half = z * stdev(obs) / sqrt(len(obs))
        return {
            "estimate": m,
            "interval": [m - half, m + half],
            "bounds": [mean(value(i, sign) for i in range(n)) for sign in [-1, 1]],
            "subset": mean(value(i) for i in subset),
        }

    series = {"g": [1, 0], "v": [0, 1], "change": [-1, 1]}
    estimates = {}
    for target, coefficients in plan["weights"].items():
        estimates[target] = {}
        for which, signs in series.items():
            terms = [
                (k, c * s)
                for pair, c in zip(plan["pairs"], coefficients, strict=True)
                for k, s in zip(pair, signs, strict=True)
                if c * s
            ]
            estimates[target][which] = summarize(terms)
    if sum(map(len, estimates.values())) != plan["family"]:
        raise ValueError("incorrect adjustment")
    return {
        "z": z,
        "common": [i + 1 for i in common],
        "subset": [i + 1 for i in subset],
        "scores": {k: mean(row[i] for i in common) for k, row in scores.items()},
        "estimates": estimates,
    }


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
