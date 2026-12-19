"""Add only the best checkpoints and original model missing from the common-opponent set."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def build(spec, prior, arms):
    assert spec["settings"] == {k: prior[k] for k in spec["settings"]}
    sha = prior["converted_sha256"]
    seen = {tuple(sha[x] for x in pair): k for k, pair in prior["labels"].items()}
    assert len(seen) == len(prior["new_runs"])
    labels, folders, weights, rows = {}, {}, {}, {}
    opponent = spec["opponent"]
    assert opponent == "c"
    for key, endpoint in spec["arms"].items():
        entries = []
        for seed in ("1", "2"):
            if endpoint == "g":
                row = {"code": "g", "sha": sha["g"], "eligible": True}
            else:
                family, checkpoint = endpoint.split(".")
                row = arms[family + seed][checkpoint]
            codes = [row["code"], opponent]
            pair = (row["sha"], sha[opponent])
            assert pair[0] != pair[1]
            if not row["eligible"]:
                entries.append({"inputs": codes, "reason": "loss"})
                continue
            if pair not in seen:
                assert key in ("g", "f", "s")
                label = "gx" + key + seed
                seen[pair] = label
                labels[label] = codes
                folders[label] = "gen3-control-" + codes[0] + "-vs-c-nodes20000"
                for name, digest in zip(codes, pair, strict=True):
                    assert weights.setdefault(name, digest) == digest
            entries.append({"inputs": codes, "run": seen[pair]})
        rows[key] = entries
    assert rows["g"][0] == rows["g"][1]
    return dict(
        **spec["settings"],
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


def resolve(folder, first, other, plan):
    policy = other / "followup.json"
    assert sha256(policy.read_bytes()).hexdigest() == plan["source"]["followup"]
    f = read(policy)
    assert f["source"] == {k: v for k, v in plan["source"].items() if k != "followup"}
    extra = runpy.run_path(str(other / "map_runs.py"))["resolve"](folder, first, f)
    assert extra == read(other / "combined.json")
    prior = runpy.run_path(str(other / "compare.py"))["joined"](
        read(first / "combined.json"), extra
    )
    arms = runpy.run_path(str(first / "map_runs.py"))["get_arms"](
        folder, read(folder / "policy.json")
    )
    return build(plan, prior, arms)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    spec = read(Path(__file__).with_name("reference.json"))
    print(
        json.dumps(resolve(*map(Path, sys.argv[1:]), spec), allow_nan=False, indent=2)
    )
