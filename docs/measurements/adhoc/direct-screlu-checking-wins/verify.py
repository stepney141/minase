"""Recheck forced wins from full game histories in a separate USI engine."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def solve(p, api, history, goal, budget):
    send, read = api["send"], api["read"]
    send(p, "setoption name MateGoal value " + goal, "isready")
    read(p, "readyok")
    send(p, "usinewgame", "position startpos moves "+" ".join(history), "state",
         f"go mate infinite nodes {budget}")
    lines = read(p, "checkmate ")
    assert lines[0].startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")
    assert lines[0].endswith(" status ongoing")
    stats, = [s for s in lines if s.startswith("info string mate-stats ")]
    fields = dict(entry.split("=") for entry in stats.split()[3:])
    opt = [s for s in lines if s.startswith("info string mate-shortest ")]
    reply = dict(status=fields["verified"], reason=fields["reason"], visits=int(fields["visits"]))
    if reply["status"] == "mate":
        assert fields["verification"] == "passed"
        reply["line"] = lines[-1].split()[1:]
        assert len(reply["line"]) >= 1
        if goal == "shortest":
            shortest, = opt
            reply["shortest"] = shortest
    return reply


def check_game(p, api, row, limit):
    run, k, j = row["run"], row["pair"], row["game"]
    pair = json.loads((Path("data/matches",run,"pairs")/f"{k:020}.json").read_text())
    game = pair["games"][j-1]
    turns = game["turns"]
    moves = [t["response"]["usi"] for t in turns]
    for point in row["found"]:
        i = point["hand"]-1
        assert moves[i] == point["actual"]
        assert turns[i]["side"] == point["side"] != game["termination"].get("winner")
        prefix = pair["opening"]["moves"]+moves[:i]
        proof = solve(p,api,prefix,"any",limit)
        assert proof["status"] == "mate" and proof["line"] == point["line"]
        assert proof["visits"] == point["visits"]
        exact = solve(p,api,prefix,"shortest",1000000)
        after = None
        if i+2 < len(turns):
            after = solve(p,api,prefix+moves[i:i+2],"any",65536)
        yield dict(run=run,pair=k,game=j,hand=i+1,actor=point["side"],actual=point["actual"],
                   proved=proof,shortest=exact,after=after)


def main(module, engine, net, data, budget):
    api = runpy.run_path(str(module))
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            api["setup"](p, net, 99999, 4)
            with data.open() as f:
                for line in f:
                    item = json.loads(line)
                    if item["found"]:
                        for result in check_game(p,api,item,budget):
                            print(json.dumps(result,separators=(",",":")),flush=True)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:5]),int(sys.argv[5]))
