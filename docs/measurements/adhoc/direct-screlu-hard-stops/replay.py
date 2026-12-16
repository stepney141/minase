"""Replay all valid hard stops on one side without transferring search state."""
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys


def positions(run, last, role):
    base=Path("data/matches",run)
    manifest=json.loads((base/"manifest.json").read_bytes())
    assert role in ("candidate","baseline")
    assert manifest["rules_source"]=="lishogi" and not manifest["ponder"]
    assert manifest["hash_mb"][role]==256 and manifest["engine_threads"][role]==1
    for i in range(1,last+1):
        pair=json.loads((base/"pairs"/f"{i:020}.json").read_bytes())
        assert pair["pair_number"]==i
        if pair["category"] is None:
            continue
        for j,game in enumerate(pair["games"],1):
            hist=pair["opening"]["moves"].copy()
            for h,t in enumerate(game["turns"],1):
                move=t["response"]["usi"]
                if t["stop_reason"]=="hard" and (game["candidate_color"]==t["side"])==(role=="candidate"):
                    assert t["evaluation"]["bound"]=="exact"
                    key=dict(pair=i,game=j,turn=h,side=t["side"],move=move,
                             elapsed=t["think_time_ns"],completed=t["completed_time_ms"],
                             score=t["evaluation"],result=game["termination"])
                    yield key,hist.copy()
                hist.append(move)


def query(engine,net,moves,limit):
    cmds = ["setoption name RuleSet value lishogi","setoption name Threads value 1",
            "setoption name USI_Hash value 256","setoption name ResignValue value 99999",
            "setoption name ByoyomiMargin value 0",f"setoption name EvalFile value {net}",
            "isready","usinewgame","position startpos moves "+" ".join(moves),"state","moves","go "+limit]
    p=subprocess.run([engine,"--protocol","usi"],input="\n".join(cmds)+"\n",
                     capture_output=True,text=True,check=True,timeout=60)
    lines=p.stdout.splitlines()
    assert not p.stderr and "info string network_sha256 "+net.stem in lines
    state,=[s for s in lines if s.startswith("state ")]
    if not state.endswith(" status ongoing"):
        return dict(end=state.split(" status ")[1])
    assert "error" not in p.stdout.lower() and "readyok" in lines
    legal,=[s.split()[1:] for s in lines if s.startswith("moves ")]
    stop,=[s.split()[3] for s in lines if s.startswith("info string stop ")]
    out=[s for s in lines if s.startswith("info depth ")]
    text=out[-1]
    assert lines[-1].startswith("bestmove ")
    best=lines[-1].split()[1]
    assert best in legal
    partial="info string partial" in lines
    hit=re.fullmatch(r"info depth (\d+) score (cp|mate) ([-+]?\d+)( lowerbound)?(?: nodes (\d+) nps \d+ time (\d+))? pv (.*)",text)
    depth,unit,value,bound,nodes,ms,pv=hit.groups()
    assert bool(bound)==partial and best==pv.split()[0]
    assert partial or nodes and ms
    exact=out[-2] if partial else text
    stable=exact.split(" pv ")[1].split()[0]
    assert stable in legal and "bound" not in exact
    assert int(exact.split()[2])==int(depth)-int(partial)
    return dict(best=best,stable=stable,stop=stop,depth=int(depth),unit=unit,value=value,partial=partial,
                nodes=None if nodes is None else int(nodes),ms=None if ms is None else int(ms))


def main(exe,net,run,last,role,first,count,factor):
    m=json.loads(Path("data/matches",run,"manifest.json").read_bytes())[role]
    assert sha256(net.read_bytes()).hexdigest()==net.stem==m["network_sha256"]
    assert sha256(exe.read_bytes()).hexdigest()==m["identity"]["sha256"]
    cases=list(positions(run,last,role))
    assert 0<=first<first+count<=len(cases) and factor in (1,4)
    for idx in range(first,first+count):
        key,hist=cases[idx]
        ms=(factor*key["elapsed"]+999999)//1000000
        result=query(exe,net,hist,f"movetime {ms}")
        assert "best" in result
        print(json.dumps(dict(idx=idx,**key,ms=ms,trial=result)),flush=True)


if __name__=="__main__":
    a,b,c,d,e,f,g,h=sys.argv[1:]
    main(Path(a),Path(b),c,int(d),e,int(f),int(g),int(h))
