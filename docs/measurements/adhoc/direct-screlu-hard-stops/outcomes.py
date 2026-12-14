"""Check the set of starting moves and compare continuations by search limit."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def outcome(row):
    status=row["status"].split()
    if status[0]=="ongoing":
        return None
    if status[0]=="draw":
        return 1
    assert status[0]=="win" and status[1] in ("black","white")
    return 2*int(status[1]==row["side"])


def compare(src,work,run):
    sample=dict()
    for item,hist in runpy.run_path(str(src/"trace.py"))["sample"](src,work,run):
        sample[item["idx"]]=item,len(hist)
    played={}
    recap={}
    ref=runpy.run_path(str(src/"summary.py"))
    initial=ref["read"](work)
    large=initial["both"]["stable_real_x4"]
    mixed={r[0] for table in initial["conditions"].values()
           for r in table["stable_real_x4"]["selected"] if r[-1]=="special"}
    direction={r[0]:r[-1] for r in large}
    for name,output,limits in (("continuations",played,(20000,80000)),("reviewed",recap,(8000000,))):
        with (work/(name+".jsonl")).open() as f:
            for key,prior in sample.values():
                for cap in limits:
                    rows={}
                    for chosen in dict.fromkeys(key["choices"]):
                        entry=json.loads(next(f))
                        assert entry["choice"]==chosen and entry["tree"]==cap
                        assert all(entry[k]==v for k,v in key.items())
                        if name=="continuations":
                            assert prior+1+len(entry["trace"])<=4096
                            rows[chosen]=outcome(entry)
                            if rows[chosen] is None:
                                assert prior+1+len(entry["trace"])==4096
                        else:
                            rows[chosen]=ref["grade"](entry)
                    output[(key["idx"],cap)]=[rows[m] for m in key["choices"]]
            assert f.readline()==""
    stats={}
    changes=[]
    for label in ("better","worse","sign","mixed","all"):
        ids=[i for i,(key,_) in sample.items()
             if label=="all" or (label=="sign" and key["sign"]) or (label=="mixed" and i in mixed)
             or direction.get(i)==label]
        counts=Counter()
        score=Counter()
        for i in ids:
            x,_,y=recap[i,8000000]
            if isinstance(x,int) and isinstance(y,int):
                counts["cp"]+=1
                counts["gain"]+=x-y>=300
                counts["loss"]+=y-x>=300
                counts["cross"]+=x*y<=0
            else:
                counts["special"]+=1
            cold=[]
            for limit in (20000,80000):
                a,b,c=played[i,limit]
                cold.append([a,b,c])
                for j,v in enumerate((a,b,c)):
                    score[f"{limit}_{j}_{v}"]+=1
                if a is not None and c is not None:
                    score[f"{limit}_delta_{(c>a)-(c<a)}"]+=1
            if None not in [r[j] for r in cold for j in (0,2)]:
                counts["both_up"]+=all(r[2]>r[0] for r in cold)
                counts["both_down"]+=all(r[2]<r[0] for r in cold)
                counts["both_equal"]+=all(r[2]==r[0] for r in cold)
            if label=="all":
                item=sample[i][0]
                changes.append([i,item["actual"],item["big"],item["sign"],x,y,*cold])
        stats[label]=dict(n=len(ids),counts=counts,score=score)
    print(json.dumps(dict(stats=stats,changes=changes),indent=2))


if __name__=="__main__":
    compare(Path(sys.argv[1]),Path(sys.argv[2]),sys.argv[3])
