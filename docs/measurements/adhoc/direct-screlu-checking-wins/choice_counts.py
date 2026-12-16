"""Count independently certified continuations; different first moves can all win."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def rows(p):
    with p.open() as file:
        for line in file:
            yield json.loads(line)


def key(r):
    return r["run"], r["pair"], r["game"], r["hand"]


def count(d):
    plays = {(key(r), r["cap"]): r for r in rows(d/"coefficient.jsonl")}
    assert len(plays) == 41*4
    groups = defaultdict(dict)
    samples = defaultdict(Counter)
    total = Counter()
    reply_status = Counter()
    missed = []
    for r in rows(d/"choices.jsonl"):
        k = key(r)
        if "terminal" in r:
            result = "win" if r["terminal"].startswith("win ") else "refuted"
            assert r["result"] == result == "win"
        else:
            replies = r["defenses"]
            assert replies
            by_status = Counter(v["status"] for v in replies.values())
            total["replies"] += len(replies)
            total["visits"] += sum(v["visits"] for v in replies.values() if "visits" in v)
            reply_status.update(by_status)
            if "played" in r["labels"]:
                actual = replies[r["reply"]]["status"]
                samples["actual_reply"][actual] += 1
                if by_status["nomate"] == 1 and actual == "nomate":
                    total["sole_nomate"] += 1
            if r["result"] == "refuted":
                assert any(s not in ("mate", "unknown") for s in by_status)
            elif r["result"] == "win":
                assert all(s == "mate" or s.startswith("win ") for s in by_status)
            else:
                assert r["result"] == "unknown" and by_status["unknown"]
        if r["move"] == r["proof"]:
            total["same_move"] += 1
            if r["result"] != "win":
                missed.append((k, r["move"], r["result"]))
        total["decisions"] += 1
        for name in r["labels"]:
            assert name not in groups[k]
            groups[k][name] = r
            samples[name][r["result"]] += 1
            if r["rule"] == "lishogi":
                samples[name+"_l"][r["result"]] += 1
    assert len(groups) == 41
    result = {}
    for cap in (20000,80000,400000,2000000):
        c = Counter()
        for k, g in groups.items():
            assert len(g) == 9 and "played" in g
            a, b = g["before"+str(cap)], g["after"+str(cap)]
            for label, r in [("before",a), ("after",b)]:
                decision = plays[k,cap][label]
                assert decision["best"] == r["move"]
                if decision["unit"] == "mate" and decision["value"] > 0:
                    c[label+"_positive_"+r["result"]] += 1
            c[a["result"]+"_"+b["result"]] += 1
        result[cap] = c
    assert len(samples["played"]) > 0 and sum(samples["played"].values()) == 41
    assert sum(samples["actual_reply"].values()) == 41
    return dict(total=total, replies=reply_status, same_but_unconfirmed=missed,
                per_choice=samples, comparison=result)


if __name__ == "__main__":
    print(json.dumps(count(Path(sys.argv[1])), indent=2))
