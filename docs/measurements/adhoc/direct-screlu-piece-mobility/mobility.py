"""Measure movement of the pieces present at the start of a game.

Index the pieces by their original squares. For each one, store the numbers of
geometrically available destinations at the start of the owner's turns.
"""

import hashlib
import json
import runpy
import sys
from pathlib import Path

ORTH = ((1, 0), (-1, 0), (0, 1), (0, -1))
DIAG = ((1, 1), (-1, -1), (-1, 1), (1, -1))
LINES = {
    "r": (ORTH, ()),
    "b": (DIAG, ()),
    "h": (DIAG, ORTH),
    "d": (ORTH, DIAG),
    "q": (ORTH + DIAG, ()),
    "o": ((), DIAG + tuple((2 * x, 2 * y) for x, y in ORTH)),
}


def lines(square, kind):
    f, r = square
    rays = []
    for steps, limit in zip(LINES[kind], (11, 1), strict=True):
        for dx, dy in steps:
            ray = []
            for s in range(1, limit + 1):
                a, b = f + dx * s, r + dy * s
                if not (1 <= a <= 12 and 0 <= b < 12):
                    break
                ray.append((a, b))
            if ray:
                rays.append(tuple(ray))
    return rays


RAYS = {(f, r): {k: lines((f, r), k) for k in LINES} for f in range(1, 13) for r in range(12)}


def count(board, square, kind, owner):
    moves = 0
    for ray in RAYS[square][kind]:
        for target in ray:
            other = board.get(target)
            if other is None:
                moves += 1
            else:
                moves += int(other[1] != owner)
                break
    return moves


def observe(api, moves):
    start = api["parse_board"](api["START"])
    board = {p: (k, s, p) for p, (k, s, _) in start.items()}
    pieces = [{}, {}]
    for square, (k, s, _) in board.items():
        if k not in LINES:
            continue
        f, r = api["owner_square"](s, *square)
        pieces[s][square] = dict(
            kind=k,
            file=f,
            rank=r,
            moved=None,
            taken=None,
            promoted=None,
            destinations=[],
            away=0,
            original=0,
            first_access=None,
        )
    for ply, mv in enumerate(moves[:160], 1):
        player = (ply - 1) % 2
        if ply >= 21:
            for pos, (k, s, tag) in board.items():
                if player != s or k not in LINES:
                    continue
                piece = pieces[s][tag]
                assert k == piece["kind"]
                m = count(board, pos, k, s)
                piece["destinations"].append(m)
                if m and piece["first_access"] is None:
                    piece["first_access"] = ply
                if ply <= 100 and m == 0:
                    if tag != pos:
                        piece["away"] += 1
                    elif all(board[ray[0]][2] == ray[0] for ray in RAYS[pos][k]):
                        piece["original"] += 1
        coords = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        assert 2 <= len(coords) <= 3, mv
        source, target = coords[0], coords[-1]
        k, s, tag = board.pop(source)
        assert s == player
        if k in LINES and pieces[s][tag]["moved"] is None:
            pieces[s][tag]["moved"] = ply
        for p in coords[1:]:
            taken = board.pop(p, None)
            assert taken is None or taken[1] != s
            if taken is not None and taken[0] in LINES:
                pieces[taken[1]][taken[2]]["taken"] = ply
        if mv.endswith("+"):
            if k in LINES:
                pieces[s][tag]["promoted"] = ply
            k = "+" + k
        board[target] = (k, s, tag)
    records = []
    for s, pcs in enumerate(pieces):
        by_id = {p["kind"] + str(p["file"]): p for p in pcs.values()}
        assert len(by_id) == len(pcs) == 10
        for v in by_id.values():
            a = v["destinations"]
            assert len(a) <= 70 and v["away"] + v["original"] <= a[:40].count(0)
            assert v["taken"] is None or v["promoted"] is None
            end = min(
                160,
                len(moves),
                v["taken"] if v["taken"] is not None else 160,
                v["promoted"] if v["promoted"] is not None else 160,
            )
            assert len(a) == len(range(21 + s, end + 1, 2))
        records.append(by_id)
    return records


def match(api, name):
    folder = Path("data/matches", name)
    invocations = json.loads((folder / "invocations.json").read_bytes())
    targets = {v["target_pairs"] for v in invocations}
    assert len(targets) == 1
    n = targets.pop()
    assert n in (100, 200)
    assert json.loads((folder / "manifest.json").read_bytes())["mode"] == {"kind": "elo"}
    assert len(list((folder / "pairs").glob("*.json"))) == n
    for i in range(1, n + 1):
        p = json.loads((folder / "pairs" / f"{i:020}.json").read_bytes())
        assert p["pair_number"] == i
        for j, (side, g) in enumerate(zip(("black", "white"), p["games"], strict=True)):
            assert g["candidate_color"] == side
            moves = p["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"]]
            raw = observe(api, moves)
            yield dict(
                pair=i,
                game=j + 1,
                opening=p["opening"],
                candidate=side,
                plies=len(moves),
                outcome=g["termination"],
                valid=p["category"] is not None,
                first=raw[j],
                second=raw[1 - j],
            )


def human_games():
    f = Path("data/lishogi/games.ndjson")
    assert (
        hashlib.sha256(f.read_bytes()).hexdigest()
        == "58bbec58dd05005f697999a1555039c76399944ea14dea0030c4d37040834b5f"
    )
    ids = set()
    choices = 0
    with f.open() as src:
        for line in src:
            g = json.loads(line)
            if "initialSfen" in g or not g.get("moves") or g["variant"] != "chushogi":
                continue
            users = [g["players"][s] for s in ("sente", "gote")]
            if any(
                "user" not in p or "aiLevel" in p or p["user"].get("title") == "BOT" for p in users
            ):
                continue
            moves = g["moves"].split()
            if len(moves) < 60:
                continue
            assert g["id"] not in ids
            ids.add(g["id"])
            high = [i for i, p in enumerate(users) if p["rating"] >= 2000]
            if high:
                for j in high:
                    choices += 1
                    yield len(ids), j, moves
    assert len(ids) == 6495 and choices == 3493


def human(api):
    for game, side, moves in human_games():
        yield dict(game=game, player=side, plies=len(moves), first=observe(api, moves)[side])


if __name__ == "__main__":
    api = runpy.run_path(sys.argv[1])
    for name in sys.argv[3:]:
        rows = human(api) if name == "human2000" else match(api, name)
        out = Path(sys.argv[2]) / (name + ".jsonl")
        with out.open("x") as f:
            for r in rows:
                print(json.dumps(r, separators=(",", ":")), file=f)
        print(out.name, out.stat().st_size, flush=True)
