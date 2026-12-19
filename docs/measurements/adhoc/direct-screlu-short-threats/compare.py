"""Compare three-ply probes on positive moves, retaining per-run and per-side costs."""

import json
import sys
from array import array
from collections import Counter
from pathlib import Path

ROLES = ("candidate", "baseline")


def latency(values):
    times = sorted(values)
    n = len(times)
    assert n
    return {k: times[(n * k + 99) // 100 - 1] for k in [50, 90, 99, 100]}


def collect(rows, k):
    prep = array("Q")
    test = array("Q")
    totals = Counter()
    observed = []
    misses = []
    for run, ref, row in rows:
        winner = row["result"]["winner"] if row["result"]["kind"] == "adjudicated_win" else None
        lost = winner and ((row["candidate"] == winner) == bool(k))
        events = [t for t in row["events"] if t["role"] == k]
        times = row["durations"][k]
        prep.extend(a for a, b in times)
        test.extend(b for a, b in times)
        outcome = "draw" if not winner else "loss" if lost else "win"
        key = dict(run=run, pair=row["pair"], game=row["game"], role=ROLES[k])
        for t in events:
            observed.append(
                dict(outcome=outcome, **key, **{name: v for name, v in t.items() if name != "role"})
            )
        assert len(times) >= len(events) + row["two"][k]
        totals.update(
            games=1,
            turns=len(times),
            two=row["two"][k],
            threats=len(events),
            games_threat=bool(events),
            escapable=sum(bool(t["escape"]) for t in events),
            games_escapable=any(t["escape"] for t in events),
            all_ns=row["clocks"][k],
            positive_ns=row["eligible"][k],
            attacked=sum(t["attacked"] for t in events),
        )
        if lost:
            rest = {t["ply"]: t for t in ref["events"] if t["forced"]}
            assert len(times) == sum(bool(t["left"]) for t in ref["events"])
            totals.update(
                losses=1,
                defeats_with_threat=bool(events),
                losing_checks=len(times),
                full_hits=len(rest),
            )
            for t in events:
                base = rest.pop(t["ply"])
                assert all(t[name] == base[name] for name in ("score", "forced", "escape", "move"))
            misses.extend(dict(**key, **t) for t in rest.values())
    assert totals["turns"] == len(test) == len(prep)
    assert totals["positive_ns"] <= totals["all_ns"] and totals["positive_ns"] > 0
    s = sum(test)
    p = sum(prep)
    return {
        **totals,
        "test_ns": s,
        "prepare_ns": p,
        "test_percent": 100 * s / totals["all_ns"],
        "test_percent_eligible": 100 * s / totals["positive_ns"],
        "combined_percent": 100 * (s + p) / totals["all_ns"],
        "test_percentiles_ns": latency(test),
        "prepare_percentiles_ns": latency(prep),
        "outcomes": dict(Counter(t["outcome"] for t in observed)),
        "events": observed,
        "misses": misses,
    }


def gather(d, e):
    runs = json.loads((d / "study.json").read_bytes())["runs"]
    result = {}
    for group in [*runs, "stc", "ltc", "all"]:
        chosen = [run for run in runs if group in (run, "all") or run.endswith("-" + group)]
        assert chosen
        result[group] = {}
        for k, role in enumerate(ROLES):

            def pairs():
                for run in chosen:
                    a = run + ".jsonl"
                    with (d / a).open() as f, (e / a).open() as g:
                        for first, second in zip(f, g, strict=True):
                            ref = json.loads(first)
                            row = json.loads(second)
                            assert all(
                                ref[name] == row[name]
                                for name in ("pair", "game", "candidate", "result")
                            )
                            yield run, ref, row

            result[group][role] = collect(pairs(), k)
    return result


if __name__ == "__main__":
    print(json.dumps(gather(*map(Path, sys.argv[1:]))))
