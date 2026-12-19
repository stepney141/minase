"""Use a fixed common opponent to decompose the change in score."""

import json
import math
import runpy
import sys
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def joined(prior, more):
    assert set(prior["folders"]).isdisjoint(more["folders"])
    for x in (
        "seed",
        "openings",
        "nodes",
        "commit",
        "runner_sha256",
        "binary",
        "rules",
        "threads",
        "hash_mb",
        "max_ply",
    ):
        assert prior[x] == more[x]
    result = dict(prior)
    for k in ("labels", "folders", "converted_sha256", "assignments"):
        result[k] = prior[k] | more[k]
        assert all(result[k][key] == v for key, v in prior[k].items())
    result["new_runs"] = list(result["folders"])
    return result


def compare(plan, spec, scores, summarize):
    assert len(scores) == len(plan["folders"]) and set(scores) == set(plan["labels"])
    n = plan["openings"]
    assert n == 200 and all(len(v) == n for v in scores.values())
    assert all(len(pair) == 2 for v in scores.values() for pair in v)
    cases = plan["assignments"]
    result = {}
    columns = ["fastc", "fastpc", "slowlc", "slowc"]
    jobs = {"fselect": ["fselect"], "sselect": ["sselect"], "early": ["early"]}
    jobs.update({k: columns for k in spec["effects"]})
    assert len(jobs) == 11
    for name, labels in jobs.items():
        weights = [1] if len(labels) == 1 else spec["effects"][name]
        # Retain zero coefficients to use the same complete cases for all 8 effects.
        # summarize() combines aliases before computing bounds on missing results.
        terms = [
            [(w, cases[k][j]) for w, k in zip(weights, labels, strict=True)]
            for j in range(2)
        ]
        both = [(w / 2, r) for seed in terms for w, r in seed]
        result[name] = {
            "both": summarize(both, scores, n, 11),
            "seeds": [summarize(seed, scores, n, 11) for seed in terms],
        }
    for j in (None, 0, 1):
        effects = [result[k] for k in spec["effects"]]
        data = [v["both"] if j is None else v["seeds"][j] for v in effects]
        if any(v["status"] == "loss" for v in data):
            assert all(v["status"] == "loss" for v in data)
            continue
        assert all(v["excluded"] == data[0]["excluded"] for v in data)
        m = {k: v["estimate"] for k, v in zip(spec["effects"], data, strict=True)}
        assert math.isclose(m["decay"] + m["choice"], m["overall"], abs_tol=1e-15)
        assert math.isclose(
            m["fastchoice"] - m["slowchoice"], m["interaction"], abs_tol=1e-15
        )
    cells = []
    for seeds in ((0,), (1,), (0, 1)):
        effect = (
            result["overall"]["both"]
            if len(seeds) == 2
            else result["overall"]["seeds"][seeds[0]]
        )
        if effect["status"] == "loss":
            cells.append(None)
            continue
        complete = [i for i in range(n) if i + 1 not in effect["excluded"]]
        rates = []
        for label in columns:
            total = sum(
                sum(scores[cases[label][j]["run"]][i]) for j in seeds for i in complete
            )
            rates.append(total / (4 * len(seeds) * len(complete)))
        assert math.isclose(rates[0] - rates[3], effect["estimate"], abs_tol=1e-15)
        cells.append({"mean": rates, "n": len(complete)})
    return {"effects": result, "cells": cells}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    source, previous = map(Path, sys.argv[1:])
    folder = Path(__file__).parent
    core = runpy.run_path(str(previous / "compare.py"))
    plan = joined(read(previous / "combined.json"), read(folder / "combined.json"))
    check = runpy.run_path(
        str(source / "direct-screlu-integrated-vs-v360-nodes20000" / "depths.py")
    )["check"]
    point = runpy.run_path(
        str(source / "direct-screlu-combined-vs-v350-stc" / "fixed.py")
    )["point"]
    scores = core["collect"](plan, check, point)
    spec = read(folder / "followup.json")
    print(
        json.dumps(
            compare(plan, spec, scores, core["summarize"]), allow_nan=False, indent=2
        )
    )
