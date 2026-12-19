"""Summarize verified checkmate lines and exact lengths for matched searches."""
from collections import Counter
import json
from pathlib import Path
import sys


def read(path):
    rows = [json.loads(line) for line in path.read_bytes().splitlines()]
    by_key = {tuple(r["key"]): r for r in rows}
    assert len(by_key) == len(rows) > 0
    return by_key


def exact(row):
    result = row["shortest"]
    if result["status"] != "mate":
        return None
    fields = dict(s.split("=") for s in result["shortest"].split()[3:])
    return int(fields["plies"]) if fields["status"] == "exact" else None


def summarize(cases):
    stats = Counter()
    lengths = []
    for k, rows in cases:
        plies = {v for v in map(exact, rows) if v is not None}
        assert len(plies) <= 1
        r = rows[0]
        a = r["any"]
        stats["turns"] += 1
        stats[a["status"]] += 1
        stats["own_exact"] += exact(r) is not None
        if a["status"] == "mate":
            n = len(a["line"])
            lengths.append(n)
            stats["three"] += n == 3
            stats["played"] += a["line"][0] == r["actual"]
            if plies:
                best, = plies
                stats["known"] += 1
                stats["shorter"] += n < best
                stats["same"] += n == best
                stats["longer"] += n > best
    return dict(stats=stats, minimum=min(lengths), maximum=max(lengths))


def compare(inputs):
    tables = list(map(read, inputs))
    first, release, fixed = tables
    assert first.keys() == release.keys() == fixed.keys()
    paired = Counter()
    for k, a in release.items():
        b = fixed[k]
        for name in ("actor", "actual", "rules", "mib", "visits"):
            assert a[name] == b[name] == first[k][name]
        x, y = a["any"], b["any"]
        paired["same_status"] += x["status"] == y["status"]
        paired["same_visits"] += x["visits"] == y["visits"]
        if x["status"] == y["status"] == "mate":
            paired["both"] += 1
            paired["same_first"] += x["line"][0] == y["line"][0]
            paired["same_line"] += x["line"] == y["line"]
    for i in range(3):
        order = tables[i:] + tables[:i]
        print(json.dumps(summarize((k, [table[k] for table in order]) for k in first)))
    print(json.dumps(paired))


if __name__ == "__main__":
    compare(list(map(Path, sys.argv[1:])))
