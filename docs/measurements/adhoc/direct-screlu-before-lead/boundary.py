"""Check each restart by independently replaying captures and promotion deltas."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def replay(api, price, moves):
    board = api["parse_board"](api["START"])
    delta = 0
    for ply, move in enumerate(moves, 1):
        path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        kind, side, promoted = board.pop(path[0])
        assert ply % 2 != side
        change = 0
        captured = False
        for sq in path[1:]:
            if sq in board:
                victim, owner, plus = board.pop(sq)
                assert owner != side
                change += price(victim.upper(), plus)
                captured = True
        if move.endswith("+"):
            assert not promoted
            change += price(kind.upper(), True) - price(kind.upper(), False)
            promoted = True
        board[path[-1]] = (kind, side, promoted)
        delta += change if side == 0 else -change
        yield delta, captured


def edge(api, price, row, moves, game_over):
    states = list(replay(api, price, moves))
    opening = row["opening"]
    base = states[opening - 1][0]
    for n in range(opening, len(moves) + 1):
        if game_over and n == len(moves):
            return n, "terminal", states
        if (states[n - 1][0] - base) * (1 if n % 2 == 0 else -1) >= 1500:
            return n, ("own" if row["side"] == n % 2 else "opponent"), states
    return len(moves), "horizon", states


def main(d, lead, study, previous, api_file, legacy, mode):
    assert __debug__ and mode in {"original", "branches"}
    api = runpy.run_path(str(api_file))
    price = runpy.run_path(str(legacy))["value"]
    inputs = runpy.run_path(str(d / "switch.py"))["inputs"]
    _, _, games, jobs, hits, _ = inputs(d, lead, study, previous)
    counts = {}
    tasks = {**jobs, **hits}
    for row in games:
        n, reason, events = edge(api, price, row, row["moves"], True)
        for mark in ("60", "120", "limit"):
            key = row[mark]
            stop = n if mark == "limit" else min(n, int(mark) + row["side"])
            cause = reason if stop == n else "horizon"
            if cause == "terminal":
                assert key is None
                continue
            name, index = key
            task = tasks[name][index]
            assert task["moves"] == row["moves"][:stop]
            assert name == {"horizon": "both", "own": "g15", "opponent": "c15"}[cause]
            counts.setdefault(mark, Counter())[cause, events[stop - 1][1]] += 1
    if mode == "branches":
        branches = json.loads((d / "window.json").read_bytes())
        for w in ("g", "c"):
            for item in branches[w]:
                row = games[item["row"]]
                prefix = item["moves"]
                status = item["reason"]
                stop, why, events = edge(api, price, row, prefix, status == "terminal")
                assert stop == len(prefix) and why == status
                if why == "horizon":
                    assert stop == 120 + row["side"]
                if why != "terminal":
                    counts.setdefault(w, Counter())[why, events[-1][1]] += 1
    print(
        json.dumps(
            {
                k: {tag: [x[tag, False], x[tag, True]] for tag in ("horizon", "own", "opponent")}
                for k, x in counts.items()
            }
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:7]), sys.argv[7])
