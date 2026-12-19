"""Read every game from the 200 matched openings and locate G's first +1500."""

import json
from collections import Counter
from hashlib import sha256
from pathlib import Path


def games(name, hits):
    first = {(r["key"][1], r["key"][2]): (i, r) for i, r in enumerate(hits)}
    assert len(first) == len(hits) == 282
    colors = ("black", "white")
    (rules,) = {r["rules"] for r in hits}
    rows = []
    for num in range(1, 201):
        pair = json.loads(
            Path("data/matches", name, "pairs", f"{num:020d}.json").read_bytes()
        )
        assert pair["pair_number"] == num and pair["category"] in range(5)
        assert len(pair["games"]) == 2
        both = []
        opening = pair["opening"]["moves"]
        for game, s in zip(pair["games"], (1, 0), strict=True):
            assert game["candidate_color"] == colors[1 - s]
            start = (num, 2 - s)
            line = opening.copy()
            for turn in game["turns"]:
                assert turn["side"] == colors[len(line) % 2]
                assert (
                    turn["stop_reason"] == "nodes"
                    and turn["response"]["kind"] == "move"
                )
                line.append(turn["response"]["usi"])
            end = game["termination"]
            if end["kind"] == "adjudicated_draw":
                score = 0.5
            else:
                assert end["kind"] == "adjudicated_win" and end["winner"] in colors
                score = int(end["winner"] == colors[s])
            both.append(score)
            event = None
            if start in first:
                event, r = first[start]
                assert r["key"] == [name, *start, 1, 1500] and s == r["side"]
                assert r["cluster"] == [pair["opening"]["seed"], num]
                ply = len(r["moves"])
                assert len(opening) <= ply < len(line) and r["moves"] == line[:ply]
                assert ply % 2 == s
            rows.append(
                {
                    "key": [name, *start],
                    "cluster": [pair["opening"]["seed"], num],
                    "rules": rules,
                    "side": s,
                    "score": score,
                    "moves": line,
                    "opening": len(opening),
                    "event": event,
                }
            )
        assert pair["category"] == 4 - 2 * sum(both)
    assert len(rows) == 400 and len({tuple(x["cluster"]) for x in rows}) == 200
    assert Counter(x["score"] for x in rows) == {1: 156, 0: 243, 0.5: 1}
    assert Counter(x["score"] for x in rows if x["event"] is not None) == {
        1: 148,
        0: 134,
    }
    return rows


def digest(rows):
    data = json.dumps(rows, separators=(",", ":"), sort_keys=True)
    return sha256(data.encode()).hexdigest()
