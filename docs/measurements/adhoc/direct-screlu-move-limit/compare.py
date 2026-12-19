"""Recount games containing searches that failed to return a verified answer."""
from collections import Counter
import json
from pathlib import Path
import sys


def load(path):
    rows={}
    for line in path.read_bytes().splitlines():
        row=json.loads(line)
        key=row["run"],row["pair"],row["game"]
        assert key not in rows
        assert row["tested"]==len(row["found"])+row["no_mate"]+sum(row["unknown"].values())
        rows[key]=row
    return rows


def analyze(before,after):
    games=load(before)
    replayed=load(after)
    pairs={k[:2] for k,v in games.items() if v["unknown"]}
    assert set(replayed)=={k for k in games if k[:2] in pairs}
    new=[]
    prior=Counter()
    final=Counter()
    for key,row in replayed.items():
        old=games[key]
        assert all(old[k]==row[k] for k in ("candidate","turns","tested","result"))
        for c,v in ((prior,old),(final,row)):
            c.update(v["unknown"])
            c.update(positions=v["tested"],no_mate=v["no_mate"],found=len(v["found"]),visits=v["visits"])
        prev={r["hand"] for r in old["found"]}
        curr={r["hand"] for r in row["found"]}
        assert prev<=curr
        new.extend([*key,h] for h in sorted(curr-prev))
    return dict(pairs=len(pairs),games=len(replayed),before=prior,after=final,new=new)


if __name__=="__main__":
    print(json.dumps(analyze(*map(Path,sys.argv[1:])),allow_nan=False))
