"""Replay each interrupted game, extending only its first unfinished turn."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def replay(case, row, keys, budget, cfg, api, engine, play):
    history = list(case["moves"])
    cut = len(history)
    target = row["depth_zero"][0]
    rules = case["rules"]
    limit = row["nodes"]
    ranks = []
    with ExitStack() as stack:
        players = [stack.enter_context(engine(api, cfg[k], rules)) for k in keys]
        last = cut + len(row["moves"]) if budget == limit else target
        for ply in range(cut + 1, last + 1):
            p = players[len(history) % 2]
            state = play["end_state"](api, p, history, rules)
            assert state.endswith(" status ongoing")
            nodes = budget if ply == target else limit
            api["send"](p, f"go nodes {nodes}")
            logs = api["read"](p, "bestmove ")
            move = logs[-1].split()[1]
            infos = [s.split() for s in logs if s.startswith("info depth ")]
            if infos:
                info = infos[-1]
                assert info[info.index("pv") + 1] == move
                assert 0 < int(info[info.index("nodes") + 1]) <= nodes
            else:
                assert logs == ["info string stop nodes", "bestmove " + move]
                api["send"](p, "moves")
                (legal,) = api["read"](p, "moves ")
                ranks.append(legal.split()[1:].index(move) + 1)
            if ply < target or budget == limit:
                assert move == row["moves"][ply - cut - 1]
                assert (not infos) == (ply in row["depth_zero"])
            if ply == target:
                first = [ply, keys[len(history) % 2], move, int(infos[-1][2]) if infos else 0]
            history.append(move)
        result = play["play"](api, players, case["moves"], history[cut:], limit, rules)
        if budget == limit:
            assert result["moves"] == row["moves"] and result["status"] == row["status"]
            assert len(ranks) == len(row["depth_zero"])
        return [budget, first, result["status"], cut + len(result["moves"]), ranks]


def cold(history, rules, config, api, engine):
    with engine(api, config, rules) as p:
        api["send"](p, "position startpos moves " + " ".join(history), "go depth 1 nodes 1280000")
        logs = api["read"](p, "bestmove ")
        choice = logs[-1].split()[1]
        rows = [s.split() for s in logs if s.startswith("info depth ")]
        if not rows:
            assert logs == ["info string stop nodes", "bestmove " + choice]
            return None
        (first,) = rows
        assert first[2] == "1" and first[first.index("pv") + 1] == choice
        nodes = int(first[first.index("nodes") + 1])
        assert 0 < nodes <= 1280000
        return [nodes, choice]


def main(d, ec, early, lead, study, previous, trade, tools, usi, mode):
    assert __debug__ and mode in ("replay", "cold")
    api = runpy.run_path(str(usi))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    play = runpy.run_path(str(tools / "continue.py"))
    load = runpy.run_path(str(d / "play.py"))["inputs"]
    plan, _, cfg, _, cases, _ = load(d, ec, early, lead, study, previous)
    rates = json.loads((d / "result.json").read_bytes())["rates"]
    for label, totals in rates.items():
        first, opponent, last, rival = label
        assert opponent == "c" and rival in ("c", "g")
        folder = d / first if rival == "g" else ec / "fixed"
        name = last if rival == "g" else label[:3]
        count = 0
        for i, case in enumerate(cases[first]):
            row = json.loads((folder / f"{i:04d}-{name}.json").read_bytes())
            assert row["nodes"] == plan["nodes"] and row["label"] == name
            if "depth_zero" not in row:
                continue
            cutoff = len(case["moves"])
            turns = [t for t in row["depth_zero"] if t > cutoff]
            if not turns:
                continue
            count += len(turns)
            assert row["key"][:4] == case["key"][:4]
            if rival == "c":
                assert row["stop"] == cutoff and row["moves"][:60] == case["moves"][-60:]
                row = dict(row, moves=row["moves"][60:], depth_zero=turns)
            keys = last + rival if case["side"] == 0 else rival + last
            if mode == "cold":
                line = case["moves"] + row["moves"]
                for ply in turns:
                    side = keys[(ply - 1) % 2]
                    samples = {
                        k: cold(line[: ply - 1], case["rules"], cfg[k], api, engine)
                        for k in ("g", "c", "u")
                    }
                    print(json.dumps([label, i, ply, side, line[ply - 1], samples]), flush=True)
                continue
            for budget in (20000, 80000, 320000, 1280000):
                data = replay(case, row, keys, budget, cfg, api, engine, play)
                print(json.dumps([label, i, *row["key"][1:3], *data]), flush=True)
        assert count == totals["zero"]


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:10]), *sys.argv[10:])
