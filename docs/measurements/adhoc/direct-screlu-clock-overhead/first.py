"""Separate the two process launch slots from the first two moves of each game."""

import json
import sys
from collections import defaultdict
from pathlib import Path
from statistics import fmean, median


def first(name, size):
    src = Path("data/matches", name)
    metadata = json.loads((src / "manifest.json").read_bytes())
    assert not metadata["ponder"] and metadata["candidate"]["limit"]["kind"] == "time"
    clock = metadata["candidate"]["limit"]["base_ms"]
    buckets = defaultdict(list)
    totals = defaultdict(int)
    omitted = []
    ok = 0
    for i in range(1, size + 1):
        t = json.loads((src / "pairs" / f"{i:020}.json").read_bytes())
        assert t["pair_number"] == i
        if t["category"] is None:
            continue
        ok += 1
        assert [g["candidate_color"] for g in t["games"]] == ["black", "white"]
        for game in t["games"]:
            moves = game["turns"]
            assert moves
            if len(moves) == 1:
                omitted.append(i)
            for j, row in enumerate(moves[:2]):
                assert row["side"] == ("black", "white")[(len(t["opening"]["moves"]) + j) % 2]
                tag = ("A" if row["side"] == game["candidate_color"] else "B") + str(j + 1)
                totals[tag] += 1
                if row["stop_reason"] != "soft":
                    continue
                done = row["completed_time_ms"]
                assert done >= 0 and row["evaluation"]["depth"] >= 1
                buckets[tag].append(row["think_time_ns"] / 1e6 - done)
    assert totals["A1"] == totals["B1"] == ok
    assert totals["A2"] + totals["B2"] + len(omitted) == 2 * ok
    cells = {}
    for k in ("A1", "A2", "B1", "B2"):
        u = buckets[k]
        cells[k] = dict(
            total=totals[k],
            n=len(u),
            mean=fmean(u),
            median=median(u),
            maximum=max(u),
            base_percent=fmean(u) * 100 / clock,
        )
    return dict(name=name, valid=ok, one_move=omitted, base=clock, cells=cells)


if __name__ == "__main__":
    print(json.dumps(first(sys.argv[1], int(sys.argv[2])), allow_nan=False))
