"""Compare aggregate work and time, keeping all eight repetitions."""
from collections import defaultdict
import json
from pathlib import Path
from statistics import median
import sys


def main(raw, checks):
    records = [json.loads(line) for line in raw.read_text().splitlines()]
    assert len(records) == 64
    signatures = {}
    for line in checks.read_text().splitlines():
        x = json.loads(line)
        if x["depth"] == 15:
            signatures[x["network"]] = x["lishogi"]
    groups = defaultdict(list)
    for r in records:
        assert r["depth"] == 15 and all(x[0] == 15 for x in r["positions"].values())
        reference = signatures[r["weight"]]
        assert r["positions"].keys() == reference.keys()
        assert r["nodes"] == sum(x[1] for x in r["positions"].values())
        if r["threads"] == 1:
            assert r["positions"] == reference
        r["other"] = sum(m[2] != reference[k][2] for k, m in r["positions"].items())
        groups[r["name"]].append(r)
    assert len(groups) == 8
    table = {}
    for label, trials in sorted(groups.items()):
        assert [r["block"] for r in trials] == list(range(8))
        table[label] = row = {}
        for attr in ("elapsed", "nps", "nodes", "other"):
            readings = [r[attr] for r in trials]
            row[attr] = [min(readings), median(readings), max(readings)]
        row["deviations"] = sum(r["other"] for r in trials)
    for a, b in [("D1P", "D1E"), ("D4P", "D1P"), ("D8P", "D1P"),
                 ("D8P", "D4P"), ("D12", "D4P"), ("D12", "D8P"), ("D12", "D1P"), ("D12E", "D1E"),
                 ("D12", "D12E"), ("G12", "G1P"), ("D12", "G12"), ("D1P", "G1P")]:
        ratios = {}
        for key in ("elapsed", "nps", "nodes"):
            values = [x[key] / y[key] for x, y in zip(groups[a], groups[b], strict=True)]
            ratios[key] = [min(values), median(values), max(values)]
            if key == "elapsed":
                ratios["faster"] = sum(v < 1 for v in values)
        table[f"{a}/{b}"] = ratios
    print(json.dumps(table, indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
