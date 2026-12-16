"""Summarize the saved worker decisions, without treating worker votes as independent."""
from collections import Counter
from itertools import combinations
import json
from pathlib import Path
from statistics import mean
import sys


def most_common(team):
    votes = Counter(w["move"] for w in team if w["depth"])
    options = [k for k, n in votes.items() if n == max(votes.values())]
    if len(options) == 1:
        return options[0]


def compare(rows):
    choices, main, polls, depth, durations, total = [], [], [], [], [], []
    pairs, equal_moves, equal_depths = Counter(), Counter(), Counter()
    by_case = {}
    for r in rows:
        team = r["team"]
        picked, = [w for w in team if w["selected"]]
        choices.append(picked)
        main.append(team[0])
        depth.append(picked["depth"])
        polls.append(most_common(team))
        durations.append(team[0]["time"])
        total.append(team[0]["total"])
        key = tuple(r["coords"])
        if r["repetition"] in by_case.setdefault(key, {}):
            raise ValueError((key, r["repetition"]))
        by_case[key][r["repetition"]] = picked["move"]
        for a, b in combinations(team[1:], 2):
            same = (a["index"] - b["index"]) % 4 == 0
            pairs[same] += 1
            equal_moves[same] += a["move"] == b["move"]
            equal_depths[same] += a["depth"] == b["depth"]
    if len(by_case) != 32 or any(set(p) != {1, 2} for p in by_case.values()):
        raise ValueError(len(by_case))
    return dict(
        searches=len(rows), stops=Counter(r["reason"] for r in rows),
        empty=sum(not w["depth"] for r in rows for w in r["team"]),
        ms=mean(durations)/1e6, wall=mean(r["wall"] for r in rows)/1e6,
        nps=sum(total)*1e9/sum(durations), nodes=mean(total),
        depth=mean(depth), main_depth=mean(w["depth"] for w in main),
        other=sum(w["index"] != 0 for w in choices),
        differs_main=sum(a["move"] != b["move"] for a, b in zip(choices, main, strict=True)),
        single_leader=sum(v is not None for v in polls),
        differs_leader=sum(v is not None and w["move"] != v
                           for w, v in zip(choices, polls, strict=True)),
        inconsistent=sum(p[1] != p[2] for p in by_case.values()),
        peer_pairs=[(pairs[k], equal_moves[k], equal_depths[k]) for k in (True, False)],
    )


def load(path):
    data = [json.loads(s) for s in Path(path).read_text().splitlines()]
    if len(data) != 384:
        raise ValueError(len(data))
    return data


def main(path):
    data = load(path)
    nets = sorted({r["network"] for r in data})
    if len(nets) != 2:
        raise ValueError(nets)
    for net in nets:
        for n in (1, 4, 12):
            rows = [r for r in data if r["threads"] == n and r["network"] == net]
            print(net[:8], n, json.dumps(compare(rows)))


if __name__ == "__main__":
    main(sys.argv[1])
