"""Count direction, rank, and move agreement on the same boards for both networks."""
import json
import sys
from collections import Counter
from itertools import groupby
from pathlib import Path
from statistics import mean


def read(p):
    return [json.loads(line) for line in p.read_text().splitlines()]


def score(x):
    if x["unit"] == "mate":
        # USI preserves the outcome even for +0 and -0.
        return -30000 if x["score"].startswith("-") else 30000
    assert x["unit"] == "cp" and abs(x["score"]) < 30000
    return x["score"]


def direction(y, x):
    return 1 if x == 0 else 2 * int(y == (x > 0))


def concordance(truth, scores):
    pairs = sorted(zip(scores, truth, strict=True))
    a = b = n = 0
    for key, group in groupby(pairs, key=lambda v: v[0]):
        group = list(group)
        wins = sum(y for _, y in group)
        losses = len(group) - wins
        n += wins * (2 * b + losses)
        a += wins
        b += losses
    return n / (2 * a * b)


def outcomes(rows):
    y = [r["outcome"] for r, _, _ in rows]
    result = {"n": len(y), "w": sum(y)}
    for method in ("ratings", "static", "search"):
        counts, auc, directions = [], [], []
        for i in ((0,) if method == "ratings" else (1, 2)):
            if method == "ratings":
                points = [r["rating"] - r["opponent"] for r, _, _ in rows]
            elif method == "static":
                points = [row[i]["static"] for row in rows]
            else:
                points = [score(row[i]) for row in rows]
            hits = [direction(t, x) for t, x in zip(y, points, strict=True)]
            counts.append([hits.count(t) for t in (2, 1, 0)])
            auc.append(round(concordance(y, points), 7))
            directions.append(hits)
        stats = dict(counts=counts, auc=auc, hit=[mean(h) / 2 for h in directions])
        if method != "ratings":
            changes = [b - a for a, b in zip(*directions, strict=True)]
            stats["change"] = [changes.count(t) for t in (-2, -1, 0, 1, 2)]
            stats["diff"] = mean(changes) / 2
        result[method] = stats
    return result


def moves(rows):
    table = Counter((a["best"] == r["move"], b["best"] == r["move"]) for r, a, b in rows)
    return dict(n=len(rows), old=table[True, False], new=table[False, True],
                both=table[True, True], changed=sum(a["best"] != b["best"] for _, a, b in rows),
                multiple=sum(a["legal"] > 1 for _, a, _ in rows),
                depth_stops=[sum(row[i]["stop"] == "depth" for row in rows) for i in (1, 2)],
                forced=[sum(row[i]["unit"] == "mate" for row in rows) for i in (1, 2)],
                depth=[mean(row[i]["depth"] for row in rows) for i in (1, 2)])


def main(inputs, baseline, candidate):
    rows = list(zip(read(inputs), read(baseline), read(candidate), strict=True))
    assert len(rows) == 11273
    for r, a, b in rows:
        assert (a["kind"], b["kind"]) == ("LayerStack", "Direct")
        assert a["game"] == b["game"] == r["game"]
        assert a["stage"] == b["stage"] == r["stage"]
        assert a["legal"] == b["legal"] > 0
    later = {r["game"] for r, _, _ in rows if r["stage"] == 100}
    summaries = {}
    for stage in (40, 100):
        all_rows = [x for x in rows if x[0]["stage"] == stage]
        decisive = [x for x in all_rows if x[0]["outcome"] is not None]
        finished = [x for x in decisive if x[0]["status"] not in ("timeout", "outoftime")]
        assert set(x[0]["status"] for x in finished) == {
            "royalsLost", "resign", "perpetualCheck", "bareKing"}
        even = [x for x in finished if abs(x[0]["rating"] - x[0]["opponent"]) <= 100]
        apart = [x for x in finished if abs(x[0]["rating"] - x[0]["opponent"]) > 100]
        strong = [x for x in all_rows if x[0]["rating"] >= 2000]
        summaries[stage] = dict(
            black=sum(r["player"] == 0 for r, _, _ in all_rows),
            normalized=sum(r["move"] != r["played"] for r, _, _ in all_rows),
            main=outcomes(finished), incl_time=outcomes(decisive), even=outcomes(even),
            apart=outcomes(apart), all_moves=moves(all_rows), top_moves=moves(strong))
        if stage == 40:
            common = [x for x in finished if x[0]["game"] in later]
            summaries[stage]["common"] = outcomes(common)
    print(json.dumps(summaries, indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
