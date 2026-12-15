"""Check the extra scan by score band against independent reconstruction of all game turns."""

import json
import sys
from array import array
from collections import Counter
from pathlib import Path

ROLES = ("candidate", "baseline")


def band(score):
    if score["kind"] != "cp":
        assert score["kind"] in ("mate_in", "mated_in")
        return score["kind"]
    v = score["value"]
    if v < -3000:
        return "below_minus_3000"
    if v < -1000:
        return "minus_3000"
    if v <= 0:
        return "minus_1000"
    return "plus_1" if v < 1000 else "plus_1000"


def gather(d, e):
    study = json.loads((d / "study.json").read_bytes())
    earlier = json.loads((d / "extended" / "comparison.json").read_bytes())
    full = json.loads((d / "summary.json").read_bytes())
    near = []
    tables = {k: Counter() for k in ROLES}
    times = {k: array("Q") for k in ROLES}
    seen = []
    for run in study["runs"]:
        directory = Path("data/matches", run, "pairs")
        counts = {k: Counter() for k in ROLES}
        prev = 0
        with (e / (run + ".jsonl")).open() as f:
            for line in f:
                row = json.loads(line)
                if row["pair"] != prev:
                    assert row["pair"] > prev and row["game"] == 1
                    prev = row["pair"]
                    pair = json.loads((directory / f"{prev:020}.json").read_bytes())
                    assert pair["category"] is not None and pair["pair_number"] == prev
                else:
                    assert row["game"] == 2
                g = pair["games"][row["game"] - 1]
                assert (
                    g["termination"] == row["result"] and row["candidate"] == g["candidate_color"]
                )
                n = len(pair["opening"]["moves"])
                events = {t["ply"]: t for t in row["events"]}
                assert len(events) == len(row["events"])
                ix = [0, 0]
                for j, turn in enumerate(g["turns"][:-1]):
                    k = int(g["candidate_color"] != turn["side"])
                    role = ROLES[k]
                    sums = counts[role]
                    ev = turn["evaluation"]
                    if ev is None or ev["bound"] != "exact":
                        sums["skip"] += 1
                        continue
                    assert ev["perspective"] == turn["side"]
                    score = ev["score"]
                    label = band(score)
                    sums["turns:" + label] += 1
                    positive = label in ("mate_in", "plus_1", "plus_1000")
                    sums["positive"] += positive
                    sums["time"] += turn["think_time_ns"]
                    prep, cost = row["durations"][k][ix[k]]
                    times[role].append(cost)
                    sums["prepare"] += prep
                    sums["test"] += cost
                    ix[k] += 1
                    ply = n + j + 1
                    if ply not in events:
                        continue
                    t = events.pop(ply)
                    assert (
                        t["role"] == k
                        and score == t["score"]
                        and t["move"] == turn["response"]["usi"]
                    )
                    assert t["depth"] == ev["depth"] and t["left"] == len(g["turns"]) - j - 1
                    sums["hits:" + label] += 1
                    if positive or label == "minus_1000":
                        assert t["forced"] and t["escape"] is not None
                        sums["escape:" + label] += bool(t["escape"])
                        hit = dict(
                            run=run,
                            pair=prev,
                            game=row["game"],
                            role=role,
                            **{a: b for a, b in t.items() if a not in ("role", "attacked")},
                        )
                        if positive:
                            seen.append(hit)
                        else:
                            near.append(hit)
                    else:
                        assert t["forced"] is None and t["escape"] is None
                assert not events
                for k, role in enumerate(ROLES):
                    assert ix[k] == len(row["durations"][k])
                    counts[role]["two"] += row["two"][k]
                    counts[role]["all_ns"] += row["clocks"][k]
                    counts[role]["games"] += 1
        for role, c in counts.items():
            ref = earlier[run][role]
            assert c["positive"] == ref["turns"] and c["games"] == ref["games"]
            assert c["all_ns"] == ref["all_ns"]
            tables[role].update(c)
    assert seen == full["forced"]
    for role, v in times.items():
        n = len(v)
        s = sorted(v)
        c = tables[role]
        c["turns"] = n
        assert n == sum(b for a, b in c.items() if a.startswith("turns:"))
        c["ratio"] = 100 * c["test"] / c["all_ns"]
        c["quantiles"] = [s[(n * q + 99) // 100 - 1] for q in (50, 90, 99, 100)]
    return dict(all=tables, forced=near)


if __name__ == "__main__":
    print(json.dumps(gather(*map(Path, sys.argv[1:]))))
