"""Average marginal changes over all orders in which groups can be replaced."""
from itertools import permutations
import json
from pathlib import Path
from statistics import mean
import sys


def pairs(rows):
    for j in range(0, len(rows), 2):
        a, b = rows[j:j+2]
        assert all(a[k] == b[k] for k in ("index", "run", "pair", "game", "turn"))
        assert a["index"] == j//2
        assert all(len(t["rows"]) == 16 and len(t["deep"]) == 2 for t in (a, b))
        yield a, b


def move(row):
    return row[4].split()[0]


def changes(values):
    by_group = [[] for _ in range(4)]
    for order in permutations(range(4)):
        before = 0
        for g in order:
            after = before | (1 << g)
            by_group[g].append(values[after] - values[before])
            before = after
    out = [{"mean": mean(a), "range": [min(a), max(a)]} for a in by_group]
    assert abs(sum(x["mean"] for x in out) - values[15] + values[0]) < 1e-9
    return out


def measure(rows):
    n = len(rows)
    depth = [mean(t["rows"][m][0] for t in rows) for m in range(16)]
    agree = [[sum(move(t["rows"][m]) == move(t["deep"][j]) for t in rows)
              for j in (0,1)] for m in range(16)]
    agreement = [mean(a) for a in agree]
    observed = [sum(move(t["rows"][0]) != move(t["rows"][m]) for t in rows)
                for m in range(16)]
    ordered = [sum(move(t["rows"][m]) != move(t["rows"][m | (1 << j)])
                   for t in rows for m in range(16) if not m & (1 << j))
               for j in range(4)]
    same = [t for t in rows if move(t["deep"][0]) == move(t["deep"][1])]
    return dict(n=n, depth=depth, differences=observed, changed_out_of_8n=ordered,
                depth_changes=changes(depth), agreement=agree, match_changes=changes(agreement),
                deep_depth=[mean(t["deep"][j][0] for t in rows) for j in (0,1)],
                deep_same=len(same),
                same_hits=[sum(move(t["rows"][m]) == move(t["deep"][0]) for t in same)
                           for m in (0,15)])


if __name__ == "__main__":
    rows = [json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()]
    assert len(rows) == 128
    two = list(pairs(rows))
    results = {}
    for j in (0, 1):
        sample = [t[j] for t in two]
        key, = {x["net"] for x in sample}
        assert key not in results
        assert len({(x["run"], x["pair"], x["game"], x["turn"]) for x in sample}) == 64
        results[key] = measure(sample)
        results[key]["by_turn"] = {i: measure([t for t in sample if t["turn"] == i])
                                   for i in (35,101)}
    print(json.dumps(results, indent=2, allow_nan=False))
