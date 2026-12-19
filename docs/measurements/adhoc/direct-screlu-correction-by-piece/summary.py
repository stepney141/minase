"""Compare all four subsets of the same historical midgame correction."""
from collections import Counter
import csv
import itertools
import json
from pathlib import Path
import sys


def read(path):
    with path.open() as f:
        return [json.loads(s) for s in f]


def removal(path):
    columns = ({}, {}, {})
    with path.open() as f:
        for group, piece, *values in csv.reader(f):
            if group == "sample":
                index, *counts = map(int, values)
                columns[index][piece] = counts
            else:
                assert group == "initial"
                _, *delta = map(int, values)
                for col, value in zip(columns, delta, strict=True):
                    col["initial" + piece] = value
    return columns


def count(board, search, selected):
    points = Counter()
    for i in selected:
        x = search[i]
        s = x["score"]
        if x["unit"] == "mate":
            s = -1 if s.startswith("-") else 1
        else:
            assert x["unit"] == "cp"
        points["even" if s == 0 else "correct" if (s > 0) == board[i]["outcome"] else "wrong"] += 1
    return [len(selected), points["correct"], points["even"], points["wrong"]]


def main(d, inputs, *nets):
    names = ("none", "two", "other", "all")
    a, b, c = removal(d / "first.csv")
    u, v, z = removal(d / "second.csv")
    assert u == b and v == c
    removal_data = {}
    for name, rows in zip(names, (a, b, c, z), strict=True):
        assert rows["initialall"] == 32
        assert sum(r[0] for k, r in rows.items() if k.isdigit()) == 780923
        assert not any(r[2] for k, r in rows.items() if k.isdigit() and k not in ("29", "30"))
        removal_data[name] = {p: [rows["initial" + p], rows[p][0], rows[p][2]] for p in ("29", "30")}
    board = read(inputs)
    assert len(board) == 11273
    results = {}
    for name, file in zip(names, nets, strict=True):
        run = read(file)
        values = (d / (file.stem + ".static")).read_text().splitlines()
        for r, t, s in zip(board, run, values, strict=True):
            assert t["kind"] == "Direct" and t["static"] == int(s)
            assert t["game"] == r["game"] and t["stage"] == r["stage"] and t["legal"] > 1
        results[name] = run
    stages = {}
    for stage in (40, 100):
        ids = [i for i, r in enumerate(board) if r["stage"] == stage]
        resolved = [i for i in ids if board[i]["outcome"] is not None and
                    board[i]["status"] not in ("timeout", "outoftime")]
        even = [i for i in resolved if abs(board[i]["rating"] - board[i]["opponent"]) <= 100]
        top = [i for i in ids if board[i]["rating"] >= 2000]
        outcome = {}
        for name, run in results.items():
            outcome[name] = dict(resolved=count(board, run, resolved), close=count(board, run, even),
                                 matches=sum(board[i]["move"] == run[i]["best"] for i in top))
        changes = {a + "/" + b: sum(results[a][i]["best"] != results[b][i]["best"] for i in ids)
                   for a, b in itertools.combinations(names, 2)}
        stages[stage] = dict(n=len(ids), top=len(top), outcomes=outcome, changed=changes)
    print(json.dumps(dict(removal=removal_data, human=stages), indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
