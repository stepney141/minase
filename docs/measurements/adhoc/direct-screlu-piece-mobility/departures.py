"""Count first departures from the initial squares around each rook and bishop."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def initial(p, api):
    start = api["parse_board"](api["START"])
    groups = {}
    for pos, (k, side, _) in start.items():
        if k not in "rb":
            continue
        tag = k + str(api["owner_square"](side, *pos)[0])
        adj = {ray[0]: start[ray[0]][0] for ray in p["RAYS"][pos][k]}
        assert set(adj.values()) == set("pvbh" if k == "r" else "vfsh")
        assert len(adj) == 4 and all(start[s][1] == side for s in adj)
        groups[side, tag] = dict(adj)
        groups[side, tag][pos] = "self"
    assert len(groups) == 8
    return groups


def departures(moves, api):
    removed = {}
    for ply, mv in enumerate(moves[:100], 1):
        path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        for step, pos in enumerate(path):
            if pos in removed:
                continue
            removed[pos] = (ply, step == 0)
    return removed


def first_change(removed, squares, limit, side):
    taken = []
    for pos, k in squares.items():
        if pos not in removed:
            continue
        t, move = removed[pos]
        if t > limit:
            continue
        assert move == ((t - 1) % 2 == side)
        assert k != "self" or not move or any(removed[s][0] < t for s in squares if s in removed)
        taken.append((t, k if move else ("target" if k == "self" else "capture")))
    if not taken:
        return "intact"
    t = min(t for t, _ in taken)
    events = {k for time, k in taken if time == t}
    if "target" in events:
        return "target"
    assert len(events) == 1
    return events.pop()


def games(api, name):
    if name == "human2000":
        human_games = runpy.run_path(str(Path(__file__).with_name("mobility.py")))["human_games"]
        for _, side, moves in human_games():
            yield moves, side
        return
    for item in sorted(Path("data/matches", name, "pairs").glob("*.json")):
        pair = json.loads(item.read_bytes())
        for j, g in enumerate(pair["games"]):
            moves = pair["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"]]
            yield moves, j


def scan(folder, name, api, groups):
    rows = [json.loads(line) for line in (folder / (name + ".jsonl")).open()]
    roles = ("first",) if name == "human2000" else ("first", "second")
    out = {}
    for (moves, j), row in zip(games(api, name), rows, strict=True):
        assert len(moves) == row["plies"]
        if name == "human2000":
            assert j == row["player"]
        else:
            assert j + 1 == row["game"] and (j == 0) == (row["candidate"] == "black")
        removed = departures(moves, api)
        for which, role in enumerate(roles):
            side = (j + which) % 2
            for tag, item in row[role].items():
                k = tag[0]
                if k not in "rb":
                    continue
                stuck = "0" * 20 in "".join(
                    "0" if x == 0 else "." for x in item["destinations"][:40]
                )
                sq = groups[side, tag]
                for limit in (20, 60, 100):
                    change = first_change(removed, sq, limit, side)
                    if change == "intact" and limit >= 60 and len(moves) >= limit:
                        assert stuck
                    for cat in ("all", "stuck" if stuck else "other"):
                        slot = f"{role}_{k}_{limit}_{cat}"
                        out.setdefault(slot, Counter())[change] += 1
    assert sum(out["first_b_60_all"].values()) == 2 * len(rows)
    return out


if __name__ == "__main__":
    api = runpy.run_path(sys.argv[1])
    folder = Path(sys.argv[2])
    groups = initial(runpy.run_path(str(folder / "mobility.py")), api)
    for name in sys.argv[3:]:
        output = scan(folder, name, api, groups)
        with (folder / (name + ".departures.json")).open("x") as f:
            json.dump(output, f, indent=2, sort_keys=True)
        print(name, flush=True)
