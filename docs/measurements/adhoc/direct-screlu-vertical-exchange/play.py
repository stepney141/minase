"""Replay both choices under the original rules with fresh engines on each branch."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def read(folder, source, api):
    cfg = api["config"](folder)
    data = api["sample"](source, cfg[0])
    assert len(list((folder / "choices").glob("*.json"))) == len(data)
    for i, r in enumerate(data):
        choice = json.loads((folder / "choices" / f"{i:04d}.json").read_bytes())
        assert choice["key"] == r["key"] and list(choice["options"]) == r["options"]
        assert choice["pick"] == min(
            r["options"], key=lambda m: (api["rank"](choice["options"][m]), m)
        )
        assert sorted(choice["deeper"]) == sorted((choice["pick"], r["actual"]))
        r["safe"] = choice["pick"]
        r["deep"] = choice["deeper"]
        r["parent"] = choice["parent"]
    return cfg, data


def run(folder, source, module, tools, limit, low, high):
    usi = runpy.run_path(str(module))
    choose = runpy.run_path(str(folder / "choose.py"))
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    cfg, data = read(folder, source, choose)
    assert 0 <= low < high <= len(data) and limit in cfg[0]["nodes"]
    output = folder / str(limit)
    output.mkdir(exist_ok=True)
    for i in range(low, high):
        r = data[i]
        for label in ("actual", "safe") if i % 2 == 0 else ("safe", "actual"):
            file = output / f"{i:04d}-{label}.json"
            if file.is_file():
                previous = json.loads(file.read_bytes())
                assert previous["key"] == r["key"] and previous["moves"][0] == r[label]
                assert previous["label"] == label and previous["nodes"] == limit
                continue
            with ExitStack() as stack:
                players = [
                    stack.enter_context(choose["engine"](usi, cfg, r["rules"])) for _ in range(2)
                ]
                result = play(usi, players, r["moves"], [r[label]], limit, r["rules"])
            with file.open("x") as dst:
                json.dump(
                    {"key": r["key"], "label": label, "nodes": limit, **result},
                    dst,
                    separators=(",", ":"),
                )
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:5]), *map(int, sys.argv[5:]))
