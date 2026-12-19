"""At the recorded stopping pair, vary only the result of each capped game."""

import json
import math
import runpy
import sys
from itertools import product


def allocations(n):
    for losses in range(n + 1):
        for draws in range(n + 1 - losses):
            yield losses, draws, n - losses - draws


def compare(record, likelihood):
    observed = record["histogram"]
    capped = record["discarded"]
    pairs, omitted, pending_through, accepted_from = {
        "direct-screlu-mean-horse-vs-corrected-gate-ltc": (1691, 26, 6, 7),
        "direct-screlu-time-allocation-ltc": (306, 4, 1, 2.5),
    }[record["run"]]
    assert len(capped) == omitted and record["pairs"] == sum(observed) + omitted == pairs
    assert math.isclose(record["llr"], likelihood(observed), abs_tol=1e-9)
    counts = [0, 0, 0]
    for scores in capped.values():
        assert len(scores) == 2 and scores.count(None) == 1
        other = next(s for s in scores if s is not None)
        assert other in (0, 1, 2)
        counts[other] += 1

    # Each pair has a known half-point score k and a replacement of 0, 1 or 2.
    ranges = []
    for half_points in range(2 * len(capped) + 1):
        ranges.append(dict(points=half_points / 2, cases=0, assignments=0, accepted=0, low=math.inf, high=-math.inf))
    for groups in product(*(allocations(n) for n in counts)):
        bins = observed.copy()
        points = 0
        multiplicity = 1
        for k, group in enumerate(groups):
            # Scores are interchangeable within a group for likelihood, but not for counting games.
            losses, draws, wins = group
            multiplicity *= math.comb(counts[k], losses) * math.comb(draws + wins, draws)
            for value, n in enumerate(group):
                bins[k + value] += n
                points += value * n
        row = ranges[points]
        value = likelihood(bins)
        row["cases"] += 1
        row["assignments"] += multiplicity
        if value >= math.log(19):
            row["accepted"] += multiplicity
        row["low"] = min(row["low"], value)
        row["high"] = max(row["high"], value)

    assert sum(r['assignments'] for r in ranges) == 3 ** omitted
    for r in ranges:
        assert r["assignments"] > 0 and r["low"] > -math.log(19)
        assert (r["accepted"] == 0) == (r["points"] <= pending_through), r
        assert (r["accepted"] == r["assignments"]) == (r["points"] >= accepted_from), r
    draws = observed.copy()
    for k, n in enumerate(counts):
        draws[k + 1] += n
    return dict(other=counts, threshold=math.log(19), all_draws=likelihood(draws), ranges=ranges)


if __name__ == "__main__":
    assert __debug__
    module, = sys.argv[1:]
    data = compare(json.load(sys.stdin), runpy.run_path(module)["likelihood"])
    print(json.dumps(data, allow_nan=False))
