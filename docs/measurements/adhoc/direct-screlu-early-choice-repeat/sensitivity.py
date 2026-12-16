"""Quantify the sensitivity of the interaction to selection at the start of the interval."""

import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean
import sys


def jackknife(data):
    selected = sum(x for x, pick in data if pick)
    total = sum(x for x, _ in data)
    size = sum(pick for _, pick in data)
    n = len(data)
    groups = [data[i : i + 2] for i in range(0, n, 2)]
    assert n == 400 and size > 2

    def contrasts(x, a, y, b):
        return x / a, x / a - y / b

    estimate = contrasts(selected, size, total, n)
    reduced = []
    for group in groups:
        part = [x for x, pick in group if pick]
        reduced.append(
            contrasts(
                selected - sum(part), size - len(part), total - sum(x for x, _ in group), n - 2
            )
        )
    answer = dict(games=size, pairs=sum(any(pick for _, pick in g) for g in groups))
    for label, v, values in zip(
        ("chosen", "shift"), estimate, zip(*reduced, strict=True), strict=True
    ):
        center = mean(values)
        se = sqrt((len(groups) - 1) / len(groups) * sum((x - center) ** 2 for x in values))
        answer[label] = dict(mean=v, se=se, ci=[v - 1.96 * se, v + 1.96 * se])
    return answer


def main(early, layout_path, price_path, work, checked):
    assert __debug__
    layout = runpy.run_path(str(layout_path))
    price = runpy.run_path(str(price_path))["value"]
    edge = runpy.run_path(str(early / "boundary.py"))["edge"]
    path = Path(__file__).resolve().parent
    design = json.loads((path / "design.json").read_bytes())
    row = []
    for n in range(1, 201):
        prefix = Path("data/matches") / design["input"]["name"] / "pairs" / f"{n:020d}.json"
        rec = json.loads(prefix.read_bytes())
        opening = len(rec["opening"]["moves"])
        for j, game in enumerate(rec["games"]):
            i = 2 * (n - 1) + j
            sides = ("black", "white")
            assert game["candidate_color"] == sides[j]
            entry = {}
            for first in "GC":
                f = json.loads((work / f"{i:03d}-{first}.json").read_bytes())
                task = f["start"]
                assert task["key"] == [n, j + 1] and task["side"] == 1 - j
                for last in "GC":
                    status = f["status"]
                    if status == "ongoing":
                        status = f["after"][last]["status"]
                    if status.startswith("win "):
                        score = int(status.split()[1] == sides[1 - j])
                    else:
                        assert status == "ongoing" or status.startswith("draw ")
                        score = 0.5
                    entry[first + last] = score
            moves = task["moves"]
            end = opening + len(game["turns"])
            assert len(moves) == min(end, 61 - j)
            _, why, _ = edge(layout, price, dict(task, opening=opening), moves, len(moves) == end)
            row.append(
                (
                    (entry["CC"] - entry["GC"]) - (entry["CG"] - entry["GG"]),
                    why == "horizon" and len(moves) < end,
                )
            )
    result = jackknife(row)
    report = json.loads(checked.read_bytes())
    assert result["games"] == report["before_lead"]
    assert abs(report["contrasts"]["change"]["mean"] - mean(x for x, _ in row)) < 1e-12
    assert abs(report["sensitivity"]["change"] - result["chosen"]["mean"]) < 1e-12
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
