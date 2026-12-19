"""Verify every opening, seed and stop reason, then compare scores with paired errors."""

import json
import sys
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import mean, stdev

ROLES = ("candidate", "baseline")


def load(f):
    return json.loads(f.read_bytes())


def settings(plan, jobs, k, folder):
    config = load(folder / "manifest.json")
    [call] = load(folder / "invocations.json")
    assert call["runner"] == {
        "version": plan["runner"],
        "sha256": "84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb",
    }
    assert call["target_pairs"] == plan["openings"]
    assert config["seed"] == plan["seed"] and config["mode"] == {"kind": "elo"}
    assert config["rules_source"] == "lishogi" and not config["ponder"]
    assert config.pop("concurrency") == jobs[k][0] and config["max_ply"] == 4096
    for role, label in zip(ROLES, plan["labels"][k], strict=True):
        spec = config[role]
        assert config["hash_mb"][role] == plan["hash_mb"]
        assert config["engine_threads"][role] == plan["threads"]
        assert spec["limit"] == {"kind": "fixed", "nodes": plan["nodes"], "depth": None}
        assert spec["identity"]["hash"] == plan["commit"]
        assert (
            spec["identity"]["sha256"]
            == "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"
        )
        net = plan["direct"] if label == "direct" else plan["converted_sha256"][label]
        assert spec.pop("network_sha256") == net
        [(key, path)] = spec.pop("options")
        assert key == "EvalFile" and Path(path).name == net + ".bin"
    return config


def comparison(a, b):
    kept = [(x, y) for x, y in zip(a, b, strict=True) if x is not None and y is not None]
    delta = [x - y for x, y in kept]
    m = mean(delta)
    half = 1.96 * stdev(delta) / sqrt(len(delta))
    return dict(
        pairs=len(delta),
        means=list(map(mean, zip(*kept, strict=True))),
        difference=m,
        interval=[m - half, m + half],
    )


def report(plan, jobs):
    assert jobs[plan["existing"]][0] == plan["concurrency"] and set(jobs) == set(plan["labels"])
    runs = {k: Path("data/matches") / v for k, v in plan["folders"].items()}
    ref = settings(plan, jobs, "gc3", runs["gc3"])
    assert all(settings(plan, jobs, k, d) == ref for k, d in runs.items())
    totals = {k: [Counter(), Counter()] for k in runs}
    points = {k: [] for k in runs}
    for n in range(1, plan["openings"] + 1):
        records = {k: load(d / "pairs" / f"{n:020d}.json") for k, d in runs.items()}
        first = records["gc3"]
        for k, r in records.items():
            assert r["pair_number"] == n and r["pair_seed"] == first["pair_seed"]
            assert r["opening"] == first["opening"]
            for g, o, color in zip(r["games"], first["games"], ("black", "white"), strict=True):
                assert g["candidate_color"] == color
                for j, s in enumerate(ROLES):
                    assert g[s + "_seed"] == o[s + "_seed"]
                    totals[k][j]["cpu"] += g[s + "_cpu_time_ns"]
                for t in g["turns"]:
                    assert t["stop_reason"] == "nodes"
                    cnt = totals[k][int(t["side"] != color)]
                    cnt["moves"] += 1
                    cnt["depth"] += t["evaluation"]["depth"]
            c = r["category"]
            points[k].append(None if c is None else c / 4)
    efforts = {
        k: [
            dict(
                moves=x["moves"], depth=x["depth"] / x["moves"], cpu_ms=x["cpu"] / x["moves"] / 1e6
            )
            for x in v
        ]
        for k, v in totals.items()
    }
    rates = {k: mean(x for x in v if x is not None) for k, v in points.items()}
    paired = {
        a + "-" + b: comparison(points[a], points[b])
        for a, b in (("gc1", "gc2"), ("gc2", "gc3"), ("gc1", "gc3"))
    }
    print(json.dumps(dict(effort=efforts, rates=rates, paired=paired), indent=2, allow_nan=False))


if __name__ == "__main__":
    report(load(Path(sys.argv[1])), load(Path(sys.argv[2]))["jobs"])
