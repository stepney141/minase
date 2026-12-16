"""Compare verification outcomes for the same history across transposition table sizes."""
from collections import Counter
from pathlib import Path
import json
import sys


def read(root, match, size, budget):
    records = {}
    for line in (root / f"{match}-{size}-{budget}.jsonl").read_bytes().splitlines():
        item = json.loads(line)
        assert item["hash_mb"] == size and item["budget"] == budget
        key = tuple(item[k] for k in ("run", "pair", "game", "hand", "role", "side", "move", "prior"))
        assert key not in records
        stats = item["stats"]
        assert stats["verified"] in {"unknown", "nomate", "mate"}
        assert (stats["verified"] == "unknown") == (stats["verification"] != "passed")
        assert int(stats["nodes"]) + int(stats["verifier_positions"]) <= int(stats["visits"]) <= budget
        assert int(stats["contradictions"]) == 0
        records[key] = stats
    return records


def measure(root, match, count):
    small, large = (read(root, match, mb, 8_388_608) for mb in (4, 64))
    longer = read(root, match, 256, 33_554_432)
    assert len(small) == count and small.keys() == large.keys()
    assert longer.keys() == {k for k, s in large.items() if s["verified"] == "unknown"}
    equal = Counter()
    residual = Counter()
    changes = Counter()
    for key, s in small.items():
        x = s["verified"]
        y = large[key]["verified"]
        z = (longer[key]["verified"] if y == "unknown" else y)
        assert len({x, y, z} - {"unknown"}) <= 1
        equal[x, y] += 1
        for field in ("visits", "nodes", "core", "reason"):
            if s[field] != large[key][field]:
                changes[field] += 1
        if s["nodes"] != large[key]["nodes"]:
            assert s["reason"] == large[key]["reason"] == "node_budget"
            assert int(s["visits"]) == int(large[key]["visits"]) == 8_388_608
        if z == "unknown":
            residual[x] += 1
        for row in (s, large[key]):
            assert row["verified"] != "mate"

    def totals(rows):
        return {field: sum(int(s[field]) for s in rows.values())
                for field in ("visits", "nodes", "verifier_positions", "store_failures")} | {
                    "failures": [[k[1], k[2], k[3], int(s["store_failures"])]
                                 for k, s in rows.items() if int(s["store_failures"])],
                    "unknown": dict(Counter(s["reason"] for s in rows.values()
                                            if s["verified"] == "unknown"))}

    print(json.dumps({"match": match, "n": count, "equal": sorted((*k, v) for k, v in equal.items()),
                      "residual": residual, "changes": changes,
                      "small": totals(small), "large": totals(large)}))


if __name__ == "__main__":
    for name, n in (("c1", 127), ("c2", 115)):
        measure(Path(sys.argv[1]), name, n)
