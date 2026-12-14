"""Find the first USI resignation averted by playing to the recorded result."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def scan(src,name,n):
    api=runpy.run_path(str(src/"resignation.py"))
    run=Path("data/matches",name)
    spec=json.loads((run/"manifest.json").read_bytes())
    sides=("candidate","baseline")
    numbers={"valid":{s:Counter() for s in sides},"excluded":{s:Counter() for s in sides}}
    exceptions=[]
    for i in range(1,n+1):
        pair=json.loads((run/"pairs"/f"{i:020}.json").read_bytes())
        assert pair["pair_number"]==i
        assert [g["candidate_color"] for g in pair["games"]]==["black","white"]
        pool="valid" if pair["category"] is not None else "excluded"
        tally=numbers[pool]
        for j,game in enumerate(pair["games"],1):
            finished=game["termination"]
            seen=set()
            for c in tally.values():
                c["games"]+=1
            for ply,turn in enumerate(game["turns"],1):
                assert turn["response"]["kind"]=="move"
                e,side=turn["evaluation"],turn["side"]
                assert e is None or e["perspective"]==side
                role="candidate" if side==game["candidate_color"] else "baseline"
                state=api["group"](e)
                c=tally[role]
                c["turns"]+=1
                c[state]+=1
                if state in ("no_report","partial"):
                    assert e is None and turn["completed_time_ms"] is None
                    assert turn["stop_reason"]=="hard"
                if state not in ("low","mated_in") or side in seen:
                    continue
                first=not seen
                seen.add(side)
                result=api["outcome"](finished,side)
                c["ever_"+result]+=1
                if first:
                    c["first_"+state]+=1
                    c["first_"+result]+=1
                    c["subsequent"]+=len(game["turns"])-ply
                if result!="loss":
                    exceptions.append(dict(pair=i,game=j,ply=ply,side=side,role=role,
                                      state=state,result=result,first=first,evaluation=e))
            for c in tally.values():
                c["none"]+=not seen
                c["both"]+=len(seen)==2
    for a,b in (t.values() for t in numbers.values()):
        assert a["games"]==b["games"]==a["none"]+sum(t["first_low"]+t["first_mated_in"] for t in (a,b))
        assert all(t["first_low"]+t["first_mated_in"]==sum(t["first_"+r]
                   for r in ("loss","draw","win","cutoff")) for t in (a,b))
    return dict(run=name,pairs=n,identities={r:[spec[r]["identity"],spec[r]["network_sha256"]]
                for r in sides},counts=numbers,exceptions=exceptions)


if __name__=="__main__":
    print(json.dumps(scan(Path(sys.argv[1]),sys.argv[2],int(sys.argv[3])),indent=2))
