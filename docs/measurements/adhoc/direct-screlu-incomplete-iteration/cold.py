"""Re-read hard stops with a cold table. Identify retries by the original bounds."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def passes(log, last):
    rows = []
    current = None
    for line in log.read_text().splitlines():
        key, *fields = line.split()
        if key == "start":
            assert current is None
            current = tuple(map(int,fields))
        elif key == "pass":
            depth, window, lo, hi, score = map(int, fields[:5])
            n, end = map(int,fields[-2:])
            assert current == (depth,window,lo,hi,end-n)
            kind = "low" if score <= lo else "high" if score >= hi else "exact"
            rows.append((depth,n,kind,end,score))
            current = None
        else:
            assert key in ("move","branch")
    counts = Counter()
    for depth,n,kind,end,score in rows:
        counts[kind] += 1
        counts[kind+"_nodes"] += n
        if depth==last+1:
            counts["tail_"+kind] += 1
            counts["tail_"+kind+"_nodes"] += n
    assert [r[0] for r in rows if r[2]=="exact"] == list(range(1,last+1))
    assert sum(r[1] for r in rows)==rows[-1][3]
    if current:
        assert current[0]==last+1 and current[-1]==rows[-1][3]
    counts["last_pass"] = rows[-1][3]
    return counts


def replay(src, home, net, name, after, before):
    run = runpy.run_path(str(src/"observe.py"))["run"]
    data = json.loads((home/(name+".json")).read_text())
    output = home/name
    output.mkdir()
    with (output/"cold.jsonl").open("x") as out:
        for selected, stats in data["stats"].items():
            for idx, item in enumerate(stats["largest"]):
                p, g, h = item["pair"],item["game"],item["turn"]
                pair = json.loads(Path("data/matches",data["name"],"pairs",f"{p:020}.json").read_bytes())
                game = pair["games"][g-1]
                t = game["turns"][h-1]
                assert (game["candidate_color"]==t["side"])==(selected=="candidate")
                assert t["response"]["usi"]==item["move"] and t["stop_reason"]=="hard"
                history = pair["opening"]["moves"]+[x["response"]["usi"] for x in game["turns"][:h-1]]
                for role, exe in (("candidate",after),("baseline",before)):
                    tag = output/f"{selected}-{idx}-{role}"
                    logged = run(home/role,net,history,"nodes 4000000",tag)
                    official = run(exe,net,history,"nodes 4000000",Path(str(tag)+"-official"))
                    assert logged==official and official["stop"]=="info string stop nodes"
                    last = logged["depths"][-1]
                    counts = passes(tag.with_suffix(".log"),last[0])
                    assert last[3] <= counts["last_pass"] <= 4000000
                    print(json.dumps(dict(selected=selected,case=item,role=role,last=last,counts=counts)),
                          file=out,flush=True)


if __name__=="__main__":
    replay(*map(Path,sys.argv[1:4]),sys.argv[4],*map(Path,sys.argv[5:7]))
