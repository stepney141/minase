"""Add the first-generation network trained with a second seed to the endpoint scores."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def measure(base, games, archive, ratings):
    assert __debug__
    design = json.loads(Path(__file__).with_name("design.json").read_bytes())
    score = runpy.run_path(str(base / "direct-screlu-path-ranking/score.py"))
    control = score["PLAN"]
    for key in ("program", "sha256", "nodes", "hash_mb", "rules", "threads", "exclude"):
        assert design[key] == control[key]
    for name, digest in design["inputs"].items():
        assert sha256((ratings / (name + ".jsonl")).read_bytes()).hexdigest() == digest
        assert design["networks"][name] == control["networks"][name]
    binary = Path("target/match-cache") / design["program"] / "minase"
    assert sha256(binary.read_bytes()).hexdigest() == design["sha256"]
    digest = design["networks"]["y2"]
    net = archive / (digest + ".bin")
    assert sha256(net.read_bytes()).hexdigest() == digest
    cfg = ({"net": digest}, str(binary), str(net.resolve()))
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    evaluate = runpy.run_path(str(base / "direct-screlu-static-adjustment/measure.py"))["evaluate"]
    data = (ratings / "y.jsonl").read_bytes().splitlines()
    assert len(data) == 796
    for (item, position), record in zip(score["endpoints"](games), data, strict=True):
        y = json.loads(record)
        with engine(api, cfg, design["rules"]) as p:
            state, fields = evaluate(api, p, position, "g")
            result = score["score"](api, p, position["moves"], design["nodes"])
        assert item["idx"] == y["idx"] and item["network"] == y["path"]
        assert state == y["state"]
        print(
            json.dumps(
                {
                    "idx": y["idx"],
                    "path": y["path"],
                    "state": state,
                    "fields": fields,
                    "search": result,
                },
                separators=(",", ":"),
            ),
            flush=True,
        )


if __name__ == "__main__":
    measure(*map(Path, sys.argv[1:]))
