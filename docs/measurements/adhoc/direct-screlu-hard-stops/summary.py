"""Compare cold recommendations without mixing the mate and repetition bands into cp."""
from collections import Counter
from pathlib import Path
import json
from statistics import median
import sys


def load(path):
    sample = [json.loads(line) for line in path.read_bytes().splitlines()]
    assert [r["idx"] for r in sample]==list(range(329))
    return sample


def outcome(row):
    result = row["result"]
    if result["kind"]=="adjudicated_draw":
        return "draw"
    assert result["kind"]=="adjudicated_win"
    return "win" if result["winner"]==row["side"] else "loss"


def grade(child):
    if "end" in child:
        return "end "+child["end"]
    n=int(child["value"])
    if child["unit"]=="mate":
        return "mate+" if n>0 else "mate-"
    assert child["unit"]=="cp"
    if abs(n)>=30000-2*256-1:
        return "rep+" if n>0 else "rep-"
    return n


def contrast(data, trials, a, b):
    changed = []
    summary = Counter()
    cp = []
    special = Counter()
    for i,row in enumerate(trials["x4"]):
        def move(label):
            return row["move"] if label=="real" else trials[label[:2]][i]["trial"][label[3:]]
        x,y=move(a),move(b)
        if x==y:
            continue
        summary["different"]+=1
        c,d=[grade(data[i]["results"][m]) for m in (x,y)]
        info=[i,row["pair"],row["game"],row["turn"],outcome(row),x,y,c,d]
        if isinstance(c,int) and isinstance(d,int):
            cp.append(c-d)
            if abs(c-d)>=300:
                summary[("better_" if c>d else "worse_")+outcome(row)]+=1
                changed.append(info+["better" if c>d else "worse"])
        else:
            v,w=["cp" if isinstance(z,int) else z for z in (c,d)]
            special[v+" to "+w]+=1
            if v!=w:
                changed.append(info+["special"])
    assert summary["different"]==len(cp)+sum(special.values())
    return dict(summary=summary,ordinary=len(cp),median=median(cp),special=special,selected=changed)


def read(root):
    trials = {"x1":load(root/"control.jsonl"),"x4":load(root/"all.jsonl")}
    n={}
    for label,records in trials.items():
        n[label]=dict(stop=Counter(r["trial"]["stop"] for r in records),
                      lower=sum(r["trial"]["partial"] for r in records),
                      partial_diff=sum(r["trial"]["best"]!=r["trial"]["stable"] for r in records))
    summaries={}
    stable={}
    for k,cap in (("low",400000),("high",2000000)):
        data=load(root/(k+".jsonl"))
        assert all(r["cap"]==cap for r in data)
        for i,point in enumerate(data):
            moves={trials["x4"][i]["move"]}|{t[i]["trial"][f] for t in trials.values() for f in ("best","stable")}
            assert set(point["results"])==(moves if len(moves)>1 else set())
        n[k]=sum(len(r["results"]) for r in data)
        summaries[k]={}
        for f in ("stable","best"):
            for a,b in (("real","x1"),("real","x4"),("x1","x4")):
                label=f+"_"+a+"_"+b
                spec=("real" if a=="real" else a+"_"+f,b+"_"+f)
                result=contrast(data,trials,*spec)
                summaries[k][label]=result
                current={(r[0],r[-1]) for r in result["selected"] if r[-1]!="special"}
                stable[label] = current if k=="low" else stable[label]&current
    both={}
    for label,items in stable.items():
        rows=summaries["high"][label]["selected"]
        both[label]=[r for r in rows if (r[0],r[-1]) in items]
    return dict(exposures=n,conditions=summaries,both=both)


if __name__=="__main__":
    print(json.dumps(read(Path(sys.argv[1])),indent=2))
