"""Classify opportunities at the first material lead and compare the two starting moves."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def assess(api, players, record, classify, legacy, notation):
    history = "position startpos moves " + " ".join(record["moves"])
    black = record["side"] == 0
    assert black == (len(record["moves"]) % 2 == 0)
    prefix = "state rules " + record["rules"] + " board "
    for p in players.values():
        api["send"](p, "usinewgame", history, "state", "moves")
    p = players["both"]
    state, line = api["read"](p, "moves ")
    assert [state, line] == api["read"](players["release"], "moves ")
    assert state.startswith(prefix) and state.endswith(
        (" b" if black else " w") + " status ongoing"
    )
    board = state.split()[4]
    legal = line.split()[1:]
    assert legal and len(legal) == len(set(legal))
    near = legacy["near_enemy_royal"]
    royal = legacy["is_royal"]
    ps = legacy["pieces"]
    assert near(board, black) == record["near"]
    assert (
        sum(legacy["value"](k, prom) for _, _, k, side, prom in ps(board) if side != black)
        == record["enemy"]
    )
    events = classify(board, black, legal, legacy, notation)
    assert not set(events["enter"]).intersection(events["exit"])
    assert set(events["quiet"]) <= set(events["enter"])
    assert set(events["rook_bishop"]) <= set(events["enter"])
    squares = {(f, r): (k, b, prom) for f, r, k, b, prom in ps(board)}
    captures = []
    kings = []
    for move in legal:
        src, *route = [
            (int(f), notation["RANKS"].index(r)) for f, r in notation["SQ"].findall(move)
        ]
        removed = [squares[q] for q in route if q != src and q in squares]
        assert all(side != black for k, side, prom in removed)
        if removed:
            captures.append(move)
        if any(royal(k, prom) for k, _, prom in removed):
            kings.append(move)
    assert set(events["quiet"]) == set(events["enter"]) - set(captures)
    moves = {}
    for name, engine in players.items():
        api["send"](engine, "go nodes 20000")
        answer = api["read"](engine, "bestmove ")
        first = answer[-1].split()[1]
        assert first in legal
        moves[name] = first

    # Count the pieces on the resulting boards as a check on the geometric tests.
    def royals(position):
        return {(f, r, s) for f, r, k, s, m in ps(position) if royal(k, m)}

    for move in sorted(set(moves.values())):
        api["send"](p, "usinewgame", history + " " + move, "state")
        (result,) = api["read"](p, "state ")
        assert result.startswith(prefix)
        after = result.split()[4]
        assert (len(ps(after)) < len(squares)) == (move in captures)
        assert (
            sum(s != black for _, _, s in royals(after))
            < sum(s != black for _, _, s in royals(board))
        ) == (move in kings)
        if royals(board) == royals(after):
            assert near(after, black) - record["near"] == int(move in events["enter"]) - int(
                move in events["exit"]
            )
    return dict(
        key=record["key"], moves=moves, legal=legal, captures=captures, royal=kings, **events
    )


def read(folder, role, cases):
    with (folder / f"choices-{role}.jsonl").open() as f:
        data = [json.loads(line) for line in f]
    assert [x["key"] for x in data] == [r["key"] for r in cases]
    return data


def branches(data):
    pairs = []
    for i, obs in enumerate(data):
        a, b = [obs["moves"][label] for label in ("both", "release")]
        x, y = (mv in obs["enter"] for mv in (a, b))
        if x != y:
            pairs.append((i, {"enter": a if x else b, "other": b if x else a}))
    return pairs


def classify_all(folder, source, usi, trade, options, legacy_path, notation_path, role):
    common = runpy.run_path(str(folder / "play.py"))
    design = json.loads((folder / "design.json").read_bytes())
    plan = json.loads((folder / "choice.json").read_bytes())
    cases = common["records"](design, source, role)
    assert [role, 20000, len(cases)] in plan["experiments"]
    api, legacy, notation = map(lambda f: runpy.run_path(str(f)), (usi, legacy_path, notation_path))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    classify = runpy.run_path(str(options))["classify"]
    settings = common["config"](design)
    results = [None] * len(cases)
    for rules in sorted({r["rules"] for r in cases}):
        with ExitStack() as stack:
            players = {
                k: stack.enter_context(engine(api, settings[k], rules)) for k in design["reduced"]
            }
            for i, r in enumerate(cases):
                if r["rules"] == rules:
                    results[i] = assess(api, players, r, classify, legacy, notation)
    with (folder / f"choices-{role}.jsonl").open("x") as out:
        for record in results:
            print(json.dumps(record, separators=(",", ":")), file=out)
    data = read(folder, role, cases)
    print(role, len(data), len(branches(data)))


if __name__ == "__main__":
    classify_all(*map(Path, sys.argv[1:-1]), int(sys.argv[-1]))
