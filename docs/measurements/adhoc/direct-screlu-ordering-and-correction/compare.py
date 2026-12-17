"""Compare move ordering and evaluation corrections on identical weights."""

import json
import runpy
import sys
from hashlib import sha256
from itertools import combinations
from pathlib import Path
from statistics import NormalDist


def read(path):
    return json.loads(path.read_bytes())


def switches(p, tag, options):
    order, correction = set(), set()
    for name, value in options[4]:
        if name.startswith(("Tune_History", "Tune_CaptureHistory", "Tune_Ordering")):
            order.add(name)
        elif name.startswith("Tune_Correction"):
            correction.add(name)
        else:
            raise ValueError(name)
    parts = {"ordering": order, "correction": correction, "both": order | correction}
    assert {k: len(v) for k, v in parts.items()} == p["counts"]
    subset = parts[p["subset"][tag]]
    ref = p["reference"][tag]
    assert p["switched"][tag] == 4 and ref in (0, 15)
    chosen = [row for row in options[15] if (row[0] in subset) == (ref == 0)]
    assert abs(len(chosen) - len(options[ref])) == len(subset)
    if tag in p["reuse"]:
        assert p["subset"][tag] == "both" and chosen == options[ref ^ 4]
    return {ref: options[ref], ref ^ 4: chosen}


def summary(p, records, compare):
    groups = {(p["labels"][k][0], p["subset"][k]): k for k in records}
    assert len(groups) == len(records) == 6
    assert p["openings"] == 200
    common = [
        i + 1 for i in range(200) if all(r["scores"][i] is not None for r in records.values())
    ]
    if len(common) < 2:
        raise ValueError("too few common pairs")

    # Zero coefficients retain the same set of complete openings for all contrasts.
    neutral = {key: [0.5] * 200 for key in ("scores", "lower", "upper")}
    rows = {**records, "half": neutral}
    z = NormalDist().inv_cdf(1 - 0.025 / 12)
    results = {}
    for net in ("c", "g"):
        keys = [groups[net, s] for s in ("ordering", "correction", "both")]
        for left, right in combinations([*keys, "half"], 2):
            weights = [int(k == left) - int(k == right) for k in rows]
            stats = compare(list(rows.values()), weights, z)
            assert stats["n"] == len(common)
            results[left + "-" + right] = stats
    assert len(results) == 12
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
        "converted_sha256",
        "commit",
    ):
        assert previous[name] == p[name]
    for k in p["reuse"]:
        for key in ("labels", "folders", "mask", "reference", "switched"):
            assert previous[key][k] == p[key][k]

    compare = runpy.run_path(str(base / "direct-screlu-evaluation-ordering/analyze.py"))
    if not tags:
        rows = {k: read(work / k / "checked.json") for k in p["folders"]}
        print(json.dumps(summary(p, rows, compare["compare"]), allow_nan=False, indent=2))
        return

    methods = runpy.run_path(str(study / "decompose.py"))
    verify = runpy.run_path(str(prior / "compare.py"))["verify"]
    convert = methods["SET"]
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    groups, defaults = convert["settings"](base)
    assert convert["declared"](tuner) == defaults
    options = [convert["options"](groups, i) for i in range(16)]
    for k in tags:
        directory = prior if k in p["reuse"] else work
        jobs = read(directory / "allocation.json")["jobs"]
        verify(p, k, jobs, switches(p, k, options), tuner)
        stats = methods["measure"](p, k, compare["result"])
        with (work / k / "checked.json").open("x") as f:
            json.dump(stats, f, allow_nan=False, indent=2)
        print(k, stats["wdl"], stats["rate"])


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:6]), sys.argv[6:])
