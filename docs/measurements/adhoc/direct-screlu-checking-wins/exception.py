"""Recheck the exceptional positive mate score without any previous search state."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def examine(module, src, net, engines):
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(src/"verify.py"))["solve"]
    check = runpy.run_path(str(src/"choices.py"))["outcomes"]
    pair = json.loads(Path("data/matches/direct-screlu-evaluation-corrected-vs-v260-stc/pairs/00000000000000000124.json").read_bytes())
    game = pair["games"][1]
    r = game["turns"][372]
    assert r["side"] == "black" and r["response"]["usi"] == "4e3f4f"
    origin = pair["opening"]["moves"]+[t["response"]["usi"] for t in game["turns"][:372]]
    for engine in engines:
        with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as p:
            try:
                api["setup"](p, net, 99999, 4)
                short = solve(p, api, origin, "shortest", 1000000)
                escapes = check(api, solve, p, origin, "4d3c", "black", 1000000)["defenses"]
                assert [m for m,v in escapes.items() if v["status"] == "nomate"] == ["6a5b"]
                print(json.dumps(dict(engine=str(engine), proof=short, escapes=escapes)), flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p,"quit")
                if p.wait(timeout=20):
                    raise ValueError(p.returncode)
        for nodes in (2000000, 32000000):
            for extra in ([], ["4d3c"], ["4d3c", "6a5b"]):
                row, = api["search"](engine, net, [(origin + extra, f"nodes {nodes}")], 99999)
                assert row["depths"][-1][3] <= nodes
                print(json.dumps(dict(engine=str(engine), extra=extra, nodes=nodes, **row)), flush=True)


if __name__ == "__main__":
    examine(*map(Path, sys.argv[1:4]), list(map(Path, sys.argv[4:])))
