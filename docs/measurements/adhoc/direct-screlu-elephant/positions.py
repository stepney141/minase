"""Read each continuation with its whole history and locate both elephants after 60 plies."""

import json
import runpy
import sys
from pathlib import Path


def position(legacy, board, side):
    location = ["missing", "missing"]
    for _, rank, kind, black, promoted in legacy["pieces"](board):
        if kind != "E":
            continue
        role = int(black != (side == 0))
        assert location[role] == "missing"
        location[role] = "prince" if promoted else (12 - rank if black else rank + 1)
    return location


def source(d, ec, early, task, i, label):
    if label == "c":
        return early / "both", task["slot"]
    if label == "u":
        return ec / "through", i
    assert label in {"ce", "ue"}
    return d / "through", i


def main(d, ec, early, lead, study, previous, trade, tools, usi, analysis):
    assert __debug__
    plan, _, cfg, _, tasks = runpy.run_path(str(d / "play.py"))["inputs"](
        d, ec, early, lead, study, previous
    )
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    paired = runpy.run_path(str(trade / "paired.py"))
    api = runpy.run_path(str(usi))
    legacy = runpy.run_path(str(analysis))
    state = runpy.run_path(str(early / "window.py"))["state"]
    settings = plan["continuation"]
    length = settings["segment"]
    assert len(list((d / "through").glob("*.json"))) == len(tasks) * len(
        settings["new"]
    )
    (rules,) = {task["rules"] for task in tasks}
    ref = tools / "target/release/referee"
    lines = []
    with engine(api, cfg["g"], rules) as probe:
        for i, task in enumerate(tasks):
            side = task["side"]
            row = {"cluster": task["cluster"], "key": task["key"], "side": side}
            for k in settings["labels"]:
                folder, n = source(d, ec, early, task, i, k)
                item, line = paired["load"](
                    folder, n, task, k, ("black", "white")[side], plan["nodes"]
                )
                lines.append(line)
                if len(lines) == 80:
                    paired["verify"](lines, ref)
                    lines.clear()
                path = item.pop("moves")
                assert path
                _, status, board = state(
                    legacy, api, probe, task["moves"] + path[:length], rules
                )
                assert status == (item["status"] if len(path) <= length else "ongoing")
                item["position"] = (
                    position(legacy, board, side)
                    if len(path) >= length
                    else ["early", "early"]
                )
                row[k] = item
            print(json.dumps(row, allow_nan=False, separators=(",", ":")))
    if lines:
        paired["verify"](lines, ref)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
