"""Measure ordinary search after 0, 4 or 16 earlier searches on a fixed game path."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys

MODES=(("empty",0),("both",4),("tt",4),("both",16),("tt",16))
LIMITS=(20000,80000,400000,2000000)


def positions():
    seen=set()
    inputs=Path(__file__).with_name("positions.tsv")
    for row in inputs.read_text().splitlines():
        run,n,j,h=row.split("\t")
        n,j,h=map(int,(n,j,h))
        key=run,n,j,h
        assert key not in seen
        seen.add(key)
        root=Path("data/matches",run)
        assert json.loads((root/"manifest.json").read_text())["rules_source"]=="lishogi"
        pair=json.loads((root/"pairs"/f"{n:020d}.json").read_bytes())
        assert pair["category"] is not None and pair["pair_number"]==n
        game=pair["games"][j-1]
        turns=game["turns"]
        actor=turns[h-1]["side"]
        assert game["termination"].get("winner")!=actor
        history=pair["opening"]["moves"]+[t["response"]["usi"] for t in turns[:h-1]]
        assert actor==("black" if len(history)%2==0 else "white")
        assert h>=33
        yield key,history
    assert len(seen)==41


def examine(api,exe,net,moves,keep,n,limit):
    send,read=api["send"],api["read"]
    with subprocess.Popen([exe,"--protocol","usi"],text=True,stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as p:
        try:
            api["setup"](p,net,99999)
            for offset in range(n,0,-1):
                api["query"](p,moves[:-2*offset],"nodes 80000")
            if keep=="tt":
                send(p,"setoption name Threads value 2","setoption name Threads value 1")
            send(p,"isready")
            read(p,"readyok")
            result=api["query"](p,moves,"nodes "+str(limit))
            depth,unit,value,used,pv=result["depths"][-1]
            assert used<=limit and pv.split()[0]==result["best"]
            return dict(best=result["best"],depth=depth,unit=unit,value=int(value),used=used)
        finally:
            if p.poll() is None:
                send(p,"quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def main(src,exe,net,lo,hi):
    assert sha256(exe.read_bytes()).hexdigest()=="ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    assert sha256(net.read_bytes()).hexdigest()==net.stem=="d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
    api=runpy.run_path(str(src/"replay.py"))
    jobs=list(positions())
    assert 1<=lo<=hi<=len(jobs)
    for i in range(lo,hi+1):
        key,moves=jobs[i-1]
        for limit in LIMITS:
            for keep,n in MODES:
                decision=examine(api,exe,net,moves,keep,n,limit)
                print(json.dumps(dict(index=i,key=key,keep=keep,n=n,cap=limit,
                                      decision=decision),separators=(",",":")),flush=True)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:4]),*map(int,sys.argv[4:]))
