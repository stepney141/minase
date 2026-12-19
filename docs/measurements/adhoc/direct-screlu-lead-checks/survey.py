"""Compare the timing and choice of checks, retaining every history in each arm."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(path):
    return json.loads(path.read_bytes())


def events(game, turns, side, horizon):
    rows = turns[side:horizon:2]
    available = [row for row in rows if row[1]]
    choice = any(row[2] for row in rows)
    first = bool(available) and available[0][2]
    ready = bool(available)
    ended = game["turns"] <= horizon
    won = ended and game["score"] == 1 - side
    lost = ended and game["score"] == side
    assert not first or choice
    assert not choice or ready
    return {
        "available": ready,
        "first": first,
        "later": choice and not first,
        "chose": choice,
        "none": ready and not choice,
        "never": not ready,
        "any_check": any(r[3] for r in rows),
        "rejected": any(r[3] and not r[2] for r in rows),
        "won": won,
        "lost": lost,
        "pending": not ended,
        "draw": ended and not (won or lost),
        "won_or_chose": won or choice,
        "won_or_available": won or ready,
    }


def describe(sample, groups, intervals):
    cols = {
        k: np.array([[int(r[a][k]) for r in sample] for a in sample[0]]) for k in sample[0]["both"]
    }
    counts = {k: v.sum(axis=1).tolist() for k, v in cols.items()}
    return dict(
        n=len(sample),
        groups=len(groups),
        counts=counts,
        difference=intervals(groups, {k: v[0] - v[1] for k, v in cols.items()}),
    )


def matched(arms, i):
    rows = [arms[k]["turns"] for k in ("both", "release")]
    for j, (a, b) in enumerate(zip(*rows)):
        if a[0] == b[0]:
            assert a == b
            continue
        assert j % 2 == 0 and a[1] == b[1]
        return dict(index=i, ply=j + 1, prefix=[v[0] for v in rows[0][:j]], both=a, release=b)
    assert rows[0] == rows[1]
    return None


def at_turn(row):
    if row is None:
        return dict(available=False, check=False, capture=False, promotion=False, any_check=False)
    return dict(
        available=row[1], check=row[2], capture=row[4] > 0, promotion=row[5], any_check=row[3]
    )


def analyze(out, folder, budget):
    src = Path(__file__).parent
    horizons = read(src / "design.json")["horizon"]
    intervals = runpy.run_path(str(folder / "contrasts.py"))["intervals"]
    keys = runpy.run_path(str(folder / "play.py"))["labels"](
        read(folder / "design.json"), 1, budget
    )
    order = ["both", "release"] + [key for key in keys if key not in {"both", "release"}]
    items = read(folder / f"items-1-{budget}.json")
    data = {k: list(map(json.loads, (out / f"{budget}-{k}.jsonl").open())) for k in order}
    assert {len(items)} == {len(v) for v in data.values()} == {391}
    samples = []
    changes = []
    for i, entry in enumerate(items):
        arms = {k: data[k][i] for k in order}
        for k, arm in arms.items():
            assert arm["key"] == [entry["key"], budget, k]
            game = read(folder / f"1-{budget}" / f"{i:04}-{k}.json")
            assert game["key"] == entry["key"] and game["status"] == entry[k]["status"]
            assert [r[0] for r in arm["turns"]] == game["moves"][:100]
            assert len(arm["turns"]) == min(100, entry[k]["turns"])
            assert all(not r[2] or r[1] and r[3] for r in arm["turns"])
        assert len({arm["turns"][0][1] for arm in arms.values()}) == 1
        change = matched(arms, i)
        samples.append((entry, arms, change))
        if change is not None:
            changes.append(change)
    results = dict(order=order)
    for label in ("all", "L0,P0,R1,E0", "L1,L2,P0,P3,R1,E1,E3"):
        current = [t for t in samples if label == "all" or t[0]["rules"] == label]
        groups = {}
        for j, (entry, _, _) in enumerate(current):
            groups.setdefault(tuple(entry["cluster"]), []).append(j)

        def stats(records):
            return describe(records, groups, intervals)

        views = {}
        for side in (0, 1):
            for h in horizons:
                views[f"{side}_{h}"] = stats(
                    [
                        {k: events(r[k], a[k]["turns"], side, h) for k in order}
                        for r, a, c in current
                    ]
                )
        for kind in ("initial", "different"):
            selected = []
            for _, arms, change in current:
                selected.append(
                    {
                        k: at_turn(
                            arms[k]["turns"][0]
                            if kind == "initial"
                            else (None if change is None else change[k])
                        )
                        for k in ("both", "release")
                    }
                )
            views[kind] = stats(selected)
            views[kind]["only"] = [
                sum(t[k]["check"] and not t[other]["check"] for t in selected)
                for k, other in (("both", "release"), ("release", "both"))
            ]
        views["diverged"] = sum(c is not None for _, _, c in current)
        results[label] = views
    discord = [d for d in changes if d["both"][2] != d["release"][2]]
    assert len(discord) == sum(results["all"]["different"]["only"])
    assert all(t["both"][1] and t["release"][1] for t in discord)
    with (out / f"moves-{budget}.json").open("w") as f:
        json.dump(discord, f)
    return results


if __name__ == "__main__":
    print(
        json.dumps(analyze(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3])), allow_nan=False)
    )
