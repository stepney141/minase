"""Replay wins in three where the winning first move was actually played."""

from collections import Counter
import json
from pathlib import Path
from statistics import median
import sys


def opportunities(row, seen, depths):
    run = Path("data/matches") / row["run"]
    pair = json.loads((run / "pairs" / f'{row["pair"]:020}.json').read_bytes())
    rules = json.loads((run / "manifest.json").read_bytes())["canonical_rules"]
    game = pair["games"][row["game"] - 1]
    prefix, turns = pair["opening"]["moves"], game["turns"]
    moves = prefix + [t["response"]["usi"] for t in turns]
    assert len(moves) == 4096 and game["termination"]["kind"] == "cutoff"
    actions = row["examined"]
    assert len(actions) == len(turns)
    sides = {a["side"] for a in actions if a["win"] or a["three"]}
    if sides:
        side, = sides
        role = "candidate" if game["candidate_color"] == side else "baseline"
        seen[role] += 1
    for i, action in enumerate(actions):
        if not action["chosen_forces_win"]:
            continue
        assert action["three"]
        end = actions[i + 2]
        assert action["side"] == end["side"] == turns[i + 2]["side"] == side
        move, reason = end["win"]
        assert reason == "BareKing"
        j = len(prefix) + i
        assert move != moves[j + 2]
        for k in (i, i + 2):
            depths[k - i].append(turns[k]["evaluation"]["depth"])
        if len(depths[0]) == 1:
            print(row["pair"], row["game"], j + 1, moves[j:j + 3], move, file=sys.stderr)
        yield dict(rules=",".join(rules), moves=moves[:j + 2] + [move],
                   status=f"win {side} bare-king")


if __name__ == "__main__":
    counts = Counter()
    levels = {0: [], 2: []}
    for line in sys.stdin:
        for record in opportunities(json.loads(line), counts, levels):
            print(json.dumps(record))
    assert counts == {"candidate": 5, "baseline": 2}, counts
    print(counts, file=sys.stderr)
    for offset, samples in levels.items():
        # Offset 0 forces a win. At offset 2 the same player misses it.
        stats = len(samples), min(samples), median(samples), max(samples)
        assert stats == {0: (416, 15, 29, 44), 2: (416, 17, 30, 44)}[offset], stats
        print(offset, *stats, file=sys.stderr)
