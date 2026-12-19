"""Check the actual and winning moves, their depth-two continuations and a larger search."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def study(api, engine, cfg, history, event, rules):
    def send(p, moves):
        api["send"](p, "usinewgame", "position startpos moves " + " ".join(moves), "state")
        (line,) = api["read"](p, "state ")
        return line.split(" status ")[1]

    won = event["win"][0]
    with engine(api, cfg, rules) as p:
        assert send(p, history + [event["move"]]) == "ongoing"
        assert send(p, history + [won]) == "win " + event["side"] + " bare-king"
    with engine(api, cfg, rules) as p:
        assert send(p, history) == "ongoing"
        api["send"](p, "moves")
        (legal,) = api["read"](p, "moves ")
        choices = legal.split()[1:]
        assert len(choices) == len(set(choices)) and won in choices
        api["send"](p, f"setoption name MultiPV value {len(choices)}", "isready")
        api["read"](p, "readyok")
        assert send(p, history) == "ongoing"
        api["send"](p, "go depth 2 nodes 1280000")
        logs = api["read"](p, "bestmove ")
        lines = {}
        for s in logs:
            if not s.startswith("info depth 2 multipv "):
                continue
            fields = s.split()
            pv = fields[fields.index("pv") + 1 :]
            assert fields[5] == "score" and int(fields[4]) == len(lines) + 1
            lines[pv[0]] = [int(fields[4]), fields[6], int(fields[7]), pv]
        chosen = logs[-1].split()[1]
        assert set(lines) == set(choices) and chosen == next(iter(lines))
    with engine(api, cfg, rules) as p:
        assert send(p, history) == "ongoing"
        api["send"](p, "go nodes 1280000")
        logs = api["read"](p, "bestmove ")
        best = logs[-1].split()[1]
        info = [s.split() for s in logs if s.startswith("info depth ")][-1]
        assert best in choices and best == info[info.index("pv") + 1]
        state = send(p, history + [best])
    return dict(
        count=len(choices),
        first=lines[chosen],
        winning=lines[won],
        actual=lines[event["move"]],
        longer=[best, int(info[2]), state],
    )


def main(src, d, name):
    assert __debug__
    root = Path("data/matches", name)
    run = json.loads((root / "manifest.json").read_bytes())
    api = runpy.run_path(str(src / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(src / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    data = json.loads((d / "hypotheses.json").read_bytes())
    with (d / (name + ".jsonl")).open() as f:
        rows = {(r["number"], r["game"]): r for r in map(json.loads, f)}
    assert len(rows) == 2 * data["n"]
    for case in data["changed"]:
        i, j = case["pair"], case["game"]
        row = rows[i, j]
        pair = json.loads((root / "pairs" / f"{i:020}.json").read_bytes())
        moves = pair["opening"]["moves"] + [
            t["response"]["usi"] for t in pair["games"][j - 1]["turns"]
        ]
        event = next(e for e in row["incidents"] if e["win"])
        assert moves[event["ply"] - 1] == event["move"] == case["move"]
        assert event["win"] == case["win"] and event["win"][1] == "BareKing"
        assert ("candidate" if event["side"] == row["candidate"] else "baseline") == case["role"]
        role = run[case["role"]]
        identity = role["identity"]
        assert identity["kind"] == "commit" and not identity["args"]
        exe = Path("target/match-cache", identity["hash"], "minase")
        assert sha256(exe.read_bytes()).hexdigest() == identity["sha256"]
        [(option, file)] = role["options"]
        digest = role["network_sha256"]
        assert option == "EvalFile" and sha256(Path(file).read_bytes()).hexdigest() == digest
        cfg = (dict(net=digest), exe, file)
        r = study(api, engine, cfg, moves[: event["ply"] - 1], event, run["rules_source"])
        print(json.dumps(dict(pair=i, game=j, **r)), flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
