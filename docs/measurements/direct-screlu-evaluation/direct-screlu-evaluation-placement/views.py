"""Count games in which both players report a favourable score at consecutive turns."""
from collections import Counter
import json
from pathlib import Path
from statistics import mean, stdev
import sys


def observations(pair, n):
    if pair["category"] is None:
        return None
    rows = []
    for game in pair["games"]:
        term = game["termination"]
        if term["kind"] == "adjudicated_win":
            points = int(term["winner"] == game["candidate_color"])
        elif term["kind"] == "adjudicated_draw":
            points = 0.5
        else:
            raise ValueError(term)
        cp = {}
        for turn in game["turns"][n:n + 2]:
            ev = turn["evaluation"]
            if ev is None or ev["score"]["kind"] != "cp":
                return None
            if ev["bound"] != "exact" or ev["perspective"] != turn["side"]:
                raise ValueError(ev)
            cp[turn["side"] == game["candidate_color"]] = ev["score"]["value"]
        if len(cp) < 2:
            return None
        rows.append((cp[True], cp[False], points))
    if len(rows) != 2:
        raise ValueError(rows)
    return rows


def report(count, names):
    if count < 2 or not names:
        raise ValueError((count, names))
    subsets = {n: [] for n in (80, 160)}
    for i in range(1, count + 1):
        records = [json.loads(Path("data/matches", name, "pairs", f"{i:020}.json").read_text())
                   for name in names]
        if not all(p["pair_number"] == i and p["opening"] == records[0]["opening"] for p in records):
            raise ValueError(i)
        for n, rows in subsets.items():
            group = [observations(p, n) for p in records]
            if None not in group:
                rows.append(group)
    for n, rows in subsets.items():
        print("completed turns", n, "common pairs", len(rows))
        for i, name in enumerate(names):
            games = [g for row in rows for g in row[i]]
            joint = [mean(int(a >= 300 and b >= 300) for a, b, _ in row[i]) for row in rows]
            if i == 0:
                control = joint
            delta = [a - b for a, b in zip(joint, control, strict=True)]
            print(name, "both", sum(joint) * 2, "of", len(games),
                  "difference", round(mean(delta), 4), "SE", round(stdev(delta) / len(delta)**0.5, 4))
            for k, player in enumerate(("candidate", "baseline")):
                counts = Counter(points if k == 0 else 1 - points for a, b, points in games
                                 if (a, b)[k] >= 300)
                print(player, ">=300 W D L", counts[1], counts[0.5], counts[0])


if __name__ == "__main__":
    report(int(sys.argv[1]), sys.argv[2:])