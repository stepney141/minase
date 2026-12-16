"""Measure the effect of replacing the opponent after the same 60-ply segment."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def games(d, ec, trade, tools, plan, tasks, cases):
    paired = runpy.run_path(str(trade / "paired.py"))
    ref = tools / "target/release/referee"
    scores, cutoffs, totals, replays = {}, {}, {}, []
    base = json.loads((ec / "result.json").read_bytes())
    for first in plan["arms"]:
        assert len(list((d / first).glob("*.json"))) == 2 * len(tasks)
    for group in plan["order"]:
        first, opponent, last, rival = group
        assert opponent == "c" and rival == "g"
        for new in (True, False):
            label = group if new else group[:3] + "c"
            folder = d / first if new else ec / "fixed"
            key = last if new else group[:3]
            data = []
            for i, task in enumerate(tasks):
                case = cases[first][i]
                side = ("black", "white")[task["side"]]
                item, line = paired["load"](
                    folder, i, case if new else task, key, side, plan["nodes"]
                )
                replays.append(line)
                if len(replays) == 80:
                    paired["verify"](replays, ref)
                    replays.clear()
                seq = json.loads(line)["moves"]
                stop = len(case["moves"])
                assert (
                    stop == 120 + task["side"]
                    and seq[:stop] == case["moves"]
                    and len(seq) > stop
                )
                data.append(
                    (
                        item["score"],
                        item["cutoff"],
                        len(seq) - stop,
                        sum(x > stop for x in item["zero"]),
                    )
                )
            score, cut, length, zero = zip(*data, strict=True)
            scores[label] = np.array(score)
            cutoffs[label] = np.array(cut, dtype=int)
            counts = [
                score.count(1),
                score.count(0),
                score.count(0.5) - sum(cut),
                sum(cut),
            ]
            if not new:
                prior = base["rates"][opponent + last][first]
                assert (
                    counts == prior["outcomes"]
                    and sum(length) + 60 * len(tasks) == prior["moves"]
                )
            totals[label] = {
                "outcomes": counts,
                "mean": sum(score) / len(tasks),
                "moves": sum(length),
                "zero": sum(zero),
            }
    if replays:
        paired["verify"](replays, ref)
    assert len(totals) == 8
    return totals, scores, cutoffs


def contrast(weights, scores, cutoffs, terms, primary):
    diff = sum(v * scores[k] for k, v in terms.items())
    span = sum(abs(v) * cutoffs[k] for k, v in terms.items()) / 2
    resampled = weights @ diff
    result = {
        "effect": float(diff.mean()),
        "interval": np.quantile(resampled, [0.025, 0.975]).tolist(),
        "bounds": [float((diff - span).mean()), float((diff + span).mean())],
        "up_equal_down": [int(sum(diff > 0)), int(sum(diff == 0)), int(sum(diff < 0))],
    }
    if primary:
        result["family"] = np.quantile(resampled, [0.0125, 0.9875]).tolist()
    return result


def contrasts():
    terms = {}
    for first in "gc":
        p = first + "c"
        terms[p + "gg-" + p + "cc"] = {p + "gg": 1, p + "cc": -1}
        terms["rival_" + p] = {
            p + a + b: (0.5 if b == "g" else -0.5) for a in "gc" for b in "gc"
        }
        for last in "gc":
            terms[p + last + "g-" + p + last + "c"] = {
                p + last + "g": 1,
                p + last + "c": -1,
            }
    terms["rival_change"] = {
        **terms["rival_cc"],
        **{k: -v for k, v in terms["rival_gc"].items()},
    }
    for rival in "gc":
        for last in "gc":
            suffix = last + rival
            terms["cc" + suffix + "-gc" + suffix] = {
                "cc" + suffix: 1,
                "gc" + suffix: -1,
            }
        terms["joint_" + rival] = {
            "cc" + "c" + rival: 1,
            "gc" + "c" + rival: -1,
            "cc" + "g" + rival: -1,
            "gc" + "g" + rival: 1,
        }
    terms["joint_change"] = {
        **terms["joint_g"],
        **{k: -v for k, v in terms["joint_c"].items()},
    }
    return terms


def main(d, ec, early, lead, study, previous, trade, tools):
    assert __debug__
    load = runpy.run_path(str(d / "play.py"))["inputs"]
    plan, _, _, rows, cases, tasks = load(d, ec, early, lead, study, previous)
    rates, scores, cutoffs = games(d, ec, trade, tools, plan, tasks, cases)
    weights = runpy.run_path(str(ec / "summary.py"))["sampler"](rows, tasks)
    terms = contrasts()
    assert set(plan["primary"]) <= terms.keys()
    table = {
        k: contrast(weights, scores, cutoffs, v, k in plan["primary"])
        for k, v in terms.items()
    }
    print(json.dumps({"rates": rates, "contrasts": table}, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
