"""Verify both players' switches and measure gains against the same network."""

import json
import runpy
import sys
from hashlib import sha256
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def verify(p, tag, cfg, options, tuner):
    folder = Path("data/matches", p["folders"][tag])
    m = read(folder / "manifest.json")
    [inv] = read(folder / "invocations.json")
    assert inv["runner"] == {"version": p["runner"], "sha256": p["runner_sha256"]}
    assert inv["target_pairs"] == p["openings"] == len(list((folder / "pairs").glob("*.json")))
    assert inv["cpu"]["logical_cores"] == m["concurrency"] == cfg[tag][0]
    assert m["mode"] == {"kind": "elo"} and not m["ponder"]
    assert m["rules_source"] == p["rules"] and m["seed"] == p["seed"]
    assert m["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    assert m["max_ply"] == p["max_ply"]
    left, right = p["labels"][tag]
    assert left == right
    digest = p["converted_sha256"][left]
    ref = p["reference"][tag]
    assert ref == {"c": 15, "g": 0}[left]
    changed = p["switched"][tag]
    assert changed in (1, 2, 4, 8, 15) and p["mask"][tag] == ref ^ changed
    for role, mask in [("candidate", ref ^ changed), ("baseline", ref)]:
        spec = m[role]
        assert m["engine_threads"][role] == p["threads"] and m["hash_mb"][role] == p["hash_mb"]
        assert spec["limit"] == {"kind": "fixed", "nodes": p["nodes"], "depth": None}
        ident = spec["identity"]
        assert Path(ident["program"]).name == tuner.name and ident["kind"] == "command"
        assert ident["protocol"] == "usi" and ident["args"] == ["--protocol", "usi"]
        (ev, path), *params = spec["options"]
        assert ev == "EvalFile" and spec["network_sha256"] == digest
        assert Path(path).name == digest + ".bin" and params == options[mask]
    assert m["candidate"]["identity"] == m["baseline"]["identity"]


def summary(p, records):
    groups = {(p["labels"][k][0], p["switched"][k]) for k in records}
    assert groups == {(w, g) for w in ("c", "g") for g in (1, 2, 4, 8, 15)}
    assert len(records) == len(groups)
    common = [
        i
        for i in range(p["openings"])
        if all(a["scores"][i] is not None for a in records.values())
    ]
    if len(common) < 2:
        raise ValueError("too few common pairs")
    z = NormalDist().inv_cdf(1 - 0.025 / len(records))
    results = {}
    for k, a in records.items():
        scores = [a["scores"][i] - 0.5 for i in common]
        avg = mean(scores)
        half = z * stdev(scores) / sqrt(len(scores))
        results[k] = {
            "gain": avg,
            "interval": [avg - half, avg + half],
            "bounds": [mean(a[t]) - 0.5 for t in ("lower", "upper")],
        }
    return {"common": [i + 1 for i in common], "z": z, "results": results}


def main(base, study, work, tuner, tags):
    p = read(Path(__file__).with_name("policy.json"))
    jobs = read(work / "allocation.json")["jobs"]
    methods = runpy.run_path(str(study / "decompose.py"))
    convert = methods["SET"]
    result = runpy.run_path(str(base / "direct-screlu-evaluation-ordering/analyze.py"))["result"]
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    groups, defaults = convert["settings"](base)
    assert convert["declared"](tuner) == defaults
    options = [convert["options"](groups, i) for i in range(16)]
    if tags:
        for k in tags:
            verify(p, k, jobs, options, tuner)
            stats = methods["measure"](p, k, result)
            with (work / k / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(k, stats["wdl"], stats["rate"])
    else:
        rows = {k: read(work / k / "checked.json") for k in p["new_runs"]}
        print(json.dumps(summary(p, rows), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:5]), sys.argv[5:])
