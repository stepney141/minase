"""Measure how the two search settings compare on each of six networks."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist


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
    assert ref == (0 if left in ("g", "gf") else 15)
    assert p["switched"][tag] == 15 and p["mask"][tag] == 15 - ref
    for role, mask in [("candidate", 15 - ref), ("baseline", ref)]:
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


def summary(p, rows, compare):
    tags = {p["labels"][k][0]: k for k in rows}
    assert set(tags) == {"v", "c", "u", "uf", "g", "gf"} and len(rows) == 6
    common = [
        i + 1
        for i in range(p["openings"])
        if all(row["scores"][i] is not None for row in rows.values())
    ]
    if len(common) < 2:
        raise ValueError("too few common pairs")

    # Orient every comparison towards v2.6.0. The candidate has those
    # parameters on G and GF. On the other four the baseline has them.
    signed = {key: 1 if p["mask"][k] == 15 else -1 for key, k in tags.items()}
    contrasts = {key: {key: 1} for key in tags} | p["contrasts"]
    assert len(contrasts) == 12 and len(common) <= 200
    z = NormalDist().inv_cdf(1 - 0.025 / len(contrasts))
    series = [rows[k] for k in tags.values()] + [
        {key: [0.5] * 200 for key in ("lower", "upper", "scores")}
    ]
    results = {}
    for label, terms in contrasts.items():
        weights = dict.fromkeys(tags, 0)
        for key, value in terms.items():
            weights[key] = signed[key] * value
        stats = compare(series, [*weights.values(), -sum(weights.values())], z)
        assert stats["n"] == len(common)
        results[label] = stats
    return {"common": common, "z": z, "results": results}


def main(base, study, prior, work, tuner, tags):
    p = read(Path(__file__).with_name("policy.json"))
    previous = read(prior / "policy.json")
    for name in (
        "rules",
        "runner",
        "runner_sha256",
        "seed",
        "tuning",
        "max_ply",
        "threads",
        "nodes",
        "openings",
        "hash_mb",
        "commit",
    ):
        assert previous[name] == p[name]
    for key, digest in previous["converted_sha256"].items():
        assert p["converted_sha256"][key] == digest
    for k in p["reuse"]:
        for key in ("labels", "folders", "mask", "reference", "switched"):
            assert previous[key][k] == p[key][k]

    compare = runpy.run_path(str(base / "direct-screlu-evaluation-ordering/analyze.py"))
    if not tags:
        rows = {k: read(work / k / "checked.json") for k in p["folders"]}
        print(json.dumps(summary(p, rows, compare["compare"]), allow_nan=False, indent=2))
        return

    methods = runpy.run_path(str(study / "decompose.py"))
    convert = methods["SET"]
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    groups, defaults = convert["settings"](base)
    assert convert["declared"](tuner) == defaults
    options = [convert["options"](groups, i) for i in range(16)]
    for k in tags:
        directory = prior if k in p["reuse"] else work
        jobs = read(directory / "allocation.json")["jobs"]
        verify(p, k, jobs, options, tuner)
        stats = methods["measure"](p, k, compare["result"])
        with (work / k / "checked.json").open("x") as f:
            json.dump(stats, f, allow_nan=False, indent=2)
        print(k, stats["wdl"], stats["rate"])


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:6]), sys.argv[6:])
