"""Classify legal moves before reading the engine choices from the same positions."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def classify(position, black, options, legacy, notation):
    is_royal = legacy["is_royal"]
    ps = legacy["pieces"](position)
    board = {(f, r): (k, s, p) for f, r, k, s, p in ps}
    assert len(board) == len(ps)
    targets = {(f, r) for f, r, k, s, p in ps if s != black and is_royal(k, p)}
    assert targets and legacy["NEAR_RADIUS"] == 3

    def inside(square):
        return any(max(abs(square[0] - f), abs(square[1] - r)) <= 3 for f, r in targets)

    events = {k: [] for k in ("enter", "quiet", "rook_bishop", "exit")}
    for move in options:
        squares = [(int(f), notation["RANKS"].index(r)) for f, r in notation["SQ"].findall(move)]
        assert 2 <= len(squares) <= 3
        src, dest = squares[0], squares[-1]
        kind, side, promoted = board[src]
        assert black == side
        if is_royal(kind, promoted) or is_royal(kind, promoted or move.endswith("+")):
            continue
        if inside(src):
            if not inside(dest):
                events["exit"].append(move)
        elif inside(dest):
            events["enter"].append(move)
            captured = [sq for sq in squares[1:] if sq != src and sq in board]
            assert all(board[sq][1] != black for sq in captured)
            if not captured:
                events["quiet"].append(move)
            if not promoted and kind in ("R", "B"):
                events["rook_bishop"].append(move)
    return events


def record(p, api, legacy, notation, row, audit):
    history = "position startpos moves " + " ".join(row["moves"])
    api["send"](p, history, "state", "moves")
    state, line = api["read"](p, "moves ")
    black = len(row["moves"]) % 2 == 0
    prefix = "state rules " + legacy["HACHU_RULES"] + " board "
    assert state.startswith(prefix) and state.endswith(
        (" b" if black else " w") + " status ongoing"
    )
    board = state.split()[4]
    near = legacy["near_enemy_royal"]
    assert near(board, black) == row["own_near"] and near(board, not black) == row["enemy_near"]
    moves = line.split()[1:]
    assert moves and len(set(moves)) == len(moves)
    classes = classify(board, black, moves, legacy, notation)
    checks = 0
    if audit:
        ps = legacy["pieces"]
        royal = legacy["is_royal"]
        for move in moves:
            api["send"](p, history + " " + move, "state")
            (post,) = api["read"](p, "state ")
            assert post.startswith(prefix)
            after = post.split()[4]

            def royals(b):
                return {(f, r, s) for f, r, k, s, m in ps(b) if royal(k, m)}

            if royals(board) != royals(after):
                continue
            # Check by counting all non-royal pieces on both boards.
            checks += 1
            change = near(after, black) - row["own_near"]
            assert change == int(move in classes["enter"]) - int(move in classes["exit"])
            if change > 0:
                assert (move in classes["quiet"]) == (len(ps(after)) == len(ps(board)))
    return {"legal": moves, **classes, "checks": checks}


def run(folder, app, legacy_path, module, notation_path):
    script = runpy.run_path(str(app / "score.py"))
    rows, labels = script["read"]()
    probe = runpy.run_path(str(Path(__file__).with_name("search.py")))
    api, legacy, notation = [runpy.run_path(str(x)) for x in (module, legacy_path, notation_path)]
    name, commit, net, digest = next(probe["experiments"](script, legacy))
    assert name == "teacher2" and net.stem == sha256(net.read_bytes()).hexdigest() == digest
    cmd, setup = legacy["engine"](commit, legacy["HACHU_RULES"], net)
    assert sha256(Path(cmd[0]).read_bytes()).hexdigest() == probe["PROGRAMS"][commit]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        try:
            api["send"](p, "usi", setup.strip(), "isready")
            assert "info string network_sha256 " + digest in api["read"](p, "readyok")
            with (folder / "options.jsonl").open("x") as out:
                for n, (index, _, _) in enumerate(labels):
                    entry = record(p, api, legacy, notation, rows[index], n % 100 == 0)
                    print(json.dumps({"index": index, **entry}, separators=(",", ":")), file=out)
                    if n % 1000 == 0:
                        print(n, flush=True)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            assert p.wait(timeout=20) == 0


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
