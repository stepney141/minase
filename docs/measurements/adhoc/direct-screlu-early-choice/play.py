"""Compare archived networks in one fixed interval, then restart with common weights."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path


def checked(path, digest):
    data = path.read_bytes()
    assert sha256(data).hexdigest() == digest, path
    return json.loads(data)


def inputs(d, early, lead, study, previous):
    design = json.loads((d / "design.json").read_bytes())
    base = d.parent
    policy = checked(base / "policy.json", design["archive"])
    prior = checked(early / "study.json", design["prior"])
    assert prior["source_sha256"] == design["games"]
    old = runpy.run_path(str(early / "switch.py"))
    match, cfg, rows, jobs, _, nodes = old["inputs"](early, lead, study, previous)
    assert nodes == design["nodes"] == 20000
    net = runpy.run_path(str(base / "static-adjustment/measure.py"))["net_config"]
    for key, digest in design["weights"].items():
        config = net(base, policy, key, digest)
        if key in cfg:
            assert cfg[key] == config
        else:
            cfg[key] = config
    tasks = []
    for pos, row in enumerate(rows):
        if not row["60"] or row["60"][0] != "both":
            continue
        slot = row["60"][1]
        case = jobs["both"][slot]
        assert case["moves"] == row["moves"][: 60 + row["side"]]
        assert case["key"] == [*row["key"], "60"]
        assert case["side"] == row["side"] and case["rules"] == row["rules"]
        tasks.append(dict(case, row=pos, slot=slot, opening=row["opening"]))
    assert len(tasks) == 343
    return design, match, cfg, rows, tasks


def line(paired, folder, task, label, index, nodes):
    side = ("black", "white")[task["side"]]
    return paired["load"](folder, index, task, label, side, nodes)[0]


def through(d, early, paired, task, label, i, nodes):
    if label in ("g", "c"):
        return line(paired, early / "both", task, label, task["slot"], nodes)
    return line(paired, d / "through", task, label, i, nodes)


def play_until(api, end_state, players, task, nodes):
    prefix = task["moves"]
    moves = prefix.copy()
    rules = task["rules"]
    zero = []
    while True:
        s = len(moves) % 2
        p = players[s]
        state = end_state(api, p, moves, rules)
        status = state.split(" status ")[1]
        if status != "ongoing" or len(moves) == len(prefix) + 60:
            assert state == end_state(api, players[1 - s], moves, rules)
            return moves[len(prefix) :], status, zero
        assert state.endswith((" b" if s == 0 else " w") + " status ongoing")
        api["send"](p, f"go nodes {nodes}")
        rows = api["read"](p, "bestmove ")
        move = rows[-1].split()[1]
        assert move not in ("resign", "none", "win")
        pv = [r.split() for r in rows if r.startswith("info depth ")]
        if pv:
            last = pv[-1]
            assert 0 < int(last[last.index("nodes") + 1]) <= nodes
            assert last[last.index("pv") + 1] == move
        else:
            assert rows == ["info string stop nodes", "bestmove " + move]
            api["send"](p, "moves")
            (legal,) = api["read"](p, "moves ")
            assert move in legal.split()[1:]
            zero.append(len(moves) + 1)
        moves.append(move)


def players(stack, engine, api, cfg, task, first, other):
    return [
        stack.enter_context(
            engine(api, cfg[first if task["side"] == s else other], task["rules"])
        )
        for s in range(2)
    ]


def fixed(d, early, trade, tools, api, cfg, tasks, design, first, opponent, last, group):
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    paired = runpy.run_path(str(trade / "paired.py"))
    play = runpy.run_path(str(tools / "continue.py"))
    window = json.loads((early / "window.json").read_bytes())
    nodes = design["nodes"]
    tag = first + opponent + last
    for i in group:
        case = tasks[i]
        path = d / "fixed" / f"{i:04d}-{tag}.json"
        assert not path.exists()
        if opponent == "c":
            game = through(d, early, paired, case, first, i, nodes)
            segment = game["moves"][:60]
            terminal = len(game["moves"]) <= 60
            status = game["status"] if terminal else "ongoing"
            zero = [z for z in game["zero"] if z <= len(case["moves"]) + len(segment)]
        else:
            assert opponent == "g"
            with ExitStack() as stack:
                pair = players(stack, engine, api, cfg, case, first, opponent)
                segment, status, zero = play_until(api, play["end_state"], pair, case, nodes)
        history = case["moves"] + segment
        use = "terminal"
        tail = []
        if status == "ongoing":
            assert len(segment) == 60 and len(history) == 120 + case["side"]
            if opponent == "c" and first in window and window[first][i]["moves"] == history:
                stop = window[first][i]
                assert stop["row"] == case["row"] and stop["slot"] == case["slot"]
                assert stop["side"] == case["side"] and stop["rules"] == case["rules"]
                game = line(paired, early / ("from-" + first), stop, last, i, nodes)
                tail, status = game["moves"], game["status"]
                zero.extend(game["zero"])
                use = "reused"
            else:
                with ExitStack() as stack:
                    pair = players(stack, engine, api, cfg, case, last, "c")
                    result = play["play"](api, pair, history, [], nodes, case["rules"])
                tail = result["moves"]
                if "depth_zero" in result:
                    zero.extend(result["depth_zero"])
                status = result["status"]
                use = "new"
            assert tail
        record = {
            "key": case["key"],
            "label": tag,
            "nodes": nodes,
            "moves": segment + tail,
            "status": status,
            "depth_zero": zero,
            "stop": len(history),
            "source": use,
        }
        with path.open("x") as out:
            json.dump(record, out, separators=(",", ":"))
        print(tag, i, use, len(tail), flush=True)


def main(d, early, lead, study, previous, trade, tools, usi, mode, args):
    assert __debug__
    design, match, cfg, _, tasks = inputs(d, early, lead, study, previous)
    api = runpy.run_path(str(usi))
    if mode == "through":
        label, low, high = args
        job = {"labels": design["through"], "against": "c"}
        match["continue_play"](
            api, tools, trade, d / mode, tasks, job, cfg, label,
            int(low), int(high), design["nodes"],
        )
    elif mode == "fixed":
        first, opponent, last, low, high = args
        assert first in design["fixed"][opponent + last]
        assert 0 <= int(low) < int(high) <= len(tasks)
        fixed(d, early, trade, tools, api, cfg, tasks, design,
              first, opponent, last, range(int(low), int(high)))
    elif mode == "inspect":
        assert not args
        print(len(tasks), len({tuple(r["cluster"]) for r in tasks}))
    else:
        raise ValueError(mode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:9]), sys.argv[9], sys.argv[10:])
