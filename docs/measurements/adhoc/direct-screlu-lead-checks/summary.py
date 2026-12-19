"""Validate selected moves, replay the records, and compare outcomes within each sample."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def read(f):
    return json.loads(f.read_bytes())


def summarize(folder, leads, work, tool, referee, nodes, limit):
    assert limit in (20000, 80000)
    intervals = runpy.run_path(str(folder / "contrasts.py"))["intervals"]
    survey = read(work / f"survey-{nodes}.json")
    choices = runpy.run_path(str(Path(__file__).with_name("compare.py")))
    measure = {}
    lines = []
    groups = {}
    rows = []
    for j, entry, origin, start, moves, _ in choices["sample"](folder, leads, work, nodes):
        i = entry["index"]
        assert j == len(rows)
        groups.setdefault(tuple(origin["cluster"]), []).append(j)
        games = {}
        for k, move in moves.items():
            record = read(work / f"forced-{nodes}-{limit}" / f"{i:04}-{k}.json")
            prefix = len(entry["prefix"])
            assert record["key"] == origin["key"] and record["ply"] == prefix + 1
            assert record["label"] == k and record["source"] == nodes and record["nodes"] == limit
            assert record["moves"][0] == move
            status = record["status"]
            history = start + record["moves"]
            lines.append(json.dumps(dict(moves=history, status=status, rules=origin["rules"])))
            n = prefix + len(record["moves"])
            assert n == len(history) - len(origin["moves"])
            cutoff = status == "ongoing"
            if cutoff or status.startswith("draw "):
                score = 0.5
            else:
                assert status.startswith(("win black ", "win white "))
                score = float(status.split()[1] == ("black", "white")[origin["side"]])
            if cutoff:
                assert len(history) == 4096
            zero = record["depth_zero"] if "depth_zero" in record else []
            assert all(len(start) + 1 < t <= len(history) for t in zero)
            games[k] = dict(
                score=score,
                win=score == 1,
                lost=score == 0,
                cap=cutoff,
                draw=not cutoff and score == 0.5,
                win100=score == 1 and n <= 100,
                zero=len(zero),
            )
        games["improved_check"] = entry["both"][2]
        rows.append(games)
    runpy.run_path(str(tool))["verify"](lines, referee)
    n = len(rows)
    assert n == sum(survey["all"]["different"]["only"])
    names = ("check", "other")
    for k in names:
        measure[k] = {field: sum(t[k][field] for t in rows) for field in rows[0][k]}
        assert sum(measure[k][key] for key in ("win", "lost", "cap", "draw")) == n
    diff = intervals(
        groups,
        {
            key: np.array([r["check"][key] - r["other"][key] for r in rows])
            for key in ("score", "win100")
        },
    )
    delta = diff["score"]["difference"]
    half = (measure["check"]["cap"] + measure["other"]["cap"]) / (2 * n)
    by_choice = np.array(
        [
            (1 if r["improved_check"] else -1) * (r["check"]["score"] - r["other"]["score"])
            for r in rows
        ]
    )
    diff.update(intervals(groups, {"first_choice": by_choice}))
    return dict(
        n=n,
        clusters=len(groups),
        stats=measure,
        contrasts=diff,
        bounds=[delta - half, delta + half],
        pairs=Counter(str((r["check"]["score"], r["other"]["score"])) for r in rows),
        plies=sum(len(json.loads(line)["moves"]) for line in lines),
    )


if __name__ == "__main__":
    print(
        json.dumps(summarize(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:])), allow_nan=False)
    )
