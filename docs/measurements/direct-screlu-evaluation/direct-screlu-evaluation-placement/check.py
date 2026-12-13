"""Check both sides of each pair against minase-core and report each reference group."""
import json
from pathlib import Path
import re
import runpy
import sys

import numpy as np


def check(directory, run, positions, placement, openings):
    run_path = directory / "matches" / run
    numbers, seeds, a, b = placement["load_run"](directory, run)
    if len(numbers) != 200:
        raise ValueError((run, len(numbers)))
    check_a, check_b = np.zeros_like(a), np.zeros_like(b)
    samples = 0
    for number, seed in enumerate(seeds, start=1):
        pair = json.loads((run_path / "pairs" / f"{number:020}.json").read_text())
        opening = pair["opening"]
        if opening["seed"] != int(seed) or opening != openings.setdefault(number, opening):
            raise ValueError((run, number, opening))
        if [game["candidate_color"] for game in pair["games"]] != ["black", "white"]:
            raise ValueError((run, number))
        for g, game in enumerate(pair["games"]):
            moves = len(opening["moves"]) + len(game["turns"])
            for ply in range(20, min(159, moves) + 1, 4):
                tag, n, j, k, board, side = next(positions).split()
                if (tag, int(n), int(j), int(k), side) != (run, number, g, ply, "b"):
                    raise ValueError((tag, n, j, k, side))
                samples += 1
                phase = (ply >= 60) + (ply >= 100)
                # SFEN rows go from the top to the bottom and files from 12 to 1.
                for y, row in enumerate(board.split("/")):
                    x = 0
                    for item in re.findall(r"\d+|\+?[a-zA-Z]", row):
                        if item.isnumeric():
                            x += int(item)
                            continue
                        if len(item) == 1:
                            kind = placement["KINDS"].index(item.lower())
                            black = item.isupper()
                            cell = 143 - (12 * x + y) if black else 12 * x + y
                            counts = check_a if black == (g == 0) else check_b
                            counts[number - 1, phase, kind, cell] += 1
                        x += 1
                    if x != 12:
                        raise ValueError(row)
    np.testing.assert_array_equal(check_a, a)
    np.testing.assert_array_equal(check_b, b)
    total = a.sum(axis=0)
    distance = placement["Distance"](placement["load_counts"](directory))
    tv = distance.tv(total)
    if not np.isfinite(tv).all():
        raise ValueError("missing reference or candidate")
    means = dict(zip(placement["REFERENCES"], tv.mean(axis=(1, 2)).tolist(), strict=True))
    print(run, samples, a.sum(), b.sum(), means, distance.m(total))


if __name__ == "__main__":
    module, boards, *names = sys.argv[1:]
    placement = runpy.run_path(module)
    openings = {}
    with open(boards) as positions:
        for run in names:
            check(Path("data"), run, positions, placement, openings)
        if positions.read():
            raise ValueError("unconsumed boards")
