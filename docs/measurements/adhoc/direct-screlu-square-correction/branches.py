"""Verify each game and compare paired continuations after the original openings."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def collect(d, ec, early, lead, study, previous, trade, tools, usi, analysis, elephant, layout):
    plan, _, cfg, rows, tasks = runpy.run_path(str(d / "play.py"))["inputs"](
        d, ec, early, lead, study, previous
    )
    settings = plan["continuation"]
    labels = settings["labels"]
    assert len(tasks) == 343 and len(list((d / "through").glob("*.json"))) == 686
    windows = json.loads((early / "window.json").read_bytes())["c"]
    api = runpy.run_path(str(usi))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    paired = runpy.run_path(str(trade / "paired.py"))
    referee = tools / "target/release/referee"
    state = runpy.run_path(str(early / "window.py"))["state"]
    position = runpy.run_path(str(elephant / "positions.py"))["position"]
    track = runpy.run_path(str(elephant / "check.py"))["track"]
    board_api = runpy.run_path(str(layout))
    pieces = runpy.run_path(str(analysis))
    score = runpy.run_path(str(ec / "verify.py"))["score"]
    (rules,) = {task["rules"] for task in tasks}
    lines, result, points = [], [], {}
    with engine(api, cfg["g"], rules) as probe:
        for i, (task, window) in enumerate(zip(tasks, windows, strict=True)):
            row = {k: task[k] for k in ("key", "cluster", "side")}
            _, number, which, stage = task["key"]
            side = task["side"]
            assert stage == "60" and side == int(which == 1) == window["side"]
            assert window["key"][:4] == task["key"]
            assert (number, which) not in points and which in {1, 2}
            base = window["moves"][: 60 + side]
            assert task["moves"] == base
            block = points[number, which] = {}
            for k in labels:
                folder, n = {
                    "c": (early / "both", window["slot"]),
                    "u": (ec / "through", i),
                    "avg": (d / "through", i),
                    "pos": (d / "through", i),
                }[k]
                item, line = paired["load"](
                    folder, n, task, k, ("black", "white")[side], plan["nodes"]
                )
                lines.append(line)
                if len(lines) == 80:
                    paired["verify"](lines, referee)
                    lines.clear()
                original = json.loads((folder / f"{n:04d}-{k}.json").read_bytes())
                half, cut = block[k] = score(original, side == 0)
                assert item["score"] * 2 == half and item["cutoff"] == cut
                path = item.pop("moves")
                assert original["moves"] == path and len(path) == item["turns"] > 0
                if cut:
                    assert len(base) + len(path) == 4096
                moves = base + path[:60]
                _, status, board = state(pieces, api, probe, moves, rules)
                assert status == (item["status"] if len(path) <= 60 else "ongoing")
                if len(path) >= 60:
                    item["position"] = position(pieces, board, side)
                    pair = track(board_api, moves)
                    assert [pair[side], pair[1 - side]] == item["position"]
                else:
                    item["position"] = ["early", "early"]
                row[k] = item
            result.append(row)
    if lines:
        paired["verify"](lines, referee)
    sample = runpy.run_path(str(ec / "summary.py"))["sampler"](rows, result)
    return plan, sample, result, points


def main(d, ec, early, lead, study, previous, trade, tools, usi, analysis, elephant, layout):
    assert __debug__
    plan, sample, data, points = collect(
        d, ec, early, lead, study, previous, trade, tools, usi, analysis, elephant, layout
    )
    zone = runpy.run_path(str(elephant / "summary.py"))["zone"]
    contrast = runpy.run_path(str(ec.parent / "handoff/summary.py"))["contrast"]
    prior = json.loads((ec / "result.json").read_bytes())["rates"]["through"]
    labels = plan["continuation"]["labels"]
    scores, cap, rates, counts, mark = {}, {}, {}, {}, {}
    for label in labels:
        records = [item[label] for item in data]
        values = scores[label] = np.array([r["score"] for r in records])
        limit = cap[label] = np.array([r["cutoff"] for r in records], dtype=int)
        w, l, n = int(sum(values == 1)), int(sum(values == 0)), int(limit.sum())
        rates[label] = {
            "outcomes": [w, l, 343 - w - l - n, n],
            "mean": float(values.mean()),
            "moves": sum(r["turns"] for r in records),
            "zero": sum(len(r["zero"]) for r in records),
        }
        if label in {"u", "c"}:
            assert rates[label] == prior[label]
        counts[label] = []
        for role in (0, 1):
            zones = [zone(r["position"][role]) for r in records]
            counter = Counter(zones)
            counts[label].append(
                [counter[k] for k in ("home", "near", "advanced", "missing", "prince", "early")]
            )
            if role == 0:
                mark[label] = np.array([z == "advanced" for z in zones], dtype=int)
    effects = {}
    placement = {}
    known = {k: np.zeros(343) for k in labels}
    for name, weights in plan["terms"].items():
        terms = dict(zip(labels, weights, strict=True))
        effects[name] = contrast(sample, scores, cap, terms, name in {"avg", "pos"})
        placement[name] = contrast(sample, mark, known, terms, False)
    verify = runpy.run_path(str(ec.parent / "handoff/check.py"))["verify_scores"]
    verify(points, rates)
    assert counts["u"][0] == [210, 125, 7, 1, 0, 0]
    assert counts["c"][0] == [22, 93, 206, 22, 0, 0]
    print(
        json.dumps(
            {
                "rates": rates,
                "ranks": counts,
                "contrasts": effects,
                "advanced": placement,
            },
            allow_nan=False,
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
