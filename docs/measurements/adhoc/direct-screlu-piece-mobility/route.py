"""Classify how the pieces on the adjacent blind tiger and dragon horse squares move."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def by_square(moves, api, side):
    seen = {}
    for ply, mv in enumerate(moves[:100], 1):
        for step, (f, r) in enumerate(api["SQ"].findall(mv)):
            file, rank = api["owner_square"](side, int(f), api["RANKS"].index(r))
            seen.setdefault((file, rank), (ply, step == 0))
    return seen


def collect(folder, name, api, dep):
    rows = [json.loads(line) for line in (folder / (name + ".jsonl")).open()]
    roles = ("first",) if name == "human2000" else ("first", "second")
    out = {}
    for (moves, j), row in zip(dep["games"](api, name), rows, strict=True):
        assert len(moves) == row["plies"]
        for which, role in enumerate(roles):
            side = (j + which) % 2
            seen = by_square(moves, api, side)
            for f in (4, 9):

                def file(x, home=f):
                    return x if home == 4 else 13 - x

                h = row[role]["h" + str(f)]
                u = seen.get((f, 3))
                if u is not None and u[1]:
                    assert h["moved"] == u[0]
                    src, dest = api["SQ"].findall(moves[u[0] - 1])
                    x, y = api["owner_square"](side, int(dest[0]), api["RANKS"].index(dest[1]))
                    target = f"{file(x)},{y}"
                elif u is None:
                    assert h["moved"] is None or h["moved"] > 100
                    target = "intact"
                else:
                    assert h["taken"] == u[0]
                    target = "capture"
                rb = [(3, 3), (3, 2), (2, 3), (3, 4), (2, 1), (4, 1)]
                refs = [seen[(file(i), r)][0] for i, r in rb if (file(i), r) in seen]
                tiger = seen.get((file(5), 2))
                if tiger is not None and tiger[1]:
                    prev, land = api["SQ"].findall(moves[tiger[0] - 1])
                    i, r = api["owner_square"](side, int(land[0]), api["RANKS"].index(land[1]))
                    spot = f"{file(i)},{r}"
                else:
                    spot = "capture" if tiger else "intact"
                for limit in (20, 60, 100):
                    mark = "intact" if tiger is None or tiger[0] > limit else spot
                    out.setdefault(f"{role}_{limit}_tiger", Counter())[mark] += 1
                    change = "intact" if u is None or u[0] > limit else target
                    out.setdefault(f"{role}_{limit}", Counter())[change] += 1
                    if change == "5,2":
                        assert mark != "intact" and tiger[0] < u[0]
                        out.setdefault(f"{role}_{limit}_to_tiger", Counter())[mark] += 1
                    if change not in ("intact", "capture") and all(t > u[0] for t in refs):
                        out.setdefault(f"{role}_{limit}_both", Counter())[target] += 1
    return out


if __name__ == "__main__":
    api = runpy.run_path(sys.argv[1])
    folder = Path(sys.argv[2])
    dep = runpy.run_path(str(folder / "departures.py"))
    for name in sys.argv[3:]:
        output = collect(folder, name, api, dep)
        with (folder / (name + ".route.json")).open("x") as f:
            json.dump(output, f, indent=2, sort_keys=True)
        print(name, flush=True)
