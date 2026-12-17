"""Translate the two preregistrations and checked trajectories to ordered matches."""

import hashlib
import json
import math
import sys
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def get_arms(folder, policy):
    arms = {}
    for arm, (seed, horizon) in policy["runs"].items():
        report = read(folder / "verified" / arm / "report.json")
        assert [report["seed"], report["horizon"]] == [seed, horizon]
        assert report["diagnostics"]["status"] == "candidate"
        losses = report["losses"]
        assert len(losses) == 9 and all(math.isfinite(x) and x > 0 for x in losses)
        checks = read(folder / "diagnostics" / arm / "checks.json")
        sel = report["selection"]
        assert sel["last"] == 8
        assert sel["best"] == min(range(1, 9), key=losses.__getitem__)
        # Locate the first pair of consecutive checkpoints failing to set a new record.
        record = [min(range(1, i + 1), key=losses.__getitem__) for i in range(1, 9)]
        stop = next((i for i, j in enumerate(record, 1) if i - j == 2), None)
        assert sel["stop"] == stop
        assert sel["patience"] == record[(8 if stop is None else stop) - 1]
        table = {}
        for name in ("middle", "last", "best", "patience"):
            k = 4 if name == "middle" else sel[name]
            test = checks[str(k)]
            sha = report["networks"][str(k)]
            ratio = losses[k] / min(losses[1 : k + 1])
            assert test == {"sha": sha, "ratio": ratio, "eligible": ratio <= 1.02}
            if test["eligible"]:
                metrics = read(folder / "diagnostics" / arm / str(k) / "metrics.json")
                assert metrics["checksum"] == sha
            table[name] = dict(code=arm + "b" + str(k), **test)
        arms[arm] = table
    for seed in ("1", "2"):
        fast, slow = [
            read(folder / "verified" / (k + seed) / "report.json") for k in ("fast", "slow")
        ]
        assert (
            fast["initial"] == slow["initial"] and fast["networks"]["0"] == slow["networks"]["0"]
        )
        assert fast["losses"][0] == slow["losses"][0]
    return arms


def build(design, arms):
    def checkpoint(name, seed):
        if name in design["fixed"]:
            return {"code": name, "sha": design["fixed"][name], "eligible": True}
        group, rule = name.split(".")
        return arms[group + str(seed)][rule]

    labels, files, names, lookup, cases = {}, {}, {}, {}, {}
    for kind in ("primary", "additional"):
        for name, pair in design[kind].items():
            cases[name] = []
            for seed in (1, 2):
                row = [checkpoint(k, seed) for k in pair]
                inputs = [t["code"] for t in row]
                if not all(t["eligible"] for t in row):
                    cases[name].append({"inputs": inputs, "reason": "loss"})
                    continue
                key = tuple(t["sha"] for t in row)
                if key[0] == key[1]:
                    cases[name].append({"inputs": inputs, "reason": "identical"})
                    continue
                if key not in lookup:
                    tag = "gz" + name + str(seed)
                    lookup[key] = tag
                    labels[tag] = inputs
                    names[tag] = "gen3-schedule-" + name + "-seed" + str(seed) + "-nodes20000"
                    for t in row:
                        assert files.setdefault(t["code"], t["sha"]) == t["sha"]
                cases[name].append({"inputs": inputs, "run": lookup[key]})
    assert len(labels) == len(lookup) and len(cases) == 11
    return dict(
        **design["settings"],
        ponder=False,
        existing=next(iter(labels)),
        sensitivity={"different_search": []},
        labels=labels,
        folders=names,
        converted_sha256=files,
        new_runs=list(labels),
        comparisons=[],
        assignments=cases,
    )


def generate(folder):
    c = folder / "contrasts.json"
    assert (
        hashlib.sha256(c.read_bytes()).hexdigest()
        == "b5ad71e3051fc0c072b4f89994f526730f53984b6ab39b1d6a8366a25dd14a4c"
    )
    design = read(c)
    p = folder / "policy.json"
    assert hashlib.sha256(p.read_bytes()).hexdigest() == design["source"]
    return build(design, get_arms(folder, read(p)))


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    print(json.dumps(generate(Path(sys.argv[1])), allow_nan=False, indent=2))
