"""Summarize the difference between USI response time and last completion."""
from collections import defaultdict
from pathlib import Path
import json
import sys


def report(name, last):
    root = Path("data/matches", name, "pairs")
    groups = defaultdict(list)
    ignored = []
    for i in range(1,last+1):
        pair = json.loads((root/f"{i:020}.json").read_bytes())
        assert pair["pair_number"] == i
        if pair["category"] is None:
            assert any(g["termination"]["kind"] == "cutoff" for g in pair["games"])
            ignored.append(i)
            continue
        for k, g in enumerate(pair["games"],1):
            for h, t in enumerate(g["turns"],1):
                label = "candidate" if t["side"]==g["candidate_color"] else "baseline"
                obs = t["think_time_ns"]
                done = t["completed_time_ms"]*1000000
                assert obs>=done>=0 and obs>0 and t["evaluation"]["depth"]>0
                assert t["stop_reason"] in ("hard","soft","depth")
                groups[label].append(dict(
                    pair=i, game=k, turn=h, move=t["response"]["usi"],
                    reason=t["stop_reason"], elapsed=obs, completed=done,
                    lag=obs-done, first=h<=2, depth=t["evaluation"]["depth"],
                    bound=t["evaluation"]["bound"]))
    out = {}
    for label, turns in groups.items():
        hard = [t for t in turns if t["reason"]=="hard"]
        soft = [t for t in turns if t["reason"]=="soft" and not t["first"]]
        assert hard and soft
        hard.sort(key=lambda t:t["lag"], reverse=True)
        out[label] = dict(
            turns=len(turns), total_ns=sum(t["elapsed"] for t in turns),
            hard=len(hard), hard_ns=sum(t["elapsed"] for t in hard),
            lag_ns=sum(t["lag"] for t in hard), hard_first=sum(t["first"] for t in hard),
            exact=sum(t["bound"]=="exact" for t in hard),
            over_half=sum(t["lag"]*2>t["elapsed"] for t in hard),
            over_nine_tenths=sum(t["lag"]*10>t["elapsed"]*9 for t in hard),
            soft=len(soft), soft_lag_ns=sum(t["lag"] for t in soft),
            largest=hard[:10])
    return dict(name=name,pairs=last,excluded=ignored,stats=out)


if __name__=="__main__":
    print(json.dumps(report(sys.argv[1],int(sys.argv[2])), indent=2))
