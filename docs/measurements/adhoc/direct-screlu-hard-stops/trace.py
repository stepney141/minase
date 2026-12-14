"""Revisit sign changes and large shifts, then play from each observed choice."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys


def sample(src, work, run):
    api=runpy.run_path(str(src/"replay.py"))
    groups=runpy.run_path(str(src/"summary.py"))
    pairs=list(api["positions"](run,151,"candidate"))
    control=groups["load"](work/"control.jsonl")
    longer=groups["load"](work/"all.jsonl")
    big={r[0] for r in groups["read"](work)["both"]["stable_real_x4"]}
    mixed=set()
    sign=set()
    for label in ("low","high"):
        data=groups["load"](work/(label+".jsonl"))
        for p,row in zip(data,longer,strict=True):
            original=row["move"]
            alt=row["trial"]["stable"]
            if original==alt:
                continue
            a,b=[groups["grade"](p["results"][m]) for m in (original,alt)]
            if isinstance(a,int) and isinstance(b,int):
                if a*b<=0:
                    sign.add(p["idx"])
            elif a!=b:
                mixed.add(p["idx"])
    assert len(pairs)==329
    for i in sorted(big|sign|mixed):
        key,hist=pairs[i]
        for source in (control[i],longer[i]):
            assert all(source[k]==v for k,v in key.items())
        choices=[key["move"],control[i]["trial"]["stable"],longer[i]["trial"]["stable"]]
        assert choices[0]!=choices[-1]
        yield dict(idx=i,big=i in big,sign=i in sign,choices=choices,
                   actual=groups["outcome"](key),side=key["side"]),hist


def continue_game(usi,parser,player,net,prefix,move,cap):
    hist=prefix+[move]
    trace=[]
    with usi["start"](player[0],net) as black,usi["start"](player[1],net) as white:
        for engine in (black,white):
            print("usinewgame",file=engine.stdin,flush=True)
        while True:
            actor=len(hist)%2
            engine=(black,white)[actor]
            status=parser["query"](usi,engine,hist)
            if status!="ongoing" or len(hist)==4096:
                assert status==parser["query"](usi,(black,white)[1-actor],hist)
                return dict(status=status,trace=trace)
            action=parser["choose"](usi,engine,cap)
            trace.append(action)
            hist.append(action[0])


def run(src,work,run,net,mode,first,stop):
    manifest=json.loads(Path("data/matches",run,"manifest.json").read_bytes())
    apps=[]
    sha=sha256(net.read_bytes()).hexdigest()
    for role in ("candidate","baseline"):
        entry=manifest[role]
        assert entry["network_sha256"]==net.stem==sha
        identity=entry["identity"]
        engine=Path("target/match-cache",identity["hash"],"minase")
        assert sha256(engine.read_bytes()).hexdigest()==identity["sha256"]
        apps.append(engine)
    usi=runpy.run_path(str(src.parent/"direct-screlu-human-games/measure.py"))
    parser=runpy.run_path(str(src.parent/"direct-screlu-short-wins/continue.py"))
    query=runpy.run_path(str(src/"replay.py"))["query"]
    assert mode in ("search","play") and 0<=first<stop<=329
    for key,hist in sample(src,work,run):
        if not first<=key["idx"]<stop:
            continue
        assert key["side"]==("black" if len(hist)%2==0 else "white")
        players=apps if key["side"]=="black" else apps[::-1]
        for n in ((8000000,) if mode=="search" else (20000,80000)):
            for move in dict.fromkeys(key["choices"]):
                if mode=="play":
                    info=continue_game(usi,parser,players,net,hist,move,n)
                else:
                    info=query(apps[0],net,hist+[move],f"nodes {n}")
                    if "end" not in info:
                        assert info["stop"] in ("nodes","depth") and not info["partial"]
                print(json.dumps(dict(**key,tree=n,choice=move,**info),separators=(",",":")),flush=True)


if __name__=="__main__":
    run(Path(sys.argv[1]),Path(sys.argv[2]),sys.argv[3],Path(sys.argv[4]),sys.argv[5],*map(int,sys.argv[6:]))
