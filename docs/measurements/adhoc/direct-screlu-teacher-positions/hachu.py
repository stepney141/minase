"""Use absolute material and exclude future game information in the recorded HaChu games."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def read_boards(legacy, moves, net):
    script = "usi\n"
    cmd, setup = legacy["engine"](legacy["V310"], legacy["HACHU_RULES"], net)
    script += setup + "isready\n"
    script += "".join(legacy["position_command"](moves[:n]) + "d\n" for n in range(len(moves) + 1))
    response = subprocess.run(
        cmd, input=script + "quit\n", capture_output=True, text=True, check=True
    )
    assert "readyok" in response.stdout and "info string error" not in response.stdout
    boards = [t.split()[1] for t in response.stdout.splitlines() if t.startswith("sfen ")]
    assert len(boards) == len(moves) + 1
    return boards


def main(legacy_file, score_file, validated):
    legacy = runpy.run_path(str(legacy_file))
    exe = Path(legacy["CACHE"], legacy["V310"], "minase")
    assert (
        sha256(exe.read_bytes()).hexdigest()
        == "5834ace483c8e7575152e9813102b496cc2f2df4fcaa8e48120b0692bec13975"
    )
    fixed, targets = runpy.run_path(str(score_file))["read"]()
    teacher = {i: score for i, kind, score in targets if kind == "cp"}
    spec = json.loads((validated / "1" / "schedule.json").read_bytes())
    (model,) = [m for m in spec["models"] if m["key"] == "g"]
    assert (
        model["sha256"]
        == Path(legacy["GEN3_NET"]).stem
        == sha256(Path(model["network"]).read_bytes()).hexdigest()
    )
    records = (validated / "positions" / "values.jsonl").open()
    keys = json.loads(next(records))["keys"]
    assert keys == ["x", "xl", "e2", "y", "e22", "y2", "g", "t", "g2"]
    rows = []
    hits = visited = 0
    openings = {}
    for version, (start, moves, side, _, _) in legacy["hachu_games"]():
        group = openings.setdefault(tuple(start), len(openings))
        assert moves[: len(start)] == start
        boards = read_boards(legacy, moves, model["network"])
        black = side == "black"
        sign = 1 if black else -1
        base = sign * legacy["material"](boards[len(start)])
        for p in range(len(start), len(moves)):
            if (p % 2 == 0) != black:
                continue
            row = fixed[visited]
            assert row["version"] == version and row["moves"] == moves[:p]
            i, prediction, _ = json.loads(next(records))
            assert i == visited and len(prediction) == len(keys)
            visited += 1
            if i not in teacher:
                continue
            board = boards[p]
            lead = sign * legacy["material"](board)
            assert lead - base == row["lead"]
            own, enemy = [legacy["near_enemy_royal"](board, c) for c in (black, not black)]
            assert (own, enemy) == (row["own_near"], row["enemy_near"])
            hits += row["lead"] >= 3000
            pieces = legacy["pieces"](board)
            totals = [sum(q == c for _, _, _, q, _ in pieces) for c in (black, not black)]
            royals = [
                sum(q == c and legacy["is_royal"](k, t) for _, _, k, q, t in pieces)
                for c in (black, not black)
            ]
            rows.append(
                dict(
                    group=group,
                    lead=lead,
                    opening=base,
                    near=own,
                    defend=enemy,
                    ours=royals[0],
                    theirs=royals[1],
                    number=totals[0],
                    opponent=totals[1],
                    ply=p,
                    teacher=teacher[i],
                    scores=[v[:2] for v in prediction[:7]],
                )
            )
    assert not records.read()
    assert visited == 12127 and len(rows) == 8359 and len(openings) == 20 and hits == 4366
    print(json.dumps(rows, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
