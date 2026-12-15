"""Track the same kirin after a 40-ply landmark, including promotion to lion."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def region(file, rank):
    if (file, rank) == (8, 1):
        return "back"
    if file <= 2:
        return "edge"
    if (file, rank) == (7, 2):
        return "start"
    return "other"


def game(api, rays, moves, side):
    board = api["parse_board"](api["START"])
    (square,) = [p for p, v in board.items() if v == ("o", side, False)]
    observations = Counter()
    landing = {}
    group = "short"
    counts = np.zeros(144, dtype=int)
    for ply, mv in enumerate(moves[:160], 1):
        path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        src, dest = path[0], path[-1]
        acting = src == square
        k, s, promoted = board.pop(src)
        assert s == (ply - 1) % 2
        if acting:
            assert (k, s) == ("o", side)
            square = dest
            if ply > 40:
                landing.setdefault("moved", ply)
        for target in path[1:]:
            captured = board.pop(target, None)
            if captured is None:
                continue
            assert captured[1] != s
            if target == square and not acting:
                assert captured[:2] == ("o", side)
                square = None
                if ply > 40:
                    landing["lost"] = ply
                    if "moved" not in landing:
                        landing["lost_on_square"] = ply
            if acting and ply > 40:
                landing.setdefault("took", ply)
        board[dest] = (k, s, promoted or mv.endswith("+"))
        if square is not None:
            assert board[square][:2] == ("o", side)
        if ply == 40:
            group = (
                "absent"
                if square is None or board[square][2]
                else region(*api["owner_square"](side, *square))
            )
        if not (20 <= ply < 100 and ply % 4 == 0) or square is None or board[square][2]:
            continue
        file, rank = api["owner_square"](side, *square)
        counts[(file - 1) * 12 + rank - 1] += 1
        if (file, rank) != (8, 1):
            continue
        hit = [board[r[0]] for r in rays[square]["o"] if r[0] in board]
        observations["back"] += 1
        observations["royal"] += int(
            any(
                owner == side and (kind == "k" or (kind == "e" and plus))
                for kind, owner, plus in hit
            )
        )
        observations["target"] += int(any(owner != side for kind, owner, plus in hit))
        observations["move"] += int(
            len(hit) < len(rays[square]["o"]) or any(v[1] != side for v in hit)
        )
    assert observations["back"] == counts[84]
    assert "lost_on_square" not in landing or "moved" not in landing
    assert "took" not in landing or landing["took"] >= landing["moved"]
    return group, landing, observations, counts


def run(folder, name, api, mob):
    source = runpy.run_path(str(folder / "departures.py"))["games"]
    groups = {}
    totals = Counter()
    hist = np.zeros(144, dtype=int)
    rows = [json.loads(s) for s in (folder / (name + ".jsonl")).read_bytes().splitlines()]
    for (line, j), row in zip(source(api, name), rows, strict=True):
        assert j + 1 == row["game"] and len(line) == row["plies"]
        group, acts, obs, counts = game(api, mob["RAYS"], line, j)
        hist += counts
        totals.update(obs)
        g = groups.setdefault(group, Counter())
        g["n"] += 1
        if group in ("absent", "short"):
            continue
        for key in ("moved", "took", "lost", "lost_on_square"):
            g[key] += int(key in acts)
            g[key + "_100"] += int(key in acts and acts[key] <= 100)
        g["through_160"] += int(len(line) >= 160)
        g["held_160"] += int(len(line) >= 160 and not acts)
        assert g["lost_on_square"] + g["moved"] <= g["n"]
    expected = api["load_run"]("data", name)[2][:, :2, api["KIND_INDEX"]["o"], :].sum(axis=(0, 1))
    np.testing.assert_array_equal(hist, expected)
    assert sum(r["n"] for r in groups.values()) == len(rows)
    with (folder / (name + ".kirin.json")).open("x") as f:
        json.dump(
            dict(groups=groups, totals=totals, all=int(hist.sum()), edge=int(hist[:24].sum())),
            f,
            indent=2,
        )
    print(name, flush=True)


if __name__ == "__main__":
    module, base, *runs = sys.argv[1:]
    folder = Path(base)
    api = runpy.run_path(module)
    assert api["PHASES"][:2] == [(20, 60), (60, 100)] and api["STEP"] == 4
    mob = runpy.run_path(str(folder / "mobility.py"))
    for name in runs:
        run(folder, name, api, mob)
