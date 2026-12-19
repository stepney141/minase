"""Decompose the material difference after the shared opening and at later plies."""

from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def entries(side, price):
    data = Counter()
    for target, n in side["targets"].items():
        take, victim = target.split(".")
        amount = price(victim[-1], victim.startswith("+")) * n
        data["small" if victim in ("P", "I") else "other"] += amount
        if take == "N":
            data["lion"] += amount
    assert data["small"] + data["other"] == sum(t for t, _, _ in side["ledger"].values())
    data["gain"] = sum(p for _, p, _ in side["ledger"].values())
    data["net"] = data["small"] + data["other"] + data["gain"]
    return data


def main(base, layout, legacy, work, report_file):
    assert __debug__
    api = runpy.run_path(str(layout))
    price = runpy.run_path(str(legacy))["value"]
    replay = runpy.run_path(str(base / "direct-screlu-before-lead/boundary.py"))["replay"]
    track = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))["track"]
    report = runpy.run_path(str(Path(__file__).with_name("analyze.py")))["report"]
    start = api["parse_board"](api["START"])
    results = {}
    for h in (60, 120, 160):
        values = []
        ends = [0, 0]
        for idx in range(400):
            both = []
            for arm, name in enumerate("GC"):
                trial = json.loads((work / f"{idx:03d}-{name}.json").read_bytes())
                assert trial["idx"] == idx and trial["label"] == name
                side = trial["side"]
                assert side == 1 - idx % 2
                begin = trial["opening"]
                if not arm:
                    common = begin
                else:
                    assert common == begin
                # The first two cuts are just before the tested side's turn.
                cut = h + side if h < 160 else h
                moves = (begin + trial["prefix"] + trial["game"]["moves"])[:cut]
                ends[arm] += int(len(moves) < cut)
                boards = track(api, price, start, moves, len(begin))[0]["end"]
                a, b = entries(boards[side], price), entries(boards[1 - side], price)
                a.subtract(b)
                assert a["net"] == list(replay(api, price, moves))[-1][0] * (1 - 2 * side)
                both.append(a)
            both[0].subtract(both[1])
            values.append(both[0])
        terms = {
            k: report([v[k] for v in values]) for k in ("small", "other", "gain", "net", "lion")
        }
        results[h] = dict(terms=terms, earlier=ends)
    assert results[60]["terms"]["net"] == json.loads(report_file.read_bytes())["material"]
    print(json.dumps(results, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
