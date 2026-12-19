"""Check repeatability when an identical history and first move occur in both samples."""

import json
import sys
from collections import Counter
from pathlib import Path


def repeat(path, budget):
    samples = {}
    for nodes in (20000, 80000):
        pairs = {}
        for row in json.loads((path / f"moves-{nodes}.json").read_bytes()):
            i = row["index"]
            key = i, tuple(row["prefix"])
            assert key not in pairs
            choices = {}
            for move in ("check", "other"):
                record = json.loads(
                    (path / f"forced-{nodes}-{budget}" / f"{i:04}-{move}.json").read_bytes()
                )
                assert record.pop("source") == nodes
                choices[record["moves"][0]] = record
            assert len(choices) == 2
            pairs[key] = choices
        samples[nodes] = pairs
    a, b = samples.values()
    common = a.keys() & b.keys()
    shared = Counter()
    for key in common:
        both = a[key].keys() & b[key].keys()
        shared[len(both)] += 1
        for move in both:
            assert a[key][move] == b[key][move]
    return dict(histories=len(common), matches=shared)


if __name__ == "__main__":
    out = [repeat(Path(sys.argv[1]), b) for b in (20000, 80000)]
    assert out[0] == out[1]
    print(json.dumps(out[0]))
