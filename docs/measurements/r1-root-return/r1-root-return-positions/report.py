"""Verify each continuation and resample by original opening, keeping both node limits together."""

import json
import random
import runpy
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROBE = runpy.run_path(str(HERE / "probe.py"))


def category(info):
    if info is None:
        return "no-depth-one"
    if info["unit"] == "mate":
        return "mated" if info["score"].startswith("-") else "mate"
    assert info["unit"] == "cp"
    score = info["score"]
    if 29_487 <= abs(score) <= 29_743:
        return "repetition-win" if score > 0 else "repetition-loss"
    assert abs(score) < 29_487
    return "negative" if score < 0 else "nonnegative"


def outcome(status, first):
    if status == "ongoing":
        return None
    kind, *tail = status.split()
    if kind == "draw":
        return 0.5
    assert kind == "win" and tail[0] in ("black", "white")
    return int(tail[0] == first)


def gap(a, b):
    return [
        (0 if b is None else b) - (1 if a is None else a),
        (1 if b is None else b) - (0 if a is None else a),
    ]


def interval(samples):
    # Each observation is one position. Resample all observations of an opening as one block.
    groups = defaultdict(list)
    for pair, low, high in samples:
        groups[pair].append((low, high))
    assert len(groups) == 75 and len(samples) == 104
    totals = [
        (len(groups[n]), sum(x for x, _ in groups[n]), sum(y for _, y in groups[n]))
        for n in sorted(groups)
    ]
    rng = random.Random(1)
    values = [[], []]
    for _ in range(10000):
        selected = rng.choices(totals, k=len(totals))
        size = sum(t[0] for t in selected)
        for j in range(2):
            values[j].append(sum(t[j + 1] for t in selected) / size)
    result = []
    for j in range(2):
        ordered = sorted(values[j])
        result.append(
            {
                "mean": sum(v[j + 1] for v in samples) / len(samples),
                "interval": [ordered[249], ordered[9750]],
            }
        )
    return result


def report(folder):
    evidence = json.loads((folder / "roots.json").read_bytes())
    rows = evidence["rows"]
    changes = Counter()
    roots = defaultdict(Counter)
    next_turn = defaultdict(Counter)
    outcomes = defaultdict(Counter)
    reasons = defaultdict(Counter)
    by_follower = defaultdict(list)
    verify = []
    for i, row in enumerate(rows, 1):
        assert row["id"] == i
        n = row["pair"]
        prefix = row["prefix"]
        first = ("black", "white")[len(prefix) % 2]
        lines = row["lines"]
        choices = list(dict.fromkeys(line["move"] for line in lines))
        different = len(choices) == 2
        changes["changed" if different else "same"] += 1
        changes["occurrence-" + str(row["count"])] += 1
        changes["period-" + str(row["period"])] += 1
        assert lines[0]["unit"] == "cp" and lines[0]["score"] == 29742
        assert row["count"] in (2, 3) and not (
            lines[1]["unit"] == "cp" and lines[1]["score"] == 29742
        )
        data = json.loads((folder / "played" / f"{i:03}.json").read_bytes())
        for move, games in zip(choices, data, strict=True):
            assert len(games) == 2
            for game in games:
                assert game["moves"][0] == move
                assert ("next" in game) == (len(game["moves"]) >= 3)
                if "next" in game and game["next"] is not None:
                    assert game["moves"][2] == game["next"]["move"]
                verify.append(
                    json.dumps(
                        {
                            "moves": prefix + game["moves"],
                            "status": game["status"],
                            "rules": PROBE["RULES"],
                        },
                        separators=(",", ":"),
                    )
                )
        for j, label in enumerate(("base", "test")):
            roots[label][category(lines[j])] += 1
        both = []
        for k, follower in enumerate(("base", "test")):
            points = []
            for j, label in enumerate(("base", "test")):
                key = label + "-" + follower
                game = data[choices.index(lines[j]["move"])][k]
                reason = game["status"]
                mark = outcome(reason, first)
                result = {None: "censored", 0: "loss", 0.5: "draw", 1: "win"}[mark]
                outcomes[key][result] += 1
                reasons[key][result + " " + reason.split()[-1]] += 1
                points.append(mark)
                next_turn[key][category(game["next"]) if "next" in game else "no-turn"] += 1
            bounds = gap(*points) if different else [0, 0]
            by_follower[follower].append((n, *bounds))
            both.append(bounds)
        low, high = [(a + b) / 2 for a, b in zip(*both, strict=True)]
        by_follower["both"].append((n, low, high))
        changes[
            "improved"
            if low > 0
            else "worse"
            if high < 0
            else "equal"
            if low == high
            else "unclear"
        ] += 1
    assert len(verify) == 2 * (104 + changes["changed"])
    checked = subprocess.run(
        [folder / "judge/target/release/referee"],
        text=True,
        input="\n".join(verify) + "\n",
        check=True,
        capture_output=True,
    )
    games, plies = map(int, checked.stdout.split())
    assert games == len(verify)
    lion = [m["full"]["move"] for m in evidence["example"][1]]
    differences = {key: interval(rows) for key, rows in by_follower.items()}
    return {
        "changes": changes,
        "roots": roots,
        "next": next_turn,
        "outcomes": outcomes,
        "reasons": reasons,
        "games": games,
        "plies": plies,
        "differences": differences,
        "lion": lion,
        "advance": lion == ["9j5f"] * 3 and differences["both"][0]["interval"][0] > 0,
    }


if __name__ == "__main__":
    print(json.dumps(report(Path(sys.argv[1])), sort_keys=True, indent=2))
