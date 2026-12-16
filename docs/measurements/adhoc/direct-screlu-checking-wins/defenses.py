"""Probe forced checking wins after every defense that can last six plies."""
from collections import Counter
import json
from pathlib import Path
import runpy
import subprocess
import sys


def probes(p, api, solve, defenses, budget):
    for line in defenses.read_text().splitlines():
        choice = json.loads(line)
        name,k,j,i = (choice[field] for field in ("run","pair","game","hand"))
        pair = json.loads((Path("data/matches", name, "pairs")/f"{k:020}.json").read_text())
        game = pair["games"][j-1]
        played = [t["response"]["usi"] for t in game["turns"]]
        history = pair["opening"]["moves"] + played[:i-1]
        assert game["turns"][i-1]["side"] != game["termination"]["winner"]
        assert i in (len(played),len(played)-1)
        for defense in choice["avoid_six"]:
            assert defense != played[i-1]
            trial = history + [defense]
            api["send"](p, "usinewgame", "position startpos moves "+" ".join(trial), "state")
            state, = api["read"](p, "state ")
            status = state.split(" status ")[1]
            if status == "ongoing":
                result = solve(p, api, trial, "any", budget)
            else:
                assert not status.startswith("win "+game["termination"]["winner"])
                result = dict(status=status)
            yield dict(run=name,pair=k,game=j,hand=i,move=defense,**result)


def main(module, solver, engine, net, defenses, budget):
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(solver))["solve"]
    counts = Counter()
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            api["setup"](p, net, 99999, 4)
            for point in probes(p, api, solve, defenses, budget):
                print(json.dumps(point,separators=(",",":")),flush=True)
                counts[point["status"]] += 1
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)
    print(counts, file=sys.stderr)


if __name__ == "__main__":
    main(*map(Path,sys.argv[1:6]), int(sys.argv[6]))
