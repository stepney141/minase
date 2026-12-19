"""Check completed depths and score differences on common openings against v3.6.0."""

import json
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def check(study, tag):
    folder, limit = study["trials"][tag]
    base = Path("data/matches") / folder
    settings = read(base / "manifest.json")
    [inv] = read(base / "invocations.json")
    assert (
        inv["target_pairs"]
        == study["pairs"]
        == len(list((base / "pairs").glob("*.json")))
    )
    assert (
        settings["mode"] == {"kind": "elo"}
        and settings["rules_source"] == study["rules"]
    )
    assert settings["seed"] == study["seed"] and settings["max_ply"] == study["max_ply"]
    assert settings["ponder"] == study["ponder"]
    for role in ("candidate", "baseline"):
        spec = settings[role]
        assert settings["engine_threads"][role] == study["threads"]
        assert settings["hash_mb"][role] == study["hash_mb"]
        assert spec["limit"] == {"kind": "fixed", "nodes": limit, "depth": None}
        assert spec["identity"]["hash"] == study[role]
        assert spec["network_sha256"] == Path(study[role + "_net"]).stem
    return base


def describe(study, tag):
    base = check(study, tag)
    counts = [
        Counter(total=0, nodes=0, depth=0, missing=0, sum_depth=0) for _ in range(2)
    ]
    observations = []
    fingerprints = []
    for n in range(1, study["pairs"] + 1):
        pair = read(base / "pairs" / f"{n:020d}.json")
        assert pair["pair_number"] == n
        observations.append(pair["category"])
        fingerprints.append(
            [pair[k] for k in ("pair_seed", "opening")]
            + [[g["candidate_seed"], g["baseline_seed"]] for g in pair["games"]]
        )
        for game, side in zip(pair["games"], ("black", "white"), strict=True):
            assert game["candidate_color"] == side
            for t in game["turns"]:
                c = counts[int(t["side"] != side)]
                c["total"] += 1
                assert t["stop_reason"] in ("depth", "nodes")
                c[t["stop_reason"]] += 1
                e = t["evaluation"]
                if t["stop_reason"] == "depth":
                    assert e["depth"] == 256
                if e is None:
                    assert t["completed_time_ms"] is None
                    c["missing"] += 1
                else:
                    c["sum_depth"] += e["depth"]
    if tag == "d58":
        comparison = check(study, "d57")
        joint = []
        for n, (fp, obs) in enumerate(zip(fingerprints, observations, strict=True), 1):
            pair = read(comparison / "pairs" / f"{n:020d}.json")
            assert pair["pair_number"] == n
            assert fp == [pair[k] for k in ("pair_seed", "opening")] + [
                [g["candidate_seed"], g["baseline_seed"]] for g in pair["games"]
            ]
            if obs is not None and pair["category"] is not None:
                joint.append((obs / 4, pair["category"] / 4))
        diff = [x - y for x, y in joint]
        mean_delta = mean(diff)
        half = 1.96 * stdev(diff) / sqrt(len(diff))
        effect = {
            "pairs": len(diff),
            "rates": list(map(mean, zip(*joint, strict=True))),
            "delta": mean_delta,
            "interval": [mean_delta - half, mean_delta + half],
        }
    else:
        effect = None
    return {"counts": counts, "comparison": effect}


if __name__ == "__main__":
    policy = read(Path(__file__).with_name("study.json"))
    print(json.dumps(describe(policy, sys.argv[1]), allow_nan=False))
