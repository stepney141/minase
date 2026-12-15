"""Play out matched alternatives with the same two engine configurations."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def end_state(api, p, moves, rules):
    api["send"](p, "position startpos moves " + " ".join(moves), "state")
    (line,) = api["read"](p, "state ")
    assert line.startswith("state rules " + rules + " board ")
    return line


def play(api, players, prefix, initial, limit, rules):
    trace = list(initial)
    interrupted = []
    history = prefix + trace
    while True:
        player = len(history) % 2
        p = players[player]
        state = end_state(api, p, history, rules)
        status = state.split(" status ")[1]
        if status != "ongoing" or len(history) == 4096:
            assert len(history) <= 4096 and state == end_state(
                api, players[1 - player], history, rules
            )
            assert status == "ongoing" or status.startswith(("draw ", "win black ", "win white "))
            result = dict(status=status, moves=trace)
            if interrupted:
                result["depth_zero"] = interrupted
            return result
        assert state.endswith((" b" if player == 0 else " w") + " status ongoing")
        api["send"](p, "go nodes " + str(limit))
        rows = api["read"](p, "bestmove ")
        reply = rows[-1].split()[1]
        assert reply not in ("resign", "none", "win")
        infos = [s.split() for s in rows if s.startswith("info depth ")]
        if infos:
            last = infos[-1]
            assert (
                last[last.index("pv") + 1] == reply
                and 0 < int(last[last.index("nodes") + 1]) <= limit
            )
        else:
            assert rows == ["info string stop nodes", "bestmove " + reply]
            api["send"](p, "moves")
            (legal,) = api["read"](p, "moves ")
            assert reply in legal.split()[1:]
            interrupted.append(len(history) + 1)
        history.append(reply)
        trace.append(reply)


def run(folder, module, low, high):
    api = runpy.run_path(str(module))
    root = runpy.run_path(str(folder / "roots.py"))
    order = root["cases"](folder)
    cfg = root["config"](folder)
    target = folder / "played"
    target.mkdir(exist_ok=True)
    selection = json.loads((folder / "selected.json").read_bytes())["records"]
    assert 0 <= low < high <= len(selection)
    for i in range(low, high):
        row = selection[i]
        case = order[row["position"]]
        assert case["key"] == row["key"]
        for label in ["open", "closed"] if i % 2 == 0 else ["closed", "open"]:
            dest = target / f"{i:04d}-{label}.json"
            first = row["options"][label]["move"]
            if dest.is_file():
                previous = json.loads(dest.read_bytes())
                assert previous["key"] == case["key"] and previous["moves"][0] == first
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(root["player"](api, cfg, False)) for _ in range(2)]
                result = play(
                    api, players, case["moves"], [first], cfg[0]["nodes"], "L1,L2,P0,P3,R1,E1,E3"
                )
            with dest.open("x") as f:
                json.dump(
                    dict(index=i, key=case["key"], label=label, **result), f, separators=(",", ":")
                )
        print(i, flush=True)


if __name__ == "__main__":
    run(Path(sys.argv[1]), sys.argv[2], *map(int, sys.argv[3:]))
