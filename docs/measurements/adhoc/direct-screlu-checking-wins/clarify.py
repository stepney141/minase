"""Recheck uncertain lengths and inconclusive positions at a larger node budget."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def targets(folder):
    for line in (folder/"verified-deep.jsonl").read_text().splitlines():
        case = json.loads(line)
        if "upper_bound" in case["shortest"]["shortest"]:
            yield case, "shortest"
    for line in (folder/"follow-deep.jsonl").read_text().splitlines():
        case = json.loads(line)
        if case["status"] == "unknown":
            yield case, "any"


def main(module, solver, engine, net, folder):
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(solver))["solve"]
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            api["setup"](p,net,99999,64)
            for row,goal in targets(folder):
                run,k,j,i = row["run"],row["pair"],row["game"],row["hand"]
                pair = json.loads((Path("data/matches",run,"pairs")/f"{k:020}.json").read_text())
                game = pair["games"][j-1]
                moves = [r["response"]["usi"] for r in game["turns"]]
                assert moves[i-1] == (row["actual"] if goal=="shortest" else row["move"])
                prefix = pair["opening"]["moves"] + moves[:i-1]
                result = solve(p,api,prefix,goal,8000000)
                print(json.dumps(dict(run=run,pair=k,game=j,hand=i,goal=goal,**result),
                                 separators=(",",":")),flush=True)
        finally:
            if p.poll() is None:
                api["send"](p,"quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


if __name__ == "__main__":
    main(*map(Path,sys.argv[1:]))
