"""Tabulate changes in decisions at fixed search limits across matched starting states."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def rows(files):
    return [json.loads(s) for p in files for s in p.read_bytes().splitlines()]


def main(src,earlier,folder):
    study=runpy.run_path(str(src/"measure.py"))
    keys=[tuple(key) for key,_ in study["positions"]()]
    index={k:i+1 for i,k in enumerate(keys)}
    assert len(index)==41
    old={}
    for row in rows([earlier/"coefficient.jsonl"]):
        if row["rule"]=="lishogi":
            key=tuple(row[k] for k in ("run","pair","game","hand"))
            old[index[key],row["cap"]]=row["after"]
    assert len(old)==39*4
    choices={}
    moves=set()
    for row in rows(folder.glob("results-*.jsonl")):
        i=index[tuple(row["key"])]
        k=i,row["cap"],row["keep"],row["n"]
        assert i==row["index"] and k not in choices
        choices[k]=r=row["decision"]
        moves.add((i,r["best"]))
        if row["keep"]=="empty" and i<=39:
            assert old[i,row["cap"]]==r
    modes=study["MODES"]
    limits=study["LIMITS"]
    assert len(choices)==len(keys)*len(limits)*len(modes)
    results={}
    total=Counter()
    for row in rows(folder.glob("mate-*.jsonl")):
        i=index[tuple(row["key"])]
        k=i,row["move"]
        assert k not in results and row["root"]["status"]=="mate" and i==row["index"]
        results[k]=row["result"]
        total[results[k]]+=1
        if "defenses" in row:
            status=Counter(r["status"] for r in row["defenses"].values())
            total["replies"]+=status.total()
            total["open"]+=status["unknown"]
            total.update(r["reason"] for r in row["defenses"].values() if r["status"]=="unknown")
            total.update({"mate_replies":status["mate"],"nomate_replies":status["nomate"]})
            if results[k]=="refuted":
                assert status["nomate"]>0
            if results[k]=="win":
                assert all(s=="mate" or s.startswith("win ") for s in status)
        else:
            assert row["terminal"].startswith("win ") and results[k]=="win"
    assert moves==set(results)
    seven=rows([folder/"seven.jsonl"])
    subset={(r["index"],r["move"]) for r in seven}
    assert len(seven)==len(subset)
    assert subset=={k for k,v in results.items() if v=="refuted"}
    short={(r["index"],r["move"]) for r in seven if r["avoids_seven"] is None}
    assert short=={(13,"4d3c"),(13,"4e3d")}
    more=rows([folder/"confirm.jsonl"])
    extra={(16,"9g9i+")}
    assert extra<=subset and len(more)==5
    second={(r["reply"],r["choice"]):r for r in more if r["step"]=="all"}
    assert len(second)==2
    one=second["5k5c+","4c5c"]
    two=second["10k10h","9h10h11h"]
    last,=[r for r in more if r["step"]=="follow"]
    assert last["reply"]=="5k5c+" and last["choice"]=="4c5c"
    for r,expected in ((one,{"mate":94}),(two,{"mate":100,"nomate":1}),(last,{"mate":87})):
        assert Counter(x["status"] for x in r["defenses"].values())==expected
    assert two["defenses"]["5k5c+"]["status"]=="nomate"
    def get(i,cap,mode):
        return choices[i,cap,*mode]
    def certified(i,cap,mode):
        k=i,get(i,cap,mode)["best"]
        return results[k]=="win" or k in short or k in extra
    def positive(i,cap,mode):
        d=get(i,cap,mode)
        return d["unit"]=="mate" and d["value"]>0
    ids=list(index.values())
    print(json.dumps(dict(total=total,decisions=len(choices),distinct=len(moves),
                          games=len({k[:3] for k in keys}))))
    for cap in limits:
        for mode in modes:
            counts=Counter(results[i,get(i,cap,mode)["best"]] for i in ids)
            assert counts.total()==41
            matches={keys[i-1][:3] for i in ids if certified(i,cap,mode)}
            print(json.dumps(dict(cap=cap,keep=mode[0],n=mode[1],proof=counts,games=len(matches),hits=sum(certified(i,cap,mode) for i in ids),
                reported=sum(positive(i,cap,mode) for i in ids),
                not_proved=[i for i in ids if positive(i,cap,mode) and not certified(i,cap,mode)])))
        for a,b in [(0,1),(0,3),(1,2),(3,4),(0,2),(0,4)]:
            def gains(x,y):
                return [i for i in ids if certified(i,cap,modes[y]) and not certified(i,cap,modes[x])]
            changed=sum(get(i,cap,modes[a])["best"]!=get(i,cap,modes[b])["best"] for i in ids)
            print(json.dumps(dict(cap=cap,before=a,after=b,changed=changed,
                                  gains=gains(a,b),losses=gains(b,a))))


if __name__=="__main__":
    main(Path(__file__).parent,*map(Path,sys.argv[1:]))
