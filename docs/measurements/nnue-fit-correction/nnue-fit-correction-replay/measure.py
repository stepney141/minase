"""Recount six fixed-budget matches from the pairs, including the discarded ones for activity.

Run from the directory containing data/matches. Pass the path of the mobility
binary built from direct-screlu-piece-mobility/replay.rs as the only argument.
"""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

HERE = Path(__file__).resolve().parent
ADHOC = HERE.parents[1] / "adhoc"
RUNNER = "84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb"


def read(path):
    return json.loads(path.read_bytes())


def estimate(bins):
    """Use sample variance of the complete pairs, with a two-sided family error of 0.05."""
    scores = [i / 4 for i, n in enumerate(bins) for _ in range(n)]
    value = mean(scores)
    half = NormalDist().inv_cdf(1 - 0.05 / 12) * stdev(scores) / sqrt(len(scores))
    return dict(rate=value, interval=[value - half, value + half])


def match(trial, spec, ref, point):
    name = trial["name"]
    d = Path("data/matches") / name
    m = read(d / "manifest.json")
    status = read(d / "summary.json")
    if status["invocation_active"] or status["interrupted"]:
        raise ValueError(name)
    [call] = read(d / "invocations.json")
    if call["runner"]["sha256"] != RUNNER or call["target_pairs"] != spec["pairs"]:
        raise ValueError(name)
    if (
        m["mode"] != {"kind": "elo"}
        or m["max_ply"] != spec["max_ply"]
        or m["ponder"]
        or m["seed"] != spec["seed"]
        or m["rules_source"] != spec["rules"]
        or m["canonical_rules"] != ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    ):
        raise ValueError(name)
    fit = read(HERE / f"gen{trial['generation']}.json")
    nets = {"candidate": fit["outputs"][trial["output"]], "baseline": fit["base"]}
    for side, digest in nets.items():
        a = m[side]
        [[key, path]] = a["options"]
        if (
            key != "EvalFile"
            or Path(path).name != digest + ".bin"
            or a["network_sha256"] != digest
            or a["identity"]["kind"] != "commit"
            or a["identity"]["args"] != []
            or a["identity"]["hash"] != spec["engine"]
            or a["identity"]["sha256"] != spec["binary"]
            or a["limit"] != {"kind": "fixed", "nodes": spec["nodes"], "depth": None}
            or m["engine_threads"][side] != spec["threads"]
            or m["hash_mb"][side] != spec["hash_mb"]
        ):
            raise ValueError((name, side))
    if len(list((d / "pairs").glob("*.json"))) != spec["pairs"]:
        raise ValueError(name)
    bins = [0] * 5
    wdl = [0] * 3
    dropped = []
    for number in range(1, spec["pairs"] + 1):
        pair = read(d / "pairs" / f"{number:020}.json")
        games = pair["games"]
        fingerprint = (
            pair["pair_seed"],
            pair["opening"],
            [(g["candidate_seed"], g["baseline_seed"]) for g in games],
        )
        if (
            pair["pair_number"] != number
            or [g["candidate_color"] for g in games] != ["black", "white"]
            or ref.setdefault(number, fingerprint) != fingerprint
        ):
            raise ValueError((name, number))
        scores = [point(g) for g in games]
        value = None if None in scores else sum(scores)
        if value != pair["category"]:
            raise ValueError((name, number, scores))
        if value is None:
            dropped.append(number)
        else:
            bins[value] += 1
            for score in scores:
                wdl[2 - score] += 1
    return dict(wdl=wdl, bins=bins, dropped=dropped, **estimate(bins))


def main(replay):
    spec = read(HERE / "matrix.json")
    point = runpy.run_path(str(ADHOC / "direct-screlu-combined-vs-v350-stc/fixed.py"))["point"]
    trace = runpy.run_path(str(ADHOC / "direct-screlu-piece-selection/activity.py"))["trace"]
    metric = runpy.run_path(
        str(
            ADHOC.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    result = {}
    ref = {}
    for trial in spec["trials"]:
        name = trial["name"]
        row = match(trial, spec, ref, point)
        row["activity"] = trace(
            metric, ADHOC / "direct-screlu-piece-mobility", replay, name, spec["pairs"]
        )["sides"]
        result[name] = row
    if len(result) != 6:
        raise ValueError("expected six different matches")
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    [mobility] = sys.argv[1:]
    main(mobility)
