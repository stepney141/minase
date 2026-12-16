"""Measure pieces still on the board, including promoted pieces, at matched plies."""
import re
import sys

import numpy as np


def counts(board, color, ply):
    pieces = re.findall(r"\+?[A-Za-z]", board)
    mine = [s.lower() for s in pieces if s[-1].isupper() == (color == 0)]
    all_mine = "".join(mine)
    pawns, go_betweens = all_mine.count("p"), all_mine.count("i")
    if not (len(mine) <= 46 and pawns <= 12 and go_betweens <= 2 and ply % 4 == 0):
        raise ValueError((board, color, ply))
    return [len(mine), pawns, go_betweens, mine.count("+p"), mine.count("+i")]


def summarize(path, names):
    observations = {k: {} for k in (80, 156)}
    with open(path) as f:
        for line in f:
            name, number, game, ply, board, side = line.split()
            ply = int(ply)
            if ply not in observations:
                continue
            key = int(number), name, int(game)
            rows = observations[ply]
            if key in rows or key[1] not in names or key[2] not in (0, 1) or side != "b":
                raise ValueError(key)
            rows[key] = [counts(board, color, ply) for color in (key[2], 1 - key[2])]

    for ply, rows in observations.items():
        values = []
        for number in range(1, 201):
            if all((number, name, g) in rows for name in names for g in (0, 1)):
                values.append([[rows[number, name, g] for g in (0, 1)] for name in names])
        # Pair both colors within each condition, then subtract the same control.
        paired = np.array(values, dtype=np.float64).mean(axis=2)
        print(ply, len(paired), "pairs; all remaining, p and i incl. promotions, +p, +i")
        for j, name in enumerate(names):
            for k, role in enumerate(("candidate", "baseline")):
                obs = paired[:, j, k]
                delta = obs - paired[:, 0, k]
                se = delta.std(axis=0, ddof=1) / len(delta)**0.5
                print(name, role, "mean", obs.mean(axis=0).round(4),
                      "difference", delta.mean(axis=0).round(4), "SE", se.round(4))


if __name__ == "__main__":
    boards, *names = sys.argv[1:]
    summarize(boards, names)
