"""Compare switch times on common openings, keeping unchanged continuations paired."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np

switch = runpy.run_path(str(Path(__file__).with_name("switch.py")))
TIMES = ["start", "60", "120", "limit"]


def read_all(d, lead, trade, tools, rows, jobs, hits, nodes):
    stats = runpy.run_path(str(trade / "paired.py"))
    referee = tools / "target/release/referee"
    files = {**jobs, **hits}
    required = {
        (ref, w)
        for row in rows
        for t in TIMES
        for w in "gc"
        if (ref := branch(row, t, w)) is not None
    }
    for name, tasks in jobs.items():
        n = len(tasks) * (2 if name == "both" else 1)
        assert sum(ref[0] == name for ref, _ in required) == n
        assert len(list((d / name).glob("*.json"))) == n
    assert len(required) == 1664 + 2 * 280 + 90
    sample = {}
    lines = []
    for (name, i), weight in sorted(required):
        case = files[name][i]
        folder = (lead if name in hits else d) / name
        side = int(case["key"][2] == 1)
        assert case["side"] == (1 - side if name == "c15" else side)
        point, record = stats["load"](
            folder, i, case, weight, ("black", "white")[side], nodes
        )
        assert point.pop("moves")
        sample[(name, i), weight] = point
        lines.append(record)
        if len(lines) == 100:
            stats["verify"](lines, referee)
            lines.clear()
    if lines:
        stats["verify"](lines, referee)
    return sample


def branch(row, t, w):
    if t == "start" and w == "c":
        # No empirical outcome for either seat. Identical deterministic programs
        # have one point across the two opposite seats on each opening.
        return None
    ref = row[t]
    if w == "g" and ref and ref[0] == "c15":
        return row["response"]
    return ref


def estimate(draws, diff, margin):
    assert diff.shape == margin.shape == (400,)
    assert np.isfinite(diff).all() and np.all(margin >= 0)
    paired = diff.reshape(200, 2).mean(axis=1)
    sample = draws @ paired / 200
    return {
        "mean": float(paired.mean()),
        "interval": np.quantile(sample, [0.025, 0.975]).tolist(),
        "bounds": [float((diff + s * margin).mean()) for s in (-1, 1)],
    }


def evaluate(games, endings):
    draws = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    actual = np.array([row["score"] for row in games])
    assert actual.mean() == 0.39125
    outcome = {}
    scores, cutoffs = {}, {}
    for t in TIMES:
        step = {}
        for w in "cg":
            results = []
            for row in games:
                ref = branch(row, t, w)
                if ref is None:
                    symbolic = t == "start" and w == "c"
                    assert symbolic or row["limit"] is None
                    results.append(
                        {"score": 0.5 if symbolic else row["score"], "cutoff": False}
                    )
                else:
                    results.append(endings[ref, w])
            v = scores[t, w] = np.array([p["score"] for p in results])
            c = cutoffs[t, w] = (
                np.array([p["cutoff"] for p in results], dtype=float) / 2
            )
            step[w] = {
                "score": float(v.mean()),
                "against_actual": estimate(draws, v - actual, c),
            }
            if not (t == "start" and w == "c"):
                counts = Counter(
                    "cut"
                    if p["cutoff"]
                    else {0: "loss", 0.5: "draw", 1: "win"}[p["score"]]
                    for p in results
                )
                step[w]["outcomes"] = [
                    counts[k] for k in ("win", "loss", "draw", "cut")
                ]
        step["diff"] = estimate(
            draws, scores[t, "c"] - scores[t, "g"], cutoffs[t, "c"] + cutoffs[t, "g"]
        )
        step["stopped"] = dict(Counter(x[t][0] if x[t] else "terminal" for x in games))
        outcome[t] = step
    changes = {}
    for earlier, later in [
        ("start", "120"),
        ("120", "limit"),
        ("60", "limit"),
        ("start", "60"),
    ]:
        z, m = {}, {}
        for w in "cg":
            z[w] = scores[earlier, w] - scores[later, w]
            active = np.array([row[earlier] != row[later] for row in games])
            assert np.all(z[w][~active] == 0)
            m[w] = (cutoffs[earlier, w] + cutoffs[later, w]) * active
        changes[earlier + "-" + later] = {
            "c": estimate(draws, z["c"], m["c"]),
            "g": estimate(draws, z["g"], m["g"]),
            "diff": estimate(draws, z["c"] - z["g"], m["c"] + m["g"]),
        }
    # C versus C at the opening is a symmetry argument, not an observed match.
    for key in ("diff", "c"):
        for what in ("start-60", "start-120"):
            del changes[what][key]["bounds"]
    del outcome["start"]["c"]["against_actual"]["bounds"]
    del outcome["start"]["diff"]["bounds"]
    return {"outcomes": outcome, "changes": changes}


def main(d, lead, study, previous, trade, tools):
    assert __debug__
    _, _, rows, jobs, hits, nodes = switch["inputs"](d, lead, study, previous)
    plays = read_all(d, lead, trade, tools, rows, jobs, hits, nodes)
    result = evaluate(rows, plays)
    added = [v for ((k, _), _), v in plays.items() if k in jobs]
    result["details"] = {
        "fresh": len(added),
        "reused": len(plays) - len(added),
        "plies": sum(v["turns"] for v in added),
        "unfinished": sum(len(v["zero"]) for v in added),
        "status": dict(Counter(v["status"] for v in added)),
    }
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
