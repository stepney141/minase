"""Account for every game and compare checking proofs with the recorded destinations."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def rows(path):
    with path.open() as f:
        for line in f:
            yield json.loads(line)


def key(r):
    return r["run"],r["pair"],r["game"]


def compare(short,small,expanded,won,detail,deep,paired):
    counts=defaultdict(Counter)
    cases=[]
    totals=Counter()
    for t,a,b,w in zip(*map(rows,(short,small,expanded,won)),strict=True):
        assert key(a)==key(b)==key(w)==key(t)
        assert a["candidate"]==b["candidate"]==w["candidate"]==t["candidate"]
        assert a["result"]==b["result"]==w["result"]==t["result"]
        assert a["turns"]==b["turns"]==w["turns"]==t["moves"]
        assert a["tested"]==b["tested"]==len(t["examined"])
        assert w["tested"]+a["tested"]==t["moves"]
        hands={r["hand"]:r["side"] for r in t["examined"]}
        assert len(hands)==a["tested"]
        who=w["result"].get("winner")
        assert all(side!=who for side in hands.values())
        run,k,j=key(a)
        counter=counts[run]
        counter["games"]+=1
        counter["draws"]+=who is None
        counter["moves"]+=t["moves"]
        for tag,row in (("small",a),("expanded",b),("won",w)):
            undefined=sum(row["unknown"].values())
            assert row["tested"]==undefined+row["no_mate"]+len(row["found"])
            found=row["found"]
            distinct={pt["hand"] for pt in found}
            assert len(distinct)==len(found)
            if tag=="won":
                assert not distinct.intersection(hands)
                assert all(pt["side"]==who for pt in found)
            else:
                assert all(pt["side"]==hands[pt["hand"]] for pt in found)
            c=Counter(tested=row["tested"],visits=row["visits"],nomate=row["no_mate"],
                      unknown=undefined,games=bool(found),proofs=len(found),
                      different=sum(pt["actual"]!=pt["line"][0] for pt in found),
                      candidate=len([1 for pt in found if pt["side"]==a["candidate"]]),
                      candidate_games=any(pt["side"]==a["candidate"] for pt in found),
                      in_draw=bool(found) and who is None)
            c.update(row["unknown"])
            if tag=="small" and found:
                c["prior_winner"]=bool(w["found"]) and w["found"][0]["hand"]<found[0]["hand"]
            counter.update({tag+"_"+x:n for x,n in c.items()})
        if a["found"] or b["found"]:
            left={pt["hand"]:pt for pt in a["found"]}
            right={pt["hand"]:pt for pt in b["found"]}
            counter["lost_proofs"]+=len(left.keys()-right.keys())
            for i in sorted(left.keys()|right.keys()):
                if i in left and i in right:
                    assert left[i]==right[i]
                pt=left[i] if i in left else right[i]
                cases.append(dict(run=run,pair=k,game=j,hand=i,choice=pt["actual"],candidate=a["candidate"],
                                 side=pt["side"],proved=pt["line"][0],visits=pt["visits"],small=i in left,expanded=i in right,
                                 winner_first=w["found"][0]["hand"] if w["found"] else None))
    for row in counts.values():
        totals.update(row)
    assert totals["games"]==4582 and totals["draws"]==83
    for path, level in [(detail,"small"), (deep,"expanded")]:
        checked={}
        for r in rows(path):
            identifier=(*key(r),r["hand"])
            assert identifier not in checked
            checked[identifier]=r
        expect=[v for v in cases if v[level]]
        assert len(checked)==len(expect)
        for v in expect:
            r=checked[(*key(v),v["hand"])]
            assert v["choice"]==r["actual"] and v["proved"]==r["proved"]["line"][0]
            assert r["actor"]==v["side"] and r["proved"]["visits"]==v["visits"]
    winners = {key(w):w for w in rows(paired)}
    assert len(winners) == 46
    first = {}
    for v in cases:
        if not v["expanded"]:
            continue
        game = key(v)
        w = winners[game]
        assert w["result"]["winner"] != v["side"]
        v["winner_first_deep"] = w["found"][0]["hand"] if w["found"] else None
        first.setdefault(game,v)
    assert len(first)==totals["expanded_games"]
    totals["earlier_winner_deep"]=sum(
        x["winner_first_deep"] is not None and x["winner_first_deep"] < x["hand"]
        for x in first.values())
    print(json.dumps(dict(summary=counts,total=totals,proofs=cases),indent=2))


if __name__=="__main__":
    compare(*map(Path,sys.argv[1:]))
