"""Fix the 60-ply segment and replay its entire history when replacing the opponent."""

import json
import runpy
import sys
from pathlib import Path


def inputs(d, ec, early, lead, study, previous):
    play = runpy.run_path(str(ec / "play.py"))
    routes = runpy.run_path(str(ec.parent / "value-and-choice/routes.py"))
    plan = json.loads((d / "study.json").read_bytes())
    play["checked"](ec / "design.json", plan["prior"])
    play["checked"](ec / "result.json", plan["baseline"])
    design, match, cfg, rows, tasks = play["inputs"](ec, early, lead, study, previous)
    assert design["nodes"] == plan["nodes"] == 20000
    cases = {}
    for arm in plan["arms"]:
        batch = []
        for i, task in enumerate(tasks):
            path, status = routes["branch"](ec / "fixed", i, task, arm)
            assert len(path) == 60 and status == "ongoing"
            assert len(task["moves"]) == 60 + task["side"]
            entry = dict(
                task, moves=task["moves"] + path, key=[*task["key"], arm, "120"]
            )
            batch.append(entry)
        cases[arm] = batch
    return plan, match, cfg, rows, cases, tasks


def main(d, ec, early, lead, study, previous, trade, tools, usi, args):
    assert __debug__
    plan, match, cfg, _, cases, _ = inputs(d, ec, early, lead, study, previous)
    if args == ["inspect"]:
        print({k: len(v) for k, v in cases.items()})
        return
    label, lo, hi = args
    assert label in plan["order"]
    first, opponent, last, rival = label
    assert opponent == "c" and rival == "g"
    api = runpy.run_path(str(usi))
    match["continue_play"](
        api,
        tools,
        trade,
        d / first,
        cases[first],
        {"labels": plan["arms"][first], "against": rival},
        cfg,
        last,
        int(lo),
        int(hi),
        plan["nodes"],
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:10]), sys.argv[10:])
