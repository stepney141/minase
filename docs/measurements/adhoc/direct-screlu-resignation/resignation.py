"""Compare the default resignation criterion with the result of games played to the end."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

REVISION = "e057548780ba86738fd1c25bcd67ab24b49b7430"


def outcome(result, side):
    if result["kind"] == "adjudicated_win":
        return "win" if side == result["winner"] else "loss"
    assert result["kind"] in ("cutoff","adjudicated_draw")
    return "cutoff" if result["kind"] == "cutoff" else "draw"


def group(e):
    if e is None or e["depth"] == 0:
        return "no_report"
    if e["bound"] != "exact":
        assert e["bound"] == "lower"
        return "partial"
    s = e["score"]
    if s["kind"] == "cp":
        v = s["value"]
        assert abs(v) < 29744
        if v <= -29487:
            return "negative_repetition"
        if v <= -20000:
            return "low"
        return "cp"
    assert s["kind"] in ("mated_in","mate_in")
    return s["kind"]


def main(specs):
    totals = defaultdict(Counter)
    by_network = defaultdict(Counter)
    by_run = defaultdict(Counter)
    adverse = []
    closest = {}
    for spec in specs:
        name,n = spec.split("=")
        d = Path("data/matches") / name
        m = json.loads((d / "manifest.json").read_text())
        assert m["engine_threads"]=={"candidate":1,"baseline":1} and not m["ponder"]
        for key in ("candidate","baseline"):
            assert m[key]["identity"]["hash"]==REVISION
        for k in range(1,int(n)+1):
            pair = json.loads((d/"pairs"/f"{k:020}.json").read_text())
            assert k==pair["pair_number"]
            pool = "discarded" if pair["category"] is None else "valid"
            for j,g in enumerate(pair["games"],1):
                c=totals[pool]
                r=by_run[pool+" "+name]
                c["games"]+=1
                r["games"]+=1
                result=g["termination"]
                c[result["kind"]]+=1
                seen=set()
                for i,turn in enumerate(g["turns"],1):
                    e=turn["evaluation"]
                    side=turn["side"]
                    assert e is None or e["perspective"]==side
                    ident="candidate" if side==g["candidate_color"] else "baseline"
                    label=m[ident]["network_sha256"][:8]
                    b=by_network[pool+" "+label]
                    state=group(e)
                    src=(c,r,b)
                    for t in src:
                        t["turns"]+=1
                        t[state]+=1
                    dest=outcome(result,side)
                    if state in ("partial","no_report"):
                        for t in src:
                            t["uncertain_"+dest]+=1
                    if state in ("cp","low") and dest in ("win","draw"):
                        slot=pool+" "+label+" "+dest
                        v=e["score"]["value"]
                        if slot not in closest or v<closest[slot][0]:
                            closest[slot]=[v,name,k,j,i]
                    if state not in ("low","mated_in"):
                        continue
                    first=not seen
                    if side not in seen:
                        seen.add(side)
                        if dest!="loss":
                            adverse.append(dict(pool=pool,run=name,pair=k,game=j,hand=i,
                                                side=side,network=label,result=dest,first=first,evaluation=e))
                        for t in src:
                            t["player_"+state]+=1
                            t["player_"+dest]+=1
                    if first:
                        for t in src:
                            t["first_"+dest]+=1
                            t["first_"+state]+=1
                            t["earlier_plies"]+=len(g["turns"])-i
                c["both"]+=len(seen)==2
                c["none"]+=len(seen)==0
    print(json.dumps(dict(totals=totals,networks=by_network,by_run=by_run,closest=closest,
                          adverse=adverse),indent=2))


if __name__=="__main__":
    main(sys.argv[1:])
