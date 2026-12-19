"""Trace the only observed loss after the improved engine had reached the lead threshold."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path


def run(folder, source, tools, trade, base):
    spec = json.loads((folder / "exception.json").read_bytes())
    settings = json.loads((folder / "design.json").read_bytes())
    play = runpy.run_path(str(folder / "play.py"))
    cases = play["records"](settings, source, 0)
    rows = json.loads((folder / "items-0-20000.json").read_bytes())
    (index,) = [i for i, x in enumerate(rows) if x["both"]["score"] < 1]
    r = cases[index]
    assert r["key"] == spec["key"] and r["side"] == 0
    run, num, game, _, _ = r["key"]
    store = Path("data/matches", run)
    raw = json.loads((store / "pairs" / f"{num:020}.json").read_bytes())
    history = raw["opening"]["moves"] + [
        t["response"]["usi"] for t in raw["games"][game - 1]["turns"]
    ]
    prefix = r["moves"]
    assert len(prefix) == 580 and history[:580] == prefix
    lines = []
    reference = {}
    paired = runpy.run_path(str(trade / "paired.py"))
    for k in ("release", "both"):
        result, replay = paired["load"](folder / "0-20000", index, r, k, "black", 20000)
        lines.append(replay)
        reference[k] = result
    assert reference["release"]["score"] == 1 and reference["both"]["score"] == 0
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    solve = runpy.run_path(str(base / "direct-screlu-checking-wins/verify.py"))["solve"]
    verify = runpy.run_path(str(base / "direct-screlu-mate-lines/lines.py"))["verify"]
    branch = runpy.run_path(str(tools / "continue.py"))["play"]

    def info(name):
        header = play["settings"](name)["candidate"]
        meta = header["identity"]
        exe = Path("target/match-cache", meta["hash"], "minase")
        ((key, net),) = header["options"]
        assert key == "EvalFile" and meta["args"] == []
        assert sha256(exe.read_bytes()).hexdigest() == meta["sha256"]
        assert sha256(Path(net).read_bytes()).hexdigest() == header["network_sha256"]
        return ({"net": header["network_sha256"]}, exe, net)

    normal = info(run)
    integrated = info("direct-screlu-integrated-vs-v351-ltc")
    assert normal[0] == integrated[0]
    assert normal[1].parent.name == "9275575114332847564f57fbd2fe643dfe6b61b5"
    assert integrated[1].parent.name == "a859cc8b21a3c1d861000e50b049667e4a296e53"
    follow = []
    for limit in (20000, 80000):
        for name, first in [("free", [])] + [(k, v["moves"][:1]) for k, v in reference.items()]:
            with ExitStack() as stack:
                players = [stack.enter_context(engine(api, normal, r["rules"])) for _ in range(2)]
                result = branch(api, players, prefix, first, limit, r["rules"])
            if limit == 20000 and name == "free":
                assert result["moves"] == reference["both"]["moves"]
            follow.append(dict(nodes=limit, first=name, **result))
            lines.append(
                json.dumps(
                    dict(moves=prefix + result["moves"], status=result["status"], rules=r["rules"])
                )
            )
    paired["verify"](lines, tools / "target/release/referee")
    trace = reference["both"]["moves"]
    assert len(trace) == 20
    positions = [prefix + trace[:i] for i in range(len(trace))] + [
        prefix + reference["release"]["moves"][:1]
    ]
    results = []
    for i, pos in enumerate(positions):
        actors = ("black", "white")
        item = {"hand": len(pos) + 1, "move": trace[i] if i < len(trace) else None}
        for budget in (20000, 80000):
            with engine(api, normal, r["rules"]) as p:
                q = api["query"](p, pos, "nodes " + str(budget))
                a = q["depths"][-1]
                assert 0 < a[3] <= budget
                item[str(budget)] = a
                if i == 0 and budget == 20000:
                    assert q["best"] == trace[0]
        with engine(api, integrated, r["rules"]) as p:
            for visits in (1048576, 8388608):
                mate = verify(p, api, solve, pos, actors[len(pos) % 2], "any", visits)
                item[str(visits)] = mate
                if mate["status"] != "unknown":
                    assert mate["status"] in ("mate", "nomate")
                    break
        results.append(item)
    print(json.dumps(dict(history=history[580:], follow=follow, trace=results)))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
