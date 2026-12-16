"""Descriptive check after inspecting the four opening choice frequencies."""

from pathlib import Path
import json
from statistics import mean, stdev
from math import sqrt
from collections import Counter
import sys


def compare(rows, index):
    # C and O include the adjustments for pieces other than a pawn and a go-between.
    patterns = Counter()
    lions = Counter()
    differences = []
    for row in rows:
        u, t, o, c = [int(row[k][index][0] == row["push"]) for k in "UTOC"]
        for k in "UTOCG":
            if row[k][index][0].startswith(row["lion"]):
                lions[k] += 1
        patterns[f"{u}{t}{o}{c}"] += 1
        differences.append((c - o) - (t - u))
    n = len(differences)
    center = mean(differences)
    spread = 1.96 * stdev(differences) / sqrt(n)
    result = dict(
        lions=lions, patterns=patterns, points=center, interval=[center - spread, center + spread]
    )
    if all(pattern[0] == pattern[1] for pattern in patterns):
        result["discordance_upper"] = 1 - 0.05 ** (1 / n)
    return result


if __name__ == "__main__":
    data = list(map(json.loads, Path(sys.argv[1]).read_bytes().splitlines()))
    print(json.dumps([compare(data, i) for i in range(2)], indent=2, allow_nan=False))
