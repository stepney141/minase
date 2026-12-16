"""Describe changes across the first 60 plies of each continuation."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np

metric = runpy.run_path(str(Path(__file__).with_name("summary.py")))


def snapshot(legacy, board, black):
    pieces = legacy["pieces"](board)
    normal = [own for _, _, k, own, p in pieces if not legacy["is_royal"](k, p)]
    return np.array([
        legacy["material"](board) * (1 if black else -1),
        normal.count(black), normal.count(not black),
        legacy["near_enemy_royal"](board, black),
        legacy["near_enemy_royal"](board, not black),
    ])


def observe(d, early, legacy, moves, api, engine, cfg, rows, tasks, design):
    window = runpy.run_path(str(early / "window.py"))
    boundary = runpy.run_path(str(early / "boundary.py"))
    selected = json.loads((early / "window.json").read_bytes())
    (rules,) = {r["rules"] for r in tasks}
    cases = []
    with engine(api, cfg["g"], rules) as player:
        for i, case in enumerate(tasks):
            side = case["side"]
            black = side == 0
            prefix = case["moves"]
            row = rows[case["row"]]
            _, status, start = window["state"](legacy, api, player, prefix, rules)
            assert status == "ongoing"
            base = snapshot(legacy, start, black)
            data = {"cluster": case["cluster"], "index": i}
            for group in ("cg", "gg"):
                for first in design["fixed"][group]:
                    label = first + group
                    branch = json.loads((d / "fixed" / f"{i:04d}-{label}.json").read_bytes())
                    assert branch["label"] == label and branch["key"] == case["key"]
                    path = branch["moves"][:60]
                    trace = prefix + path
                    assert len(trace) == branch["stop"]
                    _, status, board = window["state"](legacy, api, player, trace, rules)
                    ended = status != "ongoing"
                    if ended:
                        assert status == branch["status"] and len(branch["moves"]) == len(path)
                    else:
                        assert len(path) == 60 and len(branch["moves"]) > len(path)
                    stop, why, states = boundary["edge"](moves, legacy["value"], row, trace, ended)
                    if first in selected and group == "cg":
                        previous = selected[first][i]
                        assert previous["moves"] == trace[:stop] and previous["reason"] == why
                    delta = snapshot(legacy, board, black) - base
                    sign = 1 - 2 * side
                    assert delta[0] == sign * (states[-1][0] - states[len(prefix)-1][0])
                    assert stop > len(prefix)
                    data[label] = {
                        "first_lead": why,
                        "at_end": sign * (states[-1][0] - states[case["opening"] - 1][0]),
                        "finished": ended, "change": delta.tolist(),
                        "last_capture": states[-1][1],
                    }
            cases.append(data)
    return cases


def describe(rows, cases, design):
    weights = metric["sampler"](rows, cases)
    report = {}
    for group in ("cg", "gg"):
        level = {}
        changes = {}
        for first in design["fixed"][group]:
            records = [case[first + group] for case in cases]
            complete = [r for r in records if not r["finished"]]
            gained = [r for r in complete if r["first_lead"] == "own"]
            level[first] = {
                "complete": len(complete),
                "last_capture": sum(r["last_capture"] for r in complete),
                "means": np.mean([r["change"] for r in complete], axis=0).tolist(),
                "gained": len(gained),
                "sustained": sum(r["at_end"] >= 1500 for r in gained),
            }
        for a, b in [
            ("c", "g"), ("c", "u"), ("u", "j"), ("j", "g"),
            ("two", "u"), ("other", "u"), ("c", "two"), ("c", "other"),
        ]:
            if a not in level or b not in level:
                continue
            pairs = [(case[a + group], case[b + group]) for case in cases]
            ok = np.array([not (x["finished"] or y["finished"]) for x, y in pairs])
            delta = np.array([x["change"] for x, _ in pairs]) - np.array(
                [y["change"] for _, y in pairs]
            )
            mass = weights[:, ok].sum(axis=1)
            assert mass.min() > 0
            means = weights[:, ok] @ delta[ok] / mass[:, None]
            changes[a + "-" + b] = {
                "n": int(sum(ok)),
                "mean": delta[ok].mean(axis=0).tolist(),
                "interval": np.quantile(means, [0.025, 0.975], axis=0).tolist(),
            }
        report[group] = {"level": level, "changes": changes}
    return report


def main(d, early, lead, study, previous, trade, tools, usi, layout, legacy):
    assert __debug__
    design, _, cfg, rows, tasks = metric["game"]["inputs"](d, early, lead, study, previous)
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    cases = observe(
        d, early, runpy.run_path(str(legacy)), runpy.run_path(str(layout)),
        runpy.run_path(str(usi)), engine, cfg, rows, tasks, design,
    )
    print(json.dumps(describe(rows, cases, design), allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
