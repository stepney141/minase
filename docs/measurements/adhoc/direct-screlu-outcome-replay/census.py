"""Recover unpromoted dragon-horse occupancy from the archived baseline games."""
from hashlib import file_digest
import json
from pathlib import Path
import re
import sys
import tarfile

NAME = "nnue-material-linear-init-noninferiority-ltc"
SQUARE = re.compile(r"(?:1[012]|[1-9])[a-l]")


def tally(tables, opening, game):
    side = {"black": 1, "white": 0}[game["candidate_color"]]
    horses = {"4c", "9c"} if side else {"4j", "9j"}
    moves = list(opening)
    for turn in game["turns"]:
        if len(moves) == 96:
            break
        reply = turn["response"]
        if reply["kind"] != "move":
            raise ValueError(reply)
        moves.append(reply["usi"])
    for ply, move in enumerate(moves, 1):
        squares = SQUARE.findall(move)
        if len(squares) not in (2, 3) or "".join(squares) != move.removesuffix("+"):
            raise ValueError(move)
        if squares[0] in horses:
            if side != (ply-1) % 2 or len(squares) != 2:
                raise ValueError(move)
            horses.remove(squares[0])
            if not move.endswith("+"):
                horses.add(squares[1])
        else:
            horses.difference_update(squares[1:])
        if ply < 20 or ply % 4:
            continue
        for sq in horses:
            i = (int(sq[:-1])-1)*12 + (ord("l")-ord(sq[-1]))
            tables[int(ply >= 60)][143-i if side else i] += 1


def main(path, dest):
    with path.open("rb") as src:
        if file_digest(src, "sha256").hexdigest() != "837b5132c12d2083ef6af6483bd61d4a7d42f31b86f82dc6d311f4bb2d18e23b":
            raise ValueError("unexpected source archive")
    tables = [[0]*144, [0]*144]
    seen = set()
    specs = []
    with tarfile.open(path, "r|zst") as archive:
        for f in archive:
            if not f.isfile():
                continue
            if f.name == f"{NAME}/manifest.json":
                specs.append(json.load(archive.extractfile(f)))
            if not f.name.startswith(f"{NAME}/pairs/"):
                continue
            p = json.load(archive.extractfile(f))
            n = p["pair_number"]
            if n in seen or f.name != f"{NAME}/pairs/{n:020}.json":
                raise ValueError(n)
            seen.add(n)
            if sorted(g["candidate_color"] for g in p["games"]) != ["black", "white"]:
                raise ValueError(n)
            for game in p["games"]:
                tally(tables, p["opening"]["moves"], game)
    (spec,) = specs
    print(spec["baseline"]["identity"], spec["seed"], len(seen), list(map(sum, tables)))
    if spec["baseline"]["identity"]["hash"] != "6d47da2a9663918f8992290834d9c47e695de98f" or spec["seed"] != 6500000000:
        raise ValueError("wrong baseline")
    if seen != set(range(1, 1627)) - {1616, 1622, 1624, 1625} or sum(map(sum, tables)) != 126453:
        raise ValueError("incomplete sample")
    report = {"counts": {"nnue_now": {str(i): {"h": v} for i, v in enumerate(tables)}}}
    with dest.open("x") as stream:
        json.dump(report, stream)
        stream.write("\n")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
