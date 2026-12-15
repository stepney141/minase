"""Trace the first arrivals on the initial squares of both blind tigers."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def arrivals(api, side, moves):
    initial = api["parse_board"](api["START"])
    board = {p: (k, s, p) for p, (k, s, _) in initial.items()}
    homes = {p for p, (k, s, _) in board.items() if (k, s) == ("t", side)}
    assert len(homes) == 2
    left = set()
    first = {}
    for mv in moves[:60]:
        coords = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        origin, dest = coords[0], coords[-1]
        k, s, tag = board.pop(origin)
        if origin in homes:
            left.add(origin)
        for site in coords[1:]:
            victim = board.pop(site, None)
            if victim and site in homes:
                left.add(site)
        if dest in homes and dest not in first:
            file, _ = api["owner_square"](side, *dest)

            def wing(x, home=file):
                return x if home == 5 else 13 - x

            source, r = api["owner_square"](side, *origin)
            start = wing(source)
            direct = k in "gs" and tag == origin and (k, start, r) in [("g", 5, 1), ("s", 4, 1)]
            h = next(pos for pos in initial if api["owner_square"](side, *pos) == (wing(4), 3))
            untouched = h in board and board[h] == ("h", side, h)
            first[dest] = (k if s == side else "enemy", direct and s == side, untouched)
        board[dest] = ("+" + k if mv.endswith("+") else k, s, tag)
    for p in homes:
        f, _ = api["owner_square"](side, *p)
        outcome = first[p] if p in first else ("empty" if p in left else "unchanged", False, False)
        yield (3 if f == 5 else 10), outcome


def measure(folder, api, run):
    games = runpy.run_path(str(folder / "departures.py"))["games"]
    rows = [json.loads(line) for line in (folder / (run + ".rays.jsonl")).open()]
    fills = Counter()
    direct = Counter()
    with_horse = Counter()
    quiet = Counter()
    for (moves, j), pieces in zip(games(api, run), rows, strict=True):
        for f, (kind, base, adjacent) in arrivals(api, j, moves):
            idle = any(z[-1][2] >= 20 for z in pieces if not z[0] and z[1] in "rb" and z[2] == f)
            fills[kind] += 1
            direct[kind] += int(base)
            with_horse[kind] += int(base and adjacent)
            quiet[kind] += int(idle)
    reference = json.loads((folder / (run + ".route.json")).read_bytes())
    assert fills["unchanged"] == reference["first_60_tiger"]["intact"]
    assert sum(fills.values()) == sum(reference["first_60_tiger"].values())
    return dict(arrivals=fills, direct=+direct, dragon_horse_at_home=+with_horse, quiet=+quiet)


if __name__ == "__main__":
    api = runpy.run_path(sys.argv[1])
    folder = Path(sys.argv[2])
    for name in sys.argv[3:]:
        result = measure(folder, api, name)
        with (folder / (name + ".visitors.json")).open("x") as f:
            json.dump(result, f, indent=2, sort_keys=True)
        print(name, flush=True)
