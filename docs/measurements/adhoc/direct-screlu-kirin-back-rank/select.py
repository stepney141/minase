"""Find first kirin moves to the eighth file of the back rank, without looking past the move."""

import json
import runpy
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def split(api, source):
    directory = Path("data/matches", source, "pairs")
    for i in range(1, 201):
        rec = json.loads((directory / f"{i:020d}.json").read_bytes())
        assert rec["pair_number"] == i
        for side, g in enumerate(rec["games"]):
            tags = [
                p for p, v in api["parse_board"](api["START"]).items() if v == ("o", side, False)
            ]
            (pos,) = tags
            assert api["owner_square"](side, *pos) == (7, 2)
            assert g["candidate_color"] == ("black", "white")[side]
            prefix = []
            start = rec["opening"]["moves"]
            for j in range(40):
                if j < len(start):
                    move = start[j]
                else:
                    if j - len(start) >= len(g["turns"]):
                        break
                    move = g["turns"][j - len(start)]["response"]["usi"]
                coords = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
                if pos in coords:
                    if coords[0] == pos:
                        assert j % 2 == side
                        seat = api["owner_square"](side, *coords[-1])
                        if seat == (8, 1):
                            assert len(coords) == 2 and not move.endswith("+")
                            yield dict(
                                key=[source, i, side + 1],
                                moves=prefix,
                                side=side,
                                original=move,
                                opening=j < len(start),
                                targets={
                                    "o7": [
                                        api["SQ"].findall(move)[0][0]
                                        + api["SQ"].findall(move)[0][1]
                                    ]
                                },
                                quiet=["o7"],
                            )
                    break
                prefix.append(move)


if __name__ == "__main__":
    module, root, *names = sys.argv[1:]
    api = runpy.run_path(module)
    records = []
    for name in names:
        games = list(split(api, name))
        print(name, len(games), Counter(r["opening"] for r in games))
        records.extend(r for r in games if not r["opening"])
    print(
        len(records),
        len({tuple(r["key"][:2]) for r in records}),
        len({tuple(r["moves"]) for r in records}),
    )
    order = sorted(records, key=lambda r: sha256(json.dumps(r["key"]).encode()).hexdigest())
    with (Path(root) / "candidates.jsonl").open("x") as f:
        for row in order:
            print(json.dumps(row, separators=(",", ":")), file=f)
