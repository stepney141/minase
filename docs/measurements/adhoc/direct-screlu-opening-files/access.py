"""Count first opportunities and first moves after the split, including uncompleted games."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def count(pieces, hand, field, limit):
    for piece in pieces:
        ply = piece[field]
        if ply is not None:
            assert ply > hand and (ply - hand) % 2 == 0
            if ply <= limit:
                return 1
    return 0


def main(folder, mob, module):
    games = runpy.run_path(str(Path(__file__).with_name("report.py")))["collection"](folder)
    facts = json.loads((folder / "items.json").read_bytes())
    api = runpy.run_path(str(module))
    observe = runpy.run_path(str(mob / "mobility.py"))["observe"]
    out = {}
    for game, fact in zip(games, facts, strict=True):
        assert all(game[k] == fact[k] for k in ("key", "label", "group", "opened"))
        k = game["side"]
        hand = 41 + k
        board = observe(api, game["moves"])[k]
        pieces = [board[tag] for tag in game["opened"]]
        assert count(pieces, hand, "first_access", 100) == fact["option"]
        assert count(pieces, hand, "moved", 100) == fact["moved"]
        for piece in pieces:
            assert not any(piece["destinations"][:11])
            if piece["moved"] is not None:
                assert piece["first_access"] <= piece["moved"]
        group = out.setdefault(game["group"], {})
        counts = group.setdefault(game["label"], {})
        for turns in (1, 5, 10, 20, 29, 59):
            row = counts.setdefault(turns, Counter())
            end = hand + 2 * turns
            for field in ("first_access", "moved"):
                row[field] += count(pieces, hand, field, end)
    print(json.dumps(out))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
