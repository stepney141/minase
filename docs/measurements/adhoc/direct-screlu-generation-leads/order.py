"""Describe which player reached the same material margin first."""

import json
import sys
from collections import Counter
from pathlib import Path


def follow(path):
    rows = [json.loads(s) for s in path.read_text().splitlines()]
    assert [(i, j) for i, j, _ in rows] == [(i, j) for i in range(1, 201) for j in (1, 2)]

    def roles(value):
        return "CG"[value["role"]]

    def answer(value):
        return {"W": roles(value), "L": "GC"[value["role"]], "D": "D"}[value["result"]]

    result = {}
    for threshold in (1500, 3000, 5000):
        counts = Counter()
        for pair, game, items in rows:
            filtered = sorted(
                (v for v in items if v["threshold"] == threshold), key=lambda v: v["ply"]
            )
            assert len(set(map(roles, filtered))) == len(filtered)
            assert len(filtered) < 2 or filtered[0]["ply"] < filtered[1]["ply"]
            winners = {answer(value) for value in items}
            assert len(winners) <= 1
            order = "".join(map(roles, filtered))
            assert order in ("", "C", "G", "CG", "GC")
            counts[(order, answer(filtered[0]) if filtered else "?")] += 1
        result[threshold] = [list(key) + [value] for key, value in sorted(counts.items())]
    first = {0: Counter(), 1: Counter()}
    for _, _, ls in rows:
        for a in ls:
            if a["threshold"] == 1500:
                first[a["role"]][(a["ply"] <= 160, a["result"])] += 1
    result["phase"] = {
        str(k): [list(key) + [value] for key, value in sorted(c.items())] for k, c in first.items()
    }
    return result


if __name__ == "__main__":
    print(json.dumps(follow(Path(sys.argv[1])), indent=2, allow_nan=False))
