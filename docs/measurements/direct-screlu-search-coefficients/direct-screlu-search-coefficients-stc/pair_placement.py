"""Describe piece placement up to the last included pair, with and without cutoffs."""
from pathlib import Path
import json
import runpy
import sys

import numpy as np


def distances(p, name, pairs):
    base = Path("data/matches") / name
    counts = p["Distance"](p["load_counts"]("data"))
    assert p["REFERENCES"] == ("human2000", "hachu", "c0032")
    accumulated = np.zeros((2, 2, 3, 21, 144), dtype=np.int64)
    used = [0, 0]
    for number in range(1, pairs+1):
        data = json.loads((base/"pairs"/f"{number:020}.json").read_bytes())
        assert data["pair_number"] == number
        assert [g["candidate_color"] for g in data["games"]] == ["black", "white"]
        cut = int(data["category"] is None)
        assert cut == any(g["termination"]["kind"] == "cutoff" for g in data["games"])
        used[cut] += 1
        for color, game in enumerate(data["games"]):
            moves = data["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]]
            for i in (0, 1):
                accumulated[cut, i] += p["count_game"](moves, color ^ i)
    result = {}
    for tag, totals in (("valid_group", accumulated[0]), ("all", accumulated.sum(axis=0))):
        sides = {}
        for player, table in zip(("candidate", "baseline"), totals, strict=True):
            tv = counts.tv(table)
            assert tv.shape == (3,3,21) and np.isfinite(tv).all()
            sides[player] = dict(m=counts.m(table), human=float(tv[0].mean()),
                                 references=tv.mean(axis=(1,2)).tolist(),
                                 phases=tv.mean(axis=(0,2)).tolist(),
                                 pieces=tv.mean(axis=(0,1)).tolist())
        result[tag] = sides
    return dict(run=name, valid=used[0], discarded=used[1], **result)


if __name__ == "__main__":
    print(json.dumps(distances(runpy.run_path(sys.argv[1]), sys.argv[2], int(sys.argv[3]))))
