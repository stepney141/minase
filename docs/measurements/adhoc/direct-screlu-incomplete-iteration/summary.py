"""Check stopping and root pass accounting at all three budgets."""
from collections import Counter
import json
from pathlib import Path
import sys


def data(path):
    with path.open() as f:
        return [json.loads(line) for line in f]


def check(d):
    short = json.loads((d/"pilot.json").read_bytes())
    full = json.loads((d/"longer.json").read_bytes())
    assert short == json.loads((d/"traced.json").read_bytes())
    assert full == json.loads((d/"original.json").read_bytes())
    assert short["stop"]=="info string stop nodes" and full["stop"]=="info string stop depth"
    assert short["depths"]==full["depths"][:-1] and short["best"]==full["best"]=="6a5b"
    final = full["depths"][-1]
    assert final[:3]==[30,"mate","-4"] and len(final[-1].split())==6
    last=short["depths"][-1][3]
    failed = []
    explored = []
    for line in (d/"longer.log").read_text().splitlines():
        if line.startswith("pass 30 "):
            _,_,depth,low,high,value,move,nodes,total = line.split()
            depth,low,high,value,nodes,total=map(int,(depth,low,high,value,nodes,total))
            assert depth==29 and move=="6a5b" and last+nodes==total
            assert value<high
            if value<=low:
                assert len(failed)==len(explored)
                failed.append(nodes)
            explored.append([low,high,value,nodes,total])
            last=total
    assert len(failed)+1==len(explored) and last==final[3]
    for name,limit in (("pilot",4000000),("traced",128000000)):
        log=(d/(name+".log")).read_text().splitlines()
        move=log[-1].split()
        assert move[0]=="branch" and int(move[1])==limit and move[3]=="0" and move[-1]=="None"
    return dict(passes=explored,nodes=last-short["depths"][-1][3],failed=sum(failed))


def aggregate(folder,name):
    summary=json.loads((folder/(name+".json")).read_bytes())
    cases=data(folder/name/"cold.jsonl")
    assert len(cases)==40
    stats=summary["stats"]
    for key in stats:
        r=stats[key]
        selected=[x for x in cases if x["selected"]==key and x["role"]==key]
        assert [x["case"] for x in selected]==r.pop("largest")
        assert r["exact"]==r["hard"]
        r["lag_percent"]=r["lag_ns"]/r["total_ns"]*100
        r["soft_ms"]=r["soft_lag_ns"]/r["soft"]/1e6
        rows=[x for x in cases if x["role"]==key]
        assert len(rows)==20
        counts=Counter()
        for x in rows:
            c=Counter(x["counts"])
            assert c["low_nodes"]+c["high_nodes"]+c["exact_nodes"]==c["last_pass"]
            assert c["tail_low_nodes"]+c["tail_high_nodes"]==c["last_pass"]-x["last"][3]
            counts.update(c)
            counts["tail"]+=4000000-x["last"][3]
            counts["any_tail_low"]+=c["tail_low"]>0
            counts["any_tail_high"]+=c["tail_high"]>0
            counts["first_move_changed"]+=x["case"]["move"]!=x["last"][-1].split()[0]
        r["cold"]=counts
    return summary


def summarize(folder):
    windows=data(folder/"sensitivity.jsonl")
    assert [x["mask"] for x in windows]==[None]+list(range(8))
    return dict(stages=[aggregate(folder,name) for name in ("c1","c2")],
                deep=check(folder/"search"),
                windows=[[row["mask"],row["first"],row["moves"][-1]] for row in windows])


if __name__=="__main__":
    print(json.dumps(summarize(Path(sys.argv[1])),indent=2,allow_nan=False))
