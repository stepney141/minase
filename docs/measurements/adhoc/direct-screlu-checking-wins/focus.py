"""Audit an actual game continuation and replay the position with independent normal searches."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def test(module, solver, engine, net, run, number, j, hand):
    pair = json.loads((Path("data/matches",run,"pairs")/f"{number:020}.json").read_text())
    game = pair["games"][j-1]
    turns = game["turns"]
    moves = [t["response"]["usi"] for t in turns]
    pre = pair["opening"]["moves"] + moves[:hand-1]
    actor = turns[hand-1]["side"]
    assert game["termination"].get("winner") != actor
    own = moves[hand-1]
    reply = moves[hand]
    pos = pre + [own]
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(solver))["solve"]
    send, read = api["send"], api["read"]
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            api["setup"](p, net, 99999, 4)
            short = solve(p,api,pre,"shortest",1000000)
            send(p,"usinewgame","position startpos moves "+" ".join(pos),"state","moves")
            state,legal=read(p,"moves ")
            assert state.endswith(" status ongoing")
            choices=legal.split()[1:]
            assert reply in choices and len(set(choices))==len(choices)
            analysis={}
            for response in choices:
                post=pos+[response]
                send(p,"usinewgame","position startpos moves "+" ".join(post),"state")
                result,=read(p,"state ")
                if not result.endswith(" status ongoing"):
                    analysis[response]=dict(status=result.split(" status ")[-1])
                else:
                    analysis[response]=solve(p,api,post,"any",1000000)
            assert analysis[reply]["status"] in ("mate","nomate","unknown")
        finally:
            if p.poll() is None:
                send(p,"quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)
    print(json.dumps(dict(actor=actor,game=j,hand=hand,played=own,reply=reply,
                          shortest=short,defenses=analysis),separators=(",",":")),flush=True)
    for position in (pre, pos, pos+[reply]):
        trial, = api["search"](engine,net,[(position,"nodes 2000000")],99999)
        print(json.dumps(trial,separators=(",",":")),flush=True)


if __name__=="__main__":
    test(*map(Path,sys.argv[1:5]),sys.argv[5],*map(int,sys.argv[6:]))
