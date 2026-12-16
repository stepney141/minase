"""Change the budget on the first turn without a completed iteration, preserving history."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def replay(base, folder, nets, row, multiplier):
    settings = json.loads((folder / "design.json").read_bytes())
    roots = runpy.run_path(str(folder / "play.py"))
    cfg = roots["config"](nets, settings)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    start = row["opening"]
    target = row["depth_zero"][0]
    key = "CG" if len(start) % 2 == 0 else "GC"
    limit = settings["nodes"]
    history = start + [row["moves"][0]]
    with ExitStack() as stack:
        players = [stack.enter_context(engine(api, cfg[k], settings["rules"])) for k in key]
        for ply in range(len(history) + 1, target + 1):
            side = len(history) % 2
            player = players[side]
            assert play["end_state"](api, player, history, settings["rules"]).endswith(
                " status ongoing"
            )
            budget = limit * multiplier if ply == target else limit
            api["send"](player, f"go nodes {budget}")
            logs = api["read"](player, "bestmove ")
            selected = logs[-1].split()[1]
            infos = [s.split() for s in logs if s.startswith("info depth ")]
            if ply < target or multiplier == 1:
                assert selected == row["moves"][ply - len(start) - 1]
                assert bool(infos) == (ply != target)
            if infos:
                a = infos[-1]
                depth = int(a[2])
                assert (
                    a[a.index("pv") + 1] == selected and 0 < int(a[a.index("nodes") + 1]) <= budget
                )
            else:
                assert logs == ["info string stop nodes", "bestmove " + selected]
                depth = 0
            history.append(selected)
        reached = play["play"](api, players, start, history[len(start) :], limit, settings["rules"])
        if multiplier == 1:
            assert row["status"] == reached["status"] and row["moves"] == reached["moves"]
        return [
            key[side],
            target,
            budget,
            depth,
            selected,
            reached["status"],
            len(start) + len(reached["moves"]),
        ]


def main(base, nets, work, original):
    for tag in ("O20", "F20"):
        folder = work / tag
        decisions = original if tag == "O20" else folder / "evidence"
        spec = json.loads((folder / "design.json").read_bytes())
        files = sorted(decisions.glob("CCG-*.json"))
        assert spec["nodes"] == 20000 and len(files) == 2 * spec["positions"]["C"]
        for path in files:
            row = json.loads(path.read_bytes())
            if "depth_zero" not in row:
                continue
            for multiplier in (1, 4):
                print(
                    json.dumps(
                        [tag, row["n"], row["branch"], replay(base, folder, nets, row, multiplier)]
                    ),
                    flush=True,
                )


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
