"""Pairwise change in simultaneous openings by the adjacent dragon horse."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def totals(api, folder, name):
    depart = runpy.run_path(str(folder / "departures.py"))
    horse = runpy.run_path(str(folder / "route.py"))
    rows = [json.loads(line) for line in (folder / (name + ".jsonl")).open()]
    data = []
    for (moves, side), row in zip(depart["games"](api, name), rows, strict=True):
        assert len(moves) == row["plies"] and side + 1 == row["game"]
        seen = horse["by_square"](moves, api, side)
        first = to_tiger = lost = 0
        for f in (3, 10):
            pieces = row["first"]
            h = pieces["h" + str(4 if f == 3 else 9)]
            occ = [(3, 3), (3, 2), (2, 3), (3, 4), (2, 1), (4, 1)]
            r, b = (pieces[k + str(f)] for k in "rb")
            lost += sum(
                q["moved"] is None and q["taken"] is not None and q["taken"] <= 100 for q in (r, b)
            )
            time = h["moved"]
            if time is None or time > 60:
                continue
            if all(
                (a, j) not in seen or seen[a, j][0] > time
                for x, j in occ
                for a in [x if f == 3 else 13 - x]
            ):
                first += 1
            _, (file, rank) = api["SQ"].findall(moves[time - 1])
            u, v = api["owner_square"](side, int(file), api["RANKS"].index(rank))
            to_tiger += int((u, v) == (5 if f == 3 else 8, 2))
        data.append([first, to_tiger, lost])
    matrix = np.array(data)
    facts = json.loads((folder / (name + ".route.json")).read_bytes())
    assert matrix[:, 0].sum() == sum(facts["first_60_both"].values())
    assert matrix[:, 1].sum() == sum(v for k, v in facts["first_60"].items() if k == "5,2")
    return [(r["opening"], r["candidate"]) for r in rows], matrix


if __name__ == "__main__":
    module, base, x, y = sys.argv[1:]
    api = runpy.run_path(module)
    a, raw = totals(api, Path(base), x)
    b, ref = totals(api, Path(base), y)
    assert a == b and len(a) == 400
    n = len(a) // 2
    rng = np.random.default_rng(1)
    w = np.stack([np.bincount(rng.integers(0, n, n), minlength=n) for _ in range(10000)])
    change = (raw - ref).reshape(n, 2, 3).sum(axis=1) / np.array([4, 4, 8])
    result = dict(
        groups=[x, y],
        labels=["simultaneous", "to_tiger", "lost_before_moving"],
        counts=[m.sum(axis=0).tolist() for m in (raw, ref)],
        diff=change.mean(axis=0).tolist(),
        interval=np.percentile((w @ change) / n, (2.5, 97.5), axis=0).T.tolist(),
    )
    print(json.dumps(result))
