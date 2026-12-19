"""Compare human and engine moves against the same referee classifications at each stage."""
from collections import Counter
import json
from pathlib import Path
import sys


def read(src):
    return [json.loads(line) for line in src.read_text().splitlines()]


def evaluate(inputs, classes, searches):
    data = read(inputs)
    records = read(classes)
    results = {k:read(f) for k,f in searches.items()}
    stages = {}
    misses = []
    normalized = 0
    for index,(r,t) in enumerate(zip(data,records,strict=True)):
        stage = r["stage"]
        key = r["game"], stage
        assert (t["game"],t["stage"]) == key
        moves = {"human":r["move"]}
        normalized += int(r["played"]!=r["move"])
        one,three,lost = (set(t[k]) for k in ("one","three","lost"))
        n = t["legal"]
        assert 0 < n and n >= len(one | three | lost) == len(one)+len(three)+len(lost)
        for who,series in results.items():
            u = series[index]
            assert (u["game"],u["stage"],u["legal"]) == (*key,n)
            moves[who] = u["best"]
        if stage==1:
            if r["player"]==r["winner"]:
                assert r["move"] in one
            else:
                assert r["move"] in lost and r["status"]=="bareKing"
        if stage not in stages:
            stages[stage] = {"positions":Counter(),"by_move":{k:Counter() for k in moves}}
        totals = stages[stage]["positions"]
        buckets = stages[stage]["by_move"]
        totals["count"] += 1
        totals["legal"] += n
        totals["visited"] += t["visits"]
        totals["one"] += bool(one)
        totals["three_only"] += bool(three and not one)
        totals["unique_three_only"] += not one and len(three)==1
        totals["no_escape"] += len(lost)==n
        totals["at_risk"] += 0<len(lost)<n
        if stage==1:
            totals[r["status"]] += 1
        for name,move in moves.items():
            b = buckets[name]
            if one:
                b["win_now"] += move in one
                b["win_instead_in_three"] += move in three
                if stage==1 and r["status"]=="bareKing":
                    b["bare_end_win_now"] += move in one
            if not one and three:
                b["win_in_three"] += move in three
                b["unique_three"] += move in three and len(three)==1
            b["one_or_three"] += move in one or move in three
            risk = len(lost)<n and move in lost
            b["loses_with_alternative"] += risk
            miss = bool(one or three) and move not in one and move not in three
            if name!="human" and (risk or miss):
                misses.append(dict(game=key[0],stage=stage,actor=name,move=move,
                                   risk=risk,immediate=bool(one),miss=miss,one=len(one),three=len(three)))
    assert all(len(series)==len(data) for series in results.values())
    return dict(positions=len(data),normalized=normalized,stages=stages,misses=misses)


def main(early, tactical, end, uncorrected):
    configs = ("gen3","direct","trial","before")
    games = {k:end/(k+".jsonl") for k in configs}
    terminals = evaluate(end/"finishes.jsonl",end/"classified.jsonl",games)
    other = {name+str(limit):tactical/f"{name}-{limit}.jsonl"
             for name in configs[:3] for limit in (20000,80000)}
    other["before20000"] = uncorrected
    middle = evaluate(early/"selected.jsonl",end/"tactics.jsonl",other)
    assert (terminals["positions"],middle["positions"]) == (4656,11273)
    print(json.dumps(dict(middle=middle,end=terminals),indent=2))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
