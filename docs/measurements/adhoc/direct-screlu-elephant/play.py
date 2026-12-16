"""Continue the original G side from ply 60 with a subset of the correction."""

import json
import runpy
import sys
from pathlib import Path


def inputs(d, ec, early, lead, study, previous):
    game = runpy.run_path(str(ec / "play.py"))
    net = runpy.run_path(str(ec.parent / "static-adjustment/measure.py"))["net_config"]
    plan = json.loads((d / "combined.json").read_bytes())
    settings = plan["continuation"]
    game["checked"](ec.parent / "combined.json", plan["archive"])
    game["checked"](ec / "design.json", settings["prior"])
    game["checked"](ec / "result.json", settings["baseline"])
    design, match, cfg, rows, tasks = game["inputs"](ec, early, lead, study, previous)
    assert design["nodes"] == plan["nodes"] == 20000
    assert settings["against"] == "c" and settings["hash_mb"] == 32
    assert settings["segment"] == 60 and all(
        len(t["moves"]) == 60 + t["side"] for t in tasks
    )
    assert settings["labels"] == ["u", "ue", "ce", "c"]
    assert settings["new"] == ["ue", "ce"]
    for key in settings["labels"]:
        is_new = key in settings["new"]
        folder = d / "out" if is_new else ec.parent
        config = net(folder, plan, key, plan["converted_sha256"][key])
        if is_new:
            assert key not in cfg
            cfg[key] = config
        else:
            assert cfg[key] == config
    return plan, match, cfg, rows, tasks


def main(d, ec, early, lead, study, previous, trade, tools, usi, args):
    assert __debug__
    plan, match, cfg, _, tasks = inputs(d, ec, early, lead, study, previous)
    if args == ["inspect"]:
        print(len(tasks), len({tuple(t["cluster"]) for t in tasks}))
        return
    key, lo, hi = args
    policy = plan["continuation"]
    match["continue_play"](
        runpy.run_path(str(usi)),
        tools,
        trade,
        d / "through",
        tasks,
        {"labels": policy["new"], "against": policy["against"]},
        cfg,
        key,
        int(lo),
        int(hi),
        plan["nodes"],
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:10]), sys.argv[10:])
