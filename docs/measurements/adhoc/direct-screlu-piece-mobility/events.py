"""Follow the same initial pieces, including their promoted forms, through ply 160."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np

KINDS = "rbhdqo"
FIELDS = ("moved", "promoted", "took", "after_promotion", "lost", "lost_before_moving")


def events(api, start, moves):
    # The table maps current squares to initial squares. A two-step move may
    # take on either step, return to its source or do both.
    board = {s: s for s in start}
    first = {tag: {} for tag in board}
    for ply, move in enumerate(moves[:160], 1):
        path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        origin = board.pop(path[0])
        actor = first[origin]
        assert start[origin][1] == (ply - 1) % 2
        actor.setdefault("moved", ply)
        for dest in path[1:]:
            other = board.pop(dest, None)
            if other is None:
                continue
            assert start[other][1] != start[origin][1] and "lost" not in first[other]
            first[other]["lost"] = ply
            if "moved" not in first[other]:
                first[other]["lost_before_moving"] = ply
            actor.setdefault("took", ply)
            if "promoted" in actor:
                actor.setdefault("after_promotion", ply)
        if move.endswith("+"):
            assert "promoted" not in actor
            actor["promoted"] = ply
        board[path[-1]] = origin
    assert (
        len(set(board.values()))
        == len(board)
        == len(start) - sum("lost" in v for v in first.values())
    )
    return first


def sample(api, folder, run, start, games):
    rows = [json.loads(line) for line in (folder / (run + ".jsonl")).read_bytes().splitlines()]
    trace = []
    for (moves, j), row in zip(games(api, run), rows, strict=True):
        log = events(api, start, moves)
        assert len(moves) == row["plies"]
        sides = []
        for r, role in enumerate(("first", "second")):
            if role not in row:
                assert run == "human2000"
                break
            side = (j + r) % 2
            array = np.zeros((2, len(KINDS), len(FIELDS)), dtype=int)
            for tag, (kind, s, _) in start.items():
                if s != side or kind not in KINDS:
                    continue
                record = log[tag]
                file, _ = api["owner_square"](side, *tag)
                piece = row[role][kind + str(file)]
                assert record.get("moved") == piece["moved"]
                assert record.get("promoted") == piece["promoted"]
                assert (None if "promoted" in record else record.get("lost")) == piece["taken"]
                for f, label in enumerate(FIELDS):
                    if label in record:
                        array[:, KINDS.index(kind), f] += [
                            record[label] <= 100,
                            record[label] <= 160,
                        ]
            sides.append(array)
        trace.append(sides)
    counts = np.stack(trace)
    for i, role in enumerate(("first", "second")[: counts.shape[1]]):
        numbers = json.loads((folder / (run + ".json")).read_bytes())[role]["all"]
        for j, k in enumerate(KINDS):
            assert counts[:, i, 0, j, 0].sum() == numbers[k]["moved100"]
            assert counts[:, i, 1, j, 0].sum() == numbers[k]["moved160"]
            assert counts[:, i, 0, j, 1].sum() == numbers[k]["promoted100"]
    return counts, [(r["opening"], r["candidate"]) for r in rows if "opening" in r]


def table(data):
    return {
        str(n): {
            k: dict(zip(FIELDS, row.tolist(), strict=True)) for k, row in zip(KINDS, t, strict=True)
        }
        for n, t in zip((100, 160), data, strict=True)
    }


def output(folder, tag, payload):
    with (folder / (tag + ".events.json")).open("x") as f:
        json.dump(payload, f, allow_nan=False, indent=2)


if __name__ == "__main__":
    module, base, *args = sys.argv[1:]
    api = runpy.run_path(module)
    folder = Path(base)
    raw = runpy.run_path(str(folder / "departures.py"))["games"]
    initial = api["parse_board"](api["START"])
    assert all(
        Counter(k for k, s, _ in initial.values() if s == owner and k in KINDS)
        == Counter("rrbbhhddqo")
        for owner in (0, 1)
    )
    runs = {}
    for key in args:
        if "=" not in key:
            runs[key] = sample(api, folder, key, initial, raw)
            totals = runs[key][0].sum(axis=0)
            output(folder, key, [table(data) for data in totals])
        else:
            x, y = key.split("=")
            a, b = (runs[t][0] for t in (x, y))
            assert runs[x][1] == runs[y][1] and len(runs[x][1]) == len(a) == len(b)
            n = len(a) // 2
            diff = (a[:, 0] - b[:, int(x == y)]).reshape(n, 2, -1).sum(axis=1)
            rng = np.random.default_rng(1)
            weights = np.stack(
                [np.bincount(rng.integers(n, size=n), minlength=n) for _ in range(10000)]
            )
            scale = 2 * n * np.tile(np.repeat([2, 2, 2, 2, 1, 1], len(FIELDS)), 2)
            estimates = (
                np.vstack([diff.sum(axis=0), np.percentile(weights @ diff, [2.5, 97.5], axis=0)])
                / scale
            )
            output(folder, key, table(estimates.T.reshape(2, len(KINDS), len(FIELDS), 3)))
        print(key, flush=True)
