"""Pair first-move frequencies by the common opportunity and replay the prescribed games."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def frequency(cases, data, moves, k):
    which = [i for i, r in enumerate(data) if r[k]]
    groups = {}
    names = list(moves[0])
    labels = ("enter", "exit", "rook_bishop") if k == "enter" else ("quiet",)
    totals = {}
    for event in labels:
        totals[event] = {
            label: sum(int(moves[i][label] in data[i][event]) for i in which) for label in names
        }
    xor = [0, 0]
    for i in which:
        key = tuple(cases[i]["cluster"])
        a, b = [int(moves[i][label] in data[i][k]) for label in ("both", "release")]
        groups.setdefault(key, []).append(a - b)
        if a != b:
            xor[b] += 1
    n = len(groups)
    sizes = np.array([len(v) for v in groups.values()])
    sums = np.array([sum(v) for v in groups.values()])
    assert (
        sizes.sum() == len(which)
        and sums.sum() == xor[0] - xor[1] == totals[k]["both"] - totals[k]["release"]
    )
    w = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    ci = np.quantile((w @ sums) / (w @ sizes), [0.025, 0.975]).tolist()
    return dict(
        n=len(which),
        clusters=n,
        totals=totals,
        exclusive=xor,
        difference=int(sums.sum()) / len(which),
        interval=ci,
    )


def report(folder, source, tools, trade, role, nodes):
    prep = runpy.run_path(str(folder / "play.py"))
    early = runpy.run_path(str(folder / "first.py"))
    stats = runpy.run_path(str(trade / "paired.py"))
    spec = json.loads((folder / "design.json").read_bytes())
    labels = prep["labels"](spec, role, nodes)
    cases = prep["records"](spec, source, role)
    data = early["read"](folder, role, cases)
    moves = []
    for i, (r, obs) in enumerate(zip(cases, data, strict=True)):
        result = {}
        for name in labels:
            row, _ = stats["load"](
                folder / f"{role}-{nodes}", i, r, name, ("black", "white")[r["side"]], nodes
            )
            mv = row["moves"][0]
            assert mv in obs["legal"]
            if nodes == 20000 and name in spec["reduced"]:
                assert mv == obs["moves"][name]
            result[name] = mv
        moves.append(result)
    counts = {k: frequency(cases, data, moves, k) for k in ("enter", "quiet")}
    counts["same"] = sum(r["both"] == r["release"] for r in moves)
    prescribed = folder / f"forced-{role}-{nodes}"
    selected = early["branches"](data)
    assert len(list(prescribed.glob("*.json"))) == len(selected) * 2
    records = []
    lines = []
    for j, choices in selected:
        r = cases[j]
        obs = data[j]
        who = ("black", "white")[r["side"]]
        entry = choices["enter"]
        item = dict(
            cluster=r["cluster"], quiet=entry in obs["quiet"], chosen=entry == obs["moves"]["both"]
        )
        for label, mv in choices.items():
            row, line = stats["load"](prescribed, j, r, label, who, nodes)
            lines.append(line)
            assert row["moves"][0] == mv and (mv in obs["enter"]) == (label == "enter")
            item[label] = dict(row, took=mv in obs["captures"], royal=mv in obs["royal"])
        records.append(item)
    stats["verify"](lines, tools / "target/release/referee")
    if nodes == 20000:
        assert counts["enter"]["exclusive"] == [
            sum(r["chosen"] == v for r in records) for v in (True, False)
        ]

    def compare(rows):
        out = stats["pairs"](rows, "enter", "other")
        out["captures"] = {
            k: [sum(r[k][flag] for r in rows) for flag in ("took", "royal")]
            for k in ("enter", "other")
        }
        out["chosen_by_improved"] = sum(r["chosen"] for r in rows)
        return out

    summary = {"all": compare(records)}
    quiet = [r for r in records if r["quiet"]]
    if quiet:
        summary["quiet"] = compare(quiet)
    print(json.dumps({"counts": counts, "results": summary}, allow_nan=False))


if __name__ == "__main__":
    report(*map(Path, sys.argv[1:5]), *map(int, sys.argv[5:]))
