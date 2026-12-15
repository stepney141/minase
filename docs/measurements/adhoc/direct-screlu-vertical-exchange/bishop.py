"""Trace the bishop from the same original square along each of the two continuations."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def branch(api, price, start, history, continuation, target, events):
    board = {loc: (kind.upper(), side, p, loc) for loc, (kind, side, p) in start.items()}
    owner = len(history) % 2
    base = len(history)
    line = history + continuation
    assert start[target] == ("b", owner, False)
    first = {}
    count = Counter()
    snapshots = []

    def total():
        return sum((1 if c == owner else -1) * price(k, p) for k, c, p, _ in board.values())

    def snapshot():
        own = count["gain"] + count["promotion"] - count["loss"]
        net = total() - initial
        assert net == balance
        assert count["loss"] in (0, 625, 875) and count["promotion"] in (0, 250)
        assert 625 + count["promotion"] - count["loss"] == sum(
            price(k, p) for k, _, p, u in board.values() if u == target
        )
        return dict(
            active=int("again" in first),
            took=int(count["gain"] > 0),
            promoted=int("promotion" in first),
            lost=int("lost" in first),
            gain=count["gain"],
            own=own,
            rest=net - own,
            net=net,
        )

    for i, text in enumerate(line):
        j = i - base + 1
        if j == 1:
            assert board[target] == ("B", owner, False, target)
            initial = total()
            balance = 0
        src, *route = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(text)]
        k, c, p, origin = board.pop(src)
        assert c == i % 2
        if j == 1:
            actor = ("+" if p else "") + k
            taken = []
        if origin == target:
            assert j > 0
            first.setdefault("moved", i + 1)
            if j > 1:
                first.setdefault("again", i + 1)
        sign = 1 if c == owner else -1
        for dst in route:
            if dst not in board:
                continue
            q, other, raised, tag = board.pop(dst)
            assert other == 1 - c
            amount = price(q, raised)
            if j > 0:
                balance += sign * amount
            if j == 1:
                taken.append(("+" if raised else "") + q)
            if origin == target:
                count["gain"] += amount
                first.setdefault("took", i + 1)
            if tag == target:
                assert j > 0
                count["loss"] += amount
                first["lost"] = i + 1
        if text.endswith("+"):
            assert not p
            added = price(k, True) - price(k, False)
            if j > 0:
                balance += sign * added
            if origin == target:
                count["promotion"] += added
                first["promotion"] = i + 1
            p = True
        board[route[-1]] = k, c, p, origin
        if j == 40:
            snapshots.append(snapshot())
    last = snapshot()
    if len(continuation) < 40:
        snapshots.append(last)
    ref = events(api, start, line)[target]
    for key in ("moved", "took", "lost"):
        assert ref.get(key) == (first[key] if key in first and first[key] <= 160 else None)
    return dict(early=snapshots[0], final=last, actor=actor, captured=taken)


def paired(rows, indices):
    n = len(indices)
    draws = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    weights = draws @ np.array([len(v) for v in indices.values()])
    out = {}
    for time in ("early", "final"):
        out[time] = {}
        for field in rows[0]["safe"][time]:
            values = np.array([[r[k][time][field] for k in ("safe", "actual")] for r in rows])
            difference = values[:, 0] - values[:, 1]
            sums = np.array([difference[v].sum() for v in indices.values()])
            out[time][field] = dict(
                total=values.sum(axis=0).tolist(),
                difference=float(difference.mean()),
                interval=np.quantile((draws @ sums) / weights, [0.025, 0.975]).tolist(),
            )
    return out


def run(folder, source, module, legacy, mob):
    api = runpy.run_path(str(module))
    value = runpy.run_path(str(legacy))["value"]
    start = api["parse_board"](api["START"])
    events = runpy.run_path(str(mob / "events.py"))["events"]
    choose = runpy.run_path(str(folder / "choose.py"))
    cfg, cases = runpy.run_path(str(folder / "play.py"))["read"](folder, source, choose)
    result = {}
    for nodes in cfg[0]["nodes"]:
        complete = json.loads((folder / f"items-{nodes}.json").read_bytes())
        rows = []
        groups = {}
        for i, (r, record) in enumerate(zip(cases, complete, strict=True)):
            assert r["key"] == record["key"] and r["cluster"] == record["cluster"]
            f, y = api["SQ"].findall(r["safe"])[0]
            target = int(f), api["RANKS"].index(y)
            item = {}
            for label in ("safe", "actual"):
                path = record[label]["moves"]
                assert path[0] == r[label]
                item[label] = branch(api, value, start, r["moves"], path, target, events)
            rows.append(item)
            groups.setdefault(tuple(r["cluster"]), []).append(i)
        assert len(rows) == 117 and len(groups) == 102
        result[nodes] = dict(
            actors=Counter(t["actual"]["actor"] for t in rows),
            captures={k: sum(bool(t[k]["captured"]) for t in rows) for k in ("safe", "actual")},
            **paired(rows, groups),
        )
    for field in ("actors", "captures"):
        assert result[20000][field] == result[80000][field]
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
