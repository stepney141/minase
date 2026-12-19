"""Replay each disagreement about entry, fixing just the first move."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def run(folder, source, usi, tools, trade, role, nodes):
    design = json.loads((folder / "design.json").read_bytes())
    policy = json.loads((folder / "choice.json").read_bytes())
    base = runpy.run_path(str(folder / "play.py"))
    first = runpy.run_path(str(folder / "first.py"))
    api = runpy.run_path(str(usi))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    cases = base["records"](design, source, role)
    assert [role, nodes, len(cases)] in policy["experiments"]
    rows = first["read"](folder, role, cases)
    selected = first["branches"](rows)
    cfg = base["config"](design)["both"]
    dest = folder / f"forced-{role}-{nodes}"
    dest.mkdir(exist_ok=True)
    print(len(selected), flush=True)
    for j, (i, variants) in enumerate(selected):
        r = cases[i]
        for tag in ("enter", "other") if j % 2 == 0 else ("other", "enter"):
            start = variants[tag]
            out = dest / f"{i:04d}-{tag}.json"
            if out.is_file():
                prior = json.loads(out.read_bytes())
                assert prior["key"] == r["key"] and prior["label"] == tag
                assert prior["nodes"] == nodes and prior["moves"][0] == start
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(engine(api, cfg, r["rules"])) for _ in range(2)]
                result = play(api, players, r["moves"], [start], nodes, r["rules"])
            with out.open("x") as f:
                json.dump(
                    dict(key=r["key"], nodes=nodes, label=tag, **result), f, separators=(",", ":")
                )
        print(j, i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
