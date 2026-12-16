"""Compare alternative destinations of the 4c dragon horse on the same prefixes."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path

dest, source, module, notation, mob = map(Path, sys.argv[1:])
base = Path(__file__).parent
cfg = json.loads((base / "alternatives.json").read_bytes())
spec = json.loads((base / "design.json").read_bytes())
raw = (dest / "roots.jsonl").read_bytes()
assert sha256(raw).hexdigest() == cfg["input"]
log = [json.loads(l) for l in raw.splitlines()]
assert [r["hand"] for r in log] == list(range(22, 132, 2))
earlier = runpy.run_path(str(base / "earlier.py"))
root = runpy.run_path(str(source / "roots.py"))
moves = earlier["game"](spec)
api = runpy.run_path(str(module))
a = runpy.run_path(str(notation))
mobility = runpy.run_path(str(mob / "mobility.py"))
board = a["parse_board"](a["START"])
start = (4, 2)
watched = (((3, 2), "r"), ((3, 1), "b"))


def replay(b, move, side):
    path = [(int(f), a["RANKS"].index(r)) for f, r in a["SQ"].findall(move)]
    k, owner, raised = b.pop(path[0])
    assert owner == side
    for sq in path[1:]:
        taken = b.pop(sq, None)
        assert not taken or taken[1] != side
    assert not (raised and move.endswith("+"))
    b[path[-1]] = k, side, raised or move.endswith("+")


def inspect(h, alt):
    assert board[start] == ("h", 1, False)
    assert alt and len(set(alt)) == len(alt)
    for sq, k in watched:
        assert board[sq] == (k, 1, False)
        assert mobility["count"](board, sq, k, 1) == 0
        assert any(ray[0] == start for ray in mobility["RAYS"][sq][k])
    for mv in alt:
        b = board.copy()
        replay(b, mv, 1)
        assert start not in b
        for sq, k in watched:
            assert mobility["count"](b, sq, k, 1) > 0
    lion = board.get((4, 3))
    if 98 <= h <= 114:
        assert lion == ("n", 1, False)
    else:
        assert lion is None


def compare(p, h, actual, alt):
    prior = moves[: h - 1]

    def at(end, n):
        child = earlier["score"](p, api, prior + [end], spec, n)
        assert child["unit"] == "cp"
        return child

    if h == 132:
        assert actual == spec["target"] and actual in alt
        return dict(
            hand=h, actual=actual, choices=alt, parent=earlier["score"](p, api, prior, spec, 320000)
        )
    r = log[(h - 22) // 2]
    assert r["actual"] == actual and r["alternatives"] == alt
    assert actual not in alt and r["legal"] == (spec["target"] in alt)
    items = {}
    for mv in [actual] + alt:
        if r["legal"] and mv in (actual, spec["target"]):
            val = r["320000"]["played" if mv == actual else "earlier"]
            if h in spec["sample"]:
                assert at(mv, 320000) == val
        else:
            val = at(mv, 320000)
        assert val["unit"] == "cp"
        items[mv] = val
    chosen = min(alt, key=lambda m: (items[m]["score"], m))
    deeper = {mv: at(mv, 2000000) for mv in (actual, chosen)}
    if "2000000" in r:
        assert deeper[actual] == r["2000000"]["played"]
        if chosen == spec["target"]:
            assert deeper[chosen] == r["2000000"]["earlier"]
    return dict(
        hand=h,
        actual=actual,
        chosen=chosen,
        small=items,
        large=deeper,
        delta=[row[actual]["score"] - row[chosen]["score"] for row in [items, deeper]],
    )


with (
    root["player"](api, root["config"](source), False) as p,
    (dest / "alternatives.jsonl").open("x") as out,
):
    for hand, actual in enumerate(moves[:132], 1):
        if hand >= 22 and hand % 2 == 0:
            api["send"](
                p, "position startpos moves " + " ".join(moves[: hand - 1]), "state", "moves"
            )
            state, line = api["read"](p, "moves ")
            assert state.endswith(" w status ongoing") and actual in line.split()[1:]
            alts = [m for m in line.split()[1:] if m.startswith("4c")]
            inspect(hand, alts)
            print(
                json.dumps(compare(p, hand, actual, alts), separators=(",", ":")),
                file=out,
                flush=True,
            )
        replay(board, actual, (hand - 1) % 2)
