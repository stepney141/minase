"""Measure the first decision before a lead and one reply from the same opponent."""

import json
import re
import runpy
import sys
from pathlib import Path

window = runpy.run_path(str(Path(__file__).with_name("window.py")))
ROLES = "gcjv"


def route(move):
    body = move.removesuffix("+")
    path = re.findall(r"(?:1[0-2]|[1-9])[a-l]", body)
    assert "".join(path) == body and len(path) in (2, 3)
    return path


def piece_map(legacy, board):
    ps = legacy["pieces"](board)
    out = {
        str(f) + chr(ord("a") + r): (b, legacy["is_royal"](k, p))
        for f, r, k, b, p in ps
    }
    assert len(out) == len(ps)
    return out


def transition(legacy, before, after, black, move):
    a, b = piece_map(legacy, before), piece_map(legacy, after)
    src, *path = route(move)
    assert a[src][0] == b[path[-1]][0] == black
    taken = {sq for sq, (own, _) in a.items() if own != black and sq in path}
    assert {sq for sq, (own, _) in b.items() if own != black} == {
        sq for sq, (own, _) in a.items() if own != black and sq not in taken
    }
    assert len(a) - len(b) == len(taken)
    royal = any(a[sq][1] for sq in taken)
    prince = int(b[path[-1]][1]) - int(a[src][1])
    assert prince in (0, 1)
    if prince:
        assert move.endswith("+")
    return sorted(taken), royal, prince


def snapshot(legacy, api, p, history, rules):
    value, status, board = window["state"](legacy, api, p, history, rules)
    return {"board": board, "value": value, "end": status != "ongoing"}


def metrics(legacy, base, end, black):
    near = legacy["near_enemy_royal"]
    return {
        "material": (1 if black else -1) * (end["value"] - base["value"]),
        "near": near(end["board"], black) - near(base["board"], black),
    }


def analyze_line(legacy, api, p, case, base, moves, previous, until_quiet):
    black = case["side"] == 0
    history = case["moves"].copy()
    before = base
    last_capture = 0
    results = []
    for j, m in enumerate(moves[:20], 1):
        history.append(m)
        after = snapshot(legacy, api, p, history, case["rules"])
        captured, royal, prince = transition(
            legacy, before["board"], after["board"], black if j % 2 else not black, m
        )
        if captured:
            last_capture = j
        row = {
            "move": m,
            "captures": len(captured),
            "royal": royal,
            "prince": prince,
            "terminal": after["end"],
            **metrics(legacy, base, after, black),
        }
        if j == 1:
            row["recapture"] = previous in captured
        results.append(row)
        if after["end"]:
            assert j == len(moves)
            break
        if until_quiet and j - last_capture >= 2:
            break
        before = after
    return results


def inspect(legacy, api, p, engine, configs, evaluate, nodes, case, original):
    prefix = case["moves"]
    rules = case["rules"]
    assert len(prefix) % 2 == case["side"]
    prev = snapshot(legacy, api, p, prefix[:-1], rules)
    start = snapshot(legacy, api, p, prefix, rules)
    assert not prev["end"] and not start["end"]
    captured, lost, crowned = transition(
        legacy, prev["board"], start["board"], case["side"] == 1, prefix[-1]
    )
    target = route(prefix[-1])[-1] if captured else None
    api["send"](p, "moves")
    (line,) = api["read"](p, "moves ")
    legal = {m for m in line.split()[1:]}
    assert original in legal
    choices = {m for m in legal if target in route(m)[1:]}
    record = {
        "key": case["key"],
        "prior": len(captured),
        "prior_royal": lost,
        "prior_prince": crowned,
        "options": len(choices),
        "original": original,
    }
    replies = {}
    for label in ROLES:
        with engine(api, configs[label], rules) as first:
            decision = evaluate(api, first, case, label, nodes)
        best = decision["best"]
        assert best in legal
        child = {**case, "side": 1 - case["side"], "moves": [*prefix, best]}
        after = snapshot(legacy, api, p, child["moves"], rules)
        moves = [best]
        if not after["end"]:
            with engine(api, configs["c"], rules) as other:
                reply = evaluate(api, other, child, "c", nodes)["best"]
            moves.append(reply)
        assert replies.setdefault(best, moves) == moves
        points = analyze_line(legacy, api, p, case, start, moves, target, False)
        assert points[0]["recapture"] == (best in choices)
        record[label] = {**decision, "line": points}
    return record


def replay(legacy, api, p, case, pair, folder, index, nodes, record):
    prefix = case["moves"]
    start = snapshot(legacy, api, p, prefix, case["rules"])
    key = record["key"]
    assert key == case["key"] and not start["end"]
    previous = route(prefix[-1])[-1] if record["prior"] else None
    for w in "gc":
        game, _ = pair["load"](
            folder / "both", index, case, w, ("black", "white")[case["side"]], nodes
        )
        line = analyze_line(legacy, api, p, case, start, game["moves"], previous, True)
        probe = record[w]["line"]
        assert len(line) >= len(probe)
        record[w]["agreement"] = [
            a["move"] == b["move"]
            for a, b in zip(line[: len(probe)], probe, strict=True)
        ]
        if all(record[w]["agreement"]):
            assert line[: len(probe)] == probe
        assert (
            len(line) == 20
            or line[-1]["terminal"]
            or (len(line) > 1 and sum(t["captures"] for t in line[-2:]) == 0)
        )
        record[w]["long"] = line
    return record


def measure(d, lead, study, previous, trade, tools, usi, legacy_path, mode, args):
    assert __debug__
    _lib, cfg, rows, jobs, _hits, nodes = window["stats"]["switch"]["inputs"](
        d, lead, study, previous
    )
    assert nodes == 20000
    api = runpy.run_path(str(usi))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    legacy = runpy.run_path(str(legacy_path))
    evaluate = runpy.run_path(str(lead / "probe.py"))["evaluate"]
    paired = runpy.run_path(str(trade / "paired.py"))
    tasks = jobs["both"]
    assert len(tasks) == 587
    originals = {tuple(r["key"]): r["moves"] for r in rows}
    lo, hi = map(int, args)
    assert 0 <= lo < hi <= len(tasks)
    (rules,) = {t["rules"] for t in tasks}
    if mode == "replay":
        records = list(map(json.loads, (d / "first.jsonl").read_text().splitlines()))
        assert len(records) == len(tasks)
    with engine(api, cfg["g"], rules) as p:
        for i in range(lo, hi):
            t = tasks[i]
            n = len(t["moves"])
            actual = originals[tuple(t["key"][:-1])]
            assert actual[:n] == t["moves"]
            if mode == "replay":
                result = replay(legacy, api, p, t, paired, d, i, nodes, records[i])
            elif mode == "probe":
                result = inspect(
                    legacy, api, p, engine, cfg, evaluate, nodes, t, actual[n]
                )
            else:
                raise ValueError(mode)
            print(
                json.dumps(result, separators=(",", ":"), allow_nan=False), flush=True
            )


if __name__ == "__main__":
    measure(*map(Path, sys.argv[1:9]), sys.argv[9], sys.argv[10:])
