"""Check both components of the score shift against the original integer weights."""
import json
from pathlib import Path
import runpy
import sys

import numpy as np


BASE = {c:29+i for i,c in enumerate("PILAMVBRHDEFTCSGOX")}
BASE.update(Q=10,K=11,N=20)
PROMOTED = dict(P=17,I=12,L=22,A=23,M=25,V=24,B=8,R=9,H=27,D=28,
                E=21,F=6,T=26,C=4,S=5,G=7,O=20,X=10)


def component(parse, record, lion, middle, end, delta):
    parts=parse(record["board"])
    black=record["player"]==0
    q=max(0,min(90,len(parts)-2))
    pair=rest=total=0
    if lion!="-":
        file,rank=map(int,lion.split())
        row=13536+12*(rank if black else 11-rank)+file
        total=q*middle[row]+(90-q)*end[row]
    for f,r,c,own,promoted in parts:
        state=(PROMOTED if promoted else BASE)[c]
        # SFEN starts at file 12 and engine rank 11. Only the rank flips for White.
        row=(int(own!=black)*47+state)*144+(11-r if black else r)*12+(12-f)
        total+=q*middle[row]+(90-q)*end[row]
        if state in (29,30):
            pair+=delta[row]
        else:
            rest+=delta[row]
    return total,q*pair,q*rest


def score(engine,net,script,check):
    text=check["run"](engine,net,"lishogi",script,1)
    fields={k:np.array([int(line.split()[3]) for line in text if line.startswith("info string "+k+" ")],dtype=np.int64)
            for k in ["evaluation","linear","nonlinear"]}
    assert all(len(v)==11273 for v in fields.values())
    assert (fields["evaluation"]==np.clip(fields["linear"]+fields["nonlinear"],-28999,28999)).all()
    return fields


def main(work,d,inputs,engine,*nets):
    docs=work/"docs/measurements"
    source=runpy.run_path(str(docs/"adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    check=runpy.run_path(str(docs/"direct-screlu-evaluation/direct-screlu-evaluation-compatibility/compat.py"))
    records=[json.loads(l) for l in inputs.open()]
    assert len(records)==11273
    before,after=[source["sections"]((d/(name+".bin")).read_bytes()) for name in ["before","corrected"]]
    middle=np.array(before["linear_midgame"],np.int64)
    end=np.array(before["linear_endgame"],np.int64)
    delta=np.array(after["linear_midgame"],np.int64)-middle
    assert not np.any(delta[13536:])
    lions=(d/"lion.txt").read_text().splitlines()
    base,pair,rest=np.array([component(check["A"]["pieces"],r,l,middle,end,delta)
                             for r,l in zip(records,lions,strict=True)]).T
    script="".join(check["A"]["position_command"](r["moves"].split())+"eval\n" for r in records)
    limits=[base,base+pair,base+rest,base+pair+rest]
    scores=[score(engine,net,script,check) for net in nets]
    stages=np.array([r["stage"] for r in records])
    result={}
    for name,col,target in zip(["none","two","other","all"],scores,limits,strict=True):
        assert (col["nonlinear"]==scores[0]["nonlinear"]).all()
        linear=np.sign(target)*(np.abs(target)//720)
        assert (linear==col["linear"]).all(),(name,np.flatnonzero(linear!=col["linear"])[:5])
        result[name]={}
        for stage in (40,100):
            take=stages==stage
            changes=col["evaluation"][take]-scores[0]["evaluation"][take]
            result[name][stage]=dict(n=len(changes),changed=int(np.count_nonzero(changes)),
                min=int(changes.min()),max=int(changes.max()),mean=float(changes.mean()),absolute=float(np.abs(changes).mean()))
    for stage in (40,100):
        x,y=pair[stages==stage],rest[stages==stage]
        result[stage]=dict(opposite=int(np.count_nonzero(x*y<0)),larger_pair=int(np.count_nonzero(abs(x)>abs(y))),
                           same_magnitude=int(np.count_nonzero(abs(x)==abs(y))))
    for net,col in zip(nets,scores,strict=True):
        with (d/(net.stem+".static")).open("w") as f:
            for v in col["evaluation"]:
                print(v,file=f)
    print(json.dumps(result,indent=2))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
