"""Match time-controlled and node-limited games by both opening and colors."""
from collections import Counter
import json
from math import log10, sqrt
from pathlib import Path
from statistics import mean, stdev
import sys

ROLES = ("candidate", "baseline")


def load(path):
    return json.loads(path.read_text())


def check_limits(first, second):
    timed, fixed = [load(folder / "manifest.json") for folder in (first, second)]
    for role in ROLES:
        if timed[role].pop("limit") != dict(kind="time", base_ms=10000, increment_ms=100,
                                            byoyomi_ms=0):
            raise ValueError("clock")
        if fixed[role].pop("limit") != dict(kind="fixed", depth=None, nodes=20000):
            raise ValueError("node limit")
    if (timed != fixed or timed["ponder"] or timed["rules_source"] != "lishogi"
            or timed["mode"] != {"kind": "elo"}):
        raise ValueError("unmatched conditions")


def score(pair):
    points = 0
    for game in pair["games"]:
        end = game["termination"]
        if end["kind"] == "adjudicated_win":
            points += 2 * int(end["winner"] == game["candidate_color"])
        elif end["kind"] == "adjudicated_draw":
            points += 1
        else:
            raise ValueError(end)
    if points != pair["category"]:
        raise ValueError(pair["pair_number"])
    return points / 4


def main(timed, fixed):
    check_limits(timed, fixed)
    valid, excluded, fixed_scores = [], [], []
    stops = {role: Counter() for role in ROLES}
    cpu = Counter()
    for i in range(1, 201):
        a, b = [load(d / "pairs" / f"{i:020}.json") for d in (timed, fixed)]
        if (a["pair_number"] != i or b["pair_number"] != i or a["opening"] != b["opening"]
                or a["pair_seed"] != b["pair_seed"]):
            raise ValueError(i)
        for x, y, color in zip(a["games"], b["games"], ("black", "white"), strict=True):
            if x["candidate_color"] != color or y["candidate_color"] != color:
                raise ValueError((i, color))
            for role in ROLES:
                if x[role + "_seed"] != y[role + "_seed"]:
                    raise ValueError((i, role))
                cpu[role] += y[role + "_cpu_time_ns"]
            for turn in y["turns"]:
                role = "candidate" if turn["side"] == color else "baseline"
                stops[role][turn["stop_reason"]] += 1
        if b["category"] is not None:
            fixed_scores.append(score(b))
        if a["category"] is None or b["category"] is None:
            excluded.append((i, a["category"], b["category"]))
        else:
            valid.append((score(a), score(b)))
    n = len(fixed_scores)
    p = mean(fixed_scores)
    width = 1.96 * sqrt(sum((x - p)**2 for x in fixed_scores)) / n
    print("fixed valid", n, [fixed_scores.count(j / 4) for j in range(5)], p)
    print("fixed Elo, bounds", *(400 * log10(x / (1 - x)) for x in (p, p - width, p + width)))
    print("all pairs: total CPU ms / turn, stop reasons")
    for role in ROLES:
        print(role, cpu[role] / 1e6 / stops[role].total(), stops[role])
    print("excluded: (pair, timed, fixed)", excluded)
    print("common pairs", len(valid))
    delta = [b - a for a, b in valid]
    se = stdev(delta) / sqrt(len(delta))
    print("timed, fixed", *(mean(a) for a in zip(*valid, strict=True)))
    print("fixed minus timed", mean(delta), "SE", se, "95% interval",
          mean(delta) - 1.96 * se, mean(delta) + 1.96 * se)
    print("changes", sorted(Counter(delta).items()))


if __name__ == "__main__":
    _, clock, nodes = sys.argv
    main(Path(clock), Path(nodes))
