"""Compare immediate and three-ply wins within each game, keeping the units separate."""
from collections import Counter
import json
from pathlib import Path
import sys


def rows(path):
    with path.open() as f:
        for row in f:
            yield json.loads(row)


def summarize(ranges, games):
    totals = Counter()
    observations = []
    expected = set()
    names = set()
    for row in rows(ranges):
        names.add(row["name"])
        totals["pairs"] += row["last"] - row["first"] + 1
        totals["discarded"] += len(row["skipped"])
        for k, ids in row["skipped"]:
            for j in ids:
                expected.add((row["name"], k, j))
    for r in rows(games):
        name, k, j = r["run"], r["pair"], r["game"]
        expected.remove((name, k, j))
        pair = json.loads((Path("data/matches", name, "pairs")/f"{k:020}.json").read_bytes())
        g = pair["games"][j-1]
        assert g["termination"] == r["result"] == {"kind": "cutoff"}
        assert g["candidate_color"] == r["candidate"]
        assert len(g["turns"]) == r["moves"] == len(r["examined"])
        assert len(pair["opening"]["moves"]) + r["moves"] == 4096
        counts = Counter()
        example = {}
        for i, (t, info) in enumerate(zip(g["turns"], r["examined"], strict=True), 1):
            assert t["side"] == info["side"] and i == info["hand"]
            win, three = info["win"], info["three"]
            if info["draw"]:
                counts["draw"] += 1
            if three:
                counts["three"] += 1
            if win:
                counts["one"] += 1
                counts[win[1]] += 1
            if win and three:
                counts["both"] += 1
            if win or three:
                counts["either"] += 1
                counts["chosen"] += int(info["chosen_forces_win"])
                assert not win or win[0] != t["response"]["usi"]
                for kind, choice in (("one",win),("three",three)):
                    if choice and kind not in example:
                        example[kind] = dict(hand=i, side=t["side"], choice=choice,
                                             played=t["response"]["usi"])
        assert counts["either"] == counts["one"] + counts["three"] - counts["both"]
        if counts:
            observations.append(dict(run=name, pair=k, game=j, counts=counts, first=example))
        totals["games"] += 1
        totals["branches"] += r["branches"]
        totals["turns"] += r["moves"]
        for kind, value in counts.items():
            if value:
                totals[kind+"_games"] += 1
                totals[kind+"_positions"] += value
    assert not expected
    return dict(runs=len(names), totals=totals, cases=observations)


if __name__ == "__main__":
    print(json.dumps(summarize(*map(Path, sys.argv[1:])), indent=2))
