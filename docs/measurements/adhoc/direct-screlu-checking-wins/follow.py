"""Trace the fate of verified checking lines in actual game continuations."""
import json,runpy,subprocess,sys
from pathlib import Path

def follow(p,api,solve,run,k,j,hand,max_follow):
    pair=json.loads((Path("data/matches",run,"pairs")/f"{k:020}.json").read_text())
    game=pair["games"][j-1]
    turns=game["turns"]
    moves=[t["response"]["usi"] for t in turns]
    side=turns[hand-1]["side"]
    assert side!=game["termination"].get("winner")
    for i in range(hand-1,min(len(moves),hand-1+max_follow*2),2):
        prefix=pair["opening"]["moves"]+moves[:i]
        assert side==turns[i]["side"]
        result=solve(p,api,prefix,"any",1000000)
        print(json.dumps(dict(run=run,pair=k,game=j,hand=i+1,move=moves[i],side=side,**result),
                         separators=(",",":")),flush=True)
        if result["status"]=="nomate":
            break

def main(module,solver,engine,net,specs):
    api=runpy.run_path(str(module))
    solve=runpy.run_path(str(solver))["solve"]
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True) as p:
        try:
            api["setup"](p,net,99999,4)
            for spec in specs:
                run,*rest=spec.split(":")
                follow(p,api,solve,run,*map(int,rest))
        finally:
            if p.poll() is None:
                api["send"](p,"quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:5]),sys.argv[5:])
