"""Sensitivity of a GSPRT prefix to the outcomes assigned at the ply ceiling."""

import json
import math
import runpy
import sys
from pathlib import Path


def decision(llr):
    if llr >= math.log(19):
        return "H1"
    if llr <= -math.log(19):
        return "H0"
    return "pending"


def check(audit, run):
    record = audit["audit"](run)
    n = record["pairs"]
    root = Path("data/matches", run, "pairs")
    bins = [[0] * 5 for _ in range(2)]
    first = [None, None]
    for i in range(1, n + 1):
        item = json.loads((root / f"{i:020}.json").read_bytes())
        category = item["category"]
        for j in range(2):
            if i in record["discarded"]:
                cell = sum(2 * j if s is None else s for s in record["discarded"][i])
            else:
                cell = category
            bins[j][cell] += 1
            if first[j] is None:
                stop = decision(audit["likelihood"](bins[j]))
                if stop != "pending":
                    first[j] = [i, stop]
    extremes = []
    for b, crossing, rate in zip(bins, first, record["rate_bounds"], strict=True):
        assert sum(b) == n
        assert sum(i * count for i, count in enumerate(b)) / (4 * n) == rate
        value = audit["likelihood"](b)
        extremes.append(dict(bins=b, rate=rate, llr=value, last=decision(value), first=crossing))
        if not record["discarded"]:
            assert b == record["histogram"] and value == record["llr"]
    return dict(observed=record, extremes=extremes)


if __name__ == "__main__":
    module, *runs = sys.argv[1:]
    api = runpy.run_path(module)
    for name in runs:
        print(json.dumps(check(api, name), allow_nan=False))
