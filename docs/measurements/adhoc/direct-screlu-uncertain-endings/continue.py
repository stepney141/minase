"""Join the same turn numbers across budgets and choose only unresolved turns for the next check."""
from collections import Counter
import json
from pathlib import Path
import sys


def rows(path):
    return [json.loads(s) for s in path.read_bytes().splitlines()]


def key(record):
    return record["run"],record["pair"],record["game"]


def summarize(records):
    counts=Counter()
    for r in records:
        stats=r["stats"]
        result=stats["verified"]
        assert stats["reason"] in ("none","node_budget","no_witness")
        assert (result=="unknown")==(stats["reason"]!="none")
        if result=="unknown":
            counts[stats["reason"]]+=1
            counts["core_"+stats["core"]]+=1
            counts["verification_"+stats["verification"]]+=1
            if stats["reason"]=="node_budget":
                assert int(stats["visits"])==r["budget"]
        else:
            assert stats["verification"]=="passed" and result in ("mate","nomate")
        counts[result]+=1
        counts["store_failures"]+=int(stats["store_failures"])
        counts["visits"]+=int(stats["visits"])
        counts["contradictions"]+=int(stats["contradictions"])
    counts["games"]=len(set(map(key,records)))
    counts["uncertain_games"]=len({key(r) for r in records if r["stats"]["verified"]=="unknown"})
    counts["turns"]=len(records)
    return dict(counts)


def combine(source,output,mb,limit):
    known={}
    original=rows(source)
    for row in original:
        for hand,reason in row["open"]:
            k=key(row)+(hand,)
            assert k not in known
            known[k]=reason
    results=rows(output)
    unstable=set()
    for r in results:
        k=key(r)+(r["hand"],)
        assert known.pop(k)==r["prior"]
        assert r["hash_mb"]==mb and r["budget"]==limit
        if r["stats"]["verified"]=="unknown":
            unstable.add(k)
    assert not known
    for row in original:
        row["open"]=[[h,d] for h,d in row["open"] if key(row)+(h,) in unstable]
        row["unknown"]=dict(Counter(d for h,d in row["open"]))
    assert sum(len(r["open"]) for r in original)==len(unstable)
    return results,original


def main(directory,name,mode):
    first,remaining=combine(directory/(name+".jsonl"),directory/(name+"-64-8388608.jsonl"),64,8388608)
    assert len(first)=={"c1":127,"c2":115}[name]
    again=directory/(name+"-open.jsonl")
    if mode=="select":
        with again.open("x") as f:
            for row in remaining:
                print(json.dumps(row,separators=(",",":")),file=f)
        selected=first
    else:
        assert mode=="finish" and rows(again)==remaining
        high,unused=combine(again,directory/(name+"-256-33554432.jsonl"),256,33554432)
        selected=[r for r in first if r["stats"]["verified"]!="unknown"]+high
        assert len(selected)==len(first)
        print(json.dumps({"second":summarize(high)}))
    overall={"all":summarize(selected)}
    for role in ("candidate","baseline"):
        overall[role]=summarize([r for r in selected if r["role"]==role])
    print(json.dumps(overall))
    for r in selected:
        if r["stats"]["verified"]=="mate":
            print(json.dumps(r))


if __name__=="__main__":
    main(Path(sys.argv[1]),sys.argv[2],sys.argv[3])
