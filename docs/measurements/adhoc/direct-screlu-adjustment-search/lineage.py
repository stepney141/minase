"""Trace the change from the tuned weights to the corrected network on common openings."""

import json
import runpy
import sys
from pathlib import Path
from statistics import NormalDist

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def moves(file):
    pair = read(file)
    for game in pair["games"]:
        del game["wall_time_ns"]
        for side in ("candidate", "baseline"):
            del game[side + "_cpu_time_ns"], game[side + "_peak_rss_bytes"]
        for turn in game["turns"]:
            del turn["think_time_ns"], turn["completed_time_ms"]
    return pair


def repeat(first, second):
    a, b = [Path("data/matches", d) for d in (first, second)]
    assert a != b
    manifests = [read(d / "manifest.json") for d in (a, b)]
    jobs = [m.pop("concurrency") for m in manifests]
    assert manifests[0] == manifests[1]
    turns = 0
    for i in range(1, 201):
        x, y = [moves(d / "pairs" / f"{i:020d}.json") for d in (a, b)]
        assert x == y and x["pair_number"] == i, i
        turns += sum(len(g["turns"]) for g in x["games"])
    return {"concurrency": jobs, "turns": turns}


def summary(data, compare):
    nets = ("v", "u", "c", "g")
    keys = [s + m for s in nets for m in ("0", "15")]
    assert set(data) == set(keys)
    records = [data[k] for k in keys]
    z = NormalDist().inv_cdf(1 - 0.05 / 12)
    rates = {k: compare(records, [int(c == k) for c in keys], None) for k in keys}
    diffs = {}
    for a, b in [("u", "v"), ("u", "g"), ("c", "u")]:
        for m in ("0", "15"):
            weights = [int(c == a + m) - int(c == b + m) for c in keys]
            delta = compare(records, weights, z)
            assert abs(delta["mean"] - rates[a + m]["mean"] + rates[b + m]["mean"]) < 1e-12
            diffs[a + "-" + b + m] = delta
    return {"rates": rates, "differences": diffs}


def main(base, work, old):
    p = read(HERE / "policy.json")
    v = read(base / "direct-screlu-tuning-transfer/policy.json")
    earlier = read(base / "direct-screlu-two-opponents/policy.json")
    for field in ("seed", "openings", "nodes", "runner_sha256", "binary", "tuning", "existing"):
        assert p[field] == v[field]
    assert p["converted_sha256"]["j"] == v["converted_sha256"]["j"]
    result = repeat(earlier["folders"]["abuj"], p["folders"]["xau00"])
    rows = {}
    for study, folder, tags in (
        (p, work, [*p["reference"], "xau00", "xau15"]),
        (v, old, ["vpv00", "vpv15"]),
    ):
        for tag in tags:
            net, opponent = study["labels"][tag]
            assert opponent == "j"
            rows[net + str(study["mask"][tag])] = read(folder / tag / "checked.json")
    api = runpy.run_path(str(base / "direct-screlu-evaluation-ordering/analyze.py"))
    return summary(rows, api["compare"]) | {"repeat": result}


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(main(*map(Path, sys.argv[1:])), allow_nan=False, indent=2))
