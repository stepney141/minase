"""Repeat recorded completed depths from different restart points without deviating from the game."""
import json
from pathlib import Path
import runpy
import sys


def histories(root,i,j,h):
    pair=json.loads((root/"pairs"/f"{i:020d}.json").read_bytes())
    game=pair["games"][j-1]
    turns=game["turns"]
    actor=turns[h-1]["side"]
    assert actor==game["candidate_color"]
    history=pair["opening"]["moves"].copy()
    jobs=[]
    for turn in turns[:h-1]:
        if turn["side"]==actor:
            e=turn["evaluation"]
            assert e["perspective"]==actor and e["bound"]=="exact" and e["depth"]>=1
            jobs.append((history.copy(),"depth "+str(e["depth"])))
        history.append(turn["response"]["usi"])
    return jobs,(history,"nodes 2000000")


def main(earlier,src,run,i,j,h,lengths):
    search=runpy.run_path(str(earlier/"replay.py"))["search"]
    spec=runpy.run_path(str(src/"confirm.py"))["setup_run"]
    root=Path("data/matches",run)
    engine,net=spec(root,"candidate")
    jobs,current=histories(root,i,j,h)
    for count in lengths:
        n=len(jobs) if count=="all" else int(count)
        assert 0<=n<=len(jobs)
        recent=jobs[len(jobs)-n:]
        previous=search(engine,net,recent+[current],99999)
        assert len(previous)==len(recent)+1
        for (_,limit),result in zip(recent,previous[:-1],strict=True):
            if result["depths"][-1][0]!=int(limit.split()[1]):
                raise ValueError((limit,result["depths"][-1]))
        report=previous[-1]
        print(json.dumps(dict(n=n,total=len(jobs),**report)),flush=True)


if __name__=="__main__":
    main(Path(sys.argv[1]),Path(__file__).parent,sys.argv[2],*map(int,sys.argv[3:6]),sys.argv[6:])
