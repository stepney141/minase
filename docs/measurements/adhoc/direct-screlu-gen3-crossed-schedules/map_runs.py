"""Resolve the crossed comparison without playing the same ordered networks twice."""

import hashlib
import json
import runpy
import sys
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(followup, prior, arms):
    assert followup["settings"] == {k: prior[k] for k in followup["settings"]}
    seen = {
        tuple(prior["converted_sha256"][x] for x in pair): tag
        for tag, pair in prior["labels"].items()
    }
    assert len(seen) == len(prior["new_runs"])
    labels, folders, weights, rows = {}, {}, {}, {}
    for focus, pair in followup["followup"].items():
        rows[focus] = []
        for seed in ("1", "2"):
            inputs = []
            for name in pair:
                if name == "c":
                    inputs.append(
                        {
                            "code": name,
                            "sha": prior["converted_sha256"][name],
                            "eligible": True,
                        }
                    )
                else:
                    side, choice = name.split(".")
                    inputs.append(arms[side + seed][choice])
            codes = [x["code"] for x in inputs]
            key = tuple(x["sha"] for x in inputs)
            if not all(x["eligible"] for x in inputs):
                entry = {"inputs": codes, "reason": "loss"}
            elif key[0] == key[1]:
                entry = {"inputs": codes, "reason": "identical"}
            else:
                if key not in seen:
                    tag = "gw" + focus + seed
                    seen[key] = tag
                    labels[tag] = codes
                    folders[tag] = f"gen3-factorial-{focus}-seed{seed}-nodes20000"
                    for item in inputs:
                        assert (
                            weights.setdefault(item["code"], item["sha"]) == item["sha"]
                        )
                entry = {"inputs": codes, "run": seen[key]}
            rows[focus].append(entry)
    assert len(rows) == 5
    return dict(
        **followup["settings"],
        ponder=False,
        existing=next(iter(labels)),
        sensitivity={"different_search": []},
        labels=labels,
        folders=folders,
        converted_sha256=weights,
        new_runs=list(labels),
        comparisons=[],
        assignments=rows,
    )


def resolve(folder, inputs, follow):
    refs = follow["source"]
    assert digest(folder / "policy.json") == refs["policy"]
    assert digest(folder / "contrasts.json") == refs["contrasts"]
    assert digest(inputs / "map_runs.py") == refs["map_runs"]
    baseline = runpy.run_path(str(inputs / "map_runs.py"))
    prior = baseline["generate"](folder)
    assert prior == read(inputs / "combined.json")
    arms = baseline["get_arms"](folder, read(folder / "policy.json"))
    return build(follow, prior, arms)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    base, previous = map(Path, sys.argv[1:])
    spec = read(Path(__file__).with_name("followup.json"))
    print(json.dumps(resolve(base, previous, spec), allow_nan=False, indent=2))
